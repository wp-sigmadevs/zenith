use std::time::Duration;

use ::fs::PathEventKind;
use gpui::{Entity, TestAppContext};

use super::*;
use crate::{
    derive_key,
    keychain::{GITHUB_ENTRY, key_entry},
    status::NeedsYou,
    test_support::{
        Answer, G, K, KEY, P, S, SYNC_ID, T, U, World, configure, remote, start, tooltip,
    },
};

const PASS: &str = "a brand new passphrase";
const READY: &str = "Settings sync is on";
const SIGN_IN_AGAIN: &str = "Settings sync needs you: sign in to GitHub again";
const NETWORK: &str = "Settings sync failed: could not reach GitHub";
const KEYCHAIN_FAILED: &str = "Settings sync failed: the Keychain could not complete the request";
const PASSPHRASE: &str = "Settings sync needs you: enter your sync passphrase";

/// STATE, token and key stored, the load finished.
fn ready(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    (world, sync)
}

fn open(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| sync.open_rekey(cx));
}

/// Opens the step and submits `pass`, then lets everything that can run, run.
fn change(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, pass: &str) {
    let pass = Zeroizing::new(pass.to_owned());
    sync.update(cx, |sync, cx| sync.change_passphrase(pass, cx));
    cx.run_until_parked();
}

fn step(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Setup {
    sync.read_with(cx, |sync, _| sync.setup().clone())
}

fn busy(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> bool {
    sync.read_with(cx, |sync, _| sync.is_busy())
}

fn wait(cx: &mut TestAppContext, secs: u64) {
    cx.executor().advance_clock(Duration::from_secs(secs));
    cx.run_until_parked();
}

fn key_entry_of(world: &World) -> Option<(String, Vec<u8>)> {
    world.keychain.get(&key_entry(SYNC_ID).expect("entry"))
}

fn synced(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> bool {
    sync.read_with(cx, |sync, _| matches!(sync.status(), Status::Synced(_)))
}

/// The rekey is on its way to the PATCH, which answers 10 s later: the task is writing.
fn writing(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    world.slow_next_patch(Duration::from_secs(10));
    change(cx, &sync, PASS);
    assert!(sync.read_with(cx, |sync, _| sync.setup_finishing() && sync.rekey_running()));
    (world, sync)
}

#[gpui::test]
async fn change_passphrase_ends_with_the_new_key(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    assert_eq!(
        step(cx, &sync),
        Setup::Rekey {
            login: "octo-cat".to_owned(),
            error: None
        }
    );
    change(cx, &sync, PASS);

    assert_eq!(step(cx, &sync), Setup::Rekeyed);
    assert!(!busy(cx, &sync));
    // Session and Keychain hold the key the stored copy's own salt derives from the passphrase.
    let stored = world.stored_envelope();
    let header = stored.header().expect("header");
    let derived = derive_key(PASS, &header.salt, header.iterations).expect("derived");
    assert_eq!(stored.generation, 4);
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(*derived));
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), derived.to_vec()))
    );
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.session.state.clone()),
        world.saved_state()
    );
    assert_eq!(
        world.saved_state().map(|state| state.generation_seen),
        Some(4)
    );
    let debug = sync.read_with(cx, |sync, _| format!("{sync:?}"));
    assert!(!debug.contains(PASS), "{debug}");

    // The next run opens the gist with the new key.
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(synced(cx, &sync), "{:?}", tooltip(cx, &sync));
}

#[gpui::test]
async fn too_short_no_request(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    let requests = world.http.count();
    let events = world.events();
    change(cx, &sync, "eleven char");

    assert_eq!(
        step(cx, &sync),
        Setup::Rekey {
            login: "octo-cat".to_owned(),
            error: Some(SetupError::TooShort)
        }
    );
    assert_eq!(world.http.count(), requests);
    assert_eq!(world.events(), events);
    assert!(!busy(cx, &sync));
}

#[gpui::test]
async fn rekey_only_from_ready_or_synced(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    // No step open: a passphrase starts nothing.
    let requests = world.http.count();
    change(cx, &sync, PASS);
    assert_eq!(world.http.count(), requests);
    assert!(!busy(cx, &sync));

    // A conflict is waiting for the user.
    sync.update(cx, |sync, cx| {
        sync.set_status(Status::NeedsYou(NeedsYou::Conflict), cx);
    });
    open(cx, &sync);
    assert_eq!(step(cx, &sync), Setup::None);

    // A run is under way.
    sync.update(cx, |sync, cx| sync.set_status(Status::Ready, cx));
    world.slow_next_get(Duration::from_secs(10));
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(busy(cx, &sync));
    open(cx, &sync);
    assert_eq!(step(cx, &sync), Setup::None);

    // Synced is as good as Ready.
    wait(cx, 10);
    assert!(synced(cx, &sync));
    open(cx, &sync);
    assert!(matches!(step(cx, &sync), Setup::Rekey { error: None, .. }));
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));

    // Sync is off.
    configure(cx, Some(false), None);
    open(cx, &sync);
    assert_eq!(step(cx, &sync), Setup::None);
}

#[gpui::test]
async fn unauthorized_to_token_rejected(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    world.http.queue(Answer::status(401));
    change(cx, &sync, PASS);

    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert_eq!(step(cx, &sync), Setup::None);
    assert!(!busy(cx, &sync));
    assert_eq!(
        world.keychain.get(GITHUB_ENTRY),
        None,
        "the token is deleted"
    );
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
    assert_eq!(world.stored_envelope().generation, 3);
}

#[gpui::test]
async fn escape_before_the_patch_writes_nothing(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    let pass = Zeroizing::new(PASS.to_owned());
    sync.update(cx, |sync, cx| sync.change_passphrase(pass, cx));
    cx.executor().tick();
    assert!(busy(cx, &sync));
    assert!(!sync.read_with(cx, |sync, _| sync.setup_finishing()));
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    wait(cx, 60);

    assert!(world.events().iter().all(|event| event != P));
    assert_eq!(world.stored_envelope().generation, 3);
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
    assert!(!busy(cx, &sync));
    assert_eq!(step(cx, &sync), Setup::None);
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(KEY));
}

#[gpui::test]
async fn escape_after_the_patch_finishes_and_never_reopens(cx: &mut TestAppContext) {
    let (world, sync) = writing(cx);
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert_eq!(step(cx, &sync), Setup::None);
    assert!(busy(cx, &sync), "the task is not dropped");

    wait(cx, 10);
    assert!(!busy(cx, &sync));
    assert_eq!(step(cx, &sync), Setup::None, "a closed step stays closed");
    assert_eq!(world.stored_envelope().generation, 4);
    let key = sync.read_with(cx, |sync, _| sync.key()).expect("a key");
    assert_ne!(key, KEY);
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), key.to_vec()))
    );
    assert_eq!(
        world.saved_state().map(|state| state.generation_seen),
        Some(4)
    );
}

#[gpui::test]
async fn sign_out_and_off_wait_for_a_writing_rekey(cx: &mut TestAppContext) {
    let (world, sync) = writing(cx);
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(
        world.keychain.get(GITHUB_ENTRY).is_some(),
        "the token stays"
    );
    assert!(busy(cx, &sync));

    configure(cx, Some(false), None);
    assert_eq!(tooltip(cx, &sync), None);
    assert!(busy(cx, &sync), "the rekey was not dropped");

    wait(cx, 10);
    assert!(!busy(cx, &sync));
    assert_eq!(tooltip(cx, &sync), None, "off stays off");
    assert!(!sync.read_with(cx, |sync, _| sync.has_client()));
    assert_eq!(world.stored_envelope().generation, 4);
    assert_eq!(
        world.saved_state().map(|state| state.generation_seen),
        Some(4)
    );
    let stored = key_entry_of(&world).map(|(_, key)| key);
    assert!(
        stored.is_some_and(|key| key != KEY.to_vec()),
        "the new key is stored"
    );
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

#[gpui::test]
async fn a_trigger_during_a_rekey_runs_after_it(cx: &mut TestAppContext) {
    let (world, sync) = writing(cx);
    let requests = world.http.count();
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(
        world.http.count(),
        requests,
        "nothing runs beside the rekey"
    );

    wait(cx, 10);
    let events = world.events();
    let patch = events
        .iter()
        .rposition(|event| event == P)
        .expect("the PATCH");
    assert!(
        events.iter().skip(patch + 1).any(|event| event == G),
        "a run followed: {events:?}"
    );
    assert!(synced(cx, &sync), "{:?}", tooltip(cx, &sync));
}

#[gpui::test]
async fn key_not_saved_drops_the_memory_key_and_keeps_the_keychain(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    let before = world.events().len();
    // The PATCH lands but its answer is lost, and so is the confirming GET.
    world.fault_next_patch(Answer::Down, true);
    world.fault_get_after_patch(Answer::Down);
    change(cx, &sync, PASS);

    assert_eq!(world.events()[before..], [G, G, P, G]);
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), None);
    assert_eq!(step(cx, &sync), Setup::None, "the change is never claimed");
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(NETWORK));
    assert!(!busy(cx, &sync));
    assert_eq!(
        world.saved_state().map(|state| state.generation_seen),
        Some(3)
    );
}

#[gpui::test]
async fn key_not_saved_when_the_keychain_write_fails(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    world.keychain.fail_next_write();
    change(cx, &sync, PASS);

    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), None);
    assert_eq!(step(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));
    assert_eq!(world.stored_envelope().generation, 4);

    // The reload finds no key and asks for the passphrase.
    sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(PASSPHRASE));
}

#[gpui::test]
async fn uses_the_latest_state(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    // A run ends after the step opened: it pushes a file and moves the state on.
    world.write_config("settings.json", r#"{"theme":"A"}"#);
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(synced(cx, &sync), "{:?}", tooltip(cx, &sync));
    assert!(matches!(step(cx, &sync), Setup::Rekey { .. }));
    let ran = sync
        .read_with(cx, |sync, _| sync.session.state.clone())
        .expect("state");
    assert_eq!(ran.generation_seen, 4);
    assert!(ran.files.contains_key("settings.json"));

    change(cx, &sync, PASS);
    assert_eq!(step(cx, &sync), Setup::Rekeyed);
    let saved = world.saved_state().expect("state");
    assert_eq!(world.stored_envelope().generation, 5);
    assert_eq!(saved.generation_seen, 5);
    assert_eq!(saved.files, ran.files, "the bases of the run are kept");
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.session.state.clone()),
        Some(saved)
    );
}

/// A trigger that queued behind a rekey that is still deriving is not lost when Esc drops the rekey.
#[gpui::test]
async fn escape_before_the_patch_starts_the_queued_run(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    let pass = Zeroizing::new(PASS.to_owned());
    sync.update(cx, |sync, cx| sync.change_passphrase(pass, cx));
    cx.executor().tick();
    assert!(busy(cx, &sync));
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    assert!(sync.read_with(cx, |sync, _| sync.queued.is_some()));
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    cx.run_until_parked();

    assert_eq!(world.events(), [S, T, U, K, G], "one run, no PATCH");
    assert!(sync.read_with(cx, |sync, _| sync.queued.is_none()));
    assert!(synced(cx, &sync), "{:?}", tooltip(cx, &sync));
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(KEY));
}

/// Switching sync off before the PATCH drops the rekey: nothing is written and off stays off.
#[gpui::test]
async fn off_before_the_patch_drops_the_rekey(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    let pass = Zeroizing::new(PASS.to_owned());
    sync.update(cx, |sync, cx| sync.change_passphrase(pass, cx));
    cx.executor().tick();
    assert!(busy(cx, &sync));
    assert!(!sync.read_with(cx, |sync, _| sync.setup_finishing()));
    configure(cx, Some(false), None);
    wait(cx, 60);

    assert!(world.events().iter().all(|event| event != P));
    assert_eq!(world.stored_envelope().generation, 3);
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
    assert!(!busy(cx, &sync));
    assert_eq!(tooltip(cx, &sync), None, "off stays off");
    assert_eq!(step(cx, &sync), Setup::None);
}

/// A file change that settles during a writing rekey waits, then its run follows the rekey.
#[gpui::test]
async fn a_file_change_during_a_rekey_runs_after_it(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert!(synced(cx, &sync));
    open(cx, &sync);
    world.slow_next_patch(Duration::from_secs(10));
    change(cx, &sync, PASS);
    assert!(sync.read_with(cx, |sync, _| sync.setup_finishing()));

    world.write_config("settings.json", r#"{"theme":"A"}"#);
    world.emit("settings.json", PathEventKind::Changed);
    cx.run_until_parked();
    let requests = world.http.count();
    wait(cx, 6);
    assert_eq!(
        world.http.count(),
        requests,
        "nothing runs beside the rekey"
    );

    wait(cx, 5);
    let events = world.events();
    let patch = events
        .iter()
        .position(|event| event == P)
        .expect("the PATCH");
    assert!(
        events.iter().skip(patch + 1).any(|event| event == G),
        "a run followed: {events:?}"
    );
    assert_eq!(world.stored_envelope().generation, 5);
}

/// Another Mac wrote after the rekey read the gist: nothing is written, and `Changed` shows only
/// while the step is open.
#[gpui::test]
async fn refused_shows_changed_only_while_open(
    cx_open: &mut TestAppContext,
    cx_closed: &mut TestAppContext,
) {
    let (world, sync) = ready(cx_open);
    open(cx_open, &sync);
    world.queue_other_writes(vec![remote(&[], 4)]);
    change(cx_open, &sync, PASS);
    assert_eq!(
        step(cx_open, &sync),
        Setup::Rekey {
            login: "octo-cat".to_owned(),
            error: Some(SetupError::Changed)
        }
    );
    assert!(world.events().iter().all(|event| event != P));
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
    assert_eq!(sync.read_with(cx_open, |sync, _| sync.key()), Some(KEY));
    assert!(!busy(cx_open, &sync));

    // Synthetic: `clear_setup` stands in for an Esc that lands after the task set `writing` (the
    // step is closed while the task still waits for its first answer).
    let (world, sync) = ready(cx_closed);
    open(cx_closed, &sync);
    world.slow_next_get(Duration::from_secs(5));
    world.queue_other_writes(vec![remote(&[], 4)]);
    change(cx_closed, &sync, PASS);
    sync.update(cx_closed, |sync, cx| sync.clear_setup(cx));
    wait(cx_closed, 5);
    assert_eq!(
        step(cx_closed, &sync),
        Setup::None,
        "a closed step stays closed"
    );
    assert!(world.events().iter().all(|event| event != P));
    assert!(!busy(cx_closed, &sync));
}

/// A failure before the PATCH is the status, and the step closes.
#[gpui::test]
async fn a_failed_fetch_closes_the_step_with_the_status(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx);
    open(cx, &sync);
    world.http.queue(Answer::Down);
    change(cx, &sync, PASS);

    assert_eq!(step(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(NETWORK));
    assert!(!busy(cx, &sync));
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), KEY.to_vec()))
    );
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(KEY));
    assert_eq!(world.stored_envelope().generation, 3);
}
