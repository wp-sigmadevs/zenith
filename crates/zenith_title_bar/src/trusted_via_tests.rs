//! UI-09 9.3b (ii): the revoke flow in a test workspace on `FakeFs`, with the trust table read
//! back from the in-memory database.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{AppContext as _, BorrowAppContext as _, Entity, TestAppContext, VisualTestContext};
use project::{
    Project,
    trusted_worktrees::{
        DbTrustedPaths, PathTrust, TrustSource, TrustedWorktrees, TrustedWorktreesEvent,
    },
};
use serde_json::json;
use util::path;
use workspace::{
    AppState, MultiWorkspace, Workspace, WorkspaceDb, notifications::NotificationId, security_modal,
};

use crate::trusted_via::{self, prompt_message, source};

/// A focusable stand-in for the title-bar chip, which the test workspace does not have.
struct TitleBarStop(gpui::FocusHandle);

impl gpui::Render for TitleBarStop {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, Styled as _};
        gpui::div()
            .id("title-bar-stop")
            .track_focus(&self.0)
            .size(gpui::px(10.))
    }
}

fn init_app(saved: &[&str], cx: &mut TestAppContext) -> Arc<AppState> {
    cx.update(|cx| {
        cx.set_global(db::AppDatabase::test_new());
        let app_state = AppState::test(cx);
        workspace::init(app_state.clone(), cx);
        project::trusted_worktrees::init(
            DbTrustedPaths::from_iter([(None, saved.iter().map(PathBuf::from).collect())]),
            cx,
        );
        app_state
    })
}

async fn open(
    app_state: &Arc<AppState>,
    root: &str,
    cx: &mut TestAppContext,
) -> (Entity<Project>, Entity<Workspace>, VisualTestContext) {
    app_state
        .fs
        .as_fake()
        .insert_tree(root, json!({ "a.php": "" }))
        .await;
    let project =
        Project::test_with_worktree_trust(app_state.fs.clone(), [Path::new(root)], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |multi, _| multi.workspace().clone())
        .expect("window is open");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (project, workspace, cx)
}

/// What the database holds for local projects.
fn saved(cx: &mut VisualTestContext) -> BTreeSet<PathBuf> {
    cx.update(|_, cx| {
        WorkspaceDb::global(cx)
            .fetch_trusted_worktrees()
            .expect("trust table")
            .get(&None)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect()
    })
}

fn restricted(project: &Entity<Project>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
    })
}

fn trust_path(project: &Entity<Project>, abs: &str, cx: &mut VisualTestContext) {
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    let abs = PathBuf::from(abs);
    trusted.update(cx, |trusted, cx| {
        trusted.trust(&store, [PathTrust::AbsPath(abs)].into_iter().collect(), cx)
    });
    // Past the save throttle.
    cx.executor()
        .advance_clock(workspace::SERIALIZATION_THROTTLE_TIME + Duration::from_millis(50));
    cx.run_until_parked();
}

fn paths(paths: &[&str]) -> BTreeSet<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

/// A project in `/dl/shop` under the saved `/dl`, with `/x/y` trusted too.
async fn covered(
    cx: &mut TestAppContext,
) -> (Entity<Project>, Entity<Workspace>, VisualTestContext) {
    let app_state = init_app(&[path!("/dl")], cx);
    let (project, workspace, mut cx) = open(&app_state, path!("/dl/shop"), cx).await;
    trust_path(&project, path!("/x/y"), &mut cx);
    assert_eq!(saved(&mut cx), paths(&[path!("/dl"), path!("/x/y")]));
    (project, workspace, cx)
}

fn start_revoke(
    project: &Entity<Project>,
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) {
    let source = cx
        .update(|_, cx| source(project, cx))
        .expect("covered by /dl");
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let workspace = workspace.downgrade();
    cx.update(|window, cx| trusted_via::revoke(workspace, store, source, window, cx));
    cx.run_until_parked();
}

#[gpui::test]
async fn revoke_confirmed_saves_then_restarts(cx: &mut TestAppContext) {
    let (project, workspace, mut cx) = covered(cx).await;
    assert_eq!(
        cx.update(|_, cx| source(&project, cx)),
        Some(TrustSource::Covering(PathBuf::from(path!("/dl"))))
    );
    let mut restart = cx.expect_restart();
    start_revoke(&project, &workspace, &mut cx);
    assert!(cx.has_pending_prompt());
    let (message, detail) = cx.pending_prompt().expect("prompt");
    assert_eq!(message, prompt_message(Path::new(path!("/dl"))));
    assert!(detail.contains("Zenith restarts"), "{detail}");
    assert!(
        matches!(restart.try_recv(), Ok(None)),
        "not before the answer"
    );
    cx.simulate_prompt_answer("Revoke and Restart");
    cx.run_until_parked();
    assert_eq!(saved(&mut cx), paths(&[path!("/x/y")]));
    assert!(restricted(&project, &mut cx));
    assert_eq!(cx.update(|_, cx| source(&project, cx)), None);
    assert!(matches!(restart.try_recv(), Ok(Some(_))), "restarted");
}

#[gpui::test]
async fn revoke_cancelled_prompt_changes_nothing(cx: &mut TestAppContext) {
    let (project, workspace, mut cx) = covered(cx).await;
    let mut restart = cx.expect_restart();
    start_revoke(&project, &workspace, &mut cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(saved(&mut cx), paths(&[path!("/dl"), path!("/x/y")]));
    assert!(!restricted(&project, &mut cx));
    assert_eq!(
        cx.update(|_, cx| source(&project, cx)),
        Some(TrustSource::Covering(PathBuf::from(path!("/dl"))))
    );
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart");
}

#[gpui::test]
async fn revoke_replaced_save_is_err_no_restart(cx: &mut TestAppContext) {
    let (project, _workspace, mut cx) = covered(cx).await;
    let store = project.read_with(&cx, |project, _| project.worktree_store());
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    // A trust event in the same turn replaces the pending save with its own.
    let revoked = cx.update(|_, cx| {
        let revoked = security_modal::zenith_revoke_trust(&store, Path::new(path!("/dl")), cx);
        trusted.update(cx, |trusted, cx| {
            trusted.trust(
                &store,
                [PathTrust::AbsPath(PathBuf::from(path!("/x/y")))]
                    .into_iter()
                    .collect(),
                cx,
            )
        });
        revoked
    });
    cx.run_until_parked();
    assert!(revoked.await.is_err(), "a replaced save is not a save");
}

/// The whole flow: the revoke's own `Restricted` event makes something trust `/z/w` before the
/// save ran, and the workspace's save of that replaces ours.
#[gpui::test]
async fn revoke_flow_replaced_save_shows_toast_no_restart(cx: &mut TestAppContext) {
    let (project, workspace, mut cx) = covered(cx).await;
    let store = project.read_with(&cx, |project, _| project.worktree_store());
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    cx.update(|_, cx| {
        let store = store.clone();
        cx.subscribe(&trusted, move |trusted, event, cx| {
            if matches!(event, TrustedWorktreesEvent::Restricted(..)) {
                trusted.update(cx, |trusted, cx| {
                    trusted.trust(
                        &store,
                        [PathTrust::AbsPath(PathBuf::from(path!("/z/w")))]
                            .into_iter()
                            .collect(),
                        cx,
                    )
                });
            }
        })
        .detach();
    });
    let mut restart = cx.expect_restart();
    start_revoke(&project, &workspace, &mut cx);
    cx.simulate_prompt_answer("Revoke and Restart");
    cx.run_until_parked();
    cx.executor()
        .advance_clock(workspace::SERIALIZATION_THROTTLE_TIME + Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(&cx, |workspace, _| workspace.notification_ids()),
        vec![NotificationId::unique::<trusted_via::RevokeFailed>()]
    );
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart");
}

/// After a failed revoke the title-bar chip may flip to the badge: focus goes to the editor, not
/// to a control that is gone.
#[gpui::test]
async fn revoke_failure_returns_focus_to_the_editor(cx: &mut TestAppContext) {
    let (project, workspace, mut cx) = covered(cx).await;
    let store = project.read_with(&cx, |project, _| project.worktree_store());
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    cx.update(|_, cx| {
        let store = store.clone();
        cx.subscribe(&trusted, move |trusted, event, cx| {
            if matches!(event, TrustedWorktreesEvent::Restricted(..)) {
                trusted.update(cx, |trusted, cx| {
                    trusted.trust(
                        &store,
                        [PathTrust::AbsPath(PathBuf::from(path!("/z/w")))]
                            .into_iter()
                            .collect(),
                        cx,
                    )
                });
            }
        })
        .detach();
    });
    workspace.update_in(&mut cx, |workspace, window, cx| {
        let item = cx.new(workspace::item::test::TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    // Focus is on the workspace itself (where the title-bar chip would have left it).
    let elsewhere = workspace.update_in(&mut cx, |workspace, window, cx| {
        let stop = cx.new(|cx| TitleBarStop(cx.focus_handle()));
        let handle = stop.read(cx).0.clone();
        workspace.set_titlebar_item(stop.into(), window, cx);
        handle
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.focus(&elsewhere, cx));
    assert!(cx.update(|window, _| elsewhere.is_focused(window)));
    let mut restart = cx.expect_restart();
    start_revoke(&project, &workspace, &mut cx);
    cx.simulate_prompt_answer("Revoke and Restart");
    cx.run_until_parked();
    cx.executor()
        .advance_clock(workspace::SERIALIZATION_THROTTLE_TIME + Duration::from_millis(50));
    cx.run_until_parked();
    assert!(
        cx.update(|window, cx| {
            workspace
                .read(cx)
                .active_item(cx)
                .expect("an item")
                .item_focus_handle(cx)
                .is_focused(window)
        }),
        "focus is in the editor"
    );
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart");
}

#[gpui::test]
async fn revoke_refused_shows_toast_no_restart(cx: &mut TestAppContext) {
    let (project, workspace, mut cx) = covered(cx).await;
    // With trust-all on, the store refuses to revoke.
    cx.update(|_, cx| {
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.session.get_or_insert_default().trust_all_worktrees = Some(true);
            })
        })
    });
    let mut restart = cx.expect_restart();
    let store = project.read_with(&cx, |project, _| project.worktree_store());
    let weak = workspace.downgrade();
    let covering = TrustSource::Covering(PathBuf::from(path!("/dl")));
    cx.update(|window, cx| trusted_via::revoke(weak, store, covering, window, cx));
    cx.run_until_parked();
    cx.simulate_prompt_answer("Revoke and Restart");
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(&cx, |workspace, _| workspace.notification_ids()),
        vec![NotificationId::unique::<trusted_via::RevokeRefused>()]
    );
    assert_eq!(saved(&mut cx), paths(&[path!("/dl"), path!("/x/y")]));
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart");
}

/// A remote (collab) project keeps its trust on the host: nothing local to revoke, even though a
/// saved `/dl` covers its worktree.
#[gpui::test]
async fn source_is_none_for_remote(cx: &mut TestAppContext) {
    let (project, _workspace, mut cx) = covered(cx).await;
    assert!(cx.update(|_, cx| source(&project, cx)).is_some());
    project.update(&mut cx, |project, _| project.mark_as_collab_for_testing());
    assert_eq!(cx.update(|_, cx| source(&project, cx)), None);
}

/// The folder as the user knows it: the home prefix is `~`.
#[test]
fn via_label_shortens_home() {
    assert_eq!(
        trusted_via::via_label(&util::paths::home_dir().join("Sites")),
        "~/Sites"
    );
    assert_eq!(
        trusted_via::via_label(Path::new(path!("/dl"))),
        path!("/dl")
    );
}
