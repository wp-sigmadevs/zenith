use std::{collections::BTreeSet, fs, os::unix::fs::symlink, path::PathBuf, time::Duration};

use ::fs::PathEventKind;
use gpui::{Entity, TestAppContext};
use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::{
    runtime::SettingsSync,
    state::FileBase,
    status::{NeedsYou, Status},
    test_support::{
        Answer, D, G, K, P, S, STATE, T, U, USER, World, all_kinds, bases, configure,
        configure_with, remote, start, tooltip,
    },
};

const OLD: &str = r#"{"theme":"A"}"#;
const NEW: &str = r#"{"theme":"B"}"#;
const EDIT: &str = r#"{"theme":"C"}"#;
const X: &str = r#"{"php":{}}"#;
const SYNCED: &str = "Settings synced 12:29";
const SYNCING: &str = "Syncing settings…";
const PASSPHRASE: &str = "Settings sync needs you: enter your sync passphrase";
const FOLDER: &str = "Settings sync failed: the settings folder is unavailable";
const TOO_MANY: &str = "Settings sync needs you: more than 300 files to sync";
const RATE: &str = "Settings sync paused: GitHub rate limit, try again after 12:31";
/// The three merge texts of rows 6 and 7: base, local, remote and the clean merge.
const B0: &str = r#"{"theme":"A","buffer_font_size":14}"#;
const L0: &str = r#"{"theme":"B","buffer_font_size":14}"#;
const R0: &str = r#"{"theme":"A","buffer_font_size":16}"#;
const M0: &str = r#"{"theme":"B","buffer_font_size":16}"#;

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn text(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> String {
    tooltip(cx, sync).unwrap_or_default()
}

fn state_bytes(world: &World) -> Option<Vec<u8>> {
    world.fs.get(&world.state_path())
}

/// Moves the executor clock and lets everything that became due run.
fn advance(cx: &mut TestAppContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
}

/// Writes a settings file, then tells the watcher.
fn edit(cx: &mut TestAppContext, world: &World, rel: &str, body: &str) {
    world.write_config(rel, body);
    world.emit(rel, PathEventKind::Changed);
    cx.run_until_parked();
}

fn sync_now(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| sync.sync_now(cx));
}

/// Loads a stored session and lets the startup run finish.
fn load(cx: &mut TestAppContext, world: &World, state: &str) -> Entity<SettingsSync> {
    world.store_state(state);
    world.store_token();
    world.store_key();
    let sync = start(cx, world, true);
    cx.run_until_parked();
    sync
}

/// READY+: a watched world, loaded, the startup run done.
fn ready_plus(cx: &mut TestAppContext, world: &World, state: &str) -> Entity<SettingsSync> {
    let sync = load(cx, world, state);
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(world.watched_paths(), std::slice::from_ref(&world.config));
    sync
}

/// The events after READY+ (five entries).
fn since_ready(world: &World) -> Vec<String> {
    world.events().into_iter().skip(5).collect()
}

fn report_pushed(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Option<bool> {
    sync.read_with(cx, |sync, _| sync.last_run().map(|run| run.pushed))
}

#[test]
fn event_paths_are_filtered() {
    let temp = TempDir::new().unwrap();
    let c = temp.path().join("config");
    let d = temp.path().join("link");
    fs::create_dir(&c).unwrap();
    symlink(&c, &d).unwrap();
    let settings = SyncSettings {
        keymap: false,
        ..all_kinds()
    };
    let roots = [c.as_path(), d.as_path()];
    let pick = |path: PathBuf| synced_path(&path, &roots, &settings);

    let some = |text: &str| Some(text.to_string());
    assert_eq!(pick(c.join("settings.json")), some("settings.json"));
    assert_eq!(pick(d.join("settings.json")), some("settings.json"));
    assert_eq!(pick(c.join("snippets/php.json")), some("snippets/php.json"));
    assert_eq!(pick(c.join("themes/t.json")), some("themes/t.json"));
    for none in [
        c.join("keymap.json"),
        c.join(".settings.json.a1b2.tmp"),
        c.join("templates/a.php"),
        c.join("tasks.json"),
        c.join("snippets/x/y.json"),
        c.join("snippets/.DS_Store"),
        temp.path().join("outside.json"),
        c.clone(),
    ] {
        assert_eq!(pick(none.clone()), None, "{none:?}");
    }
}

#[gpui::test]
async fn startup_runs_once_after_load(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
    cx_d: &mut TestAppContext,
) {
    // (a) `sync_now` while the load is still running joins the startup run.
    let world = World::watched(cx_a).await;
    world.store_everything();
    let sync = start(cx_a, &world, true);
    sync_now(cx_a, &sync);
    assert_eq!(text(cx_a, &sync), SYNCING);
    cx_a.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert_eq!(world.http.count(), 2);
    assert_eq!(text(cx_a, &sync), SYNCED);
    assert_eq!(world.watched_paths(), std::slice::from_ref(&world.config));
    assert!(sync.read_with(cx_a, |sync, _| sync.last_run().is_some()));

    // (b) sync is off: nothing loads, nothing is watched.
    let world = World::watched(cx_b).await;
    world.store_everything();
    start(cx_b, &world, false);
    cx_b.run_until_parked();
    assert_eq!(world.events(), Vec::<String>::new());
    assert!(world.watched_paths().is_empty());

    // (c) no key: the load stops at the passphrase.
    let world = World::watched(cx_c).await;
    world.store_state(STATE);
    world.store_token();
    let sync = start(cx_c, &world, true);
    cx_c.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(text(cx_c, &sync), PASSPHRASE);
    assert!(world.watched_paths().is_empty());

    // (d) no watch handle: every automatic run is off.
    let world = World::new(cx_d);
    world.store_everything();
    let sync = start(cx_d, &world, true);
    cx_d.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(text(cx_d, &sync), "Settings sync is on");
}

#[gpui::test]
async fn edits_debounce_into_one_run(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", OLD);
    ready_plus(cx, &world, &bases(&[("settings.json", OLD)]));

    edit(cx, &world, "settings.json", NEW);
    advance(cx, 1_000);
    edit(cx, &world, "settings.json", EDIT);
    advance(cx, 1_000);
    edit(cx, &world, "settings.json", r#"{"theme":"D"}"#);
    advance(cx, 4_900);
    assert_eq!(since_ready(&world), Vec::<String>::new());
    advance(cx, 200);
    assert_eq!(since_ready(&world), [G, G, P]);
    let payload = world.stored_payload();
    assert_eq!(payload.text("settings.json"), Some(r#"{"theme":"D"}"#));
    assert_eq!(world.stored_envelope().generation, 4);
    advance(cx, 600_000);
    assert_eq!(since_ready(&world), [G, G, P]);
}

#[gpui::test]
async fn ignored_paths_never_run(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    let sync = ready_plus(cx, &world, STATE);
    configure_with(cx, |sync| sync.keymap = Some(false));
    let events = world.events();
    let requests = world.http.count();
    let shown = text(cx, &sync);

    for rel in [
        "keymap.json",
        ".settings.json.a1b2.tmp",
        "templates/a.php",
        "tasks.json",
        "snippets/x/y.json",
    ] {
        edit(cx, &world, rel, "[]");
    }
    world.emit_path(
        &world.dir.path().join("outside.json"),
        PathEventKind::Changed,
    );
    advance(cx, 60_000);

    assert_eq!(world.events(), events);
    assert_eq!(world.http.count(), requests);
    assert_eq!(text(cx, &sync), shown);
}

#[gpui::test]
async fn own_writes_echo_is_ignored(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote(&[("keymap.json", "[{}]")], 5));
    world.write_config("keymap.json", "[]");
    load(cx, &world, &bases(&[("keymap.json", "[]")]));

    // The pull, then the rerun that has nothing to push.
    assert_eq!(world.events(), [S, T, U, K, G, G]);
    assert_eq!(world.read_config("keymap.json").as_deref(), Some("[{}]"));

    // Our own write comes back as an event: no request.
    world.emit("keymap.json", PathEventKind::Changed);
    advance(cx, 60_000);
    assert_eq!(world.events(), [S, T, U, K, G, G]);

    // A real edit runs.
    edit(cx, &world, "keymap.json", "[{},{}]");
    advance(cx, 5_000);
    assert_eq!(world.events(), [S, T, U, K, G, G, G, G, P]);
    assert_eq!(world.stored_payload().text("keymap.json"), Some("[{},{}]"));
}

/// Rows 6 and 7: a clean auto-merge waits in the remote.
async fn merge_world(cx: &TestAppContext) -> World {
    let world = World::watched(cx).await;
    world.set_remote(&remote(&[("settings.json", R0)], 5));
    world.write_config("settings.json", L0);
    world
}

#[gpui::test]
async fn auto_merge_pushes_in_the_rerun(cx: &mut TestAppContext) {
    let world = merge_world(cx).await;
    let sync = load(cx, &world, &bases(&[("settings.json", B0)]));

    assert_eq!(world.events(), [S, T, U, K, G, G, G, P]);
    let local = world.read_config("settings.json").unwrap();
    assert_eq!(parse(&local), parse(M0));
    let payload = world.stored_payload();
    let pushed = payload.text("settings.json").unwrap();
    assert_eq!(parse(pushed), parse(M0));
    assert_eq!(world.stored_envelope().generation, 6);
    let state = world.saved_state().unwrap();
    assert_eq!(state.generation_seen, 6);
    assert_eq!(state.files["settings.json"], FileBase::new(pushed));
    advance(cx, 600_000);
    assert_eq!(world.events().len(), 8);
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn rerun_after_writes_is_capped(cx: &mut TestAppContext) {
    let world = merge_world(cx).await;
    let again = r#"{"theme":"A","buffer_font_size":18}"#;
    world.queue_other_writes(vec![remote(&[("settings.json", again)], 6)]);
    let sync = load(cx, &world, &bases(&[("settings.json", B0)]));

    assert_eq!(world.events(), [S, T, U, K, G, G]);
    let local = world.read_config("settings.json").unwrap();
    assert_eq!(
        parse(&local),
        parse(r#"{"theme":"B","buffer_font_size":18}"#)
    );

    // The echo of the rerun's own write, and a long wait: nothing.
    world.emit("settings.json", PathEventKind::Changed);
    advance(cx, 60_000);
    advance(cx, 600_000);
    assert_eq!(world.events(), [S, T, U, K, G, G]);

    // The merge is pushed by the next trigger.
    sync_now(cx, &sync);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, G, G, G, G, P]);
    let payload = world.stored_payload();
    assert_eq!(
        parse(payload.text("settings.json").unwrap()),
        parse(r#"{"theme":"B","buffer_font_size":18}"#)
    );
    assert_eq!(world.stored_envelope().generation, 7);
}

#[gpui::test]
async fn triggers_during_a_run_queue_one_rerun(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready_plus(cx, &world, &bases(&[("settings.json", OLD)]));
    world.slow_next_patch(Duration::from_secs(10));

    world.write_config("settings.json", NEW);
    sync_now(cx, &sync);
    cx.run_until_parked();
    advance(cx, 1_000);
    edit(cx, &world, "settings.json", EDIT);
    advance(cx, 1_000);
    sync_now(cx, &sync);
    sync_now(cx, &sync);
    cx.run_until_parked();

    advance(cx, 7_000);
    assert_eq!(since_ready(&world), [G, G, P]);
    assert_eq!(text(cx, &sync), SYNCING);
    advance(cx, 1_100);
    assert_eq!(since_ready(&world), [G, G, P, G, G, P]);
    assert_eq!(world.stored_payload().text("settings.json"), Some(EDIT));
    assert_eq!(world.stored_envelope().generation, 5);
    advance(cx, 600_000);
    assert_eq!(since_ready(&world), [G, G, P, G, G, P]);
}

#[gpui::test]
async fn rate_limit_holds_every_trigger(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.store_everything();
    world.http.queue(Answer::user(USER));
    world.http.queue(Answer::Respond {
        status: 429,
        headers: vec![("retry-after", "120")],
        body: "",
    });
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert_eq!(text(cx, &sync), RATE);
    assert_eq!(world.http.count(), 2);

    advance(cx, 10_000);
    edit(cx, &world, "settings.json", NEW);
    advance(cx, 5_000);
    assert_eq!(world.http.count(), 2);
    assert_eq!(text(cx, &sync), RATE);

    advance(cx, 45_000);
    sync_now(cx, &sync);
    cx.run_until_parked();
    assert_eq!(world.http.count(), 2);
    assert_eq!(text(cx, &sync), RATE);

    // The limit ends at 120 s: nothing starts on its own.
    advance(cx, 600_000);
    assert_eq!(world.http.count(), 2);

    edit(cx, &world, "settings.json", EDIT);
    advance(cx, 5_000);
    assert_eq!(world.events()[5..], [G, G, P]);
    assert_eq!(text(cx, &sync), "Settings synced 12:40");
}

#[gpui::test]
async fn disable_and_sign_out_stop_triggers(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    let sync = ready_plus(cx, &world, STATE);

    // (a) disable with a change waiting in the debounce.
    edit(cx, &world, "settings.json", NEW);
    advance(cx, 2_000);
    configure(cx, Some(false), None);
    advance(cx, 60_000);
    world.emit("settings.json", PathEventKind::Changed);
    advance(cx, 60_000);
    assert_eq!(tooltip(cx, &sync), None);
    assert!(world.watched_paths().is_empty());
    assert_eq!(since_ready(&world), Vec::<String>::new());

    // (b) enable: the startup run pushes the waiting file; sign out with a change waiting.
    configure(cx, Some(true), None);
    cx.run_until_parked();
    assert_eq!(world.events()[5..], [S, T, U, K, G, G, P]);
    assert_eq!(world.watched_paths(), std::slice::from_ref(&world.config));
    let seen = world.events().len();
    edit(cx, &world, "settings.json", EDIT);
    advance(cx, 2_000);
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    advance(cx, 60_000);
    assert!(world.watched_paths().is_empty());
    assert_eq!(world.events()[seen..], [T, D, S, K, crate::test_support::X]);
    assert_eq!(
        tooltip(cx, &sync),
        Status::NeedsYou(NeedsYou::SignIn).tooltip()
    );
}

#[gpui::test]
async fn disable_and_sign_out_set_the_cancel_flag(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    let sync = ready_plus(cx, &world, STATE);
    let flag = |cx: &TestAppContext| sync.read_with(cx, |sync, _| sync.cancel_flag());
    let set = |flag: &std::sync::atomic::AtomicBool| flag.load(std::sync::atomic::Ordering::SeqCst);

    // (a) disable while a run waits for GitHub.
    world.slow_next_get(Duration::from_secs(10));
    world.write_config("settings.json", NEW);
    sync_now(cx, &sync);
    cx.run_until_parked();
    let first = flag(cx);
    assert!(!set(&first), "a run in flight is not cancelled");
    configure(cx, Some(false), None);
    assert!(set(&first), "disable cancels the run");
    advance(cx, 600_000);
    assert_eq!(since_ready(&world), [G]);

    // (b) enable: the new run has a flag of its own; sign-out cancels that one.
    let seen = world.events().len();
    configure(cx, Some(true), None);
    cx.run_until_parked();
    assert_eq!(world.events()[seen..], [S, T, U, K, G, G, P]);
    world.slow_next_get(Duration::from_secs(10));
    world.write_config("settings.json", EDIT);
    sync_now(cx, &sync);
    cx.run_until_parked();
    let second = flag(cx);
    assert!(!std::sync::Arc::ptr_eq(&first, &second));
    assert!(!set(&second), "the new run starts uncancelled");
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    assert!(set(&second), "sign-out cancels the run");
    advance(cx, 600_000);
    assert_eq!(world.events()[seen..].iter().filter(|e| *e == P).count(), 1);
}

#[gpui::test]
async fn missing_config_dir_waits_for_sync_now(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    fs::remove_dir_all(&world.config).unwrap();
    let sync = load(cx, &world, STATE);
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert_eq!(text(cx, &sync), FOLDER);
    assert!(world.watched_paths().is_empty());
    assert!(!world.config.exists());

    fs::create_dir(&world.config).unwrap();
    world.write_config("settings.json", NEW);
    sync_now(cx, &sync);
    cx.run_until_parked();
    assert_eq!(world.watched_paths(), std::slice::from_ref(&world.config));
    assert_eq!(since_ready(&world), [G, G, P]);
    assert_eq!(text(cx, &sync), SYNCED);

    edit(cx, &world, "settings.json", EDIT);
    advance(cx, 5_000);
    assert_eq!(since_ready(&world), [G, G, P, G, G, P]);
}

#[gpui::test]
async fn rescan_and_root_events_always_run(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let files = [("settings.json", OLD), ("snippets/php.json", X)];
    let build = |world: &World| {
        world.set_remote(&remote(&files, 3));
        world.write_config("settings.json", OLD);
        world.write_config("snippets/php.json", X);
    };

    // (a) a rescan event with no change.
    let world = World::watched(cx_a).await;
    build(&world);
    ready_plus(cx_a, &world, &bases(&files));
    world.emit("settings.json", PathEventKind::Rescan);
    advance(cx_a, 5_000);
    assert_eq!(since_ready(&world), [G]);
    advance(cx_a, 600_000);
    assert_eq!(since_ready(&world), [G]);

    // (b) the folder is removed: only the event for the folder itself arrives.
    let world = World::watched(cx_b).await;
    build(&world);
    let sync = ready_plus(cx_b, &world, &bases(&files));
    let before = state_bytes(&world);
    fs::remove_dir_all(&world.config).unwrap();
    world.emit_path(&world.config, PathEventKind::Removed);
    advance(cx_b, 5_000);
    assert_eq!(since_ready(&world), [G]);
    assert_eq!(text(cx_b, &sync), FOLDER);
    let payload = world.stored_payload();
    assert_eq!(payload.paths().count(), 2);
    assert_eq!(state_bytes(&world), before);
    advance(cx_b, 600_000);
    assert_eq!(since_ready(&world), [G]);
}

#[test]
fn echo_check_is_exact() {
    let temp = TempDir::new().unwrap();
    let c = fs::canonicalize(temp.path()).unwrap().join("config");
    fs::create_dir_all(c.join("snippets")).unwrap();
    fs::create_dir_all(c.join("themes")).unwrap();
    fs::write(c.join("settings.json"), OLD).unwrap();
    fs::write(c.join("snippets/a.json"), "{}").unwrap();
    fs::write(c.join("snippets/b.json"), "{}").unwrap();
    let target = temp.path().join("target.json");
    fs::write(&target, OLD).unwrap();
    symlink(&target, c.join("themes/l.json")).unwrap();
    let private = DiskPrivateFs::new(c.clone()).unwrap();
    let seen: Seen = BTreeMap::from([
        ("settings.json".to_string(), Some(sha256_hex(OLD))),
        ("keymap.json".to_string(), Some(sha256_hex("[]"))),
        ("snippets/a.json".to_string(), None),
        ("themes/l.json".to_string(), Some(sha256_hex(OLD))),
    ]);
    let same = |paths: &[&str]| {
        let paths: BTreeSet<String> = paths.iter().map(|path| path.to_string()).collect();
        unchanged(&private, &c, &paths, &seen)
    };

    let mut answers = vec![same(&["settings.json"])];
    fs::write(c.join("settings.json"), "{\"theme\":\"A\"} ").unwrap();
    answers.push(same(&["settings.json"]));
    answers.push(same(&["keymap.json"]));
    answers.push(same(&["snippets/a.json"]));
    answers.push(same(&["snippets/c.json"]));
    answers.push(same(&["snippets/b.json"]));
    answers.push(same(&["themes/l.json"]));
    answers.push(same(&[]));
    // Only `snippets/b.json` is unknown now: one changed path is enough.
    fs::write(c.join("settings.json"), OLD).unwrap();
    answers.push(same(&["settings.json", "snippets/b.json"]));
    assert_eq!(
        answers,
        [true, false, false, false, true, false, false, true, false]
    );
}

#[gpui::test]
async fn a_failed_run_lets_the_next_change_run(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    let sync = ready_plus(cx, &world, STATE);

    world.write_config("settings.json", "{}");
    world.write_config("keymap.json", "[]");
    for n in 0..299 {
        world.write_config(&format!("snippets/s{n}.json"), "{}");
    }
    world.emit("snippets/s298.json", PathEventKind::Changed);
    advance(cx, 5_000);
    assert_eq!(since_ready(&world), [G]);
    assert_eq!(text(cx, &sync), TOO_MANY);

    fs::remove_file(world.config_path("snippets/s298.json")).unwrap();
    world.emit("snippets/s298.json", PathEventKind::Removed);
    advance(cx, 5_000);
    assert_eq!(since_ready(&world), [G, G, G, P]);
    assert_eq!(world.stored_payload().paths().count(), 300);
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn sync_now_runs_at_once(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
) {
    // (a) nothing changed, and the clock does not move: it still runs.
    let world = World::watched(cx_a).await;
    let sync = ready_plus(cx_a, &world, STATE);
    sync_now(cx_a, &sync);
    cx_a.run_until_parked();
    assert_eq!(since_ready(&world), [G]);
    assert_eq!(text(cx_a, &sync), SYNCED);
    assert_eq!(report_pushed(cx_a, &sync), Some(false));

    // (b) sync is off.
    let world = World::watched(cx_b).await;
    let sync = ready_plus(cx_b, &world, STATE);
    configure(cx_b, Some(false), None);
    sync_now(cx_b, &sync);
    cx_b.run_until_parked();
    assert_eq!(since_ready(&world), Vec::<String>::new());
    assert_eq!(tooltip(cx_b, &sync), None);

    // (c) the session is not ready: no key.
    let world = World::watched(cx_c).await;
    world.store_state(STATE);
    world.store_token();
    let sync = start(cx_c, &world, true);
    cx_c.run_until_parked();
    sync_now(cx_c, &sync);
    cx_c.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(text(cx_c, &sync), PASSPHRASE);
    assert!(world.watched_paths().is_empty());
}

#[gpui::test]
async fn folder_back_during_the_startup_run_is_watched(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    fs::remove_dir_all(&world.config).unwrap();
    world.store_everything();
    world.slow_next_get(Duration::from_secs(10));
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    // The startup run waits for GitHub; the folder it will read is not there yet.
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert!(world.watched_paths().is_empty());

    fs::create_dir(&world.config).unwrap();
    world.write_config("settings.json", NEW);
    sync_now(cx, &sync);
    advance(cx, 10_000);
    assert_eq!(since_ready(&world), [G, P, G]);
    assert_eq!(world.watched_paths(), std::slice::from_ref(&world.config));

    edit(cx, &world, "settings.json", EDIT);
    advance(cx, 5_000);
    assert_eq!(since_ready(&world), [G, P, G, G, G, P]);
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn a_run_answers_the_waiting_rescan(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    let sync = ready_plus(cx, &world, STATE);
    world.emit("settings.json", PathEventKind::Rescan);
    advance(cx, 1_000);
    sync_now(cx, &sync);
    cx.run_until_parked();
    assert_eq!(since_ready(&world), [G]);
    advance(cx, 600_000);
    assert_eq!(since_ready(&world), [G]);
}

#[gpui::test]
async fn a_queued_change_runs_as_the_rescan_that_joined_it(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", OLD);
    ready_plus(cx, &world, &bases(&[("settings.json", OLD)]));
    world.slow_next_patch(Duration::from_secs(10));

    // Run A starts at 5 s and sits in its PATCH until 15 s.
    edit(cx, &world, "settings.json", NEW);
    advance(cx, 6_000);
    assert_eq!(since_ready(&world), [G, G, P]);
    // The debounce of this event fires at 11 s while A runs: a queued `Change`.
    world.emit("settings.json", PathEventKind::Changed);
    cx.run_until_parked();
    advance(cx, 6_000);
    // At 12 s a file changes with no event of its own, then a rescan: pending `Rescan`.
    world.write_config("keymap.json", "[]");
    world.emit("settings.json", PathEventKind::Rescan);
    cx.run_until_parked();
    assert_eq!(since_ready(&world), [G, G, P]);
    // A ends at 15 s; the queued run reads every file and pushes the keymap.
    advance(cx, 3_100);
    assert_eq!(since_ready(&world), [G, G, P, G, G, P]);
    assert_eq!(world.stored_payload().text("keymap.json"), Some("[]"));
    advance(cx, 600_000);
    assert_eq!(since_ready(&world), [G, G, P, G, G, P]);
}

#[test]
fn extensions_outranks_a_change_and_loses_to_now() {
    let mut slot = Some(Trigger::Change);
    Trigger::Extensions.raise(&mut slot);
    assert_eq!(slot, Some(Trigger::Extensions));
    Trigger::Now.raise(&mut slot);
    assert_eq!(slot, Some(Trigger::Now));
    Trigger::Extensions.raise(&mut slot);
    assert_eq!(slot, Some(Trigger::Now));
    assert_eq!(
        Trigger::Change.higher(Trigger::Extensions),
        Trigger::Extensions
    );
}
