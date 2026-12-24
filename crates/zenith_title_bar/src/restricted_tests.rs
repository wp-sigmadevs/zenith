//! UI-09 9.3a: the Restricted Mode badge, its popover and the Trusted chip, drawn in a test
//! workspace. The real title bar is not in the test workspace, so a small host view is mounted as
//! the workspace's title-bar item and renders `restricted_badge` the way `TitleBar` does.

use std::{path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, BorrowAppContext as _, Entity, Modifiers, MouseButton, TestAppContext,
    VisualTestContext, WeakEntity, point, px, size,
};
use project::{
    Project,
    trusted_worktrees::{DbTrustedPaths, PathTrust, TrustSource, TrustedWorktrees},
};
use serde_json::json;
use ui::prelude::*;
use util::path;
use workspace::{AppState, MultiWorkspace, Workspace, security_modal::SecurityModal};
use zenith_ui::tokens as T;

use crate::restricted::{
    OpenPopover, OpenViaPopover, RecentlyTrusted, Slot, ViaCopy, badge_colours, chip_colours,
    intro_colour, restricted_badge, slot, via_colours,
};
use crate::trusted_via;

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

/// Draws `host` cached, as a real view is: it repaints only when it is notified or the windows
/// refresh, so a test that forgets the refresh sees a stale badge.
struct Shell {
    host: Entity<Host>,
    style: gpui::StyleRefinement,
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .child(self.host.clone().cached(self.style.clone()))
    }
}

enum Store {
    /// No `TrustedWorktrees` global at all.
    Missing,
    Empty,
    /// This folder was trusted in an earlier session.
    Saved(Vec<PathBuf>),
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
            Store::Saved(paths) => project::trusted_worktrees::init(
                DbTrustedPaths::from_iter([(None, paths.into_iter().collect())]),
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
    open_inserted(app_state, roots, cx).await
}

/// Like `open`, for roots already in the fake file system (a root may be a single file).
async fn open_inserted(
    app_state: &Arc<AppState>,
    roots: &[&str],
    cx: &mut TestAppContext,
) -> (Entity<Project>, Entity<Workspace>, VisualTestContext) {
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
        let mut style = gpui::StyleRefinement::default();
        style.size.width = Some(gpui::relative(1.).into());
        style.size.height = Some(px(30.).into());
        let shell = cx.new(|_| Shell { host, style });
        workspace.set_titlebar_item(shell.into(), window, cx);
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

/// A draw as the platform does it: no forced refresh, so a cached view repaints only if it was
/// notified or the windows were refreshed.
fn draw_plain(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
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

/// Binds the real keymap files, as the app does: Tab, Enter, Esc, Space and Ctrl-Cmd-S come
/// from them.
fn bind_keys(cx: &mut TestAppContext) {
    cx.update(|cx| {
        for json in [
            include_str!("../../../assets/keymaps/default-macos.json"),
            include_str!("../../../assets/keymaps/zenith.json"),
        ] {
            let bindings = match settings::KeymapFile::load(json, cx) {
                settings::KeymapFileLoadResult::Success { key_bindings }
                | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                    key_bindings
                }
                settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                    panic!("{error:#}")
                }
            };
            cx.bind_keys(bindings);
        }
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
    let app_state = init_app(Store::Saved(vec![PathBuf::from(path!("/dl/shop"))]), cx);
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

const THEMES: [&str; 4] = ["One Dark", "One Light", "Zenith Dark", "Driftwood"];

#[gpui::test]
async fn badge_contrast(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    for name in THEMES {
        set_theme(name, &mut cx);
        cx.update(|_, cx| {
            let (bg, _, fg) = badge_colours(cx);
            let ratio = T::contrast(fg, bg);
            assert!(ratio >= T::MIN_TEXT_CONTRAST, "{name}: badge text {ratio}");
            let (bg, _, fg) = chip_colours(cx);
            let ratio = T::contrast(fg, bg);
            assert!(ratio >= T::MIN_TEXT_CONTRAST, "{name}: chip text {ratio}");
            assert!(ratio >= T::MIN_ICON_CONTRAST, "{name}: chip icon {ratio}");
            let ratio = T::contrast(intro_colour(cx), cx.theme().colors().background);
            assert!(
                ratio >= T::MIN_TEXT_CONTRAST,
                "{name}: popover intro {ratio}"
            );
        });
    }
}

/// The focus ring is drawn on the title bar: it must be 3:1 there (WCAG 1.4.11).
#[gpui::test]
async fn badge_focus_ring_contrast_on_title_bar(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    for name in THEMES {
        set_theme(name, &mut cx);
        cx.update(|_, cx| {
            let colors = cx.theme().colors();
            // The ring colour `FocusRingExt::focus_ring` paints.
            let ring = zenith_ui::focus::ring_accent(colors);
            let ratio = T::contrast(
                ring,
                T::composite(colors.title_bar_background, colors.background),
            );
            assert!(
                ratio >= T::MIN_ICON_CONTRAST,
                "{name}: focus ring on the title bar {ratio}"
            );
        });
    }
}

#[gpui::test]
async fn badge_theme_and_size_matrix(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    for name in THEMES {
        set_theme(name, &mut cx);
        for (w, h) in [(1000., 700.), (640., 500.), (1000., 420.), (1000., 200.)] {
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
            // The buttons stay in view whatever the height: only the list above them scrolls.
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

/// The popover is a screen-reader dialog: its intro is a labelled text and the four rows are
/// list items. The test platform builds no accessibility tree (an assistive technology must
/// connect first), so this checks the rows are drawn one by one and that the source names the
/// roles; the owner's VoiceOver pass checks the announcement.
#[gpui::test]
async fn popover_body_is_exposed(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    for ix in 0..4 {
        let selector: &'static str =
            Box::leak(format!("zenith-restricted-off-{ix}").into_boxed_str());
        assert!(shown(selector, &mut cx), "{selector}");
    }
    let source = include_str!("restricted.rs");
    for role in ["Role::Label)", "Role::List)", "Role::ListItem)"] {
        assert!(source.contains(&format!(".role({role}")), "{role}");
    }
}

/// Space presses the badge like Enter (the keymap's `ZenithRestrictedBadge` block).
#[gpui::test]
async fn badge_space_opens_popover(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    focus_badge(&mut cx);
    assert!(!shown("zenith-restricted-popover", &mut cx));
    cx.simulate_keystrokes("space");
    settle(&mut cx);
    assert!(shown("zenith-restricted-popover", &mut cx));
}

/// With the popover closed, Esc on the badge hands focus to the editor.
#[gpui::test]
async fn escape_on_closed_badge_focuses_the_editor(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    workspace.update_in(&mut cx, |workspace, window, cx| {
        let item = cx.new(workspace::item::test::TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    focus_badge(&mut cx);
    let editor_focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            workspace
                .read(cx)
                .active_item(cx)
                .expect("an item")
                .item_focus_handle(cx)
                .is_focused(window)
        })
    };
    assert!(!editor_focused(&mut cx), "the badge has focus");
    cx.simulate_keystrokes("escape");
    settle(&mut cx);
    assert!(editor_focused(&mut cx), "Esc leaves the title bar");
}

/// The chip ends by itself: nothing but the timer repaints the window.
#[gpui::test]
async fn chip_expiry_repaints(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    draw(&mut cx);
    assert!(cx.debug_bounds("zenith-restricted-badge").is_some());
    trust(&project, None, &mut cx);
    draw_plain(&mut cx);
    assert!(
        cx.debug_bounds("zenith-trusted-chip").is_some(),
        "chip appears"
    );
    cx.executor().advance_clock(Duration::from_secs(5));
    draw_plain(&mut cx);
    assert!(
        cx.debug_bounds("zenith-trusted-chip").is_none(),
        "the chip goes without anyone redrawing it"
    );
}

/// A second trust restarts the 4 s: the first timer must not end the chip early.
#[gpui::test]
async fn second_trust_restarts_the_chip(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop"), path!("/dl/other")], cx).await;
    trust(&project, Some(0), &mut cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    trust(&project, Some(1), &mut cx);
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Chip));
    // 5 s after the first trust, 2 s after the second.
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(
        slot_of(&project, &mut cx),
        Some(Slot::Chip),
        "4 s from the second"
    );
    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), None);
}

/// Shift-Tab from Trust wraps to Manage trust.
#[gpui::test]
async fn popover_shift_tab_wraps_to_manage(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let seen = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    cx.update(|cx| {
        let seen = seen.clone();
        cx.on_action(move |action: &zed_actions::OpenSettingsAt, _| {
            seen.borrow_mut().push(action.path.clone())
        });
    });
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    focus_popover(&mut cx);
    cx.simulate_keystrokes("shift-tab");
    settle(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert_eq!(*seen.borrow(), ["session.trust_all_projects"]);
}

/// Tab from Manage trust wraps back to Trust.
#[gpui::test]
async fn popover_tab_wraps_back_to_trust(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-restricted-badge", &mut cx);
    focus_popover(&mut cx);
    cx.simulate_keystrokes("tab tab");
    settle(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    let modal = workspace.read_with(&cx, |workspace, cx| {
        workspace.active_modal::<SecurityModal>(cx)
    });
    assert!(modal.is_some(), "Trust again: the dialog opens");
}

/// The badge's tooltip names Ctrl-Cmd-S: it opens the trust dialog.
#[gpui::test]
async fn ctrl_cmd_s_opens_the_trust_dialog(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    workspace.update_in(&mut cx, |workspace, window, cx| {
        let item = cx.new(workspace::item::test::TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
        workspace.focus_center_pane(window, cx);
    });
    let open = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.active_modal::<SecurityModal>(cx).is_some()
        })
    };
    assert!(!open(&mut cx));
    cx.simulate_keystrokes("ctrl-cmd-s");
    settle(&mut cx);
    assert!(open(&mut cx));
    assert!(restricted(&project, &mut cx));
}

/// In a window too short for the popover, the buttons stay in view and the list above them
/// scrolls: its last row is clipped until scrolled to.
#[gpui::test]
async fn short_window_scrolls_the_list_not_the_buttons(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    cx.simulate_resize(size(px(1000.), px(200.)));
    click("zenith-restricted-badge", &mut cx);
    let popover = cx
        .debug_bounds("zenith-restricted-popover")
        .expect("popover");
    let scroll = cx
        .debug_bounds("zenith-restricted-scroll")
        .expect("list area");
    let trust = cx.debug_bounds("zenith-restricted-trust").expect("Trust");
    let manage = cx.debug_bounds("zenith-restricted-manage").expect("Manage");
    assert!(
        trust.bottom() <= popover.bottom(),
        "Trust in view: {trust:?} {popover:?}"
    );
    assert!(
        manage.bottom() <= popover.bottom(),
        "Manage in view: {manage:?} {popover:?}"
    );
    assert!(
        trust.top() >= scroll.bottom(),
        "buttons below the list area: {trust:?} {scroll:?}"
    );
    let last = cx
        .debug_bounds("zenith-restricted-off-3")
        .expect("last row");
    assert!(
        last.bottom() > scroll.bottom(),
        "last row clipped: {last:?} {scroll:?}"
    );
    cx.simulate_event(gpui::ScrollEvent {
        position: scroll.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    settle(&mut cx);
    let last = cx
        .debug_bounds("zenith-restricted-off-3")
        .expect("last row");
    let scroll = cx
        .debug_bounds("zenith-restricted-scroll")
        .expect("list area");
    assert!(
        last.bottom() <= scroll.bottom(),
        "scrolled into view: {last:?} {scroll:?}"
    );
    let trust_after = cx.debug_bounds("zenith-restricted-trust").expect("Trust");
    assert_eq!(trust_after, trust, "the buttons did not move");
}

/// An open popover owns Esc: the badge must not also hand focus to the editor.
#[gpui::test]
async fn escape_with_open_popover_leaves_the_editor_alone(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_app(Store::Empty, cx);
    let (_, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    workspace.update_in(&mut cx, |workspace, window, cx| {
        let item = cx.new(workspace::item::test::TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    // A click opens the popover and leaves focus on the badge (the test platform never runs
    // the frames that move it into the popover).
    click("zenith-restricted-badge", &mut cx);
    assert!(shown("zenith-restricted-popover", &mut cx));
    cx.simulate_keystrokes("escape");
    settle(&mut cx);
    let editor_focused = cx.update(|window, cx| {
        workspace
            .read(cx)
            .active_item(cx)
            .expect("an item")
            .item_focus_handle(cx)
            .is_focused(window)
    });
    assert!(
        !editor_focused,
        "Esc with the popover open did not move focus to the editor"
    );
}

/// A theme whose muted text is nearly the page colour still gets a readable intro line.
#[gpui::test]
async fn popover_intro_readable_on_a_faint_theme(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    cx.update(|_, cx| {
        let mut theme = (**cx.theme()).clone();
        let background = theme.styles.colors.background;
        let mut faint = background;
        faint.l = (faint.l + 0.1).min(1.);
        theme.styles.colors.text_muted = faint;
        assert!(T::contrast(faint, background) < T::MIN_TEXT_CONTRAST);
        theme::GlobalTheme::update_theme(cx, Arc::new(theme));
        let ratio = T::contrast(intro_colour(cx), cx.theme().colors().background);
        assert!(ratio >= T::MIN_TEXT_CONTRAST, "intro {ratio}");
    });
}

// ---- UI-09 9.3b (iii): the "Trusted via ~/X" chip and its Revoke popover --------------------

/// Like `init_app`, with a database (a confirmed revoke saves to it) and `saved` trusted from an
/// earlier session.
fn init_via(saved: &str, cx: &mut TestAppContext) -> Arc<AppState> {
    init_via_many(&[saved], cx)
}

fn init_via_many(saved: &[&str], cx: &mut TestAppContext) -> Arc<AppState> {
    cx.update(|cx| cx.set_global(db::AppDatabase::test_new()));
    init_app(Store::Saved(saved.iter().map(PathBuf::from).collect()), cx)
}

fn covering(path: &str) -> Option<Slot> {
    Some(Slot::Via(TrustSource::Covering(PathBuf::from(path))))
}

/// Does what `PopoverMenu`'s next-frame hops do on a real platform: focuses the open via popover.
fn focus_via_popover(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let popover = cx
            .global::<OpenViaPopover>()
            .0
            .upgrade()
            .expect("a via popover is open");
        gpui::Focusable::focus_handle(popover.read(cx), cx).focus(window, cx);
    });
    settle(cx);
}

fn focus_via_chip(cx: &mut VisualTestContext) {
    draw(cx);
    let bounds = cx
        .debug_bounds("zenith-trusted-via")
        .expect("chip is drawn");
    cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn add_editor_item(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(workspace::item::test::TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
}

fn editor_focused(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        workspace
            .read(cx)
            .active_item(cx)
            .expect("an item")
            .item_focus_handle(cx)
            .is_focused(window)
    })
}

fn open_settings_paths(cx: &mut TestAppContext) -> Rc<std::cell::RefCell<Vec<String>>> {
    let seen = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    cx.update(|cx| {
        let seen = seen.clone();
        cx.on_action(move |action: &zed_actions::OpenSettingsAt, _| {
            seen.borrow_mut().push(action.path.clone())
        });
    });
    seen
}

#[gpui::test]
async fn via_chip_shows_under_trusted_parent(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    assert!(!restricted(&project, &mut cx));
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
    assert!(shown("zenith-trusted-via", &mut cx));
    assert!(!shown("zenith-restricted-badge", &mut cx));
    assert!(!shown("zenith-trusted-chip", &mut cx));
    let folder = trusted_via::via_label(std::path::Path::new(path!("/dl")));
    assert_eq!(ViaCopy::new(&folder).chip, "Trusted via /dl");
}

/// A restricted folder next to a covered one: the badge wins, "trusted via" would be half a lie.
#[gpui::test]
async fn via_chip_hidden_when_restricted(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop"), path!("/other/p")], cx).await;
    assert!(restricted(&project, &mut cx));
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Badge));
    assert!(shown("zenith-restricted-badge", &mut cx));
    assert!(!shown("zenith-trusted-via", &mut cx));
}

#[gpui::test]
async fn no_via_when_trusted_directly(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl/shop"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), None);
    assert!(!shown("zenith-trusted-via", &mut cx));
}

/// Trusting with the parent box ticked: the 4 s "Trusted" chip first, then "Trusted via".
#[gpui::test]
async fn via_after_trusted_chip(cx: &mut TestAppContext) {
    let app_state = init_app(Store::Empty, cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    let store = project.read_with(&cx, |project, _| project.worktree_store());
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    trusted.update(&mut cx, |trusted, cx| {
        trusted.trust(
            &store,
            [PathTrust::AbsPath(PathBuf::from(path!("/dl")))]
                .into_iter()
                .collect(),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(!restricted(&project, &mut cx));
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Chip));
    assert!(shown("zenith-trusted-chip", &mut cx));
    assert!(!shown("zenith-trusted-via", &mut cx));
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
    assert!(shown("zenith-trusted-via", &mut cx));
    assert!(!shown("zenith-trusted-chip", &mut cx));
}

/// Revoke… only asks: nothing is revoked, closed or restarted until the prompt is answered.
#[gpui::test]
async fn via_revoke_button_prompts_only(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    let mut restart = cx.expect_restart();
    click("zenith-trusted-via", &mut cx);
    assert!(shown("zenith-trusted-via-popover", &mut cx));
    click("zenith-trust-revoke", &mut cx);
    assert!(cx.has_pending_prompt(), "the confirmation is asked");
    let (message, _) = cx.pending_prompt().expect("prompt");
    assert_eq!(message, "Revoke trust for /dl?");
    assert!(
        !shown("zenith-trusted-via-popover", &mut cx),
        "popover closes"
    );
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
    assert!(!restricted(&project, &mut cx));
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart yet");
}

#[gpui::test]
async fn via_confirm_restricts_and_restarts(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    let mut restart = cx.expect_restart();
    click("zenith-trusted-via", &mut cx);
    click("zenith-trust-revoke", &mut cx);
    cx.simulate_prompt_answer("Revoke and Restart");
    cx.run_until_parked();
    assert!(restricted(&project, &mut cx));
    assert_eq!(slot_of(&project, &mut cx), Some(Slot::Badge));
    assert!(shown("zenith-restricted-badge", &mut cx));
    assert!(!shown("zenith-trusted-via", &mut cx));
    assert!(matches!(restart.try_recv(), Ok(Some(_))), "restarted");
}

#[gpui::test]
async fn via_cancelled_prompt_keeps_trust(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    let mut restart = cx.expect_restart();
    click("zenith-trusted-via", &mut cx);
    click("zenith-trust-revoke", &mut cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
    assert!(!restricted(&project, &mut cx));
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart");
}

#[gpui::test]
async fn via_escape_closes_still_trusted(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_via(path!("/dl"), cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    focus_via_chip(&mut cx);
    let chip = cx
        .update(|window, cx| window.focused(cx))
        .expect("chip focused");
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert!(shown("zenith-trusted-via-popover", &mut cx));
    focus_via_popover(&mut cx);
    cx.simulate_keystrokes("escape");
    settle(&mut cx);
    assert!(
        !shown("zenith-trusted-via-popover", &mut cx),
        "popover closes"
    );
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
    assert!(!cx.has_pending_prompt(), "Esc asks nothing");
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)).as_ref(),
        Some(&chip),
        "focus is back on the chip"
    );
}

/// Space opens the chip, focus starts on Revoke…, Tab goes to Manage trust and wraps back.
#[gpui::test]
async fn via_keyboard_order(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_via(path!("/dl"), cx);
    let seen = open_settings_paths(cx);
    let (_, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    add_editor_item(&workspace, &mut cx);
    focus_via_chip(&mut cx);
    let chip = cx
        .update(|window, cx| window.focused(cx))
        .expect("chip focused");
    // Reach the chip the way a keyboard user does: from the editor, with F6 (region navigation
    // lands on the title bar's first control; Tab then steps through its controls).
    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.focus_center_pane(window, cx)
    });
    for _ in 0..12 {
        if cx.update(|window, cx| window.focused(cx)).as_ref() == Some(&chip) {
            break;
        }
        cx.simulate_keystrokes("f6");
        settle(&mut cx);
    }
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)).as_ref(),
        Some(&chip),
        "F6 from the editor reaches the chip"
    );
    assert!(
        !shown("zenith-trusted-via-popover", &mut cx),
        "focus alone opens nothing"
    );
    cx.simulate_keystrokes("space");
    settle(&mut cx);
    assert!(shown("zenith-trusted-via-popover", &mut cx));
    focus_via_popover(&mut cx);
    // Tab: Revoke… -> Manage trust.
    cx.simulate_keystrokes("tab");
    settle(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert_eq!(*seen.borrow(), ["session.trust_all_projects"]);
    assert!(!cx.has_pending_prompt(), "Tab left Revoke…");
    // Reopen: Enter on the first control revokes (asks), and so does Tab twice (wrap).
    click("zenith-trusted-via", &mut cx);
    focus_via_popover(&mut cx);
    cx.simulate_keystrokes("tab tab");
    settle(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert!(cx.has_pending_prompt(), "wrapped back to Revoke…");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    click("zenith-trusted-via", &mut cx);
    focus_via_popover(&mut cx);
    cx.simulate_keystrokes("shift-tab");
    settle(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert_eq!(
        seen.borrow().len(),
        2,
        "Shift-Tab from Revoke… wraps to Manage trust"
    );
    click("zenith-trusted-via", &mut cx);
    focus_via_popover(&mut cx);
    cx.simulate_keystrokes("enter");
    settle(&mut cx);
    assert!(cx.has_pending_prompt(), "focus starts on Revoke…");
}

#[gpui::test]
async fn via_manage_opens_settings(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let seen = open_settings_paths(cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-trusted-via", &mut cx);
    click("zenith-trust-manage", &mut cx);
    assert_eq!(*seen.borrow(), ["session.trust_all_projects"]);
    assert!(
        !shown("zenith-trusted-via-popover", &mut cx),
        "popover closes"
    );
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
}

/// The words, literally: "Trusted via ~/X" and never "every".
#[test]
fn via_copy_literals() {
    let copy = ViaCopy::new("~/Sites");
    assert_eq!(copy.chip, "Trusted via ~/Sites");
    assert_eq!(copy.title, "Trusted via ~/Sites");
    assert_eq!(copy.tooltip, "Trusted because ~/Sites is trusted");
    assert_eq!(
        copy.body,
        "Projects in ~/Sites are trusted, so this one is too."
    );
    for text in [&copy.chip, &copy.tooltip, &copy.title, &copy.body] {
        assert!(!text.contains("every"), "{text}");
    }
}

const LONG: &str = "/dl/a client folder with a very long name that keeps going on and on and on";

#[gpui::test]
async fn via_theme_and_size_matrix(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_via(LONG, cx);
    let child = format!("{LONG}/shop");
    let (_, _, mut cx) = open(&app_state, &[child.as_str()], cx).await;
    for name in THEMES {
        set_theme(name, &mut cx);
        cx.update(|_, cx| {
            let colors = cx.theme().colors();
            let (_, text, icon) = via_colours(cx);
            let ratio = T::contrast(text, colors.title_bar_background);
            assert!(ratio >= T::MIN_TEXT_CONTRAST, "{name}: via text {ratio}");
            let ratio = T::contrast(icon, colors.title_bar_background);
            assert!(ratio >= T::MIN_ICON_CONTRAST, "{name}: via icon {ratio}");
            let ratio = T::contrast(intro_colour(cx), colors.background);
            assert!(ratio >= T::MIN_TEXT_CONTRAST, "{name}: via body {ratio}");
        });
        for (w, h) in [(1000., 700.), (640., 500.), (1000., 200.)] {
            let window = size(px(w), px(h));
            cx.simulate_resize(window);
            draw(&mut cx);
            let chip = cx
                .debug_bounds("zenith-trusted-via")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: chip drawn"));
            assert!(chip.right() <= window.width, "{name} {w}x{h}: {chip:?}");
            let max = cx.update(|window, _| super::restricted::via_max_width(window));
            assert!(chip.size.width <= max, "{name} {w}x{h}: {chip:?}");
            // One line: a text that wrapped would be taller than the chip.
            let text = cx
                .debug_bounds("zenith-trusted-via-text")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: text drawn"));
            assert!(
                text.size.height <= chip.size.height && text.right() <= chip.right(),
                "{name} {w}x{h}: text {text:?} chip {chip:?}"
            );
            click("zenith-trusted-via", &mut cx);
            let popover = cx
                .debug_bounds("zenith-trusted-via-popover")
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
                (popover.left() - chip.left()).abs() <= px(12.),
                "{name} {w}x{h}: popover opens under the chip {popover:?} {chip:?}"
            );
            let area = gpui::Bounds::new(point(px(0.), px(0.)), window);
            let scroll = cx
                .debug_bounds("zenith-trusted-via-scroll")
                .unwrap_or_else(|| panic!("{name} {w}x{h}: body area drawn"));
            for button in ["zenith-trust-revoke", "zenith-trust-manage"] {
                let b = cx.debug_bounds(button).expect(button);
                assert!(
                    area.contains(&b.origin) && area.contains(&b.bottom_right()),
                    "{name} {w}x{h}: {button} inside the window {b:?}"
                );
                // The buttons stay in the popover and below the body, which scrolls.
                assert!(
                    b.bottom() <= popover.bottom() && b.top() >= scroll.bottom(),
                    "{name} {w}x{h}: {button} {b:?} popover {popover:?} body {scroll:?}"
                );
            }
            focus_via_popover(&mut cx);
            cx.simulate_keystrokes("escape");
            settle(&mut cx);
            assert!(
                !shown("zenith-trusted-via-popover", &mut cx),
                "{name} {w}x{h}"
            );
        }
    }
}

/// The test platform builds no accessibility tree, so the roles are checked by the drawn pieces
/// plus a source guard; the owner's VoiceOver pass checks the announcement.
#[gpui::test]
async fn via_roles_are_in_the_source(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (_, _, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    click("zenith-trusted-via", &mut cx);
    for selector in [
        "zenith-trusted-via-popover",
        "zenith-trust-revoke",
        "zenith-trust-manage",
    ] {
        assert!(shown(selector, &mut cx), "{selector}");
    }
    let source = include_str!("restricted.rs");
    // The body: from its id to its first child, it is a named label.
    let body = &source[source.find("\"zenith-trusted-via-body\"").expect("body id")..];
    let body = body.split(".child(").next().expect("body head");
    assert!(body.contains(".role(Role::Label)"), "body is a label");
    assert!(body.contains(".aria_label("), "body is named");
    // The popover dialog is named by the via title.
    let shell = &source[source
        .find("\"zenith-trusted-via-popover-view\"")
        .expect("view id")..];
    assert!(
        shell
            .get(..200)
            .unwrap_or(shell)
            .contains("self.copy.title"),
        "dialog is named"
    );
    // The chip is named by its text and described by its tooltip.
    assert!(
        source.contains("SharedString::from(copy.chip)"),
        "chip is named by its text"
    );
    assert!(
        source.contains(".aria_description(tooltip.clone())"),
        "tooltip is also the description"
    );
}

/// Esc on a closed chip hands focus to the editor, like the badge's.
#[gpui::test]
async fn via_escape_closed_focuses_editor(cx: &mut TestAppContext) {
    bind_keys(cx);
    let app_state = init_via(path!("/dl"), cx);
    let (_, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    add_editor_item(&workspace, &mut cx);
    focus_via_chip(&mut cx);
    assert!(!editor_focused(&workspace, &mut cx), "the chip has focus");
    cx.simulate_keystrokes("escape");
    settle(&mut cx);
    assert!(
        editor_focused(&workspace, &mut cx),
        "Esc leaves the title bar"
    );
}

fn focus_editor(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    add_editor_item(workspace, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_center_pane(window, cx)
    });
    cx.run_until_parked();
}

/// The command (palette, shortcut): asks first, revokes nothing until the answer.
#[gpui::test]
async fn revoke_action_prompts_only(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    focus_editor(&workspace, &mut cx);
    let mut restart = cx.expect_restart();
    cx.dispatch_action(trusted_via::RevokeTrustedVia);
    cx.run_until_parked();
    assert!(cx.has_pending_prompt(), "the confirmation is asked");
    let (message, _) = cx.pending_prompt().expect("prompt");
    assert_eq!(message, "Revoke trust for /dl?");
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
    assert!(!restricted(&project, &mut cx), "nothing revoked yet");
    assert!(matches!(restart.try_recv(), Ok(None)), "no restart yet");
}

#[gpui::test]
async fn revoke_action_without_source_does_nothing(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/other/p")], cx).await;
    focus_editor(&workspace, &mut cx);
    assert!(restricted(&project, &mut cx));
    cx.dispatch_action(trusted_via::RevokeTrustedVia);
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt(), "nothing covers this project");
}

/// The chip named /a when the popover opened; /a/x is gone now and /b covers what is left. The
/// popover's title is stale, so Revoke… asks nothing and the chip names /b.
#[gpui::test]
async fn via_revoke_with_changed_folder_only_closes(cx: &mut TestAppContext) {
    let app_state = init_via_many(&[path!("/a"), path!("/b")], cx);
    let (project, _, mut cx) = open(&app_state, &[path!("/a/x"), path!("/b/y")], cx).await;
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/a")));
    click("zenith-trusted-via", &mut cx);
    assert!(shown("zenith-trusted-via-popover", &mut cx));
    let first = project.read_with(&cx, |project, cx| {
        project
            .worktrees(cx)
            .next()
            .expect("worktree")
            .read(cx)
            .id()
    });
    project.update(&mut cx, |project, cx| project.remove_worktree(first, cx));
    cx.run_until_parked();
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/b")));
    click("zenith-trust-revoke", &mut cx);
    assert!(
        !cx.has_pending_prompt(),
        "no prompt for a folder the title did not name"
    );
    assert!(
        !shown("zenith-trusted-via-popover", &mut cx),
        "popover closes"
    );
    assert!(!restricted(&project, &mut cx));
}

/// A folder so long its sentence cannot fit a 200 px-high window: the body area scrolls, the
/// buttons stay in the popover below it.
#[gpui::test]
async fn via_long_body_scrolls_buttons_stay(cx: &mut TestAppContext) {
    let folder = format!(
        "/dl/{}",
        "a very long client folder name ".repeat(24).trim_end()
    );
    let app_state = init_via(&folder, cx);
    let child = format!("{folder}/shop");
    let (_, _, mut cx) = open(&app_state, &[child.as_str()], cx).await;
    cx.simulate_resize(size(px(1000.), px(200.)));
    click("zenith-trusted-via", &mut cx);
    let popover = cx
        .debug_bounds("zenith-trusted-via-popover")
        .expect("popover");
    let scroll = cx
        .debug_bounds("zenith-trusted-via-scroll")
        .expect("body area");
    assert!(popover.bottom() <= px(200.), "{popover:?}");
    assert!(
        scroll.bottom() <= popover.bottom(),
        "{scroll:?} {popover:?}"
    );
    for button in ["zenith-trust-revoke", "zenith-trust-manage"] {
        let b = cx.debug_bounds(button).expect(button);
        assert!(
            b.bottom() <= popover.bottom() && b.top() >= scroll.bottom(),
            "{button} {b:?} popover {popover:?} body {scroll:?}"
        );
    }
}

/// A single-file worktree under a trusted folder can be trusted, but it is not "trusted via".
#[gpui::test]
async fn single_file_under_trusted_folder_has_no_via_chip(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    app_state
        .fs
        .as_fake()
        .insert_tree(path!("/dl"), json!({ "one.php": "" }))
        .await;
    let (project, _, mut cx) = open_inserted(&app_state, &[path!("/dl/one.php")], cx).await;
    assert!(
        project.read_with(&cx, |project, cx| project
            .worktrees(cx)
            .all(|worktree| worktree.read(cx).is_single_file())),
        "the root is a single file"
    );
    assert!(!restricted(&project, &mut cx), "trusted");
    assert_eq!(slot_of(&project, &mut cx), None);
    assert!(!shown("zenith-trusted-via", &mut cx));
    assert!(!shown("zenith-restricted-badge", &mut cx));
}

#[gpui::test]
async fn via_none_when_setting_off(cx: &mut TestAppContext) {
    let app_state = init_via(path!("/dl"), cx);
    let (project, workspace, mut cx) = open(&app_state, &[path!("/dl/shop")], cx).await;
    assert_eq!(slot_of(&project, &mut cx), covering(path!("/dl")));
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
        assert!(restricted_badge(&project, &weak, cx).is_none());
    });
    assert_eq!(slot_of(&project, &mut cx), None);
    assert!(
        !shown("zenith-trusted-via", &mut cx),
        "upstream's title bar shows"
    );
}
