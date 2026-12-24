use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use gpui::TestAppContext;

use super::*;
use crate::{
    backup::{FsError, PrivateFs},
    github::{GithubToken, Transport},
    keychain::key_entry,
    runtime::Deps,
    status::NeedsYou,
    test_support::{Answer, EventLog, G, K, KEY, P, STATE, SYNC_ID, TOKEN, World, X, remote},
};

const PASS: &str = "a brand new passphrase";
const NEW: [u8; KEY_LEN] = [2u8; KEY_LEN];
const SALT: [u8; SALT_LEN] = [9u8; SALT_LEN];
const FILES: [(&str, &str); 1] = [("settings.json", r#"{"theme":"A"}"#)];
const W: &str = "write zenith-settings-sync:key:0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0";
const LOGIN_CALL: &str = "GET https://api.github.com/user";

#[test]
fn reseal_keeps_the_bytes_under_a_new_salt() {
    let old = remote(&FILES, 3);
    let next = reseal(&KEY, &old, 3, &SALT, &NEW).ok().expect("resealed");
    assert_eq!(open(&NEW, &next).ok(), open(&KEY, &old).ok());
    assert!(open(&NEW, &next).is_ok_and(|bytes| !bytes.is_empty()));
    assert!(matches!(open(&KEY, &next), Err(SyncError::Decrypt)));
    assert_ne!(next.kdf.salt, old.kdf.salt);
    assert_eq!(next.header().ok().map(|header| header.salt), Some(SALT));
    assert_eq!(next.sync_id, old.sync_id);
    assert_eq!(next.generation, 4);
}

#[test]
fn reseal_refuses_an_older_copy() {
    assert!(matches!(
        reseal(&KEY, &remote(&FILES, 2), 3, &SALT, &NEW),
        Err(Reseal::Older)
    ));
    let next = reseal(&KEY, &remote(&FILES, 5), 3, &SALT, &NEW);
    assert_eq!(next.ok().map(|next| next.generation), Some(6));
}

/// Records the event log at every state write, so a test can see what came before it.
struct Spy {
    inner: Arc<dyn PrivateFs + Send + Sync>,
    log: EventLog,
    writes: Arc<Mutex<Vec<Vec<String>>>>,
}

impl PrivateFs for Spy {
    fn create_dir_private(&self, path: &Path) -> Result<(), FsError> {
        self.inner.create_dir_private(path)
    }

    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        self.writes.lock().expect("lock").push(self.log.entries());
        self.inner.write_private(path, bytes)
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<String>, FsError> {
        self.inner.list_dir(path)
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError> {
        self.inner.remove_dir_all(path)
    }

    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError> {
        self.inner.read_private(path, max)
    }
}

/// A linked Mac: the gist holds generation 3 under `KEY`, the state has seen 3, the key is stored.
async fn linked(cx: &TestAppContext) -> (World, GithubClient, SyncState) {
    let world = World::new(cx);
    world.set_remote(&remote(&FILES, 3));
    world.store_state(STATE);
    world.store_key();
    let transport = Arc::new(Transport::new(world.deps.http.clone(), cx.executor()));
    let token = GithubToken::parse(TOKEN).expect("token");
    let client = GithubClient::connect(transport, token)
        .await
        .expect("client");
    let state = SyncState::from_bytes(STATE.as_bytes()).expect("state");
    (world, client, state)
}

async fn rekey(
    cx: &TestAppContext,
    deps: &Deps,
    client: &GithubClient,
    state: &SyncState,
) -> RekeyEnd {
    let mut cx = cx.to_async();
    rekey_steps(
        deps,
        client,
        state,
        &Zeroizing::new(KEY),
        Zeroizing::new(PASS.to_owned()),
        &AtomicBool::new(false),
        &mut cx,
    )
    .await
}

fn key_entry_name() -> String {
    key_entry(SYNC_ID).expect("entry")
}

fn old_key_kept(world: &World) {
    assert_eq!(
        world.keychain.get(&key_entry_name()),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
}

fn done(end: RekeyEnd) -> (SyncState, Zeroizing<[u8; KEY_LEN]>, Option<Status>) {
    match end {
        RekeyEnd::Done(state, key, status) => (state, key, status),
        _ => panic!("the rekey did not finish"),
    }
}

#[gpui::test]
async fn rekey_patches_before_the_keychain(cx: &mut TestAppContext) {
    let (world, client, state) = linked(cx).await;
    let writes = Arc::new(Mutex::new(Vec::new()));
    let mut deps = world.deps.clone();
    deps.state_fs = Arc::new(Spy {
        inner: world.fs.clone(),
        log: world.log.clone(),
        writes: writes.clone(),
    });
    let (saved, key, status) = done(rekey(cx, &deps, &client, &state).await);

    assert_eq!(world.events(), [LOGIN_CALL, G, G, P, K, X, W]);
    // The state file was written last: after the PATCH and the whole key replacement.
    let seen = writes.lock().expect("lock").clone();
    assert_eq!(seen, [world.events()]);
    assert_eq!(status, None);
    assert_eq!(
        (saved.generation_seen, saved.sync_id.as_deref()),
        (4, Some(SYNC_ID))
    );
    assert_eq!(world.saved_state(), Some(saved));
    let stored = world.stored_envelope();
    assert_eq!(stored.generation, 4);
    assert!(open(&key, &stored).is_ok());
    // The key is the one the stored copy's own salt and cost derive from the new passphrase.
    let header = stored.header().expect("header");
    assert_ne!(header.salt, [1u8; SALT_LEN]);
    let derived = derive_key(PASS, &header.salt, header.iterations).expect("derived");
    assert_eq!(derived.to_vec(), key.to_vec());
    assert_eq!(
        world.keychain.get(&key_entry_name()),
        Some((SYNC_ID.to_owned(), key.to_vec()))
    );
}

#[gpui::test]
async fn a_failed_patch_leaves_the_old_key(cx: &mut TestAppContext) {
    let (world, client, state) = linked(cx).await;
    let before = world.stored_envelope();
    world.fault_next_patch(Answer::status(422), false);
    let end = rekey(cx, &world.deps, &client, &state).await;

    assert!(matches!(
        end,
        RekeyEnd::Stopped(StepStop::Status(Status::Failed(Failure::Unexpected)))
    ));
    assert_eq!(world.events(), [LOGIN_CALL, G, G, P]);
    old_key_kept(&world);
    assert_eq!(world.stored_envelope(), before);
    assert_eq!(world.saved_state().map(|s| s.generation_seen), Some(3));
}

#[gpui::test]
async fn an_unclear_patch_that_landed_counts(cx: &mut TestAppContext) {
    let (world, client, state) = linked(cx).await;
    world.fault_next_patch(Answer::Down, true);
    let (saved, key, status) = done(rekey(cx, &world.deps, &client, &state).await);

    assert_eq!(world.events(), [LOGIN_CALL, G, G, P, G, K, X, W]);
    assert_eq!(status, None);
    assert_eq!(saved.generation_seen, 4);
    assert!(open(&key, &world.stored_envelope()).is_ok());
    assert_eq!(world.saved_state().map(|s| s.generation_seen), Some(4));
}

#[gpui::test]
async fn remote_changed_writes_nothing(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    // Another Mac wrote between the fetch and the PATCH.
    let (world, client, state) = linked(cx_a).await;
    world.queue_other_writes(vec![remote(&FILES, 4)]);
    let end = rekey(cx_a, &world.deps, &client, &state).await;
    assert!(matches!(end, RekeyEnd::Refused));
    assert_eq!(world.events(), [LOGIN_CALL, G, G]);
    old_key_kept(&world);
    assert_eq!(world.stored_envelope().generation, 4);
    assert_eq!(world.saved_state().map(|s| s.generation_seen), Some(3));

    // The gist is older than what this Mac has seen.
    let (world, client, state) = linked(cx_b).await;
    world.set_remote(&remote(&FILES, 2));
    let end = rekey(cx_b, &world.deps, &client, &state).await;
    assert!(matches!(end, RekeyEnd::Refused));
    assert_eq!(world.events(), [LOGIN_CALL, G]);
    old_key_kept(&world);
    assert_eq!(world.stored_envelope().generation, 2);
}

#[gpui::test]
async fn a_stale_key_says_enter_passphrase(cx: &mut TestAppContext) {
    let (world, client, state) = linked(cx).await;
    // Sealed under another key, as a Mac with another passphrase leaves it (no KDF run).
    let base = remote(&FILES, 3);
    let plain = open(&KEY, &base).expect("plaintext");
    let other = seal(&[5u8; KEY_LEN], &base.header().expect("header"), &plain).expect("sealed");
    world.set_remote(&other);
    let end = rekey(cx, &world.deps, &client, &state).await;

    assert!(matches!(
        end,
        RekeyEnd::Stopped(StepStop::Status(Status::NeedsYou(NeedsYou::Passphrase)))
    ));
    assert_eq!(world.events(), [LOGIN_CALL, G]);
    old_key_kept(&world);
    assert_eq!(world.stored_envelope(), other);
}

#[gpui::test]
async fn a_keychain_failure_after_the_patch_says_so(cx: &mut TestAppContext) {
    let (world, client, state) = linked(cx).await;
    world.keychain.fail_next_write();
    let end = rekey(cx, &world.deps, &client, &state).await;

    let RekeyEnd::KeyNotSaved(status) = end else {
        panic!("the keychain failure was not reported");
    };
    assert_eq!(status, Status::Failed(Failure::Keychain));
    assert_eq!(world.stored_envelope().generation, 4);
    assert_eq!(world.saved_state().map(|s| s.generation_seen), Some(3));
}

#[gpui::test]
async fn an_unclear_patch_leaves_the_keychain_alone(cx: &mut TestAppContext) {
    let (world, client, state) = linked(cx).await;
    // The PATCH lands but its answer is lost, and so is the confirming GET.
    world.fault_next_patch(Answer::Down, true);
    world.fault_get_after_patch(Answer::Down);
    let end = rekey(cx, &world.deps, &client, &state).await;

    let RekeyEnd::KeyNotSaved(status) = end else {
        panic!("the unclear PATCH was not reported");
    };
    assert_eq!(status, Status::Failed(Failure::Network));
    assert_eq!(world.events(), [LOGIN_CALL, G, G, P, G]);
    old_key_kept(&world);
    assert!(matches!(
        open(&KEY, &world.stored_envelope()),
        Err(SyncError::Decrypt)
    ));
    assert_eq!(world.saved_state().map(|s| s.generation_seen), Some(3));
}
