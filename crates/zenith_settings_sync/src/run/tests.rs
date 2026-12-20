use std::{
    collections::HashMap,
    fs,
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
    sync::{Mutex, atomic::AtomicBool},
    time::Duration,
};

use chrono::TimeZone as _;
use gpui::{Entity, TestAppContext};
use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::{
    Header, Redacted,
    keychain::key_entry,
    runtime::SettingsSync,
    state::FileBase,
    test_support::{
        Answer, D, G, K, KEY, P, S, STATE, SYNC_ID, T, U, World, all_kinds, bases, configure,
        configure_with, remote, session, start, tooltip,
    },
};

const OLD: &str = r#"{"theme":"A"}"#;
const NEW: &str = r#"{"theme":"B"}"#;
const EDIT: &str = r#"{"theme":"C"}"#;
const X: &str = r#"{"php":{}}"#;
const RUN: &str = "/settings_sync/backups/20261215T122900Z";
const SYNCED: &str = "Settings synced 12:29";
const READY: &str = "Settings sync is on";
const FILES: [(&str, &str); 2] = [("settings.json", OLD), ("snippets/php.json", X)];

const CONFLICT: &str = "Settings sync needs you: resolve a sync conflict";
const EXEC: &str = "Settings sync needs you: confirm settings that run commands";
const ROLLBACK: &str = "Settings sync needs you: the settings on GitHub are older than this Mac's";
const UPDATE: &str = "Settings sync needs you: update Zenith to sync";
const GIST_GONE: &str = "Settings sync needs you: the sync gist was not found";
const TOO_MANY: &str = "Settings sync needs you: more than 300 files to sync";
const FOLDER: &str = "Settings sync failed: the settings folder is unavailable";
const REMOTE_INVALID: &str = "Settings sync failed: the settings on GitHub are not valid";
const KEPT_CHANGING: &str = "Settings sync failed: the settings on GitHub kept changing";
const LOCAL_WRITE: &str = "Settings sync failed: could not update your settings files";
const NETWORK: &str = "Settings sync failed: could not reach GitHub";
const UNEXPECTED: &str = "Settings sync failed: GitHub answered in an unexpected way";
const PASSPHRASE: &str = "Settings sync needs you: enter your sync passphrase";

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// The loaded session of a machine that finished setup, with `state` stored.
fn ready(cx: &mut TestAppContext, world: &World, state: &str) -> Entity<SettingsSync> {
    world.store_state(state);
    world.store_token();
    world.store_key();
    let sync = start(cx, world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    sync
}

fn go(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    cx.run_until_parked();
}

/// The events after the load.
fn after_ready(world: &World) -> Vec<String> {
    world.events()[4..].to_vec()
}

fn state_bytes(world: &World) -> Option<Vec<u8>> {
    world.fs.get(&world.state_path())
}

fn report(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Option<RunReport> {
    sync.read_with(cx, |sync, _| sync.last_run().cloned())
}

fn text(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> String {
    tooltip(cx, sync).unwrap_or_default()
}

#[test]
fn pure_run_values_are_exact() {
    assert_eq!(machine_tag("abc"), "ba7816bf");
    assert_eq!(machine_tag(""), "e3b0c442");
    for host in ["abc", ""] {
        Payload::build(
            "2026-12-15T10:00:00Z",
            &machine_tag(host),
            Default::default(),
            Vec::new(),
        )
        .unwrap();
    }
    let rows = [
        (Status::NeedsYou(NeedsYou::Conflict), CONFLICT),
        (Status::NeedsYou(NeedsYou::ConfirmExec), EXEC),
        (Status::NeedsYou(NeedsYou::Rollback), ROLLBACK),
        (Status::NeedsYou(NeedsYou::UpdateZenith), UPDATE),
        (Status::NeedsYou(NeedsYou::GistGone), GIST_GONE),
        (Status::NeedsYou(NeedsYou::TooManyFiles), TOO_MANY),
        (Status::Failed(Failure::Folder), FOLDER),
        (Status::Failed(Failure::RemoteInvalid), REMOTE_INVALID),
        (Status::Failed(Failure::KeptChanging), KEPT_CHANGING),
        (
            Status::Failed(Failure::Backup),
            "Settings sync failed: could not back up your settings",
        ),
        (Status::Failed(Failure::LocalWrite), LOCAL_WRITE),
        (
            Status::Failed(Failure::TooLarge),
            "Settings sync failed: your settings are too large to sync",
        ),
        (
            Status::Failed(Failure::StateWrite),
            "Settings sync failed: could not save the sync state file",
        ),
    ];
    for (status, expected) in rows {
        assert_eq!(status.tooltip().as_deref(), Some(expected), "{status:?}");
        assert_eq!(status.label(), status.tooltip(), "{status:?}");
        assert!(!expected.contains("Zed"), "{status:?}");
    }
}

#[gpui::test]
async fn push_sends_stripped_local_and_bumps_generation(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", r#"{"theme":"B","api_key":"sk-LOCAL"}"#);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, P]);
    let payload = world.stored_payload();
    let pushed = payload.text("settings.json").unwrap();
    assert_eq!(parse(pushed), parse(NEW));
    assert!(!pushed.contains("sk-LOCAL"));
    let json = serde_json::to_value(&payload).unwrap();
    assert_eq!(json["written_at"], "2026-12-15T12:29:00Z");
    assert_eq!(json["machine"], "ba7816bf");
    assert_eq!(json["extensions"], serde_json::json!(["php"]));
    assert_eq!(world.stored_envelope().generation, 4);
    let state = world.saved_state().unwrap();
    assert_eq!(state.generation_seen, 4);
    assert_eq!(state.files["settings.json"], FileBase::new(pushed));
    assert_eq!(
        world.read_config("settings.json").as_deref(),
        Some(r#"{"theme":"B","api_key":"sk-LOCAL"}"#)
    );
    assert_eq!(text(cx, &sync), SYNCED);
    assert!(report(cx, &sync).unwrap().pushed);
}

#[gpui::test]
async fn pull_backs_up_writes_and_skips_patch(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", NEW)], 5));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G]);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(NEW));
    assert_eq!(
        world.fs.get(&Path::new(RUN).join("settings.json")),
        Some(OLD.as_bytes().to_vec())
    );
    let state = world.saved_state().unwrap();
    assert_eq!(state.generation_seen, 5);
    assert_eq!(state.files["settings.json"], FileBase::new(NEW));
    assert_eq!(text(cx, &sync), SYNCED);
    assert!(!report(cx, &sync).unwrap().pushed);
}

#[gpui::test]
async fn carried_paths_stay_in_gist_and_state(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    // (a) keymap switched off, a case clash, a template.
    let cx = cx_a;
    let world = World::new(cx);
    let remote_files = [
        ("settings.json", OLD),
        ("keymap.json", "[]"),
        ("snippets/php.json", X),
        ("templates/PHP Class.php", "x"),
    ];
    world.set_remote(&remote(&remote_files, 3));
    world.write_config("settings.json", NEW);
    world.write_config("snippets/PHP.json", "{}");
    let sync = ready(cx, &world, &bases(&remote_files));
    configure_with(cx, |sync| sync.keymap = Some(false));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, P]);
    let payload = world.stored_payload();
    assert_eq!(payload.text("settings.json"), Some(NEW));
    assert_eq!(
        payload.paths().collect::<Vec<_>>(),
        [
            "keymap.json",
            "settings.json",
            "snippets/php.json",
            "templates/PHP Class.php"
        ]
    );
    let state = world.saved_state().unwrap();
    for (path, text) in &remote_files[1..] {
        assert_eq!(payload.text(path), Some(*text), "{path}");
        assert_eq!(state.files[*path], FileBase::new(text), "{path}");
    }
    assert!(world.read_config("keymap.json").is_none());
    assert!(!world.config_path("templates").exists());
    let carried = report(cx, &sync).unwrap().carried;
    assert_eq!(
        carried,
        BTreeMap::from([
            ("keymap.json".to_string(), Carry::NotSynced),
            ("snippets/PHP.json".to_string(), Carry::CaseClash),
            ("snippets/php.json".to_string(), Carry::CaseClash),
            ("templates/PHP Class.php".to_string(), Carry::NotSynced),
        ])
    );

    // (b) a file that is not UTF-8, a linked snippets folder.
    let cx = cx_b;
    let world = World::new(cx);
    let remote_files = [
        ("settings.json", OLD),
        ("themes/t.json", r#"{"t":1}"#),
        ("snippets/a.json", "{}"),
    ];
    world.set_remote(&remote(&remote_files, 3));
    world.write_config("settings.json", NEW);
    fs::create_dir_all(world.config_path("themes")).unwrap();
    fs::write(world.config_path("themes/t.json"), [0xff, 0xfe, 0x7b, 0x7d]).unwrap();
    let elsewhere = world.dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("x.json"), "{}").unwrap();
    symlink(&elsewhere, world.config_path("snippets")).unwrap();
    let sync = ready(cx, &world, &bases(&remote_files));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, P]);
    let payload = world.stored_payload();
    assert_eq!(payload.text("settings.json"), Some(NEW));
    let state = world.saved_state().unwrap();
    for (path, text) in &remote_files[1..] {
        assert_eq!(payload.text(path), Some(*text), "{path}");
        assert_eq!(state.files[*path], FileBase::new(text), "{path}");
    }
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(elsewhere.join("x.json")).unwrap(), "{}");
    assert_eq!(
        report(cx, &sync).unwrap().carried,
        BTreeMap::from([
            (
                "themes/t.json".to_string(),
                Carry::Unread(LocalSkip::NotUtf8)
            ),
            ("snippets/a.json".to_string(), Carry::FolderUnread),
        ])
    );
}

/// Writes `EDIT` over `settings.json` just before its second read (the re-read of `apply_local`).
struct Racing<'a> {
    inner: &'a DiskPrivateFs,
    reads: Mutex<HashMap<PathBuf, usize>>,
    root: PathBuf,
}

impl PrivateFs for Racing<'_> {
    fn create_dir_private(&self, path: &Path) -> Result<(), FsError> {
        self.inner.create_dir_private(path)
    }

    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        self.inner.write_private(path, bytes)
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<String>, FsError> {
        self.inner.list_dir(path)
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError> {
        self.inner.remove_dir_all(path)
    }

    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError> {
        let count = {
            let mut reads = self.reads.lock().unwrap();
            let count = reads.entry(path.to_path_buf()).or_default();
            *count += 1;
            *count
        };
        if count == 2 && path == self.root.join("settings.json") {
            fs::write(path, EDIT).unwrap();
        }
        self.inner.read_private(path, max)
    }
}

#[test]
fn changed_since_read_keeps_old_base() {
    let temp = TempDir::new().unwrap();
    fs::create_dir(temp.path().join("config")).unwrap();
    fs::create_dir(temp.path().join("sync")).unwrap();
    let c = fs::canonicalize(temp.path().join("config")).unwrap();
    let s = fs::canonicalize(temp.path().join("sync")).unwrap();
    fs::write(c.join("settings.json"), OLD).unwrap();
    fs::write(c.join("keymap.json"), "[]").unwrap();
    let cfs = DiskPrivateFs::new(c.clone()).unwrap();
    let sfs = DiskPrivateFs::new(s.clone()).unwrap();
    let racing = Racing {
        inner: &cfs,
        reads: Mutex::default(),
        root: c.clone(),
    };
    let state =
        SyncState::from_bytes(bases(&[("settings.json", OLD), ("keymap.json", "[]")]).as_bytes())
            .unwrap();
    let envelope = remote(&[("settings.json", NEW), ("keymap.json", "[{}]")], 3);
    let pass = local_pass(&LocalInputs {
        config_fs: &racing,
        root: &c,
        backups_fs: &sfs,
        backups_root: &s.join("backups"),
        now: chrono::Utc
            .with_ymd_and_hms(2026, 12, 15, 12, 29, 0)
            .unwrap(),
        machine: "ba7816bf",
        settings: &all_kinds(),
        key: &KEY,
        state: &state,
        remote: &envelope,
        cancel: &AtomicBool::new(false),
        answers: &RunAnswers::default(),
        extensions: None,
    })
    .unwrap();

    assert_eq!(pass.report.applied.changed, ["settings.json"]);
    assert_eq!(pass.report.applied.done, ["keymap.json"]);
    assert_eq!(fs::read_to_string(c.join("settings.json")).unwrap(), EDIT);
    assert_eq!(pass.work.files["settings.json"], FileBase::new(OLD));
    assert_eq!(pass.work.files["keymap.json"], FileBase::new("[{}]"));
    assert!(pass.next.is_none());
}

#[test]
fn a_cancelled_pass_writes_nothing() {
    let temp = TempDir::new().unwrap();
    fs::create_dir(temp.path().join("config")).unwrap();
    fs::create_dir(temp.path().join("sync")).unwrap();
    let c = fs::canonicalize(temp.path().join("config")).unwrap();
    let s = fs::canonicalize(temp.path().join("sync")).unwrap();
    fs::write(c.join("settings.json"), OLD).unwrap();
    let cfs = DiskPrivateFs::new(c.clone()).unwrap();
    let sfs = DiskPrivateFs::new(s.clone()).unwrap();
    let state = SyncState::from_bytes(bases(&[("settings.json", OLD)]).as_bytes()).unwrap();
    let envelope = remote(&[("settings.json", NEW)], 3);
    let pass = |cancel: bool| {
        local_pass(&LocalInputs {
            config_fs: &cfs,
            root: &c,
            backups_fs: &sfs,
            backups_root: &s.join("backups"),
            now: chrono::Utc
                .with_ymd_and_hms(2026, 12, 15, 12, 29, 0)
                .unwrap(),
            machine: "ba7816bf",
            settings: &all_kinds(),
            key: &KEY,
            state: &state,
            remote: &envelope,
            cancel: &AtomicBool::new(cancel),
            answers: &RunAnswers::default(),
            extensions: None,
        })
    };

    let cancelled = pass(true);
    assert!(matches!(cancelled, Err(RunError::Cancelled)));
    assert_eq!(fs::read_to_string(c.join("settings.json")).unwrap(), OLD);
    assert!(!s.join("backups").exists(), "no backup is made either");

    let done = pass(false).unwrap();
    assert_eq!(done.report.applied.done, ["settings.json"]);
    assert_eq!(fs::read_to_string(c.join("settings.json")).unwrap(), NEW);
}

#[gpui::test]
async fn rename_is_saved_by_the_run(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", OLD);
    world.set_gist_owner("octo-kat");
    world
        .http
        .queue(Answer::user(r#"{"login":"octo-kat","id":583231}"#));
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    assert_eq!(
        world.saved_state().unwrap().login.as_deref(),
        Some("octo-cat")
    );
    go(cx, &sync);

    assert_eq!(world.events(), [S, T, U, K, G]);
    let state = world.saved_state().unwrap();
    assert_eq!(state.login.as_deref(), Some("octo-kat"));
    assert_eq!(state.user_id, Some(583_231));
    assert_eq!(text(cx, &sync), SYNCED);
}

/// Row 7 and 8: a remote that has `snippets/php.json` with no local copy and no base, and a
/// local `settings.json` to push.
fn racing_world(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.set_remote(&remote(&FILES, 3));
    world.write_config("settings.json", r#"{"theme":"B","api_key":"sk-LOCAL"}"#);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    (world, sync)
}

#[gpui::test]
async fn remote_changed_retries_then_pushes(cx: &mut TestAppContext) {
    let (world, sync) = racing_world(cx);
    world.queue_other_writes(vec![remote(&FILES, 4)]);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, G, G, P]);
    assert_eq!(world.read_config("snippets/php.json").as_deref(), Some(X));
    let payload = world.stored_payload();
    assert_eq!(world.stored_envelope().generation, 5);
    assert_eq!(payload.text("snippets/php.json"), Some(X));
    let state = world.saved_state().unwrap();
    assert_eq!(state.generation_seen, 5);
    assert_eq!(state.files["snippets/php.json"], FileBase::new(X));
    assert_eq!(
        state.files["settings.json"],
        FileBase::new(payload.text("settings.json").unwrap())
    );
    // The retry started from the pull bases of the first pass: the file is settled, not re-planned.
    let plans = report(cx, &sync).unwrap().plans;
    let php = plans.iter().find(|plan| plan.path == "snippets/php.json");
    assert_eq!(php.map(|plan| &plan.action), Some(&FileAction::Nothing));
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn remote_changed_three_times_saves_nothing(cx: &mut TestAppContext) {
    let (world, sync) = racing_world(cx);
    world.queue_other_writes((4..=9).map(|gen_| remote(&FILES, gen_)).collect());
    let before = state_bytes(&world);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, G, G, G, G]);
    assert_eq!(text(cx, &sync), KEPT_CHANGING);
    assert_eq!(world.read_config("snippets/php.json").as_deref(), Some(X));
    assert_eq!(state_bytes(&world), before);
}

#[gpui::test]
async fn unclear_patch_that_landed_counts(cx: &mut TestAppContext) {
    let (world, sync) = {
        let world = World::new(cx);
        world.set_remote(&remote(&[("settings.json", OLD)], 3));
        world.write_config("settings.json", NEW);
        let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
        (world, sync)
    };
    world.fault_next_patch(Answer::Down, true);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, P, G]);
    let state = world.saved_state().unwrap();
    assert_eq!(state.generation_seen, 4);
    assert_eq!(state.files["settings.json"], FileBase::new(NEW));
    let shown = text(cx, &sync);
    assert_eq!(shown, SYNCED);
    assert!(!shown.to_lowercase().contains("down"));
}

async fn unclear_failure(
    cx: &mut TestAppContext,
    patch: Answer,
    check: Option<Answer>,
    log: &[&str],
    shown: &str,
) {
    let world = World::new(cx);
    let old = remote(&[("settings.json", OLD)], 3);
    world.set_remote(&old);
    world.write_config("settings.json", NEW);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    world.fault_next_patch(patch, false);
    if let Some(check) = check {
        world.fault_get_after_patch(check);
    }
    let before = state_bytes(&world);
    go(cx, &sync);

    assert_eq!(after_ready(&world), log);
    assert_eq!(text(cx, &sync), shown);
    assert_eq!(state_bytes(&world), before);
    assert_eq!(world.stored_envelope(), old);
}

#[gpui::test]
async fn unclear_patch_that_did_not_land_fails(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
) {
    unclear_failure(cx_a, Answer::status(502), None, &[G, G, P, G], UNEXPECTED).await;
    unclear_failure(
        cx_b,
        Answer::Down,
        Some(Answer::Down),
        &[G, G, P, G],
        NETWORK,
    )
    .await;
    unclear_failure(cx_c, Answer::status(422), None, &[G, G, P], UNEXPECTED).await;
}

#[gpui::test]
async fn local_write_error_stops_before_patch(cx: &mut TestAppContext) {
    // 0500 does not stop root.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (world, sync) = {
        let world = World::new(cx);
        let files = [("settings.json", OLD), ("snippets/b.json", "{}")];
        world.set_remote(&remote(&files, 3));
        world.write_config("settings.json", NEW);
        fs::create_dir(world.config_path("snippets")).unwrap();
        let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
        (world, sync)
    };
    let snippets = world.config_path("snippets");
    fs::set_permissions(&snippets, fs::Permissions::from_mode(0o500)).unwrap();
    let before = state_bytes(&world);
    go(cx, &sync);
    fs::set_permissions(&snippets, fs::Permissions::from_mode(0o700)).unwrap();

    assert_eq!(after_ready(&world), [G]);
    assert_eq!(text(cx, &sync), LOCAL_WRITE);
    assert_eq!(state_bytes(&world), before);
    assert!(!snippets.join("b.json").exists());
}

/// A run against a gist that the run must refuse; nothing is written anywhere.
async fn refused(cx: &mut TestAppContext, change: impl FnOnce(&World), shown: &str) {
    let world = World::new(cx);
    // The remote differs from local, so a write before the refusal would visibly pull it.
    world.set_remote(&remote(&[("settings.json", NEW)], 2));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    change(&world);
    let before = state_bytes(&world);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G]);
    assert_eq!(text(cx, &sync), shown);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));
    assert_eq!(state_bytes(&world), before);
    assert!(
        world
            .fs
            .paths_under(Path::new("/settings_sync/backups"))
            .is_empty()
    );
    assert!(!world.events().iter().any(|event| event.starts_with("POST")));
}

fn sealed_with(key: [u8; KEY_LEN], plain: &[u8]) -> Envelope {
    let header = Header {
        iterations: crate::MIN_ITERATIONS,
        salt: [1u8; crate::SALT_LEN],
        sync_id: SYNC_ID.to_owned(),
        generation: 3,
    };
    seal(&key, &header, plain).unwrap()
}

#[gpui::test]
async fn remote_refusals_write_nothing(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
    cx_d: &mut TestAppContext,
    cx_e: &mut TestAppContext,
) {
    // (a) the remote is older than what this Mac has seen (generation 2, seen 3).
    refused(cx_a, |_| {}, ROLLBACK).await;
    // (b) another passphrase.
    refused(
        cx_b,
        |world| world.set_remote(&sealed_with([9u8; KEY_LEN], b"{}")),
        PASSPHRASE,
    )
    .await;
    // (c) sealed, but not a payload.
    refused(
        cx_c,
        |world| world.set_remote(&sealed_with(KEY, br#"{"x":1}"#)),
        REMOTE_INVALID,
    )
    .await;
    // (d) the gist is gone.
    refused(
        cx_d,
        |world| world.http.queue(Answer::status(404)),
        GIST_GONE,
    )
    .await;
    // (e) a newer envelope format.
    refused(
        cx_e,
        |world| {
            let bytes = remote(&[("settings.json", OLD)], 3).to_bytes().unwrap();
            let text = String::from_utf8(bytes).unwrap();
            world.set_remote_text(&text.replace(r#""format":1"#, r#""format":2"#));
        },
        UPDATE,
    )
    .await;
}

#[gpui::test]
async fn wrong_passphrase_keeps_the_key_entry(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&sealed_with([9u8; KEY_LEN], b"{}"));
    let sync = ready(cx, &world, STATE);
    go(cx, &sync);
    assert_eq!(text(cx, &sync), PASSPHRASE);
    assert_eq!(
        world
            .keychain
            .get(&key_entry(SYNC_ID).unwrap())
            .map(|e| e.1),
        Some(KEY.to_vec())
    );
}

#[gpui::test]
async fn github_errors_during_run(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
) {
    // (a) the token is rejected.
    let world = World::new(cx_a);
    let sync = ready(cx_a, &world, STATE);
    let before = state_bytes(&world);
    world.http.queue(Answer::status(401));
    go(cx_a, &sync);
    assert_eq!(after_ready(&world), [G, T, D]);
    assert_eq!(
        text(cx_a, &sync),
        "Settings sync needs you: sign in to GitHub again"
    );
    assert_eq!(
        world
            .keychain
            .get(&key_entry(SYNC_ID).unwrap())
            .map(|e| e.1),
        Some(KEY.to_vec())
    );
    sync.read_with(cx_a, |sync, _| assert!(!sync.has_client()));
    assert_eq!(state_bytes(&world), before);

    // (b) rate limited.
    let world = World::new(cx_b);
    let sync = ready(cx_b, &world, STATE);
    let before = state_bytes(&world);
    world.http.queue(Answer::Respond {
        status: 429,
        headers: vec![("retry-after", "120")],
        body: "",
    });
    go(cx_b, &sync);
    assert_eq!(
        text(cx_b, &sync),
        "Settings sync paused: GitHub rate limit, try again after 12:31"
    );
    assert_eq!(state_bytes(&world), before);

    // (c) the network is down: no retry on a timer.
    let world = World::new(cx_c);
    let sync = ready(cx_c, &world, STATE);
    let before = state_bytes(&world);
    world.http.queue(Answer::Down);
    go(cx_c, &sync);
    cx_c.executor().advance_clock(Duration::from_secs(600));
    cx_c.run_until_parked();
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(text(cx_c, &sync), NETWORK);
    assert_eq!(state_bytes(&world), before);
}

#[gpui::test]
async fn conflict_and_exec_wait_for_the_user(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    // (a) both sides changed `settings.json`; a new local snippet still goes up.
    let cx = cx_a;
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", NEW)], 3));
    world.write_config("settings.json", EDIT);
    world.write_config("snippets/a.json", "{}");
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, P]);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));
    assert!(
        world
            .fs
            .paths_under(Path::new("/settings_sync/backups"))
            .is_empty()
    );
    let payload = world.stored_payload();
    assert_eq!(payload.text("settings.json"), Some(NEW));
    assert_eq!(payload.text("snippets/a.json"), Some("{}"));
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(OLD)
    );
    assert_eq!(text(cx, &sync), CONFLICT);

    // (b) a pull that changes the shell waits for a confirm.
    let cx = cx_b;
    let world = World::new(cx);
    let pulled = r#"{"theme":"A","terminal":{"shell":{"program":"/bin/zsh"}}}"#;
    world.set_remote(&remote(&[("settings.json", pulled)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(OLD)
    );
    assert_eq!(text(cx, &sync), EXEC);
}

#[gpui::test]
async fn settings_folder_errors(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    // (a) the folder is gone.
    let world = World::new(cx_a);
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    let sync = ready(cx_a, &world, &bases(&[("settings.json", OLD)]));
    fs::remove_dir_all(&world.config).unwrap();
    let before = state_bytes(&world);
    go(cx_a, &sync);
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(text(cx_a, &sync), FOLDER);
    assert_eq!(state_bytes(&world), before);

    // (b) more files than sync.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    for n in 0..301 {
        world.write_config(&format!("snippets/s{n}.json"), "{}");
    }
    let sync = ready(cx_b, &world, &bases(&[("settings.json", OLD)]));
    let before = state_bytes(&world);
    go(cx_b, &sync);
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(text(cx_b, &sync), TOO_MANY);
    assert_eq!(state_bytes(&world), before);
}

#[gpui::test]
async fn run_needs_a_ready_session_and_stops_on_disable(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    // (a) no key stored: the load stops at the passphrase, and a run does nothing.
    let world = World::new(cx_a);
    world.store_state(STATE);
    world.store_token();
    let sync = start(cx_a, &world, true);
    cx_a.run_until_parked();
    let shown = text(cx_a, &sync);
    go(cx_a, &sync);
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(world.http.count(), 1);
    assert_eq!(text(cx_a, &sync), shown);
    assert_eq!(shown, PASSPHRASE);

    // (b) disabled before the run is polled.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", NEW);
    let sync = ready(cx_b, &world, &bases(&[("settings.json", OLD)]));
    let before = state_bytes(&world);
    sync.update(cx_b, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    sync.read_with(cx_b, |sync, _| assert!(sync.is_busy()));
    configure(cx_b, Some(false), None);
    cx_b.run_until_parked();
    assert_eq!(after_ready(&world), Vec::<String>::new());
    assert_eq!(tooltip(cx_b, &session(cx_b)), None);
    sync.read_with(cx_b, |sync, _| assert!(!sync.is_busy()));
    assert_eq!(state_bytes(&world), before);
}

#[test]
fn seen_after_tracks_writes_deletes_and_changes() {
    let text = |body: &str| LocalFile::Text(Redacted::new(body.to_string()));
    let local = BTreeMap::from([
        ("settings.json".to_string(), text(OLD)),
        ("keymap.json".to_string(), text("[]")),
        ("snippets/a.json".to_string(), text("{}")),
        ("snippets/b.json".to_string(), text("{}")),
        (
            "themes/t.json".to_string(),
            LocalFile::Skipped(LocalSkip::NotUtf8),
        ),
    ]);
    let write = |path: &str, body: &str| FilePlan {
        path: path.to_string(),
        action: FileAction::Write {
            text: Redacted::new(body.to_string()),
            base: FileBase::new(body),
            backup: true,
            merged: false,
            dropped: Vec::new(),
            lost_hidden: Vec::new(),
        },
    };
    let plans = [
        write("settings.json", NEW),
        FilePlan {
            path: "keymap.json".to_string(),
            action: FileAction::DeleteLocal,
        },
        write("snippets/a.json", EDIT),
    ];
    let applied = Applied {
        backup_dir: None,
        done: vec!["settings.json".to_string(), "keymap.json".to_string()],
        changed: vec!["snippets/a.json".to_string()],
    };
    let seen = seen_after(&local, &plans, &applied);
    assert_eq!(
        seen,
        BTreeMap::from([
            ("settings.json".to_string(), Some(sha256_hex(NEW))),
            ("snippets/a.json".to_string(), None),
            ("snippets/b.json".to_string(), Some(sha256_hex("{}"))),
            ("themes/t.json".to_string(), None),
        ])
    );
}

#[test]
fn r5_a_missing_local_file_is_another_conflict_than_an_empty_one() {
    let base = FileBase::new(OLD);
    let input = |local| FileInput {
        local,
        remote: Some(NEW),
        base: Some(&base),
    };
    assert_ne!(
        ConflictId::of(&input(None)),
        ConflictId::of(&input(Some("")))
    );
    assert_eq!(Sides::of(&input(None)), Sides::LocalMissing);
    assert_eq!(Sides::of(&input(Some(""))), Sides::Both);
    let no_remote = FileInput {
        local: Some(EDIT),
        remote: None,
        base: Some(&base),
    };
    assert_eq!(Sides::of(&no_remote), Sides::RemoteMissing);
}
