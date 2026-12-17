use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use workspace::Workspace;
use workspace::notifications::NotificationId;

use super::*;
use crate::{
    Applied, FilePlan, StripError,
    dialog::SettingsSyncModal,
    runtime::SettingsSync,
    status::{ClockTime, Failure},
    test_support::{Answer, World, bases, remote, session, settings},
};

const OLD: &str = r#"{"theme":"A"}"#;
const NEW: &str = r#"{"theme":"B"}"#;
const SYNCED: &str = "Settings synced 12:29";

#[test]
fn toast_step_rules() {
    let failed = Status::Failed;
    let needs = Status::NeedsYou;
    let synced = Status::Synced(ClockTime::new(12, 29));
    let net = failed(Failure::Network);
    let folder = failed(Failure::Folder);
    let conflict = needs(NeedsYou::Conflict);
    let cases = [
        (None, Status::Syncing, (None, Step::Nothing)),
        (None, net, (Some(net), Step::Show)),
        (Some(net), Status::Syncing, (Some(net), Step::Nothing)),
        (Some(net), net, (Some(net), Step::Nothing)),
        (Some(net), folder, (Some(folder), Step::Show)),
        (Some(folder), synced, (None, Step::Dismiss)),
        (None, needs(NeedsYou::SignIn), (None, Step::Nothing)),
        (None, needs(NeedsYou::FinishSetup), (None, Step::Nothing)),
        (None, needs(NeedsYou::Passphrase), (None, Step::Nothing)),
        (None, conflict, (Some(conflict), Step::Show)),
        (
            Some(conflict),
            Status::RateLimited(ClockTime::new(12, 31)),
            (None, Step::Dismiss),
        ),
        (Some(conflict), Status::Off, (None, Step::Dismiss)),
    ];
    for (last, next, want) in cases {
        assert_eq!(toast_step(last, next), want, "{last:?} then {next:?}");
    }
}

/// The shown toasts live in a process-wide list that every new workspace copies, so under plain
/// `cargo test` (one process, threads) the two gpui rows must not overlap, and each starts by
/// clearing the list.
///
/// A blocking lock, not an async one: the test scheduler forbids parking on another test's guard.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// READY+ with the toast observer and a workspace window to show toasts in.
async fn setup(
    cx: &mut TestAppContext,
) -> (
    World,
    Entity<SettingsSync>,
    Entity<Workspace>,
    &mut VisualTestContext,
) {
    let world = World::watched(cx).await;
    let (world, sync, workspace, vcx) = setup_with(cx, world, &[("settings.json", OLD)]).await;
    assert_synced(&sync, vcx);
    (world, sync, workspace, vcx)
}

/// `setup` over `world`, with these files on the remote, locally and as the base of the last
/// sync (so the first run does nothing).
async fn setup_with<'a>(
    cx: &'a mut TestAppContext,
    world: World,
    files: &[(&str, &str)],
) -> (
    World,
    Entity<SettingsSync>,
    Entity<Workspace>,
    &'a mut VisualTestContext,
) {
    world.set_remote(&remote(files, 3));
    for (path, text) in files {
        world.write_config(path, text);
    }
    world.store_state(&bases(files));
    world.store_token();
    world.store_key();
    settings(cx, true);
    cx.update(|cx| crate::runtime::init_with(world.deps.clone(), cx));
    cx.update(crate::toasts::init);
    // The `Open` action without the status icon, so a click can only come from the toast.
    cx.update(|cx| {
        cx.observe_new(|workspace: &mut Workspace, window, _| {
            if window.is_some() {
                workspace.register_action(|workspace, _: &crate::Open, window, cx| {
                    crate::dialog::open(workspace, window, cx)
                });
            }
        })
        .detach();
    });
    let sync = session(cx);
    let (workspace, vcx) = World::workspace_window(cx).await;
    vcx.update(|_, cx| {
        dismiss_app_notification(&NotificationId::unique::<SyncToast>(), cx);
        dismiss_app_notification(&NotificationId::unique::<SyncFileToast>(), cx);
    });
    vcx.run_until_parked();
    (world, sync, workspace, vcx)
}

fn assert_synced(sync: &Entity<SettingsSync>, vcx: &mut VisualTestContext) {
    let tooltip = sync.read_with(vcx, |sync, _| sync.tooltip());
    assert_eq!(tooltip.as_deref(), Some(SYNCED));
}

#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn a_failing_run_toasts_once_until_a_success(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let (world, sync, workspace, vcx) = setup(cx).await;
    let id = NotificationId::unique::<SyncToast>();
    let toast = |vcx: &mut VisualTestContext| {
        workspace.read_with(vcx, |workspace, _| workspace.has_notification(&id))
    };
    let sync_now = |vcx: &mut VisualTestContext, answer: Option<Answer>| {
        if let Some(answer) = answer {
            world.http.queue(answer);
        }
        sync.update(vcx, |sync, cx| sync.sync_now(cx));
        vcx.run_until_parked();
    };
    assert!(!toast(vcx), "a good run shows no toast");

    sync_now(vcx, Some(Answer::status(500)));
    assert!(toast(vcx), "the first failure toasts");

    workspace.update(vcx, |workspace, cx| workspace.dismiss_notification(&id, cx));
    sync_now(vcx, Some(Answer::status(500)));
    assert!(!toast(vcx), "the same failure does not toast again");

    sync_now(vcx, None);
    assert!(!toast(vcx));
    sync_now(vcx, Some(Answer::status(500)));
    assert!(toast(vcx), "a failure after a success toasts again");

    sync_now(vcx, None);
    assert!(!toast(vcx), "a success takes the toast away");
}

/// A pull ends in `Synced` and starts the rerun in the same update; the rerun fails the way the
/// first run did. The success in between must still count.
#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn a_success_replaced_in_the_same_update_still_counts(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let (world, sync, workspace, vcx) = setup(cx).await;
    let id = NotificationId::unique::<SyncToast>();
    let toast = |vcx: &mut VisualTestContext| {
        workspace.read_with(vcx, |workspace, _| workspace.has_notification(&id))
    };
    world.http.queue(Answer::status(500));
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert!(toast(vcx), "the first failure toasts");
    workspace.update(vcx, |workspace, cx| workspace.dismiss_notification(&id, cx));

    // The pull waits for GitHub, so the 500 below is not taken by its request.
    world.set_remote(&remote(&[("settings.json", NEW)], 4));
    world.slow_next_get(Duration::from_secs(10));
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    world.http.queue(Answer::status(500));
    vcx.executor().advance_clock(Duration::from_secs(10));
    vcx.run_until_parked();
    assert_eq!(world.read_config("settings.json").as_deref(), Some(NEW));
    assert!(toast(vcx), "the failure after the pull toasts again");
}

fn report(plans: Vec<(&str, FileAction)>, applied: Applied) -> RunReport {
    RunReport {
        plans: plans
            .into_iter()
            .map(|(path, action)| FilePlan {
                path: path.to_string(),
                action,
            })
            .collect(),
        carried: Default::default(),
        applied,
        pushed: false,
    }
}

fn nothing_applied() -> Applied {
    Applied {
        backup_dir: None,
        done: Vec::new(),
        changed: Vec::new(),
    }
}

#[test]
fn file_toasts_name_the_file_and_path() {
    let plans = vec![
        (
            "settings.json",
            FileAction::Skipped(Skip::Local(StripError::RefusedSecret(
                "lsp.php.token".into(),
            ))),
        ),
        (
            "keymap.json",
            FileAction::Skipped(Skip::Local(StripError::Malformed { line: 3, column: 9 })),
        ),
        (
            "tasks.json",
            FileAction::Skipped(Skip::LocalHidden("env.KEY".into())),
        ),
        ("debug.json", FileAction::Skipped(Skip::LocalMigration)),
        ("gone.json", FileAction::DeleteLocal),
        ("kept.json", FileAction::DeleteLocal),
        // Not the local copy's fault, or nothing to tell: no line.
        ("remote.json", FileAction::Skipped(Skip::Invalid)),
        ("same.json", FileAction::Nothing),
    ];
    let applied = Applied {
        backup_dir: Some("/state/backups/2026-12-17T10-00-00".into()),
        done: vec!["gone.json".to_string()],
        changed: Vec::new(),
    };
    assert_eq!(
        file_toasts(&report(plans, applied)),
        vec![
            "settings.json was not synced: A secret was found at lsp.php.token: the file is not synced",
            "keymap.json was not synced: File is not valid settings JSON (line 3, column 9)",
            "tasks.json was not synced: it holds a secret or machine-local value at env.KEY",
            "debug.json was not synced: it cannot be read after the settings migration",
            "Deleted gone.json (removed on another machine). Backup: /state/backups/2026-12-17T10-00-00",
        ]
    );
    assert!(file_toasts(&report(Vec::new(), nothing_applied())).is_empty());
    // A delete that did not happen (the file changed under the run) says nothing.
    let plans = vec![("gone.json", FileAction::DeleteLocal)];
    assert!(file_toasts(&report(plans, nothing_applied())).is_empty());
}

fn file_toast_shown(workspace: &Entity<Workspace>, vcx: &mut VisualTestContext) -> bool {
    let id = NotificationId::unique::<SyncFileToast>();
    workspace.read_with(vcx, |workspace, _| workspace.has_notification(&id))
}

#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn a_skipped_file_toasts_once(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let (world, sync, workspace, vcx) = setup(cx).await;
    let id = NotificationId::unique::<SyncFileToast>();
    let sync_now = |vcx: &mut VisualTestContext| {
        sync.update(vcx, |sync, cx| sync.sync_now(cx));
        vcx.run_until_parked();
    };
    assert!(
        !file_toast_shown(&workspace, vcx),
        "a good run shows no file toast"
    );

    world.write_config("settings.json", "{");
    sync_now(vcx);
    assert!(file_toast_shown(&workspace, vcx), "the skipped file toasts");

    workspace.update(vcx, |workspace, cx| workspace.dismiss_notification(&id, cx));
    sync_now(vcx);
    assert!(
        !file_toast_shown(&workspace, vcx),
        "the same list does not toast again"
    );

    world.write_config("settings.json", OLD);
    sync_now(vcx);
    assert!(!file_toast_shown(&workspace, vcx));
    world.write_config("settings.json", "{");
    sync_now(vcx);
    assert!(
        file_toast_shown(&workspace, vcx),
        "the file skipped again after a good run toasts again"
    );
}

/// The toast's primary button is not reachable by a selector, so the test clicks along the
/// toast's strip (bottom right of the window) until the dialog opens.
fn click_until_the_dialog_opens(workspace: &Entity<Workspace>, vcx: &mut VisualTestContext) {
    let size = vcx.update(|window, _| window.viewport_size());
    let open = |vcx: &mut VisualTestContext| {
        workspace.read_with(vcx, |workspace, cx| {
            workspace.active_modal::<SettingsSyncModal>(cx).is_some()
        })
    };
    let mut y = size.height.as_f32() - 14.;
    while y > size.height.as_f32() - 150. {
        let mut x = size.width.as_f32() - 14.;
        while x > size.width.as_f32() - 440. {
            vcx.simulate_click(
                gpui::point(gpui::px(x), gpui::px(y)),
                gpui::Modifiers::none(),
            );
            vcx.run_until_parked();
            if open(vcx) {
                return;
            }
            x -= 10.;
        }
        y -= 10.;
    }
}

#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn needs_you_toast_opens_the_dialog(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let (world, sync, workspace, vcx) = setup(cx).await;
    let id = NotificationId::unique::<SyncToast>();
    // Both sides changed: a conflict, which is a `NeedsYou` that toasts.
    world.set_remote(&remote(&[("settings.json", NEW)], 4));
    world.write_config("settings.json", r#"{"theme":"C"}"#);
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert_eq!(
        sync.read_with(vcx, |sync, _| *sync.status()),
        Status::NeedsYou(NeedsYou::Conflict)
    );
    assert!(workspace.read_with(vcx, |workspace, _| workspace.has_notification(&id)));
    let modal_open = |vcx: &mut VisualTestContext| {
        workspace.read_with(vcx, |workspace, cx| {
            workspace.active_modal::<SettingsSyncModal>(cx).is_some()
        })
    };
    assert!(!modal_open(vcx));

    click_until_the_dialog_opens(&workspace, vcx);
    assert!(modal_open(vcx), "the button opens Settings Sync");
    assert!(
        !workspace.read_with(vcx, |workspace, _| workspace.has_notification(&id)),
        "and the toast goes"
    );
}

const SNIPPET: &str = r#"{"a":{"prefix":"x","body":"y"}}"#;

#[test]
fn split_file_lines_caps_the_toast() {
    let lines = |count: usize| -> Vec<String> { (1..=count).map(|n| format!("f{n}")).collect() };
    assert_eq!(split_file_lines(&[]), None);
    assert_eq!(split_file_lines(&lines(1)), Some(("f1".into(), None)));
    assert_eq!(
        split_file_lines(&lines(5)),
        Some(("f1".into(), Some("f2\nf3\nf4\nf5".into())))
    );
    // Title and four message lines show; the sixth is the one left out.
    assert_eq!(
        split_file_lines(&lines(6)),
        Some(("f1".into(), Some("f2\nf3\nf4\nf5\nand 1 more".into())))
    );
    assert_eq!(
        split_file_lines(&lines(7)),
        Some(("f1".into(), Some("f2\nf3\nf4\nf5\nand 2 more".into())))
    );
}

#[test]
fn a_toast_is_replaced_only_for_a_new_line() {
    let skip = "settings.json was not synced: File is not valid settings JSON (line 1, column 2)";
    let deleted =
        "Deleted snippets/php.json (removed on another machine). Backup: /state/backups/1";
    let both = vec![skip.to_string(), deleted.to_string()];
    let skip_only = vec![skip.to_string()];
    // The pull lists both; its rerun lists only the skip: the toast stays.
    assert!(has_new_line(&[], &both));
    assert!(!has_new_line(&both, &skip_only));
    assert!(!has_new_line(&both, &both));
    assert!(!has_new_line(&both, &[]));
    assert!(has_new_line(&skip_only, &both));
    assert!(has_new_line(&[], &skip_only));
}

#[test]
fn a_delete_without_a_backup_says_nothing() {
    let applied = Applied {
        backup_dir: None,
        done: vec!["gone.json".to_string()],
        changed: Vec::new(),
    };
    let plans = vec![("gone.json", FileAction::DeleteLocal)];
    assert_eq!(file_toasts(&report(plans, applied)), Vec::<String>::new());
}

fn file_toast_view(
    workspace: &Entity<Workspace>,
    vcx: &mut VisualTestContext,
) -> Vec<gpui::EntityId> {
    workspace.read_with(vcx, |workspace, _| {
        workspace
            .notification_views()
            .iter()
            .map(|view| view.entity_id())
            .collect()
    })
}

/// A pull deletes `snippets/php.json` while `settings.json` is a skip; the next run lists only the skip.
/// The toast that told of the delete must stay (the same view, not a new one).
#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn a_rerun_that_lost_a_line_keeps_the_toast(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let world = World::new(cx);
    let (world, sync, workspace, vcx) = setup_with(
        cx,
        world,
        &[("settings.json", OLD), ("snippets/php.json", SNIPPET)],
    )
    .await;
    // Not watched: the first run is asked for, and there is no rerun after a pull.
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert_synced(&sync, vcx);
    world.write_config("settings.json", "{");
    world.set_remote(&remote(&[("settings.json", OLD)], 4));
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert!(file_toast_shown(&workspace, vcx), "skip and delete toast");
    assert_eq!(world.read_config("snippets/php.json"), None);
    let shown = file_toast_view(&workspace, vcx);
    assert_eq!(shown.len(), 1);

    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert_eq!(
        file_toast_view(&workspace, vcx),
        shown,
        "the rerun's shorter list keeps the toast"
    );
}

#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn an_empty_rerun_keeps_the_toast(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let (world, sync, workspace, vcx) = setup(cx).await;
    world.write_config("settings.json", "{");
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert!(file_toast_shown(&workspace, vcx));

    world.write_config("settings.json", OLD);
    sync.update(vcx, |sync, cx| sync.sync_now(cx));
    vcx.run_until_parked();
    assert!(
        file_toast_shown(&workspace, vcx),
        "a run with nothing to report leaves the toast"
    );
}
