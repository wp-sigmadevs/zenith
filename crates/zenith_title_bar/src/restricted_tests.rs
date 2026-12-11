//! UI-09 9.3a: the Restricted Mode badge, its popover and the Trusted chip, drawn in a test
//! workspace. The real title bar is not in the test workspace, so a small host view is mounted as
//! the workspace's title-bar item and renders `restricted_badge` the way `TitleBar` does.

use std::{path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, BorrowAppContext as _, Entity, KeyBinding, Modifiers, MouseButton,
    TestAppContext, VisualTestContext, WeakEntity, point, px, size,
};
use project::{
    Project,
    trusted_worktrees::{DbTrustedPaths, PathTrust, TrustedWorktrees},
};
use serde_json::json;
use ui::prelude::*;
use util::path;
use workspace::{AppState, MultiWorkspace, Workspace, security_modal::SecurityModal};
use zenith_ui::tokens as T;

use crate::restricted::{
    OpenPopover, RecentlyTrusted, Slot, badge_colours, chip_colours, restricted_badge, slot,
};

/// Renders the badge slot the way `TitleBar::render` does.
struct Host {
    project: Entity<Project>,
    workspace: WeakEntity<Workspace>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .w_full()
            .h(px(30.))
            // Where the traffic lights leave room: a popover anchored to the wrong corner is
            // pushed back into the window and no longer sits under the badge.
            .pl(px(80.))
            .children(restricted_badge(&self.project, &self.workspace, cx))
    }
}

enum Store {
    /// No `TrustedWorktrees` global at all.
    Missing,
    Empty,
    /// This folder was trusted in an earlier session.
    Saved(PathBuf),
}

fn init_app(store: Store, cx: &mut TestAppContext) -> Arc<AppState> {
    cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        match store {
            Store::Missing => {}
            Store::Empty => project::trusted_worktrees::init(Default::default(), cx),
            Store::Saved(path) => project::trusted_worktrees::init(
                DbTrustedPaths::from_iter([(None, std::iter::once(path).collect())]),
                cx,
            ),
        }
        app_state
    })
}

async fn open(
    app_state: &Arc<AppState>,
    roots: &[&str],
    cx: &mut TestAppContext,
) -> (Entity<Project>, Entity<Workspace>, VisualTestContext) {
    for dir in roots {
        app_state
            .fs
            .as_fake()
            .insert_tree(dir, json!({ "a.php": "" }))
            .await;
    }
    let project = Project::test_with_worktree_trust(
        app_state.fs.clone(),
        roots.iter().map(std::path::Path::new),
        cx,
    )
    .await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |multi, _| multi.workspace().clone())
        .expect("window is open");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    workspace.update_in(&mut cx, |workspace, window, cx| {
        let this = cx.weak_entity();
        let host = cx.new(|_| Host {
            project: project.clone(),
            workspace: this,
        });
        workspace.set_titlebar_item(host.into(), window, cx);
    });
    cx.run_until_parked();
    (project, workspace, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx)
    });
}

/// A popover takes two frames to be focused.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        draw(cx);
    }
}

fn shown(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn slot_of(project: &Entity<Project>, cx: &mut VisualTestContext) -> Option<Slot> {
    cx.update(|_, cx| slot(project, cx))
}

fn restricted(project: &Entity<Project>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
    })
}

/// Trusts the worktrees at `which` the way the dialog does, through the trust store.
fn trust(project: &Entity<Project>, which: Option<usize>, cx: &mut VisualTestContext) {
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let ids = project.read_with(cx, |project, cx| {
        project
            .worktrees(cx)
            .enumerate()
            .filter(|(index, _)| which.is_none_or(|which| which == *index))
            .map(|(_, worktree)| PathTrust::Worktree(worktree.read(cx).id()))
            .collect()
    });
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    trusted.update(cx, |trusted, cx| trusted.trust(&store, ids, cx));
    cx.run_until_parked();
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    draw(cx);
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    settle(cx);
}

/// Does what `PopoverMenu`'s next-frame hops do on a real platform: focuses the open popover.
fn focus_popover(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let popover = cx
            .global::<OpenPopover>()
            .0
            .upgrade()
            .expect("a popover is open");
        gpui::Focusable::focus_handle(popover.read(cx), cx).focus(window, cx);
    });
    settle(cx);
}

/// Focuses the badge without activating it: a mouse down, no mouse up.
fn focus_badge(cx: &mut VisualTestContext) {
    draw(cx);
    let bounds = cx
        .debug_bounds("zenith-restricted-badge")
        .expect("badge is drawn");
    cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn bind_keys(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys([
            KeyBinding::new("enter", menu::Confirm, None),
            KeyBinding::new("escape", menu::Cancel, None),
            KeyBinding::new("tab", zenith_ui::FocusNextControl, Some("ZenithDialog")),
        ]);
    });
}

fn set_theme(name: &str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let theme = theme::ThemeRegistry::global(cx).get(name).expect("theme");
        theme::GlobalTheme::update_theme(cx, theme);
    });
}

#[gpui::test]
async fn badge_some_when_restricted(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Badge));
    let weak = workspace.downgrade();
    cx.update(|_, cx| assert!(restricted_badge(&project, &weak, cx).is_some()));
    assert!(shown("zenith-restricted-badge", &mut cx));
    assert!(!shown("zenith-trusted-chip", &mut cx));
}

#[gpui::test]
async fn badge_none_when_setting_off(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    let weak = workspace.downgrade();
    cx.update(|_, cx| {
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.zenith = Some(settings::ZenithSettingsContent {
                    title_bar: Some(settings::ZenithTitleBarSettingsContent {
                        enabled: Some(false),
                    }),
                    ..Default::default()
                });
            });
        });
        assert!(restricted_badge(&project, &weak, cx).is_none(), "badge");
    });
    assert!(
        !shown("zenith-restricted-badge", &mut cx),
        "upstream's shows"
    );
    // The chip is gated the same way.
    trust(&project, None, &mut cx);
    cx.update(|_, cx| assert!(restricted_badge(&project, &weak, cx).is_none(), "chip"));
}

#[gpui::test]
async fn chip_after_trust_then_gone(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    trust(&project, None, &mut cx);
    assert!(!restricted(&project, &mut cx));
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Chip));
    assert!(shown("zenith-trusted-chip", &mut cx));
    assert!(!shown("zenith-restricted-badge", &mut cx));
    cx.executor().advance_clock(Duration::from_millis(3900));
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Chip), "still 3.9 s");
    cx.executor().advance_clock(Duration::from_millis(1100));
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), None);
    assert!(!shown("zenith-trusted-chip", &mut cx));
}

/// SEC: a chip while anything is restricted would say "trusted" about a project that is not.
#[gpui::test]
async fn chip_never_while_restricted(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop"), path!("/dl/other")], cx).await;
    trust(&project, Some(0), &mut cx);
    assert!(
        restricted(&project, &mut cx),
        "one folder is still restricted"
    );
    cx.update(|_, cx| {
        let store = project.read(cx).worktree_store().entity_id();
        assert!(
            cx.global::<RecentlyTrusted>().0.contains_key(&store),
            "a trust event was recorded"
        );
    });
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Badge));
    assert!(shown("zenith-restricted-badge", &mut cx));
    assert!(!shown("zenith-trusted-chip", &mut cx));
}

/// SEC: with no trust store nothing can be trusted, so no chip, whatever is recorded.
#[gpui::test]
async fn chip_needs_store(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Missing, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    cx.update(|_, cx| {
        let store = project.read(cx).worktree_store().entity_id();
        cx.global_mut::<RecentlyTrusted>()
            .0
            .insert(store, gpui::Task::ready(()));
        assert!(crate::run::is_restricted(&project, cx), "fails closed");
    });
    assert_eq!(slot_of(&project, &mut cx), None);
    assert!(!shown("zenith-trusted-chip", &mut cx));
}

#[gpui::test]
async fn chip_only_in_trusted_window(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project_a, _, mut cx_a) = open(&app_state, &[path!("/dl/a")], cx).await;
    let (project_b, _, mut cx_b) = open(&app_state, &[path!("/dl/b")], cx).await;
    trust(&project_b, None, &mut cx_b);
    assert_eq!(slot_of(&project_b, &mut cx_b), Some(Slot::Chip));
    cx_b.executor().advance_clock(Duration::from_secs(5));
    cx_b.run_until_parked();
    assert_eq!(slot_of(&project_b, &mut cx_b), None);
    trust(&project_a, None, &mut cx_a);
    assert_eq!(slot_of(&project_a, &mut cx_a), Some(Slot::Chip));
    assert_eq!(
        slot_of(&project_b, &mut cx_b),
        None,
        "another window's trust is not this window's chip"
    );
}

#[gpui::test]
async fn no_chip_on_open_of_saved_project(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Saved(PathBuf::from(path!("/dl/shop"))), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    assert!(!restricted(&project, &mut cx), "trusted from the start");
    assert_eq!(slot_of(&project, &mut cx), None);
    assert!(!shown("zenith-trusted-chip", &mut cx));
    assert!(!shown("zenith-restricted-badge", &mut cx));
    cx.update(|_, cx| assert!(cx.global::<RecentlyTrusted>().0.is_empty()));
}

/// SEC: "Trust Project…" opens the dialog; nothing in the popover trusts.
#[gpui::test]
async fn popover_trust_opens_modal_never_trusts(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    assert!(shown("zenith-restricted-popover", &mut cx), "popover opens");
    click("zenith-restricted-trust", &mut cx);
    let modal = workspace.read_with(&cx, |workspace, cx| {
        workspace.active_modal::<SecurityModal>(cx)
    });
    assert!(modal.is_some(), "the trust dialog is open");
    assert!(
        restricted(&project, &mut cx),
        "opening the dialog trusts nothing"
    );
    assert!(
        !shown("zenith-restricted-popover", &mut cx),
        "popover closes"
    );
    assert!(shown("zenith-restricted-badge", &mut cx));
}

#[gpui::test]
async fn badge_enter_opens_popover(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    focus_badge(&mut cx);
    assert!(
        !shown("zenith-restricted-popover", &mut cx),
        "focus alone opens nothing"
    );
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert!(shown("zenith-restricted-popover", &mut cx));
}

#[gpui::test]
async fn escape_returns_focus(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    focus_badge(&mut cx);
    let badge = cx
        .update(|window, cx| window.focused(cx))
        .expect("badge focused");
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert!(shown("zenith-restricted-popover", &mut cx));
    focus_popover(&mut cx);
    assert!(cx.update(|window, cx| window.focused(cx)).as_ref() != Some(&badge));
    cx.simulate_keystrokes("escape");
    settle(&mut cx);
    assert!(
        !shown("zenith-restricted-popover", &mut cx),
        "popover closes"
    );
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)).as_ref(),
        Some(&badge),
        "focus is back on the badge"
    );
    assert!(restricted(&project, &mut cx), "still restricted");
}

/// Trust is first in the tab order: focus starts there and Enter activates it.
#[gpui::test]
async fn popover_focus_starts_on_trust(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    focus_popover(&mut cx);
    let opened = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.active_modal::<SecurityModal>(cx).is_some()
        })
    };
    assert!(!opened(&mut cx));
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert!(
        opened(&mut cx),
        "Enter on the first control opens the dialog"
    );
    assert!(restricted(&project, &mut cx));
}

/// Tab goes from Trust to Manage trust.
#[gpui::test]
async fn popover_tab_reaches_manage(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let seen = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    cx.update(|cx| {
        let seen = seen.clone();
        cx.on_action(move |action: &zed_actions::OpenSettingsAt, _| {
            seen.borrow_mut().push(action.path.clone())
        });
    });
    let (_, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    focus_popover(&mut cx);
    cx.simulate_keystrokes("tab");
    settle(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert_eq!(*seen.borrow(), ["session.trust_all_projects"]);
    let modal = workspace.read_with(&cx, |workspace, cx| {
        workspace.active_modal::<SecurityModal>(cx)
    });
    assert!(modal.is_none(), "Tab left Trust");
}

#[gpui::test]
async fn manage_dispatches_settings(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let seen = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    cx.update(|cx| {
        let seen = seen.clone();
        cx.on_action(move |action: &zed_actions::OpenSettingsAt, _| {
            seen.borrow_mut().push(action.path.clone())
        });
    });
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    click("zenith-restricted-manage", &mut cx);
    assert_eq!(*seen.borrow(), ["session.trust_all_projects"]);
    assert!(
        !shown("zenith-restricted-popover", &mut cx),
        "popover closes"
    );
    assert!(
        restricted(&project, &mut cx),
        "managing trust trusts nothing"
    );
}

#[gpui::test]
async fn badge_contrast(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    for name in ["One Dark", "One Light"] {
        set_theme(name, &mut cx);
        cx.update(|_, cx| {
            let (bg, _, fg) = badge_colours(cx);
            let ratio = T::contrast(fg, bg);
            assert!(ratio >= T::MIN_TEXT_CONTRAST, "{name}: badge text {ratio}");
            let (bg, _, fg) = chip_colours(cx);
            let ratio = T::contrast(fg, bg);
            assert!(ratio >= T::MIN_TEXT_CONTRAST, "{name}: chip text {ratio}");
            assert!(ratio >= T::MIN_ICON_CONTRAST, "{name}: chip icon {ratio}");
        });
    }
}

#[gpui::test]
async fn badge_theme_and_size_matrix(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    for name in ["One Dark", "One Light"] {
        set_theme(name, &mut cx);
        for (w, h) in [(1000., 700.), (640., 500.), (1000., 420.)] {
            let window = size(px(w), px(h));
            cx.simulate_resize(window);
            draw(&mut cx);
            let badge = cx
                .debug_bounds("zenith-restricted-badge")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: badge drawn"));
            assert!(badge.right() <= window.width, "{name} {w}x{h}: {badge:?}");
            click("zenith-restricted-badge", &mut cx);
            let popover = cx
                .debug_bounds("zenith-restricted-popover")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: popover drawn"));
            let width = cx.update(|window, _| super::restricted::popover_width(window));
            assert_eq!(popover.size.width, width, "{name} {w}x{h}: {popover:?}");
            assert!(
                popover.bottom() <= window.height,
                "{name} {w}x{h}: {popover:?}"
            );
            assert!(
                popover.right() <= window.width,
                "{name} {w}x{h}: {popover:?}"
            );
            assert!(
                (popover.left() - badge.left()).abs() <= px(12.),
                "{name} {w}x{h}: popover opens under the badge {popover:?} {badge:?}"
            );
            assert!(popover.origin.x >= px(0.), "{name} {w}x{h}: {popover:?}");
            let trust = cx.debug_bounds("zenith-restricted-trust").expect("Trust");
            let area = gpui::Bounds::new(point(px(0.), px(0.)), window);
            assert!(
                area.contains(&trust.origin) && area.contains(&trust.bottom_right()),
                "{name} {w}x{h}: Trust inside the window {trust:?}"
            );
            focus_popover(&mut cx);
            cx.simulate_keystrokes("escape");
            settle(&mut cx);
            assert!(
                !shown("zenith-restricted-popover", &mut cx),
                "{name} {w}x{h}"
            );
        }
    }
}
