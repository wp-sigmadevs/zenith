mod brand;
mod env_highlight;
mod status_order;
pub use brand::rebrand_text;

use gpui::App;

#[cfg(not(feature = "welcome"))]
pub use onboarding::show_onboarding_view;
#[cfg(feature = "welcome")]
pub use zenith_welcome::show_onboarding_view;

#[cfg(not(feature = "welcome"))]
pub use workspace::{prompt_for_open_path_and_open, prompt_for_open_path_and_open as open_project};
/// File > Open, its palette action and its keymap: asks which window a folder opens in.
#[cfg(feature = "welcome")]
pub use zenith_welcome::open_choice::prompt_for_open_path_and_open;
/// File > Open with the in-app Open Project dialog, when the system panel is turned off.
#[cfg(feature = "welcome")]
pub use zenith_welcome::open_dialog::open_project;

/// Shows the startup card unless `zenith.splash.enabled` is false; call right after
/// `release_channel::init`.
pub fn show_splash(cx: &mut App) {
    #[cfg(feature = "splash")]
    zenith_splash::show_if_enabled(cx);
    #[cfg(not(feature = "splash"))]
    let _ = cx;
}

/// Must run after `onboarding::init` so Zenith's global action listeners
/// take precedence over upstream ones.
pub fn init(cx: &mut App) {
    env_highlight::init(cx);
    status_order::init(cx);
    zenith_title_bar::init(cx);
    zenith_about::init(cx);
    zenith_ui::init(cx);
    #[cfg(feature = "trust")]
    zenith_trust::init(cx);
    #[cfg(feature = "welcome")]
    zenith_welcome::init(cx);
    #[cfg(feature = "search")]
    zenith_search::init(cx);
    #[cfg(feature = "rails")]
    zenith_rails::init(cx);
    #[cfg(feature = "php")]
    zenith_php_tools::init(cx);
    #[cfg(feature = "inspections")]
    zenith_inspections::init(cx);
    #[cfg(feature = "look")]
    zenith_look::init(cx);
    #[cfg(feature = "todo")]
    zenith_todo::init(cx);
    #[cfg(feature = "markdown")]
    zenith_markdown::init(cx);
    #[cfg(feature = "problems")]
    zenith_problems::init(cx);
    #[cfg(feature = "folds")]
    zenith_folds::init(cx);
    #[cfg(feature = "templates")]
    zenith_templates::init(cx);
    #[cfg(feature = "scratches")]
    zenith_scratches::init(cx);
    #[cfg(feature = "local_history")]
    zenith_local_history::init(cx);
    #[cfg(feature = "wordpress")]
    zenith_wordpress::init(cx);
    #[cfg(feature = "laravel")]
    zenith_laravel::init(cx);
    #[cfg(feature = "nextjs")]
    zenith_nextjs::init(cx);
    #[cfg(feature = "postfix")]
    zenith_postfix::init(cx);
    #[cfg(feature = "http")]
    zenith_http::init(cx);
    #[cfg(feature = "refactor")]
    zenith_refactor::init(cx);
    #[cfg(feature = "external_libraries")]
    zenith_external_libraries::init(cx);
    #[cfg(feature = "agent_review")]
    zenith_agent_review::init(cx);
    #[cfg(all(feature = "search", feature = "agent_review"))]
    zenith_search::set_agent_buffers_source(zenith_agent_review::pending_buffer_ids, cx);
    #[cfg(feature = "ide_server")]
    zenith_ide_server::init(cx);
    #[cfg(feature = "navbar")]
    zenith_navbar::init(cx);
    #[cfg(feature = "deploy")]
    zenith_deploy::init(cx);
    #[cfg(feature = "menus")]
    zenith_menus::init(cx);
    #[cfg(feature = "menus")]
    wire_menus(cx);
    #[cfg(feature = "terminal_agent_tabs")]
    terminal_view::zenith_agent_tab::init(cx);
    #[cfg(feature = "settings_sync")]
    zenith_settings_sync::init(cx);
    #[cfg(feature = "settings_sync")]
    zenith_title_bar::set_sync_source(zenith_settings_sync::title_look, cx);
}

/// Makes every menu rebuild apply the brand pass. `init` and its test both call this.
#[cfg(feature = "menus")]
pub(crate) fn wire_menus(cx: &mut App) {
    zenith_menus::set_rebrand(brand::rebrand_menus, cx);
}

/// The menu bar: upstream's menus in PhpStorm order with a Tools menu. Call instead of
/// `upstream` wherever the bar is (re)built.
pub fn app_menus(upstream: fn(&mut App) -> Vec<gpui::Menu>, cx: &mut App) -> Vec<gpui::Menu> {
    #[cfg(feature = "menus")]
    {
        brand::rebrand_menus(zenith_menus::app_menus(upstream, cx))
    }
    #[cfg(not(feature = "menus"))]
    {
        brand::rebrand_menus(upstream(cx))
    }
}

/// Whether the editor toolbar's right-hand items are drawn at the tab bar's end (the rails are
/// on and the tab bar and its buttons are shown) instead of in the toolbar.
pub fn draws_tab_bar_end(cx: &App) -> bool {
    #[cfg(feature = "rails")]
    {
        zenith_rails::draws_tab_bar_end(cx)
    }
    #[cfg(not(feature = "rails"))]
    {
        let _ = cx;
        false
    }
}

/// Draws the editor's quick-action menu at the right end of its pane's tab bar, while the
/// `quick_actions` setting is on and the active tab is an editor.
pub fn quick_actions_tab_bar_end(
    view: impl Into<gpui::AnyView>,
    cx: &mut gpui::Context<workspace::Toolbar>,
) {
    #[cfg(feature = "rails")]
    zenith_rails::quick_actions_tab_bar_end(view, cx);
    #[cfg(not(feature = "rails"))]
    let _ = (view, cx);
}

#[cfg(all(test, feature = "menus"))]
mod menu_actions {
    use gpui::TestAppContext;

    /// Optional crates each name prefix needs; a name is skipped (not failed) when its crate
    /// is compiled out of this build, as the menu itself drops such an item.
    /// Actions defined in `debugger_ui`, which only the `zed` binary links (this crate has no
    /// `debugger_ui` dependency, by decision). Verified by grep of `debugger_ui/src/debugger_ui.rs`
    /// and by rendering the Run menu only, not by this test.
    const BINARY_ONLY: &[&str] = &[
        "debugger::Start",
        "debugger::Continue",
        "debugger::Pause",
        "debugger::Restart",
        "debugger::StepOver",
        "debugger::StepInto",
        "debugger::StepOut",
        "debugger::Stop",
        "debugger::ClearAllBreakpoints",
        "debugger::FocusBreakpointList",
        // Defined in the `zed` binary crate (`crates/zed/src/zed.rs`).
        "zed::Minimize",
        "zed::Zoom",
        "zed::OpenProjectSettingsFile",
        "zed::OpenDefaultSettings",
    ];

    fn linked(name: &str) -> bool {
        if BINARY_ONLY.contains(&name) {
            return false;
        }
        // `git_ui` (a valid name there: `DeployBranchDiff`, name = "DiffBranch") is linked by
        // the `zed` binary only.
        if name == "git::DiffBranch" {
            return false;
        }
        if name == "zenith::JumpToNavigationBar" {
            return cfg!(feature = "navbar");
        }
        let Some((krate, _)) = name.split_once("::") else {
            return true;
        };
        match krate {
            // Upstream's CLI installer is linked by the `zed` binary, not by this crate.
            "cli" => false,
            // Linked by the `zed` binary only.
            "outline_panel" => false,
            "terminal_panel" => cfg!(feature = "terminal_agent_tabs"),
            "zenith_agent_review" => cfg!(feature = "agent_review"),
            "zenith_deploy" => cfg!(feature = "deploy"),
            "zenith_external_libraries" => cfg!(feature = "external_libraries"),
            "zenith_http" => cfg!(feature = "http"),
            "zenith_ide_server" => cfg!(feature = "ide_server"),
            "zenith_inspections" => cfg!(feature = "inspections"),
            "zenith_laravel" => cfg!(feature = "laravel"),
            "zenith_markdown" => cfg!(feature = "markdown"),
            "zenith_nextjs" => cfg!(feature = "nextjs"),
            "zenith_open_project" => cfg!(feature = "welcome"),
            "zenith_php_tools" => cfg!(feature = "php"),
            "zenith_postfix" => cfg!(feature = "postfix"),
            "zenith_problems" => cfg!(feature = "problems"),
            "zenith_refactor" => cfg!(feature = "refactor"),
            "zenith_scratches" => cfg!(feature = "scratches"),
            "zenith_search" => cfg!(feature = "search"),
            "zenith_templates" => cfg!(feature = "templates"),
            "zenith_todo" => cfg!(feature = "todo"),
            "zenith_wordpress" => cfg!(feature = "wordpress"),
            _ => true,
        }
    }

    /// A typo in a menu's action name silently drops the item; `zenith_menus` cannot resolve
    /// the actions of crates it does not link, so this does, with every feature crate linked.
    #[gpui::test]
    fn every_menu_action_name_resolves(cx: &mut TestAppContext) {
        let names: Vec<&str> = zenith_menus::tools_action_names()
            .into_iter()
            .chain(zenith_menus::bar_action_names())
            .chain(zenith_menus::editor_action_names())
            .filter(|name| linked(name))
            .collect();
        assert!(names.len() > 100, "name lists shrank: {}", names.len());
        let missing: Vec<&str> = cx.update(|cx| {
            names
                .into_iter()
                .filter(|name| cx.build_action(name, None).is_err())
                .collect()
        });
        assert!(missing.is_empty(), "no such action: {missing:?}");
    }
}

/// The bar after a rebuild keeps the brand pass: nothing visible says "Zed".
#[cfg(all(test, feature = "menus"))]
mod rebuilt_bar {
    use gpui::{App, Menu, MenuItem, NoAction, TestAppContext};
    use settings::SettingsStore;
    use util::path_list::PathList;

    fn upstream(_: &mut App) -> Vec<Menu> {
        vec![
            Menu::new("Zed").items([
                MenuItem::action("About Zed", NoAction),
                MenuItem::action("Quit Zed", NoAction),
            ]),
            Menu::new("Help").items([MenuItem::action("Zed Repository", NoAction)]),
        ]
    }

    fn labels(menus: &[Menu], out: &mut Vec<String>) {
        for menu in menus {
            out.push(menu.name.to_string());
            items(&menu.items, out);
        }
    }

    fn items(list: &[MenuItem], out: &mut Vec<String>) {
        for item in list {
            match item {
                MenuItem::Action { name, .. } => out.push(name.to_string()),
                MenuItem::Submenu(menu) => {
                    out.push(menu.name.to_string());
                    items(&menu.items, out);
                }
                _ => {}
            }
        }
    }

    fn rebuilt_labels(rebrand: bool, cx: &mut TestAppContext) -> Vec<String> {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            if rebrand {
                crate::wire_menus(cx);
            }
            let first = crate::app_menus(upstream, cx);
            cx.set_menus(first);
            zenith_menus::seed_recent_projects(vec![PathList::new(&["/work/Zed Notes"])], cx);
            let mut out = Vec::new();
            labels(&cx.get_menus().expect("menus"), &mut out);
            out
        })
    }

    #[gpui::test]
    fn a_rebuild_keeps_the_brand_pass_and_project_folder_names(cx: &mut TestAppContext) {
        let found = rebuilt_labels(true, cx);
        assert!(
            found.iter().any(|label| label == "Zed Notes"),
            "project row lost: {found:?}"
        );
        let leaks: Vec<&String> = found
            .iter()
            .filter(|label| label.contains("Zed") && *label != "Zed Notes")
            .collect();
        assert!(leaks.is_empty(), "upstream name after a rebuild: {leaks:?}");
    }

    #[gpui::test]
    fn the_brand_pass_runs_twice_without_harm(cx: &mut TestAppContext) {
        let once = crate::brand::rebrand_menus(upstream_menus(cx));
        let again = crate::brand::rebrand_menus(crate::brand::rebrand_menus(upstream_menus(cx)));
        let (mut a, mut b) = (Vec::new(), Vec::new());
        item_names(&once, &mut a);
        item_names(&again, &mut b);
        assert_eq!(a, b);
    }

    fn upstream_menus(cx: &mut TestAppContext) -> Vec<Menu> {
        cx.update(upstream)
    }

    fn item_names(menus: &[Menu], out: &mut Vec<String>) {
        for menu in menus {
            out.push(menu.name.to_string());
            for item in &menu.items {
                match item {
                    MenuItem::Action { name, .. } => out.push(name.to_string()),
                    MenuItem::Submenu(menu) => item_names(std::slice::from_ref(menu), out),
                    _ => {}
                }
            }
        }
    }
}

/// The title-bar sync button finds its action by name: the name `zenith_title_bar` holds must be
/// the one `zenith_settings_sync` registers.
#[cfg(all(test, feature = "settings_sync"))]
mod sync_wiring {
    use gpui::Action as _;

    #[test]
    fn the_title_bar_names_the_real_open_action() {
        assert_eq!(
            zenith_settings_sync::Open.name(),
            zenith_title_bar::SYNC_OPEN_ACTION
        );
        assert_eq!(
            zenith_title_bar::SYNC_OPEN_ACTION,
            "zenith_settings_sync::Open"
        );
    }
}
