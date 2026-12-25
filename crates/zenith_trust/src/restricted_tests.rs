//! UI-09 9.2: the Restricted Mode banner and the status badge, drawn in a test workspace.

use std::path::Path;

use gpui::AppContext as _;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use project::{
    Project,
    trusted_worktrees::{PathTrust, TrustedWorktrees},
};
use serde_json::json;
use util::path;
use workspace::{
    MultiWorkspace, SplitDirection, StatusItemView as _, ToolbarItemLocation, Workspace,
    item::test::TestItem, security_modal::SecurityModal,
};

use crate::{
    RestrictedStatus,
    banner::{DismissedBanners, RestrictedBanner, banner_colours},
};

pub(crate) fn init_app(cx: &mut TestAppContext) -> std::sync::Arc<workspace::AppState> {
    cx.update(|cx| {
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        zenith_ui::init(cx);
        crate::init(cx);
        project::trusted_worktrees::init(Default::default(), cx);
        app_state
    })
}

pub(crate) async fn open_project<'a>(
    app_state: &std::sync::Arc<workspace::AppState>,
    roots: &[&str],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Project>,
    Entity<Workspace>,
    &'a mut VisualTestContext,
) {
    for dir in roots {
        app_state
            .fs
            .as_fake()
            .insert_tree(dir, json!({ "a.php": "" }))
            .await;
    }
    let project =
        Project::test_with_worktree_trust(app_state.fs.clone(), roots.iter().map(Path::new), cx)
            .await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    // The toolbar only shows items for a pane that has an active item.
    workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    cx.run_until_parked();
    (project, workspace, cx)
}

async fn open<'a>(
    roots: &[&str],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Project>,
    Entity<Workspace>,
    &'a mut VisualTestContext,
) {
    let app_state = init_app(cx);
    open_project(&app_state, roots, cx).await
}

pub(crate) fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn banner_shown(cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds("zenith-restricted-banner").is_some()
}

fn status_shown(cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds("zenith-restricted-status").is_some()
}

fn restricted(project: &Entity<Project>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
    })
}

/// Trusts every worktree the way the dialog does, through the trust store.
fn trust_all(project: &Entity<Project>, cx: &mut VisualTestContext) {
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let ids = project.read_with(cx, |project, cx| {
        project
            .worktrees(cx)
            .map(|worktree| PathTrust::Worktree(worktree.read(cx).id()))
            .collect()
    });
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    trusted.update(cx, |trusted, cx| trusted.trust(&store, ids, cx));
    cx.run_until_parked();
}

async fn add_worktree(project: &Entity<Project>, path: &str, cx: &mut VisualTestContext) {
    let fs = project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake().insert_tree(path, json!({ "a.php": "" })).await;
    project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path, true, cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
}

pub(crate) fn click(selector: &'static str, cx: &mut VisualTestContext) {
    draw(cx);
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
async fn banner_shows_when_restricted(cx: &mut TestAppContext) {
    let (project, _, cx) = open(&[path!("/dl/shop")], cx).await;
    assert!(restricted(&project, cx));
    assert!(banner_shown(cx));
}

#[gpui::test]
async fn banner_hidden_after_trust(cx: &mut TestAppContext) {
    let (project, _, cx) = open(&[path!("/dl/shop")], cx).await;
    assert!(banner_shown(cx));
    trust_all(&project, cx);
    assert!(!restricted(&project, cx));
    assert!(!banner_shown(cx));
}

#[gpui::test]
async fn banner_returns_when_new_folder_restricted(cx: &mut TestAppContext) {
    let (project, _, cx) = open(&[path!("/dl/shop")], cx).await;
    trust_all(&project, cx);
    assert!(!banner_shown(cx));
    add_worktree(&project, path!("/other/new"), cx).await;
    assert!(restricted(&project, cx));
    assert!(banner_shown(cx));
}

/// Removing the last restricted worktree emits no trust event, only a store event.
#[gpui::test]
async fn banner_hidden_when_restricted_worktree_removed(cx: &mut TestAppContext) {
    let (project, _, cx) = open(&[path!("/dl/shop")], cx).await;
    assert!(banner_shown(cx));
    let id = project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    project.update(cx, |project, cx| project.remove_worktree(id, cx));
    cx.run_until_parked();
    assert!(!restricted(&project, cx));
    assert!(!banner_shown(cx));
}

#[gpui::test]
async fn banner_trust_button_opens_modal_never_trusts(cx: &mut TestAppContext) {
    let (project, workspace, cx) = open(&[path!("/dl/shop")], cx).await;
    click("zenith-banner-trust", cx);
    let modal = workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<SecurityModal>(cx)
    });
    assert!(modal.is_some(), "the Trust button opens the trust dialog");
    assert!(
        restricted(&project, cx),
        "opening the dialog trusts nothing"
    );
    assert!(banner_shown(cx));
}

#[gpui::test]
async fn banner_dismiss_keeps_restricted(cx: &mut TestAppContext) {
    let (project, _, cx) = open(&[path!("/dl/shop")], cx).await;
    assert!(banner_shown(cx));
    click("zenith-banner-dismiss", cx);
    assert!(!banner_shown(cx));
    assert!(restricted(&project, cx), "dismissing never trusts");
    assert!(status_shown(cx), "the badge stays");
}

#[gpui::test]
async fn banner_dismiss_hides_every_pane(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open(&[path!("/dl/shop")], cx).await;
    workspace.update_in(cx, |workspace, window, cx| {
        let pane = workspace.active_pane().clone();
        let new_pane = workspace.split_pane(pane, SplitDirection::Right, window, cx);
        let item = cx.new(TestItem::new);
        new_pane.update(cx, |pane, cx| {
            pane.add_item(Box::new(item), true, true, None, window, cx)
        });
        new_pane
    });
    cx.run_until_parked();
    let locations = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .panes()
                .iter()
                .map(|pane| {
                    pane.read(cx)
                        .toolbar()
                        .read(cx)
                        .item_of_type::<RestrictedBanner>()
                        .expect("every pane has the banner")
                        .read(cx)
                        .location(cx)
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(
        locations(cx),
        [
            ToolbarItemLocation::Secondary,
            ToolbarItemLocation::Secondary
        ]
    );
    assert!(banner_shown(cx));
    click("zenith-banner-dismiss", cx);
    assert_eq!(
        locations(cx),
        [ToolbarItemLocation::Hidden, ToolbarItemLocation::Hidden]
    );
    // Neither pane draws it.
    assert!(!banner_shown(cx));
}

#[gpui::test]
async fn dismiss_cleared_by_new_restricted_folder(cx: &mut TestAppContext) {
    let (project, _, cx) = open(&[path!("/dl/shop")], cx).await;
    click("zenith-banner-dismiss", cx);
    assert!(!banner_shown(cx));
    add_worktree(&project, path!("/other/new"), cx).await;
    assert!(banner_shown(cx), "a new restricted folder brings it back");
}

#[gpui::test]
async fn banner_comes_back_in_a_new_project(cx: &mut TestAppContext) {
    let app_state = init_app(cx);
    {
        let (_, _, first) = open_project(&app_state, &[path!("/dl/shop")], cx).await;
        click("zenith-banner-dismiss", first);
        assert!(!banner_shown(first));
    }
    let (_, _, second) = open_project(&app_state, &[path!("/dl/other")], cx).await;
    assert!(banner_shown(second), "a dismissal belongs to one project");
    second.update(|_, cx| assert_eq!(cx.global::<DismissedBanners>().0.len(), 1));
}

#[gpui::test]
async fn status_shows_only_when_restricted(cx: &mut TestAppContext) {
    let (project, workspace, cx) = open(&[path!("/dl/shop")], cx).await;
    assert!(status_shown(cx));
    trust_all(&project, cx);
    assert!(!status_shown(cx));
    add_worktree(&project, path!("/other/new"), cx).await;
    assert!(status_shown(cx));
    // A repaint only happens when the item is notified; a draw alone would hide a missing one.
    let status = workspace.read_with(cx, |workspace, cx| {
        workspace
            .status_bar()
            .read(cx)
            .item_of_type::<RestrictedStatus>()
            .expect("badge")
    });
    let repaints = std::rc::Rc::new(std::cell::Cell::new(0));
    let _watch = cx.update(|_, cx| {
        let repaints = repaints.clone();
        cx.observe(&status, move |_, _| repaints.set(repaints.get() + 1))
    });
    let id = project.read_with(cx, |project, cx| {
        project.worktrees(cx).last().unwrap().read(cx).id()
    });
    project.update(cx, |project, cx| project.remove_worktree(id, cx));
    cx.run_until_parked();
    assert!(repaints.get() > 0, "removing a folder repaints the badge");
    assert!(
        !status_shown(cx),
        "removing the restricted folder clears it"
    );
}

#[gpui::test]
async fn status_not_hideable(cx: &mut TestAppContext) {
    let (_, workspace, cx) = open(&[path!("/dl/shop")], cx).await;
    let status = workspace.read_with(cx, |workspace, cx| {
        workspace
            .status_bar()
            .read(cx)
            .item_of_type::<RestrictedStatus>()
            .expect("init() adds the badge to the status bar")
    });
    assert!(
        status
            .read_with(cx, |status, cx| status.hide_setting(cx))
            .is_none()
    );
}

#[gpui::test]
async fn banner_colours_contrast_in_both_themes(cx: &mut TestAppContext) {
    let (_, _, cx) = open(&[path!("/dl/shop")], cx).await;
    for name in ["One Dark", "One Light"] {
        cx.update(|_, cx| {
            let theme = theme::ThemeRegistry::global(cx).get(name).expect("theme");
            theme::GlobalTheme::update_theme(cx, theme);
            let (bg, fg) = banner_colours(cx);
            let ratio = zenith_ui::tokens::contrast(fg, bg);
            assert!(ratio >= 4.5, "{name}: banner text contrast {ratio}");
        });
    }
}

#[gpui::test]
async fn banner_theme_and_size_matrix(cx: &mut TestAppContext) {
    let (_, _, cx) = open(&[path!("/dl/shop")], cx).await;
    for name in ["One Dark", "One Light"] {
        cx.update(|_, cx| {
            let theme = theme::ThemeRegistry::global(cx).get(name).expect("theme");
            theme::GlobalTheme::update_theme(cx, theme);
        });
        for (w, h) in [(1000., 700.), (640., 500.), (360., 480.)] {
            let window = size(px(w), px(h));
            // 36 px at the app's 16 px rem; the test window's rem is smaller.
            let min_height =
                cx.update(|window, _| zenith_ui::tokens::H_TAB.to_pixels(window.rem_size()));
            cx.simulate_resize(window);
            draw(cx);
            let banner = cx
                .debug_bounds("zenith-restricted-banner")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: banner drawn"));
            assert!(
                banner.size.height >= min_height,
                "{name} {w}x{h}: {banner:?}"
            );
            assert!(banner.right() <= window.width, "{name} {w}x{h}: {banner:?}");
            let trust = cx
                .debug_bounds("zenith-banner-trust")
                .expect("Trust button");
            assert!(
                trust.right() <= banner.right() && trust.left() >= banner.left(),
                "{name} {w}x{h}: Trust button inside the banner {trust:?} {banner:?}"
            );
            let status = cx
                .debug_bounds("zenith-restricted-status")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: badge drawn"));
            let area = gpui::Bounds::new(point(px(0.), px(0.)), window);
            assert!(
                area.contains(&status.origin) && area.contains(&status.bottom_right()),
                "{name} {w}x{h}: badge inside the window {status:?}"
            );
            assert!(
                status.origin.x < px(60.),
                "{name} {w}x{h}: badge first on the left {status:?}"
            );
        }
    }
}
