//! Zenith additions to the title bar (plan 34, step 2).

mod project_switcher;
mod restricted;
#[cfg(test)]
mod restricted_tests;
mod run;
mod switcher_rows;
mod sync_button;
#[cfg(test)]
mod sync_button_tests;
mod trusted_via;
#[cfg(test)]
mod trusted_via_tests;

use std::collections::HashMap;

use gpui::{
    Action, AnyElement, Empty, Entity, EntityId, FontWeight, Global, Hsla, MouseButton, anchored,
    point,
};
use project::Project;
use settings::{RegisterSetting, Settings, SettingsContent};
use ui::{ButtonLike, IconButton, Tooltip, prelude::*, utils::platform_title_bar_height};
use zenith_ui::{KeyCap, tokens as T};

pub use project_switcher::{
    ProjectSwitcher, ToggleProjectSwitcher, open_recent_paths, project_switcher,
};
pub use restricted::restricted_badge;
pub use run::{DebugSelected, RerunLast, RunConfig, RunModel, RunSelected, StopRun};
pub use sync_button::{SYNC_OPEN_ACTION, SyncSource, set_sync_source};

pub fn init(cx: &mut gpui::App) {
    run::init(cx);
    project_switcher::init(cx);
    restricted::init(cx);
}

/// `zenith.title_bar.enabled`: off, the title bar is upstream's. Read on every render.
#[derive(Clone, Copy, RegisterSetting)]
pub struct ZenithTitleBarSettings {
    pub enabled: bool,
}

impl Settings for ZenithTitleBarSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let title_bar = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.title_bar.as_ref());
        Self {
            enabled: title_bar
                .and_then(|title_bar| title_bar.enabled)
                .unwrap_or(true),
        }
    }
}

/// Badge shown before the project name, e.g. "LG" for `lumen-gallery` (rule in
/// [`zenith_ui::avatar::initials`]), in a colour taken from the name.
pub fn project_badge(project_name: &str, cx: &App) -> Option<impl IntoElement + use<>> {
    if !ZenithTitleBarSettings::get_global(cx).enabled {
        return None;
    }
    // The title bar shows `repo/subfolder` for a project opened in a repo subfolder: the repo
    // name is the project, as in the switcher's rows.
    let (initials, color) = switcher_rows::badge_for(&[badge_name(project_name)])?;
    // No logo mark before the badge (owner, 2026-12-02: wasted space), unlike the board.
    Some(badge(&initials, color))
}

/// The repo name of `repo/subfolder`: what the badge is made from.
fn badge_name(project_name: &str) -> &str {
    project_name
        .split(['/', '\\'])
        .next()
        .unwrap_or(project_name)
}

/// The project-name button's chevron under Zenith's switcher: always shown (upstream shows
/// it only with several roots, and still does with `zenith.title_bar.enabled` off).
pub fn chevron(cx: &App) -> Option<Icon> {
    ZenithTitleBarSettings::get_global(cx).enabled.then(|| {
        Icon::new(IconName::ChevronDown)
            .size(IconSize::XSmall)
            .color(Color::Muted)
    })
}

/// 20 px badge, radius 5, 11 px bold white letters on `color`.
fn badge(initials: &str, color: Hsla) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .bg(color)
        .text_color(gpui::white())
        .text_size(rems_from_px(11_f32))
        .font_weight(FontWeight::BOLD)
        .child(SharedString::from(initials.to_string()))
}

/// Icon size of Zenith's title-bar buttons (search, run, rerun, settings).
pub(crate) const BUTTON_ICON: IconSize = IconSize::Medium;

/// Board: 340 × 28 search box (`--r-search` 7).
const SEARCH_WIDTH: Pixels = px(340.);
const SEARCH_HEIGHT: Pixels = px(28.);
/// shortcut: fixed breakpoint, not the measured left group; below it the box is drawn in the row.
pub const CENTRED_SEARCH_MIN_WIDTH: Pixels = px(1100.);

/// Board 55: below this width the title bar shows icons only.
pub const COMPACT_TITLE_BELOW: Pixels = px(700.);

/// Never with `zenith.title_bar.enabled` off: the title bar is then upstream's, which keeps
/// the project name at every width.
pub fn compact(window: &Window, cx: &App) -> bool {
    ZenithTitleBarSettings::get_global(cx).enabled
        && window.viewport_size().width < COMPACT_TITLE_BELOW
}

/// Zenith's title bar middle: search, run controls, agent chip. One element, because
/// the upstream title bar holds its sections in a fixed-size `ArrayVec`.
pub fn middle(project: &Entity<Project>, window: &Window, cx: &App) -> AnyElement {
    if !ZenithTitleBarSettings::get_global(cx).enabled {
        return Empty.into_any_element();
    }
    let compact = compact(window, cx);
    let search = cx
        .build_action("zenith_search::Toggle", None)
        .ok()
        .map(|action| {
            if compact {
                div()
                    .debug_selector(|| "zenith-search-icon".into())
                    .child(
                        IconButton::new("zenith-search-everywhere-icon", IconName::MagnifyingGlass)
                            .icon_size(BUTTON_ICON)
                            .tab_index(0isize)
                            .aria_label("Search Everywhere")
                            .tooltip(action_tooltip("Search Everywhere", action.boxed_clone()))
                            .on_click(dispatch(action)),
                    )
                    .into_any_element()
            } else {
                search_box(action, cx).into_any_element()
            }
        });
    let viewport = window.viewport_size().width;
    let centred = viewport >= CENTRED_SEARCH_MIN_WIDTH;
    h_flex()
        .items_center()
        .gap(px(2.))
        // Like upstream's left group: a click here must not start a window drag.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when_some(search, |this, search| {
            if centred {
                let top = (platform_title_bar_height(window) - SEARCH_HEIGHT) * 0.5;
                // Offset by ButtonLike's 4 px (`px_1`) horizontal padding so the 340 px box itself sits centred.
                this.child(
                    anchored()
                        .position(point((viewport - SEARCH_WIDTH) * 0.5 - px(4.), top))
                        // The anchored box sits outside this row's bounds, so the row's guard
                        // above never sees a press on it.
                        .child(
                            div()
                                // The button's 4 px padding either side, and the full box height.
                                .w(SEARCH_WIDTH + px(8.))
                                .h(SEARCH_HEIGHT)
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(search),
                        ),
                )
            } else {
                this.child(search).child(div().w(px(10.)))
            }
        })
        .child(run::run_controls(project, compact, cx))
        .child(div().w(px(8.)))
        .child(agent_chip(project, compact, cx))
        .child(div().w(px(4.)))
        .children(sync_button::sync_button(cx))
        .child(
            div()
                .debug_selector(|| "zenith-settings-gear".into())
                .child(
                    IconButton::new("zenith-settings", IconName::Settings)
                        .icon_size(BUTTON_ICON)
                        .tab_index(0isize)
                        .tooltip(action_tooltip(
                            "Settings",
                            Box::new(zed_actions::OpenSettings),
                        ))
                        .on_click(dispatch(Box::new(zed_actions::OpenSettings))),
                ),
        )
        .into_any_element()
}

/// "Search Everywhere" box for the middle of the title bar; dispatches `action`.
fn search_box(action: Box<dyn gpui::Action>, cx: &App) -> impl IntoElement + use<> {
    let colors = cx.theme().colors();
    ButtonLike::new("zenith-search-everywhere")
        .style(ButtonStyle::Transparent)
        // ButtonLike is 22 px by default; a 28 px box inside it would overflow 3 px each way.
        .height(SEARCH_HEIGHT.into())
        .tab_index(0isize)
        .child(
            h_flex()
                .debug_selector(|| "zenith-search-everywhere-box".into())
                .w(SEARCH_WIDTH)
                .h(SEARCH_HEIGHT)
                .min_w_0()
                .pl(px(10.))
                .pr(px(8.))
                .gap(px(8.))
                .rounded(T::R_SEARCH)
                .bg(T::bg_field(cx))
                .child(
                    Icon::new(IconName::MagnifyingGlass)
                        .size(IconSize::Small)
                        .color(Color::Placeholder),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(rems(13. / 16.))
                        .text_color(colors.text_muted)
                        .child("Search everywhere"),
                )
                .child(KeyCap::new("⇧⇧")),
        )
        .tooltip({
            let action = action.boxed_clone();
            move |_window, cx| Tooltip::for_action("Search Everywhere", action.as_ref(), cx)
        })
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

/// Plan 34: orange marks anything an agent did; nothing else in the UI uses it.
pub const AGENT_ORANGE: u32 = zenith_ui::tokens::AGENT;

/// Agent orange as text on its wash; darker on a light theme, as it is 1.7:1 in One Light.
pub fn agent_text(cx: &App) -> Hsla {
    T::agent_for(cx.theme())
}

/// Agent orange as an icon or mark on its wash (3:1 is enough, WCAG 1.4.11).
pub fn agent_icon(cx: &App) -> Hsla {
    let theme = cx.theme();
    let wash = T::composite(T::agent_bg_for(theme), theme.colors().background);
    T::readable_on_min(gpui::rgb(AGENT_ORANGE).into(), wash, T::MIN_ICON_CONTRAST)
}

/// Agent activity of one project, as the title-bar chip shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentCounts {
    pub running: usize,
    /// Files with agent edits waiting for review.
    pub review: usize,
}

/// Per-project agent counts, written by the agent review queue. A global, so the title bar
/// needs no dependency on the agent crates.
#[derive(Default)]
pub struct AgentChip(HashMap<EntityId, AgentCounts>);

impl Global for AgentChip {}

impl AgentChip {
    pub fn counts(project_id: EntityId, cx: &App) -> AgentCounts {
        cx.try_global::<Self>()
            .and_then(|chip| chip.0.get(&project_id).copied())
            .unwrap_or_default()
    }

    /// Callers notify the workspace afterwards so the title bar repaints.
    pub fn set(project_id: EntityId, counts: AgentCounts, cx: &mut App) {
        let chip = cx.default_global::<Self>();
        if counts == AgentCounts::default() {
            chip.0.remove(&project_id);
        } else {
            chip.0.insert(project_id, counts);
        }
    }
}

/// Chip text and the review count for its badge: "Agents" when idle, else the non-zero
/// parts, e.g. "1 running · review" with badge 2.
pub fn agent_chip_label(counts: AgentCounts) -> (String, Option<usize>) {
    let running = (counts.running > 0).then(|| format!("{} running", counts.running));
    let review = (counts.review > 0).then(|| "review".to_string());
    let text = [running, review].into_iter().flatten().collect::<Vec<_>>();
    if text.is_empty() {
        return ("Agents".to_string(), None);
    }
    (
        text.join(" · "),
        (counts.review > 0).then_some(counts.review),
    )
}

/// What a screen reader says for the chip, e.g. "Agents: 1 running, 2 files to review".
fn agent_chip_aria_label(counts: AgentCounts) -> String {
    let mut parts = Vec::new();
    if counts.running > 0 {
        parts.push(format!("{} running", counts.running));
    }
    if counts.review > 0 {
        let plural = if counts.review == 1 { "" } else { "s" };
        parts.push(format!("{} file{plural} to review", counts.review));
    }
    if parts.is_empty() {
        "Agents".to_string()
    } else {
        format!("Agents: {}", parts.join(", "))
    }
}

/// Agent chip with live counts; toggles the agent panel.
fn agent_chip(project: &Entity<Project>, compact: bool, cx: &App) -> impl IntoElement + use<> {
    let counts = AgentChip::counts(project.entity_id(), cx);
    let (text, badge) = agent_chip_label(counts);
    let orange: Hsla = gpui::rgb(AGENT_ORANGE).into();
    let (text_tone, icon_tone) = (agent_text(cx), agent_icon(cx));
    let show_icon = !compact || badge.is_none();
    let show_text = !compact;
    // Board: 26 px pill, rgba(255,122,61,.14), 12 px / 500 orange text; with a badge the
    // right padding is 6 px and the badge is a 16 px orange pill, 10.5 px / 700 dark text.
    ButtonLike::new("zenith-agent-chip")
        .style(ButtonStyle::Transparent)
        .tab_index(0isize)
        .aria_label(agent_chip_aria_label(counts))
        .child(
            h_flex()
                .h(px(26.))
                .pl(px(if show_icon { 9. } else { 6. }))
                .pr(px(if badge.is_some() { 6. } else { 9. }))
                .gap(px(6.))
                .rounded_full()
                .bg(orange.opacity(0.14))
                .when(show_icon, |this| {
                    this.child(
                        Icon::new(IconName::ZenithBot)
                            .size(IconSize::XSmall)
                            .color(Color::Custom(icon_tone)),
                    )
                })
                .when(show_text, |this| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(text_tone)
                            .child(text),
                    )
                })
                .when_some(badge, |this, count| {
                    this.child(
                        div()
                            .h(px(16.))
                            .min_w(px(16.))
                            .px(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(orange)
                            .text_color(gpui::rgb(0x1e1f22))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .child(count.to_string()),
                    )
                }),
        )
        .tooltip(action_tooltip(
            "Agents",
            Box::new(zed_actions::assistant::ToggleFocus),
        ))
        .on_click(dispatch(Box::new(zed_actions::assistant::ToggleFocus)))
}

fn action_tooltip(
    title: &'static str,
    action: Box<dyn Action>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    move |_window, cx| Tooltip::for_action(title, action.as_ref(), cx)
}

fn dispatch(action: Box<dyn Action>) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx)
}

#[cfg(test)]
mod tests {
    use super::{AgentChip, AgentCounts, agent_chip_aria_label, agent_chip_label, badge_name};
    use gpui::{EntityId, Hsla, TestAppContext};

    #[gpui::test]
    fn test_badge_shows_under_rails(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = settings::SettingsStore::test(cx);
            cx.set_global(store);
            cx.set_global(workspace::dock::RailsActive);
            cx.set_global(workspace::IslandsActive);
            assert!(super::project_badge("lumen-gallery", cx).is_some());
        });
    }

    #[test]
    fn test_badge_is_made_from_the_repo_name() {
        assert_eq!(
            badge_name("easy-demo-importer/src/lib"),
            "easy-demo-importer"
        );
        assert_eq!(badge_name("easy-demo-importer\\src"), "easy-demo-importer");
        assert_eq!(badge_name("zenith"), "zenith");
    }

    #[gpui::test]
    fn test_emoji_only_name_gets_no_badge(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = settings::SettingsStore::test(cx);
            cx.set_global(store);
            assert!(super::project_badge("🚀", cx).is_none());
            assert!(super::project_badge("rocket", cx).is_some());
        });
    }

    #[gpui::test]
    fn test_setting_off_drops_the_badge(cx: &mut TestAppContext) {
        use gpui::BorrowAppContext as _;
        cx.update(|cx| {
            let store = settings::SettingsStore::test(cx);
            cx.set_global(store);
            assert!(super::project_badge("lumen-gallery", cx).is_some());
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
            assert!(super::project_badge("lumen-gallery", cx).is_none());
        });
    }

    #[test]
    fn test_agent_chip_label() {
        let counts = |running, review| AgentCounts { running, review };
        assert_eq!(agent_chip_label(counts(0, 0)), ("Agents".to_string(), None));
        assert_eq!(
            agent_chip_label(counts(1, 2)),
            ("1 running · review".to_string(), Some(2))
        );
        assert_eq!(
            agent_chip_label(counts(2, 0)),
            ("2 running".to_string(), None)
        );
        assert_eq!(
            agent_chip_label(counts(0, 1)),
            ("review".to_string(), Some(1))
        );
        assert_eq!(
            agent_chip_aria_label(counts(1, 2)),
            "Agents: 1 running, 2 files to review"
        );
        assert_eq!(agent_chip_aria_label(counts(0, 0)), "Agents");
    }

    #[gpui::test]
    fn test_agent_chip_counts_per_project(cx: &mut TestAppContext) {
        let (first, second) = (EntityId::from(1u64), EntityId::from(2u64));
        let busy = AgentCounts {
            running: 1,
            review: 0,
        };
        cx.update(|cx| {
            assert_eq!(AgentChip::counts(first, cx), AgentCounts::default());
            AgentChip::set(first, busy, cx);
            assert_eq!(AgentChip::counts(first, cx), busy);
            assert_eq!(AgentChip::counts(second, cx), AgentCounts::default());
            AgentChip::set(first, AgentCounts::default(), cx);
            assert_eq!(AgentChip::counts(first, cx), AgentCounts::default());
        });
    }

    struct MiddleProbe(gpui::Entity<project::Project>);

    impl gpui::Render for MiddleProbe {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            super::middle(&self.0, window, cx)
        }
    }

    async fn setup_probe(root: &str, cx: &mut TestAppContext) -> gpui::VisualTestContext {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(root, serde_json::json!({ "index.php": "" }))
            .await;
        let project =
            project::Project::test(app_state.fs.clone(), [std::path::Path::new(root)], cx).await;
        let window = cx.add_window(|_, _| MiddleProbe(project.clone()));
        let cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        cx
    }

    #[gpui::test]
    async fn test_search_box_is_window_centred(cx: &mut TestAppContext) {
        let mut cx = setup_probe("/search-centred", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(900.)));
        cx.run_until_parked();
        let bounds = cx
            .debug_bounds("zenith-search-everywhere-box")
            .expect("search box rendered");
        assert_eq!(bounds.origin.x, gpui::px(630.));
        assert_eq!(bounds.size.width, gpui::px(340.));
    }

    struct PressProbe {
        project: gpui::Entity<project::Project>,
        presses: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl gpui::Render for PressProbe {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{InteractiveElement as _, ParentElement as _, Styled as _};
            let presses = self.presses.clone();
            // Stands in for the platform title bar, which starts a window move on a left press.
            gpui::div()
                .w_full()
                .h_full()
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| {
                    presses.set(presses.get() + 1)
                })
                .child(super::middle(&self.project, window, cx))
        }
    }

    #[gpui::test]
    async fn test_press_on_the_centred_search_box_does_not_reach_the_title_bar(
        cx: &mut TestAppContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree("/search-press", serde_json::json!({ "index.php": "" }))
            .await;
        let project = project::Project::test(
            app_state.fs.clone(),
            [std::path::Path::new("/search-press")],
            cx,
        )
        .await;
        let presses = std::rc::Rc::new(std::cell::Cell::new(0));
        let window = cx.add_window({
            let presses = presses.clone();
            move |_, _| PressProbe { project, presses }
        });
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(900.)));
        cx.run_until_parked();
        let bounds = cx
            .debug_bounds("zenith-search-everywhere-box")
            .expect("search box rendered");
        for point in [
            bounds.center(),
            bounds.origin + gpui::point(gpui::px(1.), gpui::px(1.)),
            // The box's lower edge lies outside the button, which the press fell through.
            bounds.bottom_right() - gpui::point(gpui::px(1.), gpui::px(1.)),
        ] {
            cx.simulate_mouse_down(point, gpui::MouseButton::Left, gpui::Modifiers::none());
        }
        assert_eq!(presses.get(), 0);
        // Control: a press elsewhere in the bar does reach the parent.
        cx.simulate_mouse_down(
            gpui::point(gpui::px(5.), gpui::px(100.)),
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
        );
        assert_eq!(presses.get(), 1);
    }

    #[gpui::test]
    async fn test_search_box_in_the_row_below_breakpoint(cx: &mut TestAppContext) {
        let mut cx = setup_probe("/search-narrow", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(700.)));
        cx.run_until_parked();
        let search = cx
            .debug_bounds("zenith-search-everywhere-box")
            .expect("search box rendered");
        let run = cx
            .debug_bounds("zenith-run-configuration")
            .expect("run config rendered");
        assert_ne!(search.origin.x, gpui::px(330.));
        assert!(search.right() <= run.left());
    }

    /// `middle` in a row built like the platform title bar: full width, `platform_title_bar_height`.
    struct BarProbe(gpui::Entity<project::Project>);

    impl gpui::Render for BarProbe {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{InteractiveElement as _, ParentElement as _, Styled as _};
            ui::h_flex()
                .debug_selector(|| "test-title-bar".into())
                .w_full()
                .h(ui::utils::platform_title_bar_height(window))
                .child(super::middle(&self.0, window, cx))
        }
    }

    #[gpui::test]
    async fn test_search_box_sits_inside_the_bar_with_equal_gaps(cx: &mut TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree("/search-gaps", serde_json::json!({ "index.php": "" }))
            .await;
        let project = project::Project::test(
            app_state.fs.clone(),
            [std::path::Path::new("/search-gaps")],
            cx,
        )
        .await;
        let window = cx.add_window(|_, _| BarProbe(project.clone()));
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        // 1000 wide draws the box in the row, 1400 wide anchors it at the window centre.
        for (width, height) in [(1000., 700.), (1400., 900.)] {
            cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
            cx.run_until_parked();
            let bar = cx.debug_bounds("test-title-bar").expect("bar rendered");
            let search = cx
                .debug_bounds("zenith-search-everywhere-box")
                .expect("search box rendered");
            assert_eq!(search.size.height, gpui::px(28.), "at {width}");
            assert!(
                search.top() >= bar.top() && search.bottom() <= bar.bottom(),
                "box {search:?} outside bar {bar:?} at {width}"
            );
            let (above, below) = (search.top() - bar.top(), bar.bottom() - search.bottom());
            assert!(
                (above - below).abs() <= gpui::px(1.),
                "gaps {above:?} / {below:?} at {width}"
            );
        }
    }

    /// UI-02 2.5: the board's title row is 42 px with the 28 px search box 7 px from top and bottom.
    #[gpui::test]
    async fn test_title_bar_row_is_42px_with_search_box_7px_from_the_top(cx: &mut TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree("/search-42", serde_json::json!({ "index.php": "" }))
            .await;
        let project = project::Project::test(
            app_state.fs.clone(),
            [std::path::Path::new("/search-42")],
            cx,
        )
        .await;
        let window = cx.add_window(|_, _| BarProbe(project.clone()));
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(900.)));
        cx.run_until_parked();
        let bar = cx.debug_bounds("test-title-bar").expect("bar rendered");
        let search = cx
            .debug_bounds("zenith-search-everywhere-box")
            .expect("search box rendered");
        assert_eq!(bar.size.height, gpui::px(42.));
        assert_eq!(search.top() - bar.top(), gpui::px(7.));
        assert_eq!(bar.bottom() - search.bottom(), gpui::px(7.));
    }

    #[gpui::test]
    async fn test_compact_title_bar_shows_search_icon(cx: &mut TestAppContext) {
        let mut cx = setup_probe("/search-compact", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(600.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-search-icon").is_some());
        assert!(cx.debug_bounds("zenith-search-everywhere-box").is_none());
    }

    #[gpui::test]
    async fn test_title_bar_buttons_use_medium_icons(cx: &mut TestAppContext) {
        let mut cx = setup_probe("/medium-icons", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(600.)));
        cx.run_until_parked();
        let button = cx.debug_bounds("zenith-search-icon").expect("search icon");
        // A Medium (16 px) icon in the button's 4 px padding; Small (14 px) is 22 px wide.
        assert_eq!(button.size.width, gpui::px(24.));
    }

    #[gpui::test]
    async fn test_compact_title_bar_hides_run_configuration(cx: &mut TestAppContext) {
        let mut cx = setup_probe("/run-compact", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(600.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-run-configuration").is_none());
        cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(600.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-run-configuration").is_some());
    }

    #[gpui::test]
    async fn test_compact_breakpoint(cx: &mut TestAppContext) {
        let mut cx = setup_probe("/compact-breakpoint", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(700.), gpui::px(600.)));
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| super::compact(window, cx)));
        cx.simulate_resize(gpui::size(gpui::px(699.), gpui::px(600.)));
        cx.run_until_parked();
        assert!(cx.update(|window, cx| super::compact(window, cx)));
    }

    #[gpui::test]
    async fn test_compact_never_with_the_title_bar_setting_off(cx: &mut TestAppContext) {
        use gpui::BorrowAppContext as _;
        let mut cx = setup_probe("/compact-off", cx).await;
        cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(600.)));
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
        });
        assert!(!cx.update(|window, cx| super::compact(window, cx)));
    }

    fn activate(cx: &mut gpui::App, name: &str) {
        let theme = theme::ThemeRegistry::global(cx)
            .get(name)
            .expect("theme bundled");
        theme::GlobalTheme::update_theme(cx, theme);
    }

    fn init_themes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = settings::SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        });
    }

    /// Agent text, icons and marks sit on the 14% orange wash over a bar, status bar or panel;
    /// in One Light the raw orange was 1.7:1 there (B4b).
    #[gpui::test]
    fn test_agent_tone_is_readable_in_a_light_theme(cx: &mut TestAppContext) {
        use theme::ActiveTheme as _;
        use zenith_ui::tokens::{MIN_ICON_CONTRAST, MIN_TEXT_CONTRAST, composite, contrast};
        init_themes(cx);
        cx.update(|cx| {
            activate(cx, "One Light");
            let colors = cx.theme().colors();
            let wash: Hsla = gpui::rgb(super::AGENT_ORANGE).into();
            let wash = wash.opacity(0.14);
            let (text, icon) = (super::agent_text(cx), super::agent_icon(cx));
            let mut failures = Vec::new();
            for (what, tone, surface, min) in [
                (
                    "chip text",
                    text,
                    composite(wash, colors.title_bar_background),
                    MIN_TEXT_CONTRAST,
                ),
                (
                    "chip icon",
                    icon,
                    composite(wash, colors.title_bar_background),
                    MIN_ICON_CONTRAST,
                ),
                (
                    "status bar text",
                    text,
                    colors.status_bar_background,
                    MIN_TEXT_CONTRAST,
                ),
                (
                    "panel row icon",
                    text,
                    colors.panel_background,
                    MIN_ICON_CONTRAST,
                ),
                (
                    "panel row icon, selected",
                    text,
                    composite(colors.ghost_element_selected, colors.panel_background),
                    MIN_ICON_CONTRAST,
                ),
                (
                    "panel status word",
                    text,
                    composite(wash, colors.panel_background),
                    MIN_TEXT_CONTRAST,
                ),
            ] {
                let ratio = contrast(tone, surface);
                if ratio < min {
                    failures.push(format!("{what} is {ratio:.2}:1, needs {min}"));
                }
            }
            assert!(failures.is_empty(), "{}", failures.join("\n"));
        });
    }

    #[gpui::test]
    fn test_dark_agent_tone_is_the_pinned_orange(cx: &mut TestAppContext) {
        init_themes(cx);
        cx.update(|cx| {
            activate(cx, "Zenith Dark");
            let pinned: Hsla = gpui::rgb(zenith_ui::tokens::AGENT).into();
            assert_eq!(super::agent_text(cx), pinned);
            assert_eq!(super::agent_icon(cx), pinned);
        });
    }
}
