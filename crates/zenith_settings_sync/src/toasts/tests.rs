use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use workspace::Workspace;
use workspace::notifications::NotificationId;

use super::*;
use crate::{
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
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", OLD);
    world.store_state(&bases(&[("settings.json", OLD)]));
    world.store_token();
    world.store_key();
    settings(cx, true);
    cx.update(|cx| crate::runtime::init_with(world.deps.clone(), cx));
    cx.update(crate::toasts::init);
    let sync = session(cx);
    let (workspace, vcx) = World::workspace_window(cx).await;
    vcx.update(|_, cx| dismiss_app_notification(&NotificationId::unique::<SyncToast>(), cx));
    vcx.run_until_parked();
    let tooltip = sync.read_with(vcx, |sync, _| sync.tooltip());
    assert_eq!(tooltip.as_deref(), Some(SYNCED));
    (world, sync, workspace, vcx)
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
