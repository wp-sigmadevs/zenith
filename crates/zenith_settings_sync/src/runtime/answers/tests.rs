use std::path::Path;

use gpui::{Entity, TestAppContext};
use serde_json::Value;

use super::*;
use crate::{
    Side,
    run::RunAnswers,
    runtime::SettingsSync,
    state::FileBase,
    test_support::{D, G, K, P, S, STATE, T, U, World, bases, configure, remote, start, tooltip},
};

const OLD: &str = r#"{"theme":"A"}"#;
const NEW: &str = r#"{"theme":"B"}"#;
const EDIT: &str = r#"{"theme":"C"}"#;
const SHELL: &str = r#"{"theme":"B","terminal":{"shell":{"program":"/bin/zsh"}}}"#;
const EVIL: &str = r#"{"theme":"B","terminal":{"shell":{"program":"/bin/evil"}}}"#;
const RUN: &str = "/settings_sync/backups/20261215T122900Z";
const SYNCED: &str = "Settings synced 12:29";
const CONFLICT: &str = "Settings sync needs you: resolve a sync conflict";
const EXEC: &str = "Settings sync needs you: confirm settings that run commands";
const ROLLBACK: &str = "Settings sync needs you: the settings on GitHub are older than this Mac's";

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ready(cx: &mut TestAppContext, world: &World, state: &str) -> Entity<SettingsSync> {
    world.store_state(state);
    world.store_token();
    world.store_key();
    let sync = start(cx, world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    sync
}

fn go(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    cx.run_until_parked();
}

fn after_ready(world: &World) -> Vec<String> {
    world.events()[4..].to_vec()
}

fn text(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> String {
    tooltip(cx, sync).unwrap_or_default()
}

/// Both sides changed `settings.json` from `OLD`: a conflict after one run.
async fn conflicted(
    cx: &mut TestAppContext,
    local: &str,
    remote_text: &str,
    base: &str,
) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", remote_text)], 3));
    world.write_config("settings.json", local);
    let sync = ready(cx, &world, &bases(&[("settings.json", base)]));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), CONFLICT);
    (world, sync)
}

/// Returns how many answers were recorded.
fn resolve(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, resolution: Resolution) -> usize {
    let id = pending(cx, sync)[0].id.clone();
    sync.update(cx, |sync, _| {
        sync.resolve_conflicts(vec![("settings.json".to_string(), id, resolution)])
    })
}

/// Approves what the dialog would have shown right now.
fn approve(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) -> usize {
    let shown = sync.read_with(cx, |sync, _| sync.pending_exec());
    sync.update(cx, |sync, _| sync.approve_exec(&shown))
}

/// `Use it anyway` for the rollback the last run refused.
fn accept(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) -> bool {
    let shown = sync.read_with(cx, |sync, _| sync.rollback()).unwrap();
    sync.update(cx, |sync, _| sync.accept_rollback(shown))
}

fn pending(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Vec<PendingConflict> {
    sync.read_with(cx, |sync, _| sync.pending_conflicts())
}

#[gpui::test]
async fn keep_local_pushes_local(cx: &mut TestAppContext) {
    let (world, sync) = conflicted(cx, EDIT, NEW, OLD).await;
    let open = pending(cx, &sync);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].path, "settings.json");
    assert_eq!(open[0].keys, ["theme".to_string()]);
    assert!(open[0].mergeable);
    assert_eq!(after_ready(&world), [G]);

    assert_eq!(resolve(cx, &sync, Resolution::KeepLocal), 1);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(world.stored_envelope().generation, 4);
    assert_eq!(
        parse(world.stored_payload().text("settings.json").unwrap()),
        parse(EDIT)
    );
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(EDIT)
    );
    assert_eq!(text(cx, &sync), SYNCED);
    assert!(pending(cx, &sync).is_empty());
}

#[gpui::test]
async fn use_remote_backs_up_then_writes(cx: &mut TestAppContext) {
    let (world, sync) = conflicted(cx, EDIT, NEW, OLD).await;
    assert!(
        world
            .fs
            .paths_under(Path::new("/settings_sync/backups"))
            .is_empty()
    );

    resolve(cx, &sync, Resolution::UseRemote);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(NEW));
    assert_eq!(
        world.fs.get(&Path::new(RUN).join("settings.json")),
        Some(EDIT.as_bytes().to_vec())
    );
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(NEW)
    );
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn merge_choices_per_key(cx: &mut TestAppContext) {
    let base = r#"{"theme":"A","ui_font_size":14}"#;
    let local = r#"{"theme":"L","ui_font_size":15}"#;
    let remote_text = r#"{"theme":"R","ui_font_size":16}"#;
    let (world, sync) = conflicted(cx, local, remote_text, base).await;
    assert_eq!(
        pending(cx, &sync)[0].keys,
        ["theme".to_string(), "ui_font_size".to_string()]
    );

    // `theme` takes the remote value; `ui_font_size` is not listed and keeps the local one.
    resolve(
        cx,
        &sync,
        Resolution::Merge(vec![("theme".to_string(), Side::Remote)]),
    );
    go(cx, &sync);

    assert_eq!(
        parse(&world.read_config("settings.json").unwrap()),
        parse(r#"{"theme":"R","ui_font_size":15}"#)
    );
    assert_eq!(
        world.fs.get(&Path::new(RUN).join("settings.json")),
        Some(local.as_bytes().to_vec())
    );
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn stale_answer_asks_again(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    // (a) the local file changed after the prompt.
    let (world, sync) = conflicted(cx_a, EDIT, NEW, OLD).await;
    resolve(cx_a, &sync, Resolution::KeepLocal);
    world.write_config("settings.json", r#"{"theme":"D"}"#);
    go(cx_a, &sync);
    assert_eq!(text(cx_a, &sync), CONFLICT);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(world.stored_payload().text("settings.json"), Some(NEW));
    assert_eq!(pending(cx_a, &sync).len(), 1);

    // (b) the remote changed after the prompt.
    let (world, sync) = conflicted(cx_b, EDIT, NEW, OLD).await;
    resolve(cx_b, &sync, Resolution::UseRemote);
    world.set_remote(&remote(&[("settings.json", r#"{"theme":"E"}"#)], 4));
    go(cx_b, &sync);
    assert_eq!(text(cx_b, &sync), CONFLICT);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));
    assert_eq!(pending(cx_b, &sync).len(), 1);
}

#[gpui::test]
async fn use_remote_with_new_command_asks_then_applies(cx: &mut TestAppContext) {
    let (world, sync) = conflicted(cx, EDIT, SHELL, OLD).await;
    resolve(cx, &sync, Resolution::UseRemote);
    go(cx, &sync);

    // The remote brings a new shell: nothing is written, the choice waits for the approval.
    assert_eq!(text(cx, &sync), EXEC);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));
    assert!(pending(cx, &sync).is_empty());
    let exec = sync.read_with(cx, |sync, _| sync.pending_exec());
    assert_eq!(exec.len(), 1);
    assert_eq!(exec[0].0, "settings.json");
    assert_eq!(exec[0].1.path, "terminal.shell");

    assert_eq!(approve(cx, &sync), 1);
    go(cx, &sync);

    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(
        parse(&world.read_config("settings.json").unwrap()),
        parse(SHELL)
    );
    assert_eq!(
        world.fs.get(&Path::new(RUN).join("settings.json")),
        Some(EDIT.as_bytes().to_vec())
    );
    assert!(sync.read_with(cx, |sync, _| sync.pending_exec()).is_empty());
}

#[gpui::test]
async fn approval_covers_only_what_was_shown(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", SHELL)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), EXEC);
    approve(cx, &sync);

    // The payload changed to another program after the prompt: it asks again, nothing is written.
    world.set_remote(&remote(&[("settings.json", EVIL)], 4));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), EXEC);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));
    let exec = sync.read_with(cx, |sync, _| sync.pending_exec());
    assert_eq!(
        exec[0].1.remote.as_deref(),
        Some(r#"{"program":"/bin/evil"}"#)
    );

    // Approving what is shown now applies it.
    approve(cx, &sync);
    go(cx, &sync);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(
        parse(&world.read_config("settings.json").unwrap()),
        parse(EVIL)
    );
}

fn seen_42() -> String {
    STATE.replace(r#""generation_seen":3"#, r#""generation_seen":42"#)
}

#[gpui::test]
async fn use_it_anyway_binds_generation_and_reseals(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    // (a) seen 42, remote 40: accepted, the older copy is republished at 43.
    let world = World::new(cx_a);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_a, &world, &seen_42());
    go(cx_a, &sync);
    assert_eq!(text(cx_a, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G]);
    let rollback = sync.read_with(cx_a, |sync, _| sync.rollback());
    assert_eq!(
        rollback,
        Some(Rollback {
            remote: 40,
            seen: 42
        })
    );

    assert!(accept(cx_a, &sync));
    go(cx_a, &sync);
    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(world.stored_envelope().generation, 43);
    assert_eq!(world.stored_payload().text("settings.json"), Some(OLD));
    assert_eq!(world.saved_state().unwrap().generation_seen, 43);
    assert_eq!(text(cx_a, &sync), SYNCED);
    assert_eq!(sync.read_with(cx_a, |sync, _| sync.rollback()), None);

    // (b) accepted for 40, but the gist is now at 39: asked again, nothing is sent.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_b, &world, &seen_42());
    go(cx_b, &sync);
    accept(cx_b, &sync);
    world.set_remote(&remote(&[("settings.json", OLD)], 39));
    go(cx_b, &sync);
    assert_eq!(text(cx_b, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(world.stored_envelope().generation, 39);
    let rollback = sync.read_with(cx_b, |sync, _| sync.rollback());
    assert_eq!(
        rollback,
        Some(Rollback {
            remote: 39,
            seen: 42
        })
    );
}

#[gpui::test]
async fn answers_dropped_on_disable(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
) {
    // (a) switch off, then on: the startup run asks the conflict again.
    let (world, sync) = conflicted(cx_a, EDIT, NEW, OLD).await;
    resolve(cx_a, &sync, Resolution::KeepLocal);
    assert_ne!(
        sync.read_with(cx_a, |sync, _| sync.answers().clone()),
        RunAnswers::default()
    );
    configure(cx_a, Some(false), None);
    assert_eq!(
        sync.read_with(cx_a, |sync, _| sync.answers().clone()),
        RunAnswers::default()
    );
    assert!(pending(cx_a, &sync).is_empty());
    configure(cx_a, Some(true), None);
    go(cx_a, &sync);
    assert_eq!(text(cx_a, &sync), CONFLICT);
    assert_eq!(world.stored_payload().text("settings.json"), Some(NEW));
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));

    // (b) sign out: the answers and a recorded rollback are gone with the session.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_b, &world, &seen_42());
    go(cx_b, &sync);
    accept(cx_b, &sync);
    assert_eq!(
        sync.read_with(cx_b, |sync, _| sync.answers().accept_rollback),
        Some(Rollback {
            remote: 40,
            seen: 42
        })
    );
    sync.update(cx_b, |sync, cx| sync.sign_out(cx));
    cx_b.run_until_parked();
    assert_eq!(
        sync.read_with(cx_b, |sync, _| sync.answers().clone()),
        RunAnswers::default()
    );
    assert_eq!(world.events()[4..], [G, T, D, S, K, crate::test_support::X]);
    assert_eq!(sync.read_with(cx_b, |sync, _| sync.rollback()), None);
    assert!(
        sync.read_with(cx_b, |sync, _| sync.pending_exec())
            .is_empty()
    );

    // (c) an approval that was recorded is gone after a switch-off.
    let world = World::new(cx_c);
    world.set_remote(&remote(&[("settings.json", SHELL)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_c, &world, &bases(&[("settings.json", OLD)]));
    go(cx_c, &sync);
    assert_eq!(text(cx_c, &sync), EXEC);
    approve(cx_c, &sync);
    assert_eq!(
        sync.read_with(cx_c, |sync, _| sync.answers().exec_approved.len()),
        1
    );
    configure(cx_c, Some(false), None);
    assert_eq!(
        sync.read_with(cx_c, |sync, _| sync.answers().clone()),
        RunAnswers::default()
    );
}

#[gpui::test]
async fn approval_binds_to_what_was_shown(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
) {
    // (a) exec: the dialog showed SHELL; the last run now holds EVIL; the approval is ignored.
    let world = World::new(cx_a);
    world.set_remote(&remote(&[("settings.json", SHELL)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_a, &world, &bases(&[("settings.json", OLD)]));
    go(cx_a, &sync);
    let shown = sync.read_with(cx_a, |sync, _| sync.pending_exec());
    assert_eq!(shown.len(), 1);
    world.set_remote(&remote(&[("settings.json", EVIL)], 4));
    go(cx_a, &sync);
    assert_eq!(sync.update(cx_a, |sync, _| sync.approve_exec(&shown)), 0);
    assert!(sync.read_with(cx_a, |sync, _| sync.answers().exec_approved.is_empty()));
    go(cx_a, &sync);
    assert_eq!(text(cx_a, &sync), EXEC);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));

    // (b) rollback: the dialog showed remote 40; the last run now holds remote 39.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_b, &world, &seen_42());
    go(cx_b, &sync);
    let shown = sync.read_with(cx_b, |sync, _| sync.rollback()).unwrap();
    world.set_remote(&remote(&[("settings.json", OLD)], 39));
    go(cx_b, &sync);
    assert!(!sync.update(cx_b, |sync, _| sync.accept_rollback(shown)));
    assert_eq!(
        sync.read_with(cx_b, |sync, _| sync.answers().accept_rollback),
        None
    );
    go(cx_b, &sync);
    assert_eq!(text(cx_b, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G, G]);
    assert_eq!(world.stored_envelope().generation, 39);

    // (c) conflict: the dialog showed one conflict; the file changed and the run found another.
    let (world, sync) = conflicted(cx_c, EDIT, NEW, OLD).await;
    let shown = pending(cx_c, &sync)[0].id.clone();
    world.write_config("settings.json", r#"{"theme":"D"}"#);
    go(cx_c, &sync);
    assert_ne!(pending(cx_c, &sync)[0].id, shown);
    let recorded = sync.update(cx_c, |sync, _| {
        sync.resolve_conflicts(vec![(
            "settings.json".to_string(),
            shown,
            Resolution::KeepLocal,
        )])
    });
    assert_eq!(recorded, 0);
    assert!(sync.read_with(cx_c, |sync, _| sync.answers().resolutions.is_empty()));
    go(cx_c, &sync);
    assert_eq!(text(cx_c, &sync), CONFLICT);
    assert_eq!(world.stored_payload().text("settings.json"), Some(NEW));
}

#[gpui::test]
async fn use_it_anyway_binds_to_seen(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &seen_42());
    go(cx, &sync);
    // The choice is made while a run that was not sent it is on its way; that run ends at 44.
    world.set_remote(&remote(&[("settings.json", OLD)], 44));
    sync.update(cx, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    accept(cx, &sync);
    cx.run_until_parked();
    assert_eq!(world.saved_state().unwrap().generation_seen, 44);

    // The gist goes back to 40, but this Mac has now seen 44: asked again, nothing is sent.
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G, G]);
    assert_eq!(world.stored_envelope().generation, 40);
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.rollback()),
        Some(Rollback {
            remote: 40,
            seen: 44
        })
    );
}

#[gpui::test]
async fn declining_exec_returns_the_file_to_the_queue(cx: &mut TestAppContext) {
    let (world, sync) = conflicted(cx, EDIT, SHELL, OLD).await;
    resolve(cx, &sync, Resolution::UseRemote);
    go(cx, &sync);
    assert_eq!(text(cx, &sync), EXEC);
    assert!(pending(cx, &sync).is_empty());

    sync.update(cx, |sync, _| sync.decline_exec("settings.json"));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), CONFLICT);
    assert_eq!(pending(cx, &sync).len(), 1);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));

    resolve(cx, &sync, Resolution::KeepLocal);
    go(cx, &sync);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(
        parse(world.stored_payload().text("settings.json").unwrap()),
        parse(EDIT)
    );
}

#[gpui::test]
async fn answers_given_during_a_run_survive_it(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    // (a) a resolution given while a run is on its way is used by the next run.
    let (world, sync) = conflicted(cx_a, EDIT, NEW, OLD).await;
    sync.update(cx_a, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    resolve(cx_a, &sync, Resolution::KeepLocal);
    cx_a.run_until_parked();
    assert_eq!(text(cx_a, &sync), CONFLICT);
    go(cx_a, &sync);
    assert_eq!(text(cx_a, &sync), SYNCED);
    assert_eq!(world.stored_envelope().generation, 4);

    // (b) so is an approval.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", SHELL)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_b, &world, &bases(&[("settings.json", OLD)]));
    go(cx_b, &sync);
    sync.update(cx_b, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    approve(cx_b, &sync);
    cx_b.run_until_parked();
    assert_eq!(text(cx_b, &sync), EXEC);
    go(cx_b, &sync);
    assert_eq!(text(cx_b, &sync), SYNCED);
    assert_eq!(
        parse(&world.read_config("settings.json").unwrap()),
        parse(SHELL)
    );
}

#[gpui::test]
async fn the_report_ends_with_the_session(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    // (a) switch off and on: nothing is pending until a run has finished.
    let (_world, sync) = conflicted(cx_a, EDIT, NEW, OLD).await;
    configure(cx_a, Some(false), None);
    configure(cx_a, Some(true), None);
    assert!(sync.read_with(cx_a, |sync, _| sync.last_run().is_none()));
    assert!(pending(cx_a, &sync).is_empty());
    assert!(sync.read_with(cx_a, |sync, _| sync.pending_exec().is_empty()));
    go(cx_a, &sync);
    assert_eq!(pending(cx_a, &sync).len(), 1);

    // (b) sign out.
    let world = World::new(cx_b);
    world.set_remote(&remote(&[("settings.json", SHELL)], 3));
    world.write_config("settings.json", OLD);
    let sync = ready(cx_b, &world, &bases(&[("settings.json", OLD)]));
    go(cx_b, &sync);
    assert_eq!(sync.read_with(cx_b, |sync, _| sync.pending_exec().len()), 1);
    sync.update(cx_b, |sync, cx| sync.sign_out(cx));
    cx_b.run_until_parked();
    assert!(sync.read_with(cx_b, |sync, _| sync.last_run().is_none()));
    assert!(sync.read_with(cx_b, |sync, _| sync.pending_exec().is_empty()));
}

const KEYMAP: &str = r#"[{"bindings":{"cmd-k":["terminal::SendText","echo hi"]}}]"#;

#[gpui::test]
async fn a_rollback_accept_does_not_outlive_an_ok_run(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &seen_42());
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);

    // The gist is fine again at 42; the accept is given while that run is on its way.
    world.set_remote(&remote(&[("settings.json", OLD)], 42));
    sync.update(cx, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    assert!(accept(cx, &sync));
    cx.run_until_parked();
    assert_eq!(text(cx, &sync), SYNCED);

    // Back at 40 with other settings: the old accept is spent, so it is refused again.
    world.set_remote(&remote(&[("settings.json", NEW)], 40));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G, G]);
    assert_eq!(world.stored_envelope().generation, 40);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));
}

#[gpui::test]
async fn approving_one_file_keeps_the_other_approval(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(
        &[("settings.json", SHELL), ("keymap.json", KEYMAP)],
        3,
    ));
    world.write_config("settings.json", OLD);
    world.write_config("keymap.json", "[]");
    let sync = ready(
        cx,
        &world,
        &bases(&[("settings.json", OLD), ("keymap.json", "[]")]),
    );
    go(cx, &sync);
    assert_eq!(text(cx, &sync), EXEC);
    let shown = sync.read_with(cx, |sync, _| sync.pending_exec());
    assert_eq!(
        shown
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["keymap.json", "settings.json"]
    );

    assert_eq!(sync.update(cx, |sync, _| sync.approve_exec(&shown[..1])), 1);
    assert_eq!(sync.update(cx, |sync, _| sync.approve_exec(&shown[1..])), 1);
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.answers().exec_approved.len()),
        2
    );
    // The same answer twice is one approval.
    assert_eq!(sync.update(cx, |sync, _| sync.approve_exec(&shown)), 2);
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.answers().exec_approved.len()),
        2
    );
    go(cx, &sync);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(world.read_config("keymap.json").as_deref(), Some(KEYMAP));
}

#[gpui::test]
async fn a_stale_decline_keeps_a_newer_resolution(cx: &mut TestAppContext) {
    let (world, sync) = conflicted(cx, EDIT, NEW, OLD).await;
    assert_eq!(resolve(cx, &sync, Resolution::KeepLocal), 1);

    // A dialog that was open on an older exec confirm declines the file: no longer held back.
    sync.update(cx, |sync, _| sync.decline_exec("settings.json"));
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.answers().resolutions.len()),
        1
    );
    go(cx, &sync);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(
        parse(world.stored_payload().text("settings.json").unwrap()),
        parse(EDIT)
    );
}

// 56.6e-3b: an answer that picks the side with no file settles the conflict.

#[gpui::test]
async fn r1_keep_local_with_no_local_file_settles_without_a_push(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", NEW)], 3));
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), CONFLICT);
    let open = pending(cx, &sync);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].sides, Sides::LocalMissing);
    assert!(!open[0].mergeable);

    assert_eq!(resolve(cx, &sync, Resolution::KeepLocal), 1);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(text(cx, &sync), SYNCED);
    assert!(pending(cx, &sync).is_empty());
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(NEW)
    );
    assert_eq!(world.read_config("settings.json"), None);

    // The conflict does not come back.
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, G]);
    assert_eq!(text(cx, &sync), SYNCED);
    assert!(pending(cx, &sync).is_empty());
}

#[gpui::test]
async fn r2_use_remote_with_no_remote_file_settles_without_a_write(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[], 3));
    world.write_config("settings.json", EDIT);
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), CONFLICT);
    let open = pending(cx, &sync);
    assert_eq!(open[0].sides, Sides::RemoteMissing);

    assert_eq!(resolve(cx, &sync, Resolution::UseRemote), 1);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(EDIT)
    );
    assert_eq!(world.read_config("settings.json").as_deref(), Some(EDIT));
    assert_eq!(world.stored_payload().text("settings.json"), None);

    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, G]);
    assert_eq!(text(cx, &sync), SYNCED);
    assert!(pending(cx, &sync).is_empty());
}

#[gpui::test]
async fn r4_each_pending_conflict_says_which_sides_hold_the_file(cx: &mut TestAppContext) {
    const KEY_REMOTE: &str = r#"[{"bindings":{"cmd-k":"editor::Fold"}}]"#;
    let world = World::new(cx);
    world.set_remote(&remote(
        &[("keymap.json", KEY_REMOTE), ("settings.json", NEW)],
        3,
    ));
    world.write_config("settings.json", EDIT);
    world.write_config("snippets/a.json", r#"{"a":2}"#);
    let sync = ready(
        cx,
        &world,
        &bases(&[
            ("keymap.json", "[]"),
            ("settings.json", OLD),
            ("snippets/a.json", r#"{"a":1}"#),
        ]),
    );
    go(cx, &sync);

    let open = pending(cx, &sync);
    assert_eq!(
        open.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(),
        ["keymap.json", "settings.json", "snippets/a.json"]
    );
    assert_eq!(
        open.iter().map(|c| c.sides).collect::<Vec<_>>(),
        [Sides::LocalMissing, Sides::Both, Sides::RemoteMissing]
    );
    assert_eq!(
        open.iter()
            .map(|c| c.outcome(&Resolution::KeepLocal))
            .collect::<Vec<_>>(),
        [
            Some(AnswerOutcome::LeaveBoth),
            Some(AnswerOutcome::Upload),
            Some(AnswerOutcome::Upload)
        ]
    );
    assert_eq!(open[1].outcome(&Resolution::Merge(Vec::new())), None);
}

#[gpui::test]
async fn n3_outcome_is_none_for_a_path_the_sync_does_not_handle(cx: &mut TestAppContext) {
    let (_world, sync) = conflicted(cx, EDIT, NEW, OLD).await;
    let mut conflict = pending(cx, &sync)[0].clone();
    assert_eq!(
        conflict.outcome(&Resolution::KeepLocal),
        Some(AnswerOutcome::Upload)
    );
    for path in ["../settings.json", "other/x.json", "settings.json.bak"] {
        conflict.path = path.to_string();
        assert_eq!(conflict.outcome(&Resolution::KeepLocal), None, "{path}");
        assert_eq!(conflict.outcome(&Resolution::UseRemote), None, "{path}");
    }
}

// 56.6e-3c-1: a push that would shrink the shared copy is held for the user.

const SYNCED4: &str =
    r#"{"theme":"One Dark","vim_mode":true,"tab_size":2,"languages":{"PHP":{"tab_size":4}}}"#;
const SMALL: &str = r#"{"theme":"Driftwood","ui_font_size":16}"#;

fn e1_shrink(held: bool) -> Option<Shrink> {
    Some(Shrink {
        names: ["languages", "tab_size", "vim_mode"]
            .map(String::from)
            .to_vec(),
        removed: 3,
        changed: 1,
        total: 4,
        held,
    })
}

/// The remote is what the last run saw (the base), and the local file is a small new one.
async fn shrunk(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", SYNCED4)], 3));
    world.write_config("settings.json", SMALL);
    let sync = ready(cx, &world, &bases(&[("settings.json", SYNCED4)]));
    go(cx, &sync);
    (world, sync)
}

#[gpui::test]
async fn r1_a_push_that_shrinks_the_remote_is_held_as_a_conflict(cx: &mut TestAppContext) {
    let (world, sync) = shrunk(cx).await;
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(world.stored_envelope().generation, 3);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(SMALL));
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(SYNCED4)
    );
    assert!(
        world
            .fs
            .paths_under(Path::new("/settings_sync/backups"))
            .is_empty()
    );
    assert_eq!(text(cx, &sync), CONFLICT);
    let open = pending(cx, &sync);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].shrink, e1_shrink(true));
    assert_eq!(open[0].sides, Sides::Both);
    assert!(!open[0].mergeable);
}

#[gpui::test]
async fn r2_keep_local_on_a_held_push_uploads_it(cx: &mut TestAppContext) {
    let (world, sync) = shrunk(cx).await;
    assert_eq!(resolve(cx, &sync, Resolution::KeepLocal), 1);
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(world.stored_envelope().generation, 4);
    assert_eq!(
        parse(world.stored_payload().text("settings.json").unwrap()),
        parse(SMALL)
    );
    assert_eq!(text(cx, &sync), SYNCED);
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, G, P, G]);
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn r3_a_local_edit_after_the_answer_asks_again(cx: &mut TestAppContext) {
    let (world, sync) = shrunk(cx).await;
    let old = pending(cx, &sync)[0].id.clone();
    assert_eq!(resolve(cx, &sync, Resolution::KeepLocal), 1);
    world.write_config(
        "settings.json",
        r#"{"theme":"Driftwood","ui_font_size":17}"#,
    );
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(text(cx, &sync), CONFLICT);
    let open = pending(cx, &sync);
    assert_eq!(open.len(), 1);
    assert_ne!(open[0].id, old);
}

#[gpui::test]
async fn r4_use_remote_on_a_held_push_backs_up_and_downloads(cx: &mut TestAppContext) {
    let (world, sync) = shrunk(cx).await;
    assert_eq!(resolve(cx, &sync, Resolution::UseRemote), 1);
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(
        parse(&world.read_config("settings.json").unwrap()),
        parse(SYNCED4)
    );
    assert_eq!(
        world.fs.get(&Path::new(RUN).join("settings.json")),
        Some(SMALL.as_bytes().to_vec())
    );
    assert_eq!(text(cx, &sync), SYNCED);
}

/// The 56.6e-3b sequence: a deleted file, `Keep local` (the base moves to the remote), and then
/// the app writes its real template back. The remote is the template plus one key of the user's
/// and another theme: too little is lost for the counts, so only the template rule holds it.
#[gpui::test]
async fn r5_a_recreated_template_does_not_overwrite_the_remote(cx: &mut TestAppContext) {
    const TEMPLATE: &str =
        include_str!("../../../../../assets/settings/initial_user_settings.json");
    let mut synced =
        match crate::jsonc::parse(TEMPLATE).map(|parsed| crate::jsonc::to_json(&parsed.root)) {
            Ok(Value::Object(object)) => object,
            other => panic!("{other:?}"),
        };
    synced.insert("vim_mode".into(), true.into());
    synced.insert("theme".into(), "One Dark".into());
    let synced = Value::Object(synced).to_string();
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", &synced)], 3));
    let sync = ready(cx, &world, &bases(&[("settings.json", OLD)]));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), CONFLICT);
    assert_eq!(resolve(cx, &sync, Resolution::KeepLocal), 1);
    go(cx, &sync);
    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(
        world.saved_state().unwrap().files["settings.json"],
        FileBase::new(&synced)
    );

    world.write_config("settings.json", TEMPLATE);
    go(cx, &sync);
    assert!(!after_ready(&world).iter().any(|event| event == P));
    assert_eq!(text(cx, &sync), CONFLICT);
    let open = pending(cx, &sync);
    let shrink = open[0].shrink.as_ref().unwrap();
    assert_eq!(shrink.names, ["vim_mode"]);
    assert_eq!((shrink.removed, shrink.changed, shrink.total), (1, 1, 11));
    assert!(shrink.held);
}

#[gpui::test]
async fn r6_a_template_keymap_over_a_bound_one_is_held(cx: &mut TestAppContext) {
    const KEYS: &str =
        r#"[{"context":"Editor","bindings":{"cmd-k":"editor::Fold","cmd-j":"editor::Unfold"}}]"#;
    let world = World::new(cx);
    world.set_remote(&remote(&[("keymap.json", KEYS)], 3));
    world.write_config(
        "keymap.json",
        include_str!("../../../../../assets/keymaps/initial.json"),
    );
    let sync = ready(cx, &world, &bases(&[("keymap.json", KEYS)]));
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(text(cx, &sync), CONFLICT);
    let open = pending(cx, &sync);
    assert_eq!(open[0].path, "keymap.json");
    assert_eq!(
        open[0].shrink,
        Some(Shrink {
            names: Vec::new(),
            removed: 2,
            changed: 0,
            total: 2,
            held: true
        })
    );
}

#[gpui::test]
async fn r7_losing_one_key_of_three_still_pushes(cx: &mut TestAppContext) {
    const REMOTE3: &str = r#"{"a":1,"b":2,"c":3}"#;
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", REMOTE3)], 3));
    world.write_config("settings.json", r#"{"a":1,"b":2}"#);
    let sync = ready(cx, &world, &bases(&[("settings.json", REMOTE3)]));
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, P]);
    assert_eq!(world.stored_envelope().generation, 4);
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn s_a_a_merge_answer_for_a_conflict_that_cannot_merge_is_ignored(cx: &mut TestAppContext) {
    let (_world, sync) = shrunk(cx).await;
    assert_eq!(resolve(cx, &sync, Resolution::Merge(Vec::new())), 0);
    assert_eq!(
        resolve(
            cx,
            &sync,
            Resolution::Merge(vec![("theme".to_string(), Side::Remote)])
        ),
        0
    );
    assert!(sync.read_with(cx, |sync, _| sync.answers().resolutions.is_empty()));
}

#[gpui::test]
async fn rollback_carries_the_saved_date_and_the_gist(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &seen_42());
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.rollback_saved_at(), None);
        assert_eq!(sync.gist_id(), Some(crate::test_support::GIST_ID));
    });
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    // The date the other machine saved the copy (`remote` writes it at 10:00 on 2026-12-15).
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.rollback_saved_at(), Some("2026-12-15T10:00:00Z"));
    });
    // It goes with the rollback: gone when the answer is accepted and the run ends well.
    assert!(accept(cx, &sync));
    go(cx, &sync);
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.rollback(), None);
        assert_eq!(sync.rollback_saved_at(), None);
    });
}

#[gpui::test]
async fn an_accept_for_one_version_does_not_accept_the_next(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &seen_42());
    go(cx, &sync);
    let shown = sync.read_with(cx, |sync, _| sync.rollback()).unwrap();
    for other in [
        Rollback {
            remote: shown.remote + 1,
            ..shown
        },
        Rollback {
            seen: shown.seen + 1,
            ..shown
        },
    ] {
        assert!(!sync.update(cx, |sync, _| sync.accept_rollback(other)));
        assert_eq!(
            sync.read_with(cx, |sync, _| sync.answers().accept_rollback),
            None
        );
    }
    assert!(sync.update(cx, |sync, _| sync.accept_rollback(shown)));
}

/// The held rollback, read once: the generations and the copy of the gist.
fn held(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> (Rollback, crate::run::CopyId) {
    sync.read_with(cx, |sync, _| {
        let held = sync.rollback_held().expect("a rollback is held");
        (held.rollback, held.copy)
    })
}

#[gpui::test]
async fn an_accept_for_one_copy_does_not_accept_another_at_the_same_generations(
    cx: &mut TestAppContext,
) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", OLD);
    let sync = ready(cx, &world, &seen_42());
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    let (shown, copy_a) = held(cx, &sync);
    assert!(sync.update(cx, |sync, _| sync.accept_rollback_copy(shown, &copy_a)));

    // Another copy of the gist, same content, same generation (a fresh seal has a fresh nonce),
    // is there when the run starts: the accept was for copy A.
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G], "nothing was sent");
    assert_eq!(world.stored_envelope().generation, 40);
    let (shown_b, copy_b) = held(cx, &sync);
    assert_eq!(shown_b, shown, "the same generations");
    assert_ne!(copy_a, copy_b, "another copy");
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.answers().accept_rollback, None);
        assert_eq!(sync.answers().accept_copy, None);
    });

    // The id of copy A does not accept copy B either; B's own id does.
    assert!(!sync.update(cx, |sync, _| sync.accept_rollback_copy(shown, &copy_a)));
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.answers().accept_rollback, None);
        assert_eq!(sync.answers().accept_copy, None);
    });
    assert!(sync.update(cx, |sync, _| sync.accept_rollback_copy(shown_b, &copy_b)));
    go(cx, &sync);
    assert_eq!(after_ready(&world), [G, G, G, G, P]);
    assert_eq!(world.stored_envelope().generation, 43);
    assert_eq!(text(cx, &sync), SYNCED);
}

#[gpui::test]
async fn the_rollback_is_read_once_and_gone_when_sync_is_off_or_signed_out(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let held_now = |cx: &TestAppContext, sync: &Entity<SettingsSync>| {
        sync.read_with(cx, |sync, _| {
            (
                sync.rollback_held().map(|held| held.rollback),
                sync.rollback(),
                sync.rollback_saved_at().map(str::to_owned),
                sync.gist_id().map(str::to_owned),
            )
        })
    };
    let shown = Some(Rollback {
        remote: 40,
        seen: 42,
    });
    for (cx, switch_off) in [(cx_a, true), (cx_b, false)] {
        let world = World::new(cx);
        world.set_remote(&remote(&[("settings.json", OLD)], 40));
        world.write_config("settings.json", OLD);
        let sync = ready(cx, &world, &seen_42());
        go(cx, &sync);
        assert_eq!(
            held_now(cx, &sync),
            (
                shown,
                shown,
                Some("2026-12-15T10:00:00Z".to_owned()),
                Some(crate::test_support::GIST_ID.to_owned())
            )
        );
        if switch_off {
            configure(cx, Some(false), None);
        } else {
            sync.update(cx, |sync, cx| sync.sign_out(cx));
            cx.run_until_parked();
        }
        assert_eq!(held_now(cx, &sync), (None, None, None, None));
    }
}

#[test]
fn copies_of_the_gist_have_their_own_ids() {
    let a = remote(&[("settings.json", OLD)], 40);
    let same_a = a.clone();
    let b = remote(&[("settings.json", OLD)], 40);
    let later = crate::envelope::Envelope {
        generation: 41,
        ..a.clone()
    };
    use crate::run::CopyId;
    assert_eq!(CopyId::of(&a), CopyId::of(&same_a));
    assert_ne!(
        CopyId::of(&a),
        CopyId::of(&b),
        "a fresh seal has a fresh nonce"
    );
    assert_ne!(CopyId::of(&a), CopyId::of(&later));
}

// 56.6e-5d-1: `Keep this Mac's copy` publishes this Mac's files over the older remote copy.

const FIVE: &str =
    r#"{"theme":"One Dark","vim_mode":true,"tab_size":2,"ui_font_size":16,"buffer_font_size":14}"#;
const SNIPPET: &str = r#"{"x":{"prefix":"p","body":"b"}}"#;

/// `bases` with the highest generation seen at 42.
fn bases_42(files: &[(&str, &str)]) -> String {
    let state = bases(files);
    let state = state.replace(r#""generation_seen":3"#, r#""generation_seen":42"#);
    assert!(state.contains(r#""generation_seen":42"#), "{state}");
    state
}

/// `Keep this Mac's copy` for the rollback the last run refused.
fn keep(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) -> bool {
    let (shown, copy) = held(cx, sync);
    sync.update(cx, |sync, _| sync.keep_local_copy(shown, &copy))
}

fn keep_local(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> bool {
    sync.read_with(cx, |sync, _| sync.answers().keep_local)
}

/// Seen 42, the gist at 40 with `remote_files`, this Mac holds `local` and the base `base`.
async fn refused(
    cx: &mut TestAppContext,
    remote_files: &[(&str, &str)],
    local: &str,
    base: &[(&str, &str)],
) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.set_remote(&remote(remote_files, 40));
    world.write_config("settings.json", local);
    let sync = ready(cx, &world, &bases_42(base));
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    (world, sync)
}

#[gpui::test]
async fn keep_this_macs_copy_republishes_local(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    world.write_config("settings.json", NEW);
    let sync = ready(cx, &world, &seen_42());
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);

    assert!(keep(cx, &sync));
    assert!(keep_local(cx, &sync));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(world.stored_envelope().generation, 43);
    assert_eq!(world.stored_payload().text("settings.json"), Some(NEW));
    assert_eq!(world.read_config("settings.json").as_deref(), Some(NEW));
    assert_eq!(world.saved_state().unwrap().generation_seen, 43);
    assert_eq!(text(cx, &sync), SYNCED);
    sync.read_with(cx, |sync, _| {
        assert_eq!(*sync.answers(), RunAnswers::default());
    });
}

#[gpui::test]
async fn keep_never_writes_a_local_file(cx: &mut TestAppContext) {
    let (world, sync) = refused(
        cx,
        &[("settings.json", OLD), ("snippets/php.json", SNIPPET)],
        NEW,
        &[("settings.json", NEW)],
    )
    .await;
    assert!(keep(cx, &sync));
    go(cx, &sync);

    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(NEW));
    assert_eq!(world.read_config("snippets/php.json"), None);
    let payload = world.stored_payload();
    assert_eq!(payload.text("snippets/php.json"), None);
    assert_eq!(payload.text("settings.json"), Some(NEW));
    assert!(
        world
            .fs
            .paths_under(Path::new("/settings_sync/backups"))
            .is_empty()
    );
}

#[gpui::test]
async fn keep_binds_to_the_copy_shown(cx: &mut TestAppContext) {
    let (world, sync) = refused(cx, &[("settings.json", OLD)], NEW, &[]).await;
    assert!(keep(cx, &sync));
    // Another copy of the gist, same content and generation, is there when the run starts.
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    go(cx, &sync);

    assert_eq!(text(cx, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(world.stored_envelope().generation, 40);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(NEW));
}

#[gpui::test]
async fn stale_keep_never_becomes_use_it_anyway(cx: &mut TestAppContext) {
    let (world, sync) = refused(cx, &[("settings.json", OLD)], NEW, &[]).await;
    let (shown, copy_a) = held(cx, &sync);
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    go(cx, &sync);
    let (_, copy_b) = held(cx, &sync);
    assert_ne!(copy_a, copy_b);
    let answers = |sync: &Entity<SettingsSync>, cx: &TestAppContext| {
        sync.read_with(cx, |sync, _| sync.answers().clone())
    };

    // A keep for the other copy or other generations records nothing at all.
    assert!(!sync.update(cx, |sync, _| sync.keep_local_copy(shown, &copy_a)));
    let other = Rollback {
        remote: shown.remote + 1,
        ..shown
    };
    assert!(!sync.update(cx, |sync, _| sync.keep_local_copy(other, &copy_b)));
    assert_eq!(answers(&sync, cx), RunAnswers::default());

    // Keep, keep again, a stale keep leaves it, a Use it anyway ends it, a Keep brings it back.
    let mut flags = vec![keep(cx, &sync), keep_local(cx, &sync)];
    assert!(!sync.update(cx, |sync, _| sync.keep_local_copy(shown, &copy_a)));
    flags.push(keep_local(cx, &sync));
    assert!(accept(cx, &sync));
    flags.push(keep_local(cx, &sync));
    // A stale Use it anyway leaves the keep alone.
    assert!(keep(cx, &sync));
    assert!(!sync.update(cx, |sync, _| sync.accept_rollback_copy(shown, &copy_a)));
    flags.push(keep_local(cx, &sync));
    assert_eq!(flags, [true, true, true, false, true]);
}

#[gpui::test]
async fn keep_skips_the_exec_gate_here(cx: &mut TestAppContext) {
    let (world, sync) = refused(
        cx,
        &[("settings.json", SHELL)],
        OLD,
        &[("settings.json", OLD)],
    )
    .await;
    assert!(keep(cx, &sync));
    go(cx, &sync);

    assert_eq!(text(cx, &sync), SYNCED);
    assert!(sync.read_with(cx, |sync, _| sync.pending_exec()).is_empty());
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));
    assert_eq!(world.stored_payload().text("settings.json"), Some(OLD));
}

#[gpui::test]
async fn keep_refused_when_this_macs_file_shrank(cx: &mut TestAppContext) {
    let (world, sync) = refused(
        cx,
        &[("settings.json", OLD)],
        "{}",
        &[("settings.json", FIVE)],
    )
    .await;
    sync.read_with(cx, |sync, _| {
        let held = sync.rollback_held().unwrap();
        assert_eq!(held.keep_blocked, ["settings.json".to_string()]);
    });
    assert!(!keep(cx, &sync));
    sync.read_with(cx, |sync, _| {
        assert_eq!(*sync.answers(), RunAnswers::default());
    });
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(world.stored_envelope().generation, 40);
}

#[gpui::test]
async fn keep_rechecked_in_the_run(cx: &mut TestAppContext) {
    let (world, sync) = refused(
        cx,
        &[("settings.json", OLD)],
        FIVE,
        &[("settings.json", FIVE)],
    )
    .await;
    assert!(keep(cx, &sync));
    // The file shrinks after the prompt: the run asks again and sends nothing.
    world.write_config("settings.json", "{}");
    go(cx, &sync);

    assert_eq!(text(cx, &sync), ROLLBACK);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(world.stored_envelope().generation, 40);
    assert_eq!(world.read_config("settings.json").as_deref(), Some("{}"));
    assert!(!keep_local(cx, &sync));
    sync.read_with(cx, |sync, _| {
        let held = sync.rollback_held().unwrap();
        assert_eq!(held.keep_blocked, ["settings.json".to_string()]);
    });
}

#[gpui::test]
async fn keep_ignores_shrink_against_the_older_copy(cx: &mut TestAppContext) {
    // This Mac holds exactly what it last synced; the older gist copy has five keys.
    let (world, sync) = refused(
        cx,
        &[("settings.json", FIVE)],
        OLD,
        &[("settings.json", OLD)],
    )
    .await;
    assert!(keep(cx, &sync));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(world.stored_payload().text("settings.json"), Some(OLD));
    assert_eq!(world.stored_envelope().generation, 43);
}

#[gpui::test]
async fn carried_kinds_keep_the_gist_entry(cx: &mut TestAppContext) {
    let (world, sync) = refused(
        cx,
        &[("settings.json", OLD), ("themes/x.json", SNIPPET)],
        NEW,
        &[],
    )
    .await;
    crate::test_support::configure_with(cx, |sync| sync.themes = Some(false));
    assert!(keep(cx, &sync));
    go(cx, &sync);

    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(world.stored_envelope().generation, 43);
    let payload = world.stored_payload();
    assert_eq!(payload.text("themes/x.json"), Some(SNIPPET));
    assert_eq!(payload.text("settings.json"), Some(NEW));
}

#[gpui::test]
async fn a_keep_given_during_a_run_survives_its_refusal(cx: &mut TestAppContext) {
    let (world, sync) = refused(cx, &[("settings.json", OLD)], NEW, &[]).await;
    assert!(accept(cx, &sync));
    // Another copy refuses the run that was sent only the accept; the keep is given meanwhile.
    world.set_remote(&remote(&[("settings.json", OLD)], 40));
    sync.update(cx, |sync, cx| {
        sync.start_run(crate::triggers::Trigger::Now, cx)
    });
    assert!(keep(cx, &sync));
    cx.run_until_parked();

    assert_eq!(text(cx, &sync), ROLLBACK);
    assert!(keep_local(cx, &sync));
}

/// Seen 42, the gist at 40 holds `remote_files`, this Mac has no base; `put` makes the local files.
async fn refused_without_base(
    cx: &mut TestAppContext,
    remote_files: &[(&str, &str)],
    put: impl FnOnce(&World),
) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.set_remote(&remote(remote_files, 40));
    put(&world);
    let sync = ready(cx, &world, &seen_42());
    go(cx, &sync);
    assert_eq!(text(cx, &sync), ROLLBACK);
    (world, sync)
}

/// Keep is refused for `path`, at record time and by the run, and nothing is sent.
fn assert_keep_refused(
    cx: &mut TestAppContext,
    world: &World,
    sync: &Entity<SettingsSync>,
    path: &str,
) {
    sync.read_with(cx, |sync, _| {
        let held = sync.rollback_held().unwrap();
        assert_eq!(held.keep_blocked, [path.to_string()]);
    });
    assert!(!keep(cx, sync));
    sync.read_with(cx, |sync, _| {
        assert_eq!(*sync.answers(), RunAnswers::default());
    });
    go(cx, sync);
    assert_eq!(text(cx, sync), ROLLBACK);
    assert_eq!(after_ready(world), [G, G], "nothing was sent");
    assert_eq!(world.stored_envelope().generation, 40);
}

#[gpui::test]
async fn keep_refused_when_this_macs_settings_file_is_missing(cx: &mut TestAppContext) {
    let (world, sync) = refused_without_base(cx, &[("settings.json", OLD)], |_| {}).await;
    assert_keep_refused(cx, &world, &sync, "settings.json");
    assert_eq!(world.read_config("settings.json"), None);
}

#[gpui::test]
async fn keep_refused_when_this_macs_settings_file_is_unparseable(cx: &mut TestAppContext) {
    let (world, sync) = refused_without_base(cx, &[("settings.json", OLD)], |world| {
        world.write_config("settings.json", "{ not json");
    })
    .await;
    assert_keep_refused(cx, &world, &sync, "settings.json");
    assert_eq!(
        world.read_config("settings.json").as_deref(),
        Some("{ not json")
    );
}

#[gpui::test]
async fn keep_refused_when_this_macs_settings_file_cannot_be_read(cx: &mut TestAppContext) {
    let (world, sync) = refused_without_base(cx, &[("settings.json", OLD)], |world| {
        std::fs::write(world.config_path("settings.json"), [0xff, 0xfe]).unwrap();
    })
    .await;
    assert_keep_refused(cx, &world, &sync, "settings.json");
}

#[gpui::test]
async fn keep_refused_for_a_tiny_keymap_with_no_base(cx: &mut TestAppContext) {
    const KEYS: &str =
        r#"[{"bindings":{"cmd-a":"x::A","cmd-b":"x::B","cmd-c":"x::C","cmd-d":"x::D"}}]"#;
    let (world, sync) = refused_without_base(cx, &[("keymap.json", KEYS)], |world| {
        world.write_config("keymap.json", "[]");
    })
    .await;
    assert_keep_refused(cx, &world, &sync, "keymap.json");
    assert_eq!(world.read_config("keymap.json").as_deref(), Some("[]"));
}

const BAD_TYPE: &str = r#"{"theme":"A","tab_size":"wide"}"#;

#[gpui::test]
async fn keep_publishes_local_when_the_older_text_fails_the_pull_checks(cx: &mut TestAppContext) {
    // This Mac holds what it last synced; the older copy has a wrong-typed value, so the pull
    // is skipped. Keep must still replace it.
    let (world, sync) = refused(
        cx,
        &[("settings.json", BAD_TYPE)],
        OLD,
        &[("settings.json", OLD)],
    )
    .await;
    assert!(keep(cx, &sync));
    go(cx, &sync);

    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(world.stored_payload().text("settings.json"), Some(OLD));
    assert_eq!(world.stored_envelope().generation, 43);
    assert_eq!(world.read_config("settings.json").as_deref(), Some(OLD));
}

#[gpui::test]
async fn keep_publishes_local_when_a_clean_merge_fails_the_pull_checks(cx: &mut TestAppContext) {
    // Both sides changed; the merge of the older copy would carry the wrong-typed value.
    let local = r#"{"theme":"A","ui_font_size":16}"#;
    let (world, sync) = refused(
        cx,
        &[("settings.json", BAD_TYPE)],
        local,
        &[("settings.json", OLD)],
    )
    .await;
    assert!(keep(cx, &sync));
    go(cx, &sync);

    assert_eq!(text(cx, &sync), SYNCED);
    assert_eq!(world.stored_payload().text("settings.json"), Some(local));
    assert_eq!(world.read_config("settings.json").as_deref(), Some(local));
}
