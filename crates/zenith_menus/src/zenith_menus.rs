//! The menu bar in PhpStorm order, plus a Tools menu whose check marks switch Zenith features
//! on and off (plan 44 item 14).

mod app_menu;
mod bar_items;
mod editor_menu;
mod flatten;
mod minimap;
mod recent;
mod recents;
mod sticky;
mod tab_menu;
#[cfg(test)]
mod tests;
mod tools;

use gpui::{Action as _, App, AppContext as _, DismissEvent, Global, Menu};
use schemars::JsonSchema;
use serde::Deserialize;
use settings::{Settings as _, SettingsStore};
use ui::{Color, IconName};
use workspace::notifications::{
    NotificationId, show_app_notification, simple_message_notification::MessageNotification,
};

pub use bar_items::bar_action_names;
pub use editor_menu::editor_action_names;
pub use recent::OpenRecentProject;
pub use tools::tools_action_names;
use tools::{
    FEATURES, Feature, ToggleIslands, ToggleNavbar, ToggleToolWindowRails,
    changed_restart_features, feature, feature_states, set_feature, tools_menu,
};

/// Switches one Zenith feature on or off in the user settings; the Tools menu items run it.
///
/// From a keymap: `["zenith_menus::ToggleFeature", {"feature": "navbar"}]`. Valid keys, each
/// the `enabled` setting under `zenith` of the same name (`islands` is `zenith.ui.islands`):
/// `agent_review`, `local_history`, `scratches`, `todo`, `inspections`, `deploy`, `wordpress`,
/// `laravel`, `nextjs`, `search`, `navbar`, `rails`, `look`, `islands`, `templates`,
/// `external_libraries`, `title_bar`, `hover_card`, `welcome`, `editor_menu`, `tab_menu`,
/// `inspection_widget`. An unknown key does nothing.
///
/// Each feature also has an action without a field, `zenith_features::Toggle<Feature>`
/// (`ToggleNavbar`, ...), which the Tools menu runs and the command palette lists.
#[derive(Clone, PartialEq, Deserialize, JsonSchema, gpui::Action)]
#[action(namespace = zenith_menus)]
#[serde(deny_unknown_fields)]
pub struct ToggleFeature {
    pub feature: String,
}

/// Every Tools-menu feature's state, in `FEATURES` order.
#[derive(Clone, PartialEq, settings::RegisterSetting)]
struct FeatureToggles(Vec<bool>);

impl settings::Settings for FeatureToggles {
    fn from_settings(content: &settings::SettingsContent) -> Self {
        Self(feature_states(content))
    }
}

/// The builder of upstream's menus, kept so a settings change can rebuild the bar.
#[derive(Clone, Copy)]
struct UpstreamMenus(fn(&mut App) -> Vec<Menu>);

impl Global for UpstreamMenus {}

/// The brand pass over a finished menu bar, set by the app (`set_rebrand`). Every rebuild after
/// the first applies it, so a rebuilt bar never shows upstream's product name again.
#[derive(Clone, Copy)]
struct Rebrand(fn(Vec<Menu>) -> Vec<Menu>);

impl Global for Rebrand {}

/// Sets the brand pass applied to the bar on every rebuild; it must be safe to run twice, as
/// the app also applies it to the first build. Without one the menus are left as built.
pub fn set_rebrand(rebrand: fn(Vec<Menu>) -> Vec<Menu>, cx: &mut App) {
    cx.set_global(Rebrand(rebrand));
}

/// Whether the navbar was on when Zenith started: its Jump action is registered only then, so
/// switching the navbar on later leaves Jump to Navigation Bar greyed until a restart.
#[derive(Clone, Copy)]
struct NavbarAtStartup(bool);

impl Global for NavbarAtStartup {}

pub fn init(cx: &mut App) {
    editor_menu::init(cx);
    minimap::init(cx);
    sticky::init(cx);
    tab_menu::init(cx);
    recents::init(cx);
    cx.on_action(toggle_feature);
    for feature in FEATURES {
        (feature.register)(cx);
    }
    let mut shown = FeatureToggles::get_global(cx).clone();
    cx.set_global(NavbarAtStartup(feature_on("navbar", &shown.0)));
    let mut view_shown = view_state(cx);
    let mut search_shown = editor_menu::search_on(cx);
    cx.observe_global::<SettingsStore>(move |cx| {
        let now = FeatureToggles::get_global(cx).clone();
        let view_now = view_state(cx);
        let search_now = editor_menu::search_on(cx);
        if now == shown && view_now == view_shown && search_now == search_shown {
            return;
        }
        view_shown = view_now;
        search_shown = search_now;
        // The notice follows the settings actually changing, so a failed write shows none.
        for feature in changed_restart_features(&shown.0, &now.0) {
            show_restart_notice(feature, cx);
        }
        shown = now;
        if let Some(&UpstreamMenus(upstream)) = cx.try_global::<UpstreamMenus>() {
            let menus = rebranded(menu_bar(upstream, &shown.0, cx), cx);
            cx.set_menus(menus);
        }
    })
    .detach();
}

/// What the View menu's check marks show: minimap, sticky lines, sticky folders.
fn view_state(cx: &App) -> (bool, bool, bool) {
    (
        minimap::is_shown(cx),
        sticky::editor_on(cx),
        sticky::project_on(cx),
    )
}

/// Upstream's menus rearranged into PhpStorm's order, with the Tools menu added.
pub fn app_menus(upstream: fn(&mut App) -> Vec<Menu>, cx: &mut App) -> Vec<Menu> {
    cx.set_global(UpstreamMenus(upstream));
    let toggles = FeatureToggles::get_global(cx).0.clone();
    menu_bar(upstream, &toggles, cx)
}

/// Builds the bar again and sets it, for a change that is not a setting (the recent projects).
pub(crate) fn rebuild_menus(cx: &mut App) {
    if let Some(&UpstreamMenus(upstream)) = cx.try_global::<UpstreamMenus>() {
        let toggles = FeatureToggles::get_global(cx).0.clone();
        let menus = rebranded(menu_bar(upstream, &toggles, cx), cx);
        cx.set_menus(menus);
    }
}

/// Replaces the stored recent projects and rebuilds the bar, as the workspace database read
/// does. For tests of the app crate, which cannot reach the module.
#[doc(hidden)]
pub fn seed_recent_projects(stored: Vec<util::path_list::PathList>, cx: &mut App) {
    recents::seed(stored, cx);
}

fn rebranded(menus: Vec<Menu>, cx: &App) -> Vec<Menu> {
    match cx.try_global::<Rebrand>() {
        Some(&Rebrand(rebrand)) => rebrand(menus),
        None => menus,
    }
}

fn feature_on(key: &str, toggles: &[bool]) -> bool {
    feature(key).map_or(true, |(i, _)| toggles.get(i).copied().unwrap_or(true))
}

fn menu_bar(upstream: fn(&mut App) -> Vec<Menu>, toggles: &[bool], cx: &mut App) -> Vec<Menu> {
    let upstream = upstream(cx);
    let tools = tools_menu(toggles, |name| cx.build_action(name, None).ok());
    let mut extras = bar_items::resolve(cx);
    let on = |key: &str| feature_on(key, toggles);
    let marks = [
        (ToggleNavbar.name(), on("navbar")),
        (ToggleToolWindowRails.name(), on("rails")),
        (ToggleIslands.name(), on("islands")),
        (minimap::ToggleMinimap.name(), minimap::is_shown(cx)),
        (
            sticky::ToggleStickyLinesInEditor.name(),
            sticky::editor_on(cx),
        ),
        (
            sticky::ToggleStickyFoldersInProject.name(),
            sticky::project_on(cx),
        ),
    ];
    let projects = recents::for_menu_bar(cx);
    recent::fill(&mut extras, &projects);
    let search = editor_menu::search_on(cx);
    // ponytail: startup state only; falls back to the live setting before `init` has run.
    let navbar = cx
        .try_global::<NavbarAtStartup>()
        .map_or_else(|| on("navbar"), |startup| startup.0);
    for (_, items) in &mut extras {
        bar_items::check(items, &marks);
        bar_items::gate(items, search, navbar);
    }
    let menus = app_menu::arrange(upstream, tools, extras);
    flatten::for_platform(menus, cfg!(target_os = "macos"))
}

fn toggle_feature(action: &ToggleFeature, cx: &mut App) {
    toggle_key(&action.feature, cx);
}

/// Flips the setting of the feature `key` in the user settings; the restart notice follows
/// from the observer in `init` once the setting has changed.
pub(crate) fn toggle_key(key: &str, cx: &mut App) {
    let Some((index, _)) = feature(key) else {
        log::warn!("zenith_menus: unknown feature {key:?}");
        return;
    };
    let on = !FeatureToggles::get_global(cx)
        .0
        .get(index)
        .copied()
        .unwrap_or(true);
    let key = key.to_string();
    settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |content, _| {
        set_feature(content, &key, on);
    });
}

/// `workspace::Reload`, as the command palette titles it.
const RELOAD_IN_PALETTE: &str = "workspace: reload";

pub(crate) fn restart_notice_id(feature: &Feature) -> NotificationId {
    NotificationId::named(format!("zenith-menus-restart-{}", feature.key).into())
}

pub(crate) fn restart_notice_text(feature: &Feature) -> String {
    format!(
        "Restart Zenith to apply {}. Command palette: \"{RELOAD_IN_PALETTE}\".",
        feature.label
    )
}

fn show_restart_notice(feature: &'static Feature, cx: &mut App) {
    show_app_notification(restart_notice_id(feature), cx, move |cx| {
        cx.new(|cx| {
            MessageNotification::zenith(
                restart_notice_text(feature),
                None,
                IconName::Info,
                Color::Accent,
                cx,
            )
            .primary_message("Restart")
            .primary_on_click(|_, cx| {
                cx.emit(DismissEvent);
                workspace::reload(cx);
            })
        })
    });
}
