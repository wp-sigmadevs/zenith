//! Calls that wait for the user (06.7a), through the test tool `zenithTestWait`. Calls are sent
//! straight to the pump (no sockets), as `selection_tests` does.

use crate::{
    server::{CallOutcome, CallsTap, IdeServer, LockDirOverride, ServerTap},
    waits::{MAX_WAITS, Refused, TEST_GATED, TestWaits},
    ws::Call,
};
use futures::channel::{
    mpsc,
    oneshot::{self, Canceled},
};
use gpui::{BorrowAppContext as _, Entity, TestAppContext, VisualTestContext};
use project::Project;
use serde_json::{Value, json};
use settings::SettingsStore;
use std::time::Duration;
use workspace::{AppState, MultiWorkspace};

const WAIT: &str = "zenithTestWait";

struct Fx {
    calls: mpsc::Sender<Call>,
    _root: tempfile::TempDir,
}

fn set_enabled(cx: &mut VisualTestContext, enabled: bool) {
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .ide_server
                    .get_or_insert_default()
                    .enabled = Some(enabled);
            });
        });
    });
    cx.run_until_parked();
}

async fn setup(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let root = tempfile::tempdir().unwrap();
    let ide_dir = root.path().join("ide");
    let app_state = cx.update(|cx| {
        // A database of its own: the shared fallback would carry answers between tests.
        cx.set_global(db::AppDatabase::test_new());
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        workspace::init(app_state.clone(), cx);
        editor::init(cx);
        crate::init(cx);
        cx.set_global(LockDirOverride(ide_dir));
        cx.set_global(CallsTap(Vec::new()));
        cx.set_global(ServerTap(Vec::new()));
        cx.set_global(TestWaits::default());
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree("/dir", json!({ "a.php": "x\n" }))
        .await;
    let project = Project::test(app_state.fs.clone(), ["/dir".as_ref()], cx).await;
    let (_multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    set_enabled(cx, true);
    let calls = cx.update(|_, cx| cx.global::<CallsTap>().0[0].clone());
    (Fx { calls, _root: root }, cx)
}

fn server(cx: &mut VisualTestContext) -> Entity<IdeServer> {
    cx.update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .unwrap()
}

/// Sends one call as a client allowed at `generation`, and lets the pump see it.
fn send(
    f: &mut Fx,
    cx: &mut VisualTestContext,
    name: &str,
    generation: u64,
) -> oneshot::Receiver<Value> {
    let (reply, rx) = oneshot::channel();
    f.calls
        .try_send(Call::Tool {
            client: "client".into(),
            conn: 1,
            generation,
            name: name.into(),
            args: json!({}),
            reply,
        })
        .unwrap();
    cx.run_until_parked();
    rx
}

/// Lets the `n`th started wait end, as if the user had answered.
fn release(cx: &mut VisualTestContext, n: usize) {
    cx.update(|_, cx| {
        // The wait may already be gone; then there is nobody to tell.
        cx.global_mut::<TestWaits>().release.remove(n).send(()).ok();
    });
    cx.run_until_parked();
}

fn started(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<TestWaits>().release.len())
}

fn applied(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<TestWaits>().applied.get())
}

fn live(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<TestWaits>().live.get())
}

fn forget(cx: &mut VisualTestContext) {
    let server = server(cx);
    server.update(cx, |server, cx| server.forget_approvals(cx));
    cx.run_until_parked();
}

fn denied() -> Value {
    json!({"success": false, "message": "Denied by the user"})
}

#[gpui::test]
async fn pump_serves_while_user_waits(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut wait = send(&mut f, cx, WAIT, 0);
    assert_eq!(wait.try_recv(), Ok(None));
    let mut other = send(&mut f, cx, "getWorkspaceFolders", 0);
    assert_eq!(
        other.try_recv().unwrap().unwrap()["success"],
        true,
        "another call is answered while the user is asked"
    );
    // No deadline while the user decides.
    cx.executor().advance_clock(Duration::from_secs(600));
    cx.run_until_parked();
    assert_eq!(wait.try_recv(), Ok(None));
    assert_eq!(live(cx), 1);
    release(cx, 0);
    assert_eq!(wait.try_recv(), Ok(Some(json!({"success": true}))));
    assert_eq!(applied(cx), 1);
    assert_eq!(live(cx), 0);
    let log = server(cx).read_with(cx, |server, _| server.log().clone());
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].tool, WAIT);
    assert!(matches!(log[0].outcome, CallOutcome::Ok(_)));
}

#[gpui::test]
async fn stale_generation_runs_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    forget(cx);
    for name in [WAIT, "getWorkspaceFolders"] {
        let mut stale = send(&mut f, cx, name, 0);
        assert_eq!(stale.try_recv(), Ok(Some(denied())), "{name}");
    }
    assert_eq!(started(cx), 0, "the stale wait never started");
    let log = server(cx).read_with(cx, |server, _| server.log().clone());
    assert_eq!(log.len(), 2);
    assert!(
        log.iter()
            .all(|entry| entry.outcome == CallOutcome::Error("revoked".into()))
    );
    let mut current = send(&mut f, cx, "getWorkspaceFolders", 1);
    assert_eq!(current.try_recv().unwrap().unwrap()["success"], true);
}

#[gpui::test]
async fn forget_while_waiting_applies_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    // Forgotten while the user is being asked.
    let mut first = send(&mut f, cx, WAIT, 0);
    assert_eq!(live(cx), 1);
    forget(cx);
    assert_eq!(live(cx), 0, "the wait is dropped at once");
    assert_eq!(first.try_recv(), Ok(Some(denied())));
    release(cx, 0);
    assert_eq!(applied(cx), 0);
    // The answer and the Forget arrive in the same turn: the answer must not be applied.
    let mut second = send(&mut f, cx, WAIT, 1);
    assert_eq!(live(cx), 1);
    let server = server(cx);
    cx.update(|_, cx| {
        cx.global_mut::<TestWaits>()
            .release
            .remove(0)
            .send(())
            .unwrap();
        server.update(cx, |server, cx| server.forget_approvals(cx));
    });
    cx.run_until_parked();
    assert_eq!(applied(cx), 0);
    assert_eq!(second.try_recv(), Ok(Some(denied())));
    assert_eq!(live(cx), 0);
}

#[gpui::test]
async fn disconnect_cancels_wait(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let wait = send(&mut f, cx, WAIT, 0);
    assert_eq!(live(cx), 1);
    assert_eq!(server(cx).read_with(cx, |s, _| s.waits_open()), 1);
    drop(wait);
    cx.run_until_parked();
    assert_eq!(live(cx), 0, "the wait ends when its client leaves");
    assert_eq!(server(cx).read_with(cx, |s, _| s.waits_open()), 0);
    release(cx, 0);
    assert_eq!(applied(cx), 0);
}

#[gpui::test]
async fn disable_cancels_wait(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut wait = send(&mut f, cx, WAIT, 0);
    assert_eq!(server(cx).read_with(cx, |s, _| s.waits_listed()), 1);
    set_enabled(cx, false);
    assert_eq!(wait.try_recv(), Err(Canceled));
    assert_eq!(live(cx), 0);
    assert_eq!(
        server(cx).read_with(cx, |s, _| s.waits_listed()),
        0,
        "the list is emptied, not only left to its dropped futures"
    );
    release(cx, 0);
    assert_eq!(applied(cx), 0);
}

#[gpui::test]
async fn waits_capped(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    assert_eq!(MAX_WAITS, 16);
    let mut waits = Vec::new();
    for _ in 0..MAX_WAITS {
        waits.push(send(&mut f, cx, WAIT, 0));
    }
    assert!(waits.iter_mut().all(|wait| wait.try_recv() == Ok(None)));
    let mut seventeenth = send(&mut f, cx, WAIT, 0);
    assert_eq!(
        seventeenth.try_recv(),
        Ok(Some(
            json!({"success": false, "message": "too many diffs open"})
        ))
    );
    assert_eq!(started(cx), MAX_WAITS, "the 17th never started");
    // An ended wait frees its slot.
    release(cx, 0);
    let mut again = send(&mut f, cx, WAIT, 0);
    assert_eq!(again.try_recv(), Ok(None));
    assert_eq!(
        started(cx),
        MAX_WAITS,
        "16 left after one ended, plus the new one"
    );
}

/// The wait's own generation re-check, behind the one in `begin_wait`: a wait that exists (its
/// slot is alive) for a client revoked meanwhile applies nothing.
#[gpui::test]
async fn wait_of_a_revoked_client_applies_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut call = send(&mut f, cx, TEST_GATED, 0);
    assert_eq!(call.try_recv(), Ok(None));
    forget(cx);
    // The gate opens after the Forget: the wait begins, under the server's current generation.
    cx.update(|_, cx| {
        cx.global_mut::<TestWaits>()
            .gates
            .remove(0)
            .send(())
            .unwrap();
    });
    cx.run_until_parked();
    assert_eq!(live(cx), 1, "the wait exists");
    release(cx, 0);
    assert_eq!(applied(cx), 0);
    assert_eq!(call.try_recv(), Ok(Some(denied())));
    let log = server(cx).read_with(cx, |server, _| server.log().clone());
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].tool, TEST_GATED);
    assert_eq!(log[0].outcome, CallOutcome::Error("revoked".into()));
}

/// A client revoked while its call was starting gets no wait at all.
#[gpui::test]
async fn begin_wait_refuses_a_stale_generation(cx: &mut TestAppContext) {
    let (_f, cx) = setup(cx).await;
    forget(cx);
    let server = server(cx);
    let refused = server.update(cx, |server, _| server.begin_wait(0));
    assert_eq!(refused.err(), Some(Refused::Revoked));
    let _slot = server.update(cx, |server, _| server.begin_wait(1)).unwrap();
    assert_eq!(server.read_with(cx, |s, _| s.waits_open()), 1);
}
