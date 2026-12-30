use gpui::{Action, App, BorrowAppContext as _, Menu, MenuItem, TestAppContext, VisualTestContext};
use project::Project;
use settings::{Settings as _, SettingsContent, SettingsStore};
use util::path_list::PathList;
use workspace::{AppState, MultiWorkspace};
use zenith_welcome::open_choice::{Choice, OpenProjectDialog, ZenithOpenProjectSettings};

use crate::{
    ToggleFeature,
    app_menu::arrange as arrange_with,
    bar_items::{self, Extras},
    editor_menu::{ALTERNATES, Entry, SEP, Spec, Sub, entries, live_action, spec_names},
    flatten::for_platform,
    recent::{self, OpenRecentProject},
    restart_notice_id, restart_notice_text, toggle_feature,
    tools::{
        FEATURES, GROUPS, changed_restart_features, feature, feature_states, set_feature,
        tools_action_names, tools_menu,
    },
};

/// Not registered anywhere, so a name here never clashes with a real action.
struct Fake(&'static str);

impl Action for Fake {
    fn boxed_clone(&self) -> Box<dyn Action> {
        Box::new(Fake(self.0))
    }
    fn partial_eq(&self, other: &dyn Action) -> bool {
        other
            .as_any()
            .downcast_ref::<Fake>()
            .is_some_and(|other| other.0 == self.0)
    }
    fn name(&self) -> &'static str {
        self.0
    }
    fn name_for_type() -> &'static str {
        "Fake"
    }
    fn build(_: serde_json::Value) -> anyhow::Result<Box<dyn Action>> {
        anyhow::bail!("Fake is test-only")
    }
}

/// Like `Fake`, but carries a value, so a test can tell two items of one action name apart.
struct Valued(&'static str, u32);

impl Action for Valued {
    fn boxed_clone(&self) -> Box<dyn Action> {
        Box::new(Valued(self.0, self.1))
    }
    fn partial_eq(&self, other: &dyn Action) -> bool {
        other
            .as_any()
            .downcast_ref::<Valued>()
            .is_some_and(|other| other.0 == self.0 && other.1 == self.1)
    }
    fn name(&self) -> &'static str {
        self.0
    }
    fn name_for_type() -> &'static str {
        "Valued"
    }
    fn build(_: serde_json::Value) -> anyhow::Result<Box<dyn Action>> {
        anyhow::bail!("Valued is test-only")
    }
}

fn arrange(upstream: Vec<Menu>, tools: Menu) -> Vec<Menu> {
    arrange_with(upstream, tools, Vec::new())
}

fn fake(name: &str) -> Box<dyn Action> {
    // Leaked: a handful of short names per test run.
    Box::new(Fake(Box::leak(name.to_string().into_boxed_str())))
}

fn extras_where(keep: impl Fn(&str) -> bool, ai_disabled: bool) -> Extras {
    bar_items::build(|name| keep(name).then(|| fake(name)), ai_disabled)
}

fn tools() -> Menu {
    Menu::new("Tools").items([item("T", "tools::T")])
}

fn with_extras(extras: Extras) -> Vec<Menu> {
    arrange_with(upstream(), tools(), extras)
}

fn item(label: &'static str, name: &'static str) -> MenuItem {
    MenuItem::action(label, Fake(name))
}

fn menu(name: &'static str, items: Vec<MenuItem>) -> Menu {
    Menu::new(name).items(items)
}

/// A small upstream bar: every menu upstream has, with the items the arrange step acts on.
fn upstream() -> Vec<Menu> {
    vec![
        menu(
            "Zed",
            vec![
                item("About Zed", "zed::About"),
                item("Check for Updates", "auto_update::Check"),
                item("Install CLI", "cli::InstallCliBinary"),
                MenuItem::separator(),
                MenuItem::submenu(menu(
                    "Settings",
                    vec![item("Open Settings", "zed::OpenSettings")],
                )),
                MenuItem::separator(),
                item("Quit Zed", "zed::Quit"),
            ],
        ),
        menu("File", vec![item("New", "workspace::NewFile")]),
        menu(
            "Edit",
            vec![
                item("Undo", "editor::Undo"),
                MenuItem::separator(),
                item("Toggle Line Comment", "editor::ToggleComments"),
            ],
        ),
        menu(
            "Selection",
            vec![
                item("Select All", "editor::SelectAll"),
                MenuItem::separator(),
                item("Move Line Up", "editor::MoveLineUp"),
                item("Move Line Down", "editor::MoveLineDown"),
                item("Duplicate Selection", "editor::DuplicateLineDown"),
            ],
        ),
        menu(
            "View",
            vec![
                item("Project Panel", "project_panel::ToggleFocus"),
                item("Collab Panel", "collab_panel::ToggleFocus"),
                item("Terminal Panel", "terminal_panel::Toggle"),
                item("Zoom In", "zed::IncreaseBufferFontSize"),
                item("Zoom Out", "zed::DecreaseBufferFontSize"),
                item("Reset Zoom", "zed::ResetBufferFontSize"),
                item("Reset All Zoom", "zed::ResetAllZoom"),
                item("Theme", "theme_selector::Toggle"),
                item("Icon Theme", "icon_theme_selector::Toggle"),
            ],
        ),
        menu(
            "Go",
            vec![
                item("Back", "pane::GoBack"),
                item("Forward", "pane::GoForward"),
                MenuItem::separator(),
                item("Command Palette...", "command_palette::Toggle"),
                MenuItem::separator(),
                item("Go to File...", "file_finder::Toggle"),
                item("Go to Symbol in Editor...", "outline::Toggle"),
                item("Go to Line/Column...", "go_to_line::Toggle"),
                MenuItem::separator(),
                item("Go to Definition", "editor::GoToDefinition"),
                item("Go to Declaration", "editor::GoToDeclaration"),
                item("Go to Type Definition", "editor::GoToTypeDefinition"),
                item("Find All References", "editor::FindAllReferences"),
                item("Show Incoming Calls", "call_hierarchy::ShowIncomingCalls"),
                item("Show Outgoing Calls", "call_hierarchy::ShowOutgoingCalls"),
                MenuItem::separator(),
                item("Next Problem", "editor::GoToDiagnostic"),
                item("Previous Problem", "editor::GoToPreviousDiagnostic"),
            ],
        ),
        menu("Run", vec![item("Spawn Task", "task::Spawn")]),
        menu("Plugins", vec![item("Plugin Thing", "plugin::Thing")]),
        menu(
            "Window",
            vec![item("Minimize", "zed::Minimize"), MenuItem::separator()],
        ),
        menu(
            "Help",
            vec![
                item(
                    "View Release Notes Locally",
                    "auto_update::ViewReleaseNotesLocally",
                ),
                item("View Telemetry", "zed::OpenTelemetryLog"),
                MenuItem::separator(),
                item("File Bug Report...", "feedback::FileBugReport"),
                item("Request Feature...", "feedback::RequestFeature"),
                item("Email Us...", "feedback::EmailZed"),
                MenuItem::separator(),
                item("Documentation", "zed::OpenBrowser"),
                item("Zed Repository", "zed::OpenZedRepo"),
            ],
        ),
    ]
}

/// Every row of the real upstream menus (`crates/zed/src/zed/app_menus.rs`), under the real
/// action names, with the same platform `cfg`s. Upstream's AI-only (Agent Panel) and Dev-only
/// (GPUI Inspector) rows are always included, so every row is checked. Labels are not asserted on.
fn full_upstream() -> Vec<Menu> {
    vec![
        menu(
            "Zed",
            vec![
                item("About Zed", "zed::About"),
                item("Check for Updates", "auto_update::Check"),
                MenuItem::separator(),
                MenuItem::submenu(menu(
                    "Settings",
                    vec![
                        item("Open Settings", "zed::OpenSettings"),
                        item("Open Settings File", "zed::OpenSettingsFile"),
                        item("Open Project Settings", "zed::OpenProjectSettings"),
                        item("Open Project Settings File", "zed::OpenProjectSettingsFile"),
                        item("Open Default Settings", "zed::OpenDefaultSettings"),
                        MenuItem::separator(),
                        item("Open Keymap", "zed::OpenKeymap"),
                        item("Open Keymap File", "zed::OpenKeymapFile"),
                        item("Open Default Key Bindings", "zed::OpenDefaultKeymap"),
                        MenuItem::separator(),
                        item("Select Theme...", "theme_selector::Toggle"),
                        item("Select Icon Theme...", "icon_theme_selector::Toggle"),
                    ],
                )),
                MenuItem::separator(),
                #[cfg(target_os = "macos")]
                MenuItem::os_submenu("Services", gpui::SystemMenuType::Services),
                MenuItem::separator(),
                item("Extensions", "zed::Extensions"),
                #[cfg(not(target_os = "windows"))]
                item("Install CLI", "cli::InstallCliBinary"),
                MenuItem::separator(),
                #[cfg(target_os = "macos")]
                item("Hide Zed", "zed::Hide"),
                #[cfg(target_os = "macos")]
                item("Hide Others", "zed::HideOthers"),
                #[cfg(target_os = "macos")]
                item("Show All", "zed::ShowAll"),
                MenuItem::separator(),
                item("Quit Zed", "zed::Quit"),
            ],
        ),
        menu(
            "File",
            vec![
                item("New", "workspace::NewFile"),
                item("New Window", "workspace::NewWindow"),
                MenuItem::separator(),
                #[cfg(not(target_os = "macos"))]
                item("Open File...", "workspace::OpenFiles"),
                item("Open…", "workspace::Open"),
                item("Open Recent…", "projects::OpenRecent"),
                item("Open Remote…", "projects::OpenRemote"),
                MenuItem::separator(),
                item("Add Folder to Project…", "workspace::AddFolderToProject"),
                MenuItem::separator(),
                item("Save", "workspace::Save"),
                item("Save As…", "workspace::SaveAs"),
                item("Save All", "workspace::SaveAll"),
                MenuItem::separator(),
                item("Close Editor", "pane::CloseActiveItem"),
                item("Close Project", "workspace::CloseProject"),
                item("Close Window", "workspace::CloseWindow"),
            ],
        ),
        menu(
            "Edit",
            vec![
                item("Undo", "editor::Undo"),
                item("Redo", "editor::Redo"),
                MenuItem::separator(),
                item("Cut", "editor::Cut"),
                item("Copy", "editor::Copy"),
                item("Copy and Trim", "editor::CopyAndTrim"),
                item("Paste", "editor::Paste"),
                MenuItem::separator(),
                item("Find", "buffer_search::Deploy"),
                item("Find in Project", "pane::DeploySearch"),
                MenuItem::separator(),
                item("Toggle Line Comment", "editor::ToggleComments"),
            ],
        ),
        menu(
            "Selection",
            vec![
                item("Select All", "editor::SelectAll"),
                item("Expand Selection", "editor::SelectLargerSyntaxNode"),
                item("Shrink Selection", "editor::SelectSmallerSyntaxNode"),
                item("Select Next Sibling", "editor::SelectNextSyntaxNode"),
                item(
                    "Select Previous Sibling",
                    "editor::SelectPreviousSyntaxNode",
                ),
                MenuItem::separator(),
                item("Add Cursor Above", "editor::AddSelectionAbove"),
                item("Add Cursor Below", "editor::AddSelectionBelow"),
                item("Select Next Occurrence", "editor::SelectNext"),
                item("Select Previous Occurrence", "editor::SelectPrevious"),
                item("Select All Occurrences", "editor::SelectAllMatches"),
                MenuItem::separator(),
                item("Move Line Up", "editor::MoveLineUp"),
                item("Move Line Down", "editor::MoveLineDown"),
                item("Duplicate Selection", "editor::DuplicateLineDown"),
            ],
        ),
        menu(
            "View",
            vec![
                item("Zoom In", "zed::IncreaseBufferFontSize"),
                item("Zoom Out", "zed::DecreaseBufferFontSize"),
                item("Reset Zoom", "zed::ResetBufferFontSize"),
                item("Reset All Zoom", "zed::ResetAllZoom"),
                MenuItem::separator(),
                item("Toggle Left Dock", "workspace::ToggleLeftDock"),
                item("Toggle Right Dock", "workspace::ToggleRightDock"),
                item("Toggle Bottom Dock", "workspace::ToggleBottomDock"),
                item("Toggle All Docks", "workspace::ToggleAllDocks"),
                MenuItem::submenu(menu(
                    "Editor Layout",
                    vec![
                        item("Split Up", "pane::SplitUp"),
                        item("Split Down", "pane::SplitDown"),
                        item("Split Left", "pane::SplitLeft"),
                        item("Split Right", "pane::SplitRight"),
                    ],
                )),
                MenuItem::separator(),
                item("Project Panel", "project_panel::ToggleFocus"),
                item("Outline Panel", "outline_panel::ToggleFocus"),
                item("Collab Panel", "collab_panel::ToggleFocus"),
                item("Terminal Panel", "terminal_panel::Toggle"),
                item("Debugger Panel", "debug_panel::ToggleFocus"),
                item("Agent Panel", "agent::ToggleFocus"),
                item("Git Panel", "git_panel::ToggleFocus"),
                MenuItem::separator(),
                item("Diagnostics", "diagnostics::Deploy"),
                MenuItem::separator(),
                item("Toggle GPUI Inspector", "dev::ToggleInspector"),
                MenuItem::separator(),
            ],
        ),
        menu(
            "Go",
            vec![
                item("Back", "pane::GoBack"),
                item("Forward", "pane::GoForward"),
                MenuItem::separator(),
                item("Command Palette...", "command_palette::Toggle"),
                MenuItem::separator(),
                item("Go to File...", "file_finder::Toggle"),
                item("Go to Symbol in Editor...", "outline::Toggle"),
                item("Go to Line/Column...", "go_to_line::Toggle"),
                MenuItem::separator(),
                item("Go to Definition", "editor::GoToDefinition"),
                item("Go to Declaration", "editor::GoToDeclaration"),
                item("Go to Type Definition", "editor::GoToTypeDefinition"),
                item("Find All References", "editor::FindAllReferences"),
                item("Show Incoming Calls", "call_hierarchy::ShowIncomingCalls"),
                item("Show Outgoing Calls", "call_hierarchy::ShowOutgoingCalls"),
                MenuItem::separator(),
                item("Next Problem", "editor::GoToDiagnostic"),
                item("Previous Problem", "editor::GoToPreviousDiagnostic"),
            ],
        ),
        menu(
            "Run",
            vec![
                item("Spawn Task", "task::Spawn"),
                item("Start Debugger", "debugger::Start"),
                MenuItem::separator(),
                item("Edit tasks.json…", "zed::OpenProjectTasks"),
                item("Edit debug.json…", "debugger::OpenProjectDebugTasks"),
                MenuItem::separator(),
                item("Continue", "debugger::Continue"),
                item("Step Over", "debugger::StepOver"),
                item("Step Into", "debugger::StepInto"),
                item("Step Out", "debugger::StepOut"),
                MenuItem::separator(),
                item("Toggle Breakpoint", "editor::ToggleBreakpoint"),
                item("Edit Breakpoint", "editor::EditLogBreakpoint"),
                item("Clear All Breakpoints", "debugger::ClearAllBreakpoints"),
            ],
        ),
        menu(
            "Window",
            vec![
                item("Minimize", "zed::Minimize"),
                item("Zoom", "zed::Zoom"),
                MenuItem::separator(),
            ],
        ),
        menu(
            "Help",
            vec![
                item(
                    "View Release Notes Locally",
                    "auto_update::ViewReleaseNotesLocally",
                ),
                item("View Telemetry", "zed::OpenTelemetryLog"),
                item("View Dependency Licenses", "zed::OpenLicenses"),
                item("Show Welcome", "zed::ShowWelcome"),
                MenuItem::separator(),
                item("File Bug Report...", "feedback::FileBugReport"),
                item("Request Feature...", "feedback::RequestFeature"),
                item("Email Us...", "feedback::EmailZed"),
                MenuItem::separator(),
                item("Documentation", "zed::OpenBrowser"),
                item("Zed Repository", "zed::OpenZedRepo"),
                item("Zed Twitter", "zed::OpenBrowser"),
                item("Join the Team", "zed::OpenBrowser"),
            ],
        ),
    ]
}

fn names(menus: &[Menu]) -> Vec<String> {
    menus.iter().map(|menu| menu.name.to_string()).collect()
}

fn find<'a>(menus: &'a [Menu], name: &str) -> &'a Menu {
    menus
        .iter()
        .find(|menu| menu.name == name)
        .unwrap_or_else(|| panic!("no {name} menu in {:?}", names(menus)))
}

/// Action names of a menu's own items, top level only; "-" stands for a separator.
fn shape(menu: &Menu) -> Vec<String> {
    menu.items
        .iter()
        .map(|item| match item {
            MenuItem::Action { action, .. } => action.name().to_string(),
            MenuItem::Separator => "-".to_string(),
            MenuItem::Submenu(submenu) => format!("[{}]", submenu.name),
            MenuItem::SystemMenu(_) => "system".to_string(),
        })
        .collect()
}

fn labels(menu: &Menu) -> Vec<String> {
    menu.items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect()
}

fn all_action_names(menus: &[Menu], out: &mut Vec<String>) {
    for menu in menus {
        for item in &menu.items {
            match item {
                MenuItem::Action { action, .. } => out.push(action.name().to_string()),
                MenuItem::Submenu(submenu) => all_action_names(std::slice::from_ref(submenu), out),
                _ => {}
            }
        }
    }
}

const DROPPED: [&str; 7] = [
    "auto_update::Check",
    "auto_update::ViewReleaseNotesLocally",
    "feedback::EmailZed",
    "feedback::FileBugReport",
    "feedback::RequestFeature",
    "zed::OpenBrowser",
    "zed::OpenZedRepo",
];

#[test]
fn arrange_keeps_every_action() {
    let mut before = Vec::new();
    all_action_names(&upstream(), &mut before);
    let mut expected: Vec<String> = before
        .into_iter()
        .filter(|name| !DROPPED.contains(&name.as_str()) && name != "collab_panel::ToggleFocus")
        .collect();
    let mut after = Vec::new();
    all_action_names(
        &arrange(
            upstream(),
            Menu::new("Tools").items([item("T", "tools::T")]),
        ),
        &mut after,
    );
    after.retain(|name| name != "tools::T");
    expected.sort();
    after.sort();
    assert_eq!(after, expected);
}

#[test]
fn arrange_bar_order() {
    let arranged = arrange(
        upstream(),
        Menu::new("Tools").items([item("T", "tools::T")]),
    );
    // Code, Refactor and Git have no items without extras, so they are left out; the unknown menu
    // sits before Window.
    assert_eq!(
        names(&arranged),
        [
            "Zenith", "File", "Edit", "View", "Navigate", "Run", "Tools", "Plugins", "Window",
            "Help"
        ]
    );
    assert_eq!(
        shape(find(&arranged, "Edit")),
        [
            "editor::Undo",
            "-",
            "editor::ToggleComments",
            "-",
            "editor::SelectAll",
            "-",
            "editor::MoveLineUp",
            "editor::MoveLineDown",
            "editor::DuplicateLineDown"
        ]
    );
}

#[test]
fn arrange_moves_and_relabels() {
    let arranged = arrange(
        upstream(),
        Menu::new("Tools").items([item("T", "tools::T")]),
    );
    // Without extras nothing moves to Code.
    assert!(!names(&arranged).contains(&"Code".to_string()));
    assert_eq!(
        labels(find(&arranged, "Help")),
        ["Find Action…", "View Telemetry"]
    );
    assert_eq!(
        labels(find(&arranged, "Navigate")),
        [
            "Back",
            "Forward",
            "Go to File...",
            "Go to Symbol in Editor...",
            "Go to Line/Column...",
            "Go to Definition",
            "Go to Declaration",
            "Go to Type Definition",
            "Find All References",
            "Show Incoming Calls",
            "Show Outgoing Calls",
            "Next Problem",
            "Previous Problem",
        ]
    );
    let app = find(&arranged, "Zenith");
    assert_eq!(labels(app), ["About Zenith", "Install CLI", "Quit Zenith"]);
    // Check for Updates, the feedback forms and the Zed links are gone.
    let mut kept = Vec::new();
    all_action_names(&arranged, &mut kept);
    assert!(
        kept.iter().all(|name| !DROPPED.contains(&name.as_str())),
        "{kept:?}"
    );
}

#[test]
fn tidy_separators() {
    let arranged = arrange(
        vec![
            menu("Zed", vec![item("About Zed", "zed::About")]),
            menu(
                "File",
                vec![
                    MenuItem::separator(),
                    item("New", "workspace::NewFile"),
                    MenuItem::separator(),
                    MenuItem::separator(),
                    item("Save", "workspace::Save"),
                    MenuItem::separator(),
                ],
            ),
        ],
        Menu::new("Tools"),
    );
    assert_eq!(
        shape(find(&arranged, "File")),
        ["workspace::NewFile", "-", "workspace::Save"]
    );
}

#[test]
fn set_feature_round_trip() {
    for (index, feature) in FEATURES.iter().enumerate() {
        let mut content = SettingsContent::default();
        assert!(
            feature_states(&content).iter().all(|on| *on),
            "unset means on"
        );
        assert!(set_feature(&mut content, feature.key, false));
        let states = feature_states(&content);
        assert!(!states[index], "{} should be off", feature.key);
        assert_eq!(
            states.iter().filter(|on| !**on).count(),
            1,
            "{}",
            feature.key
        );
        assert!(set_feature(&mut content, feature.key, true));
        assert!(
            feature_states(&content)[index],
            "{} should be on",
            feature.key
        );
    }
    let mut content = SettingsContent::default();
    assert!(!set_feature(&mut content, "nope", false));
    set_feature(&mut content, "islands", false);
    let islands = content
        .zenith
        .and_then(|zenith| zenith.ui)
        .and_then(|ui| ui.islands);
    assert_eq!(islands, Some(false));
}

/// The feature a unit toggle action belongs to.
fn key_of(action: &dyn Action) -> Option<&'static str> {
    FEATURES
        .iter()
        .find(|feature| (feature.toggle)().name() == action.name())
        .map(|feature| feature.key)
}

/// (key, checked) of every feature toggle in the menu, submenus included; panics when a
/// submenu nests deeper than one level.
fn checked_flags(menu: &Menu) -> Vec<(String, bool)> {
    let mut flags = Vec::new();
    for item in &menu.items {
        match item {
            MenuItem::Submenu(submenu) => {
                for inner in &submenu.items {
                    assert!(
                        !matches!(inner, MenuItem::Submenu(_)),
                        "menus nest one level at most"
                    );
                }
                flags.extend(checked_flags(submenu));
            }
            MenuItem::Action {
                action, checked, ..
            } => {
                if let Some(key) = key_of(action.as_ref()) {
                    flags.push((key.to_string(), *checked));
                }
            }
            _ => {}
        }
    }
    flags
}

fn tools_with(on: &[bool]) -> Menu {
    tools_menu(on, |name| Some(fake(name)))
}

#[test]
fn tools_menu_checked() {
    let on: Vec<bool> = (0..FEATURES.len()).map(|index| index % 3 != 0).collect();
    let flags = checked_flags(&tools_with(&on));
    assert_eq!(flags.len(), FEATURES.len());
    for (index, feature) in FEATURES.iter().enumerate() {
        let (_, checked) = flags
            .iter()
            .find(|(key, _)| key == feature.key)
            .unwrap_or_else(|| panic!("{} missing", feature.key));
        assert_eq!(*checked, on[index], "{}", feature.key);
    }
    // A short list counts as on.
    assert!(
        checked_flags(&tools_with(&[]))
            .iter()
            .all(|(_, checked)| *checked)
    );
}

#[test]
fn tools_menu_structure_and_order() {
    let tools = tools_with(&[]);
    assert_eq!(
        shape(&tools),
        [
            "[AI]",
            "[Templates]",
            "[Local History]",
            "[Scratches]",
            "[TODO]",
            "[Inspections]",
            "[Deployment]",
            "[PHP]",
            "[WordPress]",
            "[Laravel]",
            "[Next.js]",
            "[Postfix]",
            "[HTTP Client]",
            "[Markdown]",
            "-",
            "[IDE Features]",
            "-",
            "zenith_open_project::ConfirmWindow",
            "cli::InstallCliBinary",
        ]
    );
    let Some(MenuItem::Submenu(ai)) = tools.items.first() else {
        panic!("AI first");
    };
    assert_eq!(
        shape(ai),
        [
            "zenith_agent_review::ToggleFocus",
            "zenith_agent_review::KeepAll",
            "zenith_agent_review::RevertTurn",
            "-",
            "zenith_features::ToggleAgentReview",
        ]
    );
    assert_eq!(labels(ai).last().map(String::as_str), Some("Enabled"));
    assert_eq!(
        labels(&tools),
        [
            "Confirm Window to Open Project In",
            "Create Command Line Launcher…"
        ],
        "the Open Project reset and the launcher are the only top-level actions"
    );
}

#[test]
fn tools_menu_without_resolvable_actions_keeps_the_switches() {
    let tools = tools_menu(&[], |_| None);
    let submenus: Vec<&str> = tools
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Submenu(menu) => Some(menu.name.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(
        submenus,
        [
            "AI",
            "Local History",
            "Scratches",
            "TODO",
            "Inspections",
            "Deployment",
            "WordPress",
            "Laravel",
            "Next.js",
            "IDE Features"
        ]
    );
    assert_eq!(checked_flags(&tools).len(), FEATURES.len());
    assert_no_stray_separators(&tools);
}

fn assert_no_stray_separators(menu: &Menu) {
    let shown = shape(menu);
    assert_ne!(
        shown.first().map(String::as_str),
        Some("-"),
        "{}",
        menu.name
    );
    assert_ne!(shown.last().map(String::as_str), Some("-"), "{}", menu.name);
    assert!(
        shown.windows(2).all(|w| w[0] != "-" || w[1] != "-"),
        "{}: {shown:?}",
        menu.name
    );
    for item in &menu.items {
        if let MenuItem::Submenu(sub) = item {
            assert!(!sub.items.is_empty(), "{} is empty", sub.name);
            assert_no_stray_separators(sub);
        }
    }
}

#[test]
fn every_feature_has_one_toggle_in_tools() {
    let flags = checked_flags(&tools_with(&[]));
    for feature in FEATURES {
        let count = flags.iter().filter(|(key, _)| key == feature.key).count();
        assert_eq!(count, 1, "{} needs exactly one Tools toggle", feature.key);
        let name = (feature.toggle)().name();
        assert!(name.starts_with("zenith_features::Toggle"), "{name}");
    }
    let mut names: Vec<_> = FEATURES.iter().map(|f| (f.toggle)().name()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), FEATURES.len(), "one unit action per feature");
    // A group's switch is its own feature's, and IDE features keep theirs in IDE Features.
    for group in GROUPS {
        if let Some(key) = group.feature {
            assert!(!feature(key).expect("feature").1.ide, "{key}");
        }
    }
}

#[gpui::test]
fn unit_actions_are_listed_for_the_palette(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let listed = cx
            .all_action_names()
            .iter()
            .filter(|name| name.starts_with("zenith_features::"))
            .count();
        assert_eq!(listed, FEATURES.len(), "no unit action without a row");
        for feature in FEATURES {
            let name = (feature.toggle)().name();
            assert!(cx.build_action(name, None).is_ok(), "{name}");
        }
    });
}

#[test]
fn hover_card_is_disabled_while_look_is_off() {
    let hover_disabled = |on: &[bool]| {
        let tools = tools_with(on);
        let ide = tools
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Submenu(menu) if menu.name == "IDE Features" => Some(menu),
                _ => None,
            })
            .expect("IDE Features");
        ide.items
            .iter()
            .filter(|item| matches!(item, MenuItem::Action { name, .. } if name == "Hover Card"))
            .map(MenuItem::is_disabled)
            .collect::<Vec<_>>()
    };
    let (look, _) = feature("look").expect("look");
    let mut on = vec![true; FEATURES.len()];
    assert_eq!(hover_disabled(&on), [false]);
    on[look] = false;
    assert_eq!(hover_disabled(&on), [true]);
    // Nothing else goes grey with Look.
    let disabled_items = |on: &[bool]| {
        let mut count = 0;
        for item in &tools_with(on).items {
            if let MenuItem::Submenu(menu) = item {
                count += menu.items.iter().filter(|item| item.is_disabled()).count();
            }
        }
        count
    };
    assert_eq!(disabled_items(&on), 1);
}

/// Names whose crate this one does not link, so `build_action` cannot see them here; the
/// umbrella test resolves them (`zenith_menus::tools_action_names`).
const UNLINKED_TOOLS: &[&str] = &[
    "zenith_agent_review::",
    "zenith_templates::",
    "zenith_scratches::",
    "zenith_todo::",
    "zenith_inspections::",
    "zenith_deploy::",
    "zenith_php_tools::",
    "zenith_external_libraries::",
    "zenith_wordpress::",
    "zenith_laravel::",
    "zenith_nextjs::",
    "zenith_postfix::",
    "zenith_http::",
    "zenith_markdown::",
    // `install_cli` is only compiled (and linked as a dev-dependency) off Windows.
    #[cfg(target_os = "windows")]
    "cli::",
];

#[gpui::test]
fn linked_tools_actions_exist(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let missing: Vec<&str> = tools_action_names()
            .into_iter()
            .filter(|name| !UNLINKED_TOOLS.iter().any(|prefix| name.starts_with(prefix)))
            .filter(|name| cx.build_action(name, None).is_err())
            .collect();
        assert!(missing.is_empty(), "no such action: {missing:?}");
    });
}

fn all_menus() -> Vec<Menu> {
    arrange_with(upstream(), tools_with(&[]), extras_where(|_| true, false))
}

#[test]
fn flattening_leaves_no_submenus_and_labels_each_item() {
    let flat = for_platform(all_menus(), false);
    for menu in &flat {
        assert!(
            menu.items.iter().all(|item| depth(item) == 0),
            "{} still nests",
            menu.name
        );
        assert!(!menu.items.is_empty(), "{} is empty", menu.name);
        assert_no_stray_separators(menu);
    }
    let tools = find(&flat, "Tools");
    let tools_labels = labels(tools);
    for expected in [
        "AI: Agent Review Panel",
        "AI: Enabled",
        "Markdown: Preview Only",
        "IDE Features: Navigation Bar",
        "Create Command Line Launcher…",
    ] {
        assert!(tools_labels.iter().any(|l| l == expected), "{expected}");
    }
    // A submenu sits between separators.
    let shown = shape(tools);
    let at = shown
        .iter()
        .position(|name| name == "zenith_agent_review::ToggleFocus")
        .expect("AI item");
    assert!(at == 0 || shown[at - 1] == "-" || shown[at - 1].starts_with("zenith"));
    // Every action survives, and the check marks with it.
    let mut before = Vec::new();
    all_action_names(&all_menus(), &mut before);
    let mut after = Vec::new();
    all_action_names(&flat, &mut after);
    before.sort();
    after.sort();
    assert_eq!(before, after);
    assert_eq!(checked_flags(tools).len(), FEATURES.len());
}

#[test]
fn flattening_is_off_where_menus_nest() {
    let nested = for_platform(all_menus(), true);
    assert_eq!(
        nested.iter().map(shape).collect::<Vec<_>>(),
        all_menus().iter().map(shape).collect::<Vec<_>>()
    );
    assert!(
        nested
            .iter()
            .any(|menu| menu.items.iter().any(|i| depth(i) == 1))
    );
}

#[test]
fn flattening_edge_cases() {
    let menus = vec![
        menu(
            "A",
            vec![
                MenuItem::submenu(menu("Empty", vec![])),
                MenuItem::submenu(menu("One", vec![item("x", "a::X")]).disabled(true)),
                MenuItem::submenu(menu("Two", vec![item("y", "a::Y")])),
                item("z", "a::Z"),
            ],
        ),
        menu(
            "B",
            vec![MenuItem::submenu(menu("Only", vec![item("w", "b::W")]))],
        ),
    ];
    let flat = for_platform(menus, false);
    assert_eq!(shape(&flat[0]), ["a::X", "-", "a::Y", "-", "a::Z"]);
    assert_eq!(labels(&flat[0]), ["One: x", "Two: y", "z"]);
    let disabled: Vec<bool> = flat[0].items.iter().map(MenuItem::is_disabled).collect();
    assert_eq!(disabled, [true, false, false, false, false]);
    assert_eq!(shape(&flat[1]), ["b::W"]);
}

fn fake_upstream(_: &mut App) -> Vec<Menu> {
    vec![menu("Zed", vec![item("About Zed", "zed::About")])]
}

fn navbar_checked(menus: &[Menu]) -> bool {
    let tools = menus
        .iter()
        .find(|menu| menu.name == "Tools")
        .expect("Tools menu");
    let ide = tools
        .items
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu(menu) if menu.name == "IDE Features" => Some(menu),
            _ => None,
        })
        .expect("IDE Features");
    ide.items
        .iter()
        .find_map(|item| match item {
            MenuItem::Action { name, checked, .. } if name == "Navigation Bar" => Some(*checked),
            _ => None,
        })
        .expect("Navigation Bar item")
}

#[gpui::test]
fn toggle_rebuilds_menus(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        assert!(navbar_checked(&cx.get_menus().expect("menus")));
    });
    // A separate update: the observer is only active once the first one has flushed.
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                set_feature(content, "navbar", false);
            });
        });
    });
    cx.update(|cx| {
        assert!(!navbar_checked(&cx.get_menus().expect("menus")));
    });
}

/// Marks the app menu, so a bar that skipped the brand pass is told apart.
fn shout(mut menus: Vec<Menu>) -> Vec<Menu> {
    if let Some(first) = menus.first_mut() {
        first.name = format!("{}!", first.name).into();
    }
    menus
}

fn first_menu_name(cx: &App) -> String {
    cx.get_menus().expect("menus")[0].name.to_string()
}

#[gpui::test]
fn a_settings_change_and_a_rebuild_both_apply_the_brand_pass(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        crate::set_rebrand(shout, cx);
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        assert_eq!(first_menu_name(cx), "Zenith");
        crate::recents::seed(paths(&["/root/a"]), cx);
        assert_eq!(first_menu_name(cx), "Zenith!");
    });
    cx.update(|cx| {
        // Back to a bar without the pass, so only the settings observer can add it.
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        assert_eq!(first_menu_name(cx), "Zenith");
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                set_feature(content, "navbar", false);
            });
        });
    });
    cx.update(|cx| {
        assert!(!navbar_checked(&cx.get_menus().expect("menus")));
        assert_eq!(first_menu_name(cx), "Zenith!");
    });
}

#[test]
fn restart_features_follow_flips() {
    let all_on = vec![true; FEATURES.len()];
    assert!(changed_restart_features(&all_on, &all_on).is_empty());
    let mut flipped = all_on.clone();
    for key in ["navbar", "agent_review", "islands"] {
        let (index, _) = feature(key).expect("feature");
        flipped[index] = false;
    }
    let keys: Vec<&str> = changed_restart_features(&all_on, &flipped)
        .iter()
        .map(|feature| feature.key)
        .collect();
    // agent_review applies live, so it never asks for a restart.
    assert_eq!(keys, ["navbar", "islands"]);
}

#[test]
fn restart_notice_names_the_palette_command() {
    let (_, navbar) = feature("navbar").expect("navbar");
    let text = restart_notice_text(navbar);
    assert_eq!(
        text,
        "Restart Zenith to apply Navigation Bar. Command palette: \"workspace: reload\"."
    );
    // The palette titles `workspace::Reload` as "workspace: reload".
    assert_eq!(workspace::Reload.name(), "workspace::Reload");
}

fn has_notice(
    key: &str,
    workspace: &gpui::Entity<workspace::Workspace>,
    cx: &mut VisualTestContext,
) -> bool {
    let (_, feature) = feature(key).expect("feature");
    let id = restart_notice_id(feature);
    workspace.read_with(cx, |workspace, _| workspace.has_notification(&id))
}

// Uses a feature no other test flips: app notifications live in a process-wide store.
#[gpui::test]
async fn restart_notice_follows_the_setting(cx: &mut TestAppContext) {
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        app_state
    });
    let project = Project::test(app_state.fs.clone(), [], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    cx.run_until_parked();

    assert!(!has_notice("templates", &workspace, cx));

    // The toggle only asks for a write; the notice comes when the setting has changed.
    cx.update(|_, cx| {
        toggle_feature(
            &ToggleFeature {
                feature: "templates".into(),
            },
            cx,
        )
    });
    cx.run_until_parked();
    let templates_off = cx.update(|_, cx| {
        !crate::FeatureToggles::get_global(cx).0[feature("templates").expect("templates").0]
    });
    assert!(templates_off, "the write reached the settings");
    assert!(has_notice("templates", &workspace, cx));

    // A live feature changing shows nothing.
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                set_feature(content, "agent_review", false);
            });
        });
    });
    cx.run_until_parked();
    assert!(!has_notice("agent_review", &workspace, cx));
}

#[test]
fn bar_items_follow_phpstorm_order() {
    let arranged = with_extras(extras_where(|_| true, false));
    assert_eq!(
        names(&arranged),
        [
            "Zenith", "File", "Edit", "View", "Navigate", "Code", "Refactor", "Run", "Tools",
            "Git", "Plugins", "Window", "Help"
        ]
    );
    let file = find(&arranged, "File");
    assert_eq!(
        shape(file),
        [
            "[New]",
            "workspace::Open",
            "[Open Recent]",
            "workspace::AddFolderToProject",
            "workspace::CloseProject",
            "-",
            "projects::OpenRemote",
            "-",
            "[Local History]",
            "-",
            "workspace::SaveAll",
            "workspace::Save",
            "workspace::SaveAs",
        ]
    );
    assert_eq!(
        labels(file),
        [
            "Open…",
            "Add Folder to Project…",
            "Close Project",
            "Remote Development…",
            "Save All",
            "Save",
            "Save As…",
        ]
    );
    let new = submenu(file, "New");
    assert_eq!(
        shape(new),
        [
            "workspace::NewFile",
            "zenith_scratches::NewScratchFile",
            "zenith_templates::NewPhpClass",
            "zenith_templates::NewFromTemplate",
            "-",
            "workspace::NewWindow",
        ]
    );
    assert_eq!(
        labels(new),
        [
            "File",
            "Scratch File",
            "PHP Class…",
            "From Template…",
            "Window"
        ]
    );
    assert_eq!(
        labels(submenu(file, "Local History")),
        ["Show History", "Recover Deleted Files…"]
    );
    let edit = find(&arranged, "Edit");
    assert_eq!(
        shape(edit),
        [
            "editor::Undo",
            "editor::Redo",
            "-",
            "editor::Cut",
            "editor::Copy",
            "editor::CopyAndTrim",
            "[Copy Path/Reference]",
            "editor::Paste",
            "-",
            "[Find]",
            "-",
            "editor::SelectAll",
            "editor::SelectLargerSyntaxNode",
            "editor::SelectSmallerSyntaxNode",
            "[Multiple Carets]",
            "-",
            "editor::JoinLines",
            "editor::Rewrap",
            "editor::DuplicateLineDown",
            "editor::SortLinesCaseSensitive",
            "editor::ReverseLines",
            "editor::ToggleCase",
        ]
    );
    assert_eq!(
        labels(edit),
        [
            "Undo",
            "Redo",
            "Cut",
            "Copy",
            "Copy and Trim",
            "Paste",
            "Select All",
            "Extend Selection",
            "Shrink Selection",
            "Join Lines",
            "Fill Paragraph",
            "Duplicate Line or Selection",
            "Sort Lines",
            "Reverse Lines",
            "Toggle Case",
        ]
    );
    let find_menu = submenu(edit, "Find");
    assert_eq!(
        shape(find_menu),
        [
            "buffer_search::Deploy",
            "buffer_search::DeployReplace",
            "-",
            "editor::SelectAllMatches",
            "editor::SelectNext",
            "editor::SelectPrevious",
            "editor::UndoSelection",
            "-",
            "zenith_search::FindInFiles",
            "zenith_search::ReplaceInFiles",
            "-",
            "editor::FindAllReferences",
            "zenith_search::ShowUsages",
        ]
    );
    assert_eq!(
        labels(find_menu),
        [
            "Find…",
            "Replace…",
            "Select All Occurrences",
            "Add Selection for Next Occurrence",
            "Add Selection for Previous Occurrence",
            "Unselect Occurrence",
            "Find in Files…",
            "Replace in Files…",
            "Find Usages",
            "Show Usages",
        ]
    );
    let copy_path = submenu(edit, "Copy Path/Reference");
    assert_eq!(
        shape(copy_path),
        [
            "workspace::CopyPath",
            "editor::CopyFileName",
            "workspace::CopyRelativePath"
        ]
    );
    assert_eq!(
        labels(copy_path),
        ["Absolute Path", "File Name", "Path From Content Root"]
    );
    let carets = submenu(edit, "Multiple Carets");
    assert_eq!(
        shape(carets),
        [
            "editor::AddSelectionAbove",
            "editor::AddSelectionBelow",
            "editor::SplitSelectionIntoLines",
            "-",
            "editor::SelectNextSyntaxNode",
            "editor::SelectPreviousSyntaxNode",
        ]
    );
    assert_eq!(
        labels(carets),
        [
            "Add Caret Above",
            "Add Caret Below",
            "Add Carets to Ends of Selected Lines",
            "Select Next Sibling",
            "Select Previous Sibling",
        ]
    );
    assert_eq!(
        shape(find(&arranged, "Code")),
        [
            "[Code Completion]",
            "editor::ToggleCodeActions",
            "-",
            "zenith_postfix::SurroundWith",
            "zenith_postfix::LiveTemplates",
            "[Folding]",
            "-",
            "editor::ToggleComments",
            "editor::ToggleBlockComments",
            "-",
            "editor::Format",
            "editor::FormatSelections",
            "editor::AutoIndent",
            "editor::OrganizeImports",
            "-",
            "editor::MoveLineUp",
            "editor::MoveLineDown",
            "-",
            "[Inspect Code]",
            "-",
            "zenith_ide_server::SendToClaudeCode",
        ]
    );
    assert_eq!(
        shape(find(&arranged, "Refactor")),
        [
            "zenith_refactor::RefactorThis",
            "editor::Rename",
            "zenith_refactor::ChangeSignature",
            "zenith_refactor::MoveClass",
            "zenith_refactor::SafeDelete",
            "[Extract / Introduce]",
        ]
    );
    assert_eq!(
        shape(find(&arranged, "Git")),
        [
            "git::Commit",
            "git::Amend",
            "git::Push",
            "git::ForcePush",
            "git::Pull",
            "git::Fetch",
            "-",
            "[Branches]",
            "-",
            "[Uncommitted Changes]",
            "[Current File]",
            "-",
            "git::Init",
            "git::Clone",
            "git::GenerateCommitMessage",
        ]
    );
    assert_eq!(count_of(&arranged, "git_panel::ToggleFocus"), 1);
    // Upstream's project and terminal panel rows are claimed into Tool Windows; its Collab Panel is dropped.
    let view = find(&arranged, "View");
    assert_eq!(
        shape(view),
        [
            "[Tool Windows]",
            "[Appearance]",
            "-",
            "editor::Hover",
            "editor::ShowSignatureHelp",
            "-",
            "zenith_search::RecentFiles",
            "zenith_search::RecentLocations",
            "-",
            "editor::DiffClipboardWithSelection",
            "-",
            "[Active Editor]",
        ]
    );
    assert_eq!(
        labels(view),
        [
            "Quick Documentation",
            "Parameter Info",
            "Recent Files",
            "Recent Locations",
            "Compare with Clipboard",
        ]
    );
    let active_editor = submenu(view, "Active Editor");
    assert_eq!(
        shape(active_editor),
        [
            "editor::ToggleSoftWrap",
            "editor::ToggleLineNumbers",
            "editor::ToggleIndentGuides",
            "editor::ToggleInlayHints",
        ]
    );
    assert_eq!(
        labels(active_editor),
        [
            "Soft-Wrap",
            "Show Line Numbers",
            "Show Indent Guides",
            "Show Inlay Hints",
        ]
    );
    assert_eq!(
        labels(submenu(find(&arranged, "Code"), "Code Completion")),
        ["Basic", "Word Completion"]
    );
    assert_eq!(count_of(&arranged, "editor::ShowSignatureHelp"), 1);
    for name in [
        "zed::IncreaseBufferFontSize",
        "zed::DecreaseBufferFontSize",
        "zed::ResetBufferFontSize",
        "zed::ResetAllZoom",
        "theme_selector::Toggle",
        "icon_theme_selector::Toggle",
    ] {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
    }
    let tool_windows = submenu(view, "Tool Windows");
    assert_eq!(
        shape(tool_windows),
        [
            "project_panel::ToggleFocus",
            "debug_panel::ToggleFocus",
            "zenith_problems::ToggleFocus",
            "outline_panel::ToggleFocus",
            "git_panel::ToggleFocus",
            "terminal_panel::Toggle",
            "-",
            "agent::ToggleFocus",
            "zenith_agent_review::ToggleFocus",
            "zenith_laravel::ToggleLaravelPanel",
            "zenith_nextjs::ToggleNextJsPanel",
            "zenith_deploy::ToggleFocus",
            "zenith_scratches::ToggleFocus",
            "zenith_todo::ToggleFocus",
            "zenith_wordpress::ToggleWpHooksPanel",
        ]
    );
    assert_eq!(
        labels(tool_windows),
        [
            "Project",
            "Debug",
            "Problems",
            "Structure",
            "Git",
            "Terminal",
            "Agent",
            "Agent Review",
            "Laravel",
            "Next.js",
            "Remote Host",
            "Scratches",
            "TODO",
            "WordPress Hooks",
        ]
    );
    let appearance = submenu(view, "Appearance");
    assert_eq!(
        shape(appearance),
        [
            "zed::IncreaseBufferFontSize",
            "zed::DecreaseBufferFontSize",
            "zed::ResetBufferFontSize",
            "zed::ResetAllZoom",
            "-",
            "workspace::ToggleCenteredLayout",
            "-",
            "zenith_features::ToggleNavbar",
            "zenith_features::ToggleToolWindowRails",
            "zenith_features::ToggleIslands",
            "-",
            "zenith_menus::ToggleMinimap",
            "zenith_menus::ToggleStickyLinesInEditor",
            "zenith_menus::ToggleStickyFoldersInProject",
            "-",
            "theme_selector::Toggle",
            "icon_theme_selector::Toggle",
        ]
    );
    assert_eq!(
        labels(appearance),
        [
            "Zoom In",
            "Zoom Out",
            "Reset Zoom",
            "Reset All Zoom",
            "Centered Layout",
            "Navigation Bar (restart)",
            "Tool Window Bars (restart)",
            "Islands (restart)",
            "Minimap",
            "Sticky Lines in Editor",
            "Sticky Folders in Project",
            "Quick Switch Theme…",
            "Icon Theme…",
        ]
    );
    // Upstream's Command Palette moved to Help, Find All References went to Edit › Find Usages and
    // "Go to File..." yields to Search Everywhere's File… (an alternate); nothing else is left.
    let navigate = find(&arranged, "Navigate");
    assert_eq!(
        shape(navigate),
        [
            "pane::GoBack",
            "pane::GoForward",
            "editor::GoToPreviousChange",
            "editor::GoToNextChange",
            "-",
            "[Bookmarks]",
            "-",
            "zenith_search::Toggle",
            "zenith_search::GoToClass",
            "zenith_search::GoToFile",
            "zenith_search::GoToSymbol",
            "go_to_line::Toggle",
            "-",
            "pane::RevealInProjectPanel",
            "editor::RevealInFileManager",
            "zenith::JumpToNavigationBar",
            "-",
            "editor::GoToDefinition",
            "editor::GoToDeclaration",
            "editor::GoToImplementation",
            "editor::GoToTypeDefinition",
            "-",
            "outline::Toggle",
            "[Call Hierarchy]",
            "-",
            "editor::GoToDiagnostic",
            "editor::GoToPreviousDiagnostic",
        ]
    );
    assert_eq!(
        labels(navigate),
        [
            "Back",
            "Forward",
            "Last Edit Location",
            "Next Edit Location",
            "Search Everywhere",
            "Class…",
            "File…",
            "Symbol…",
            "Line/Column…",
            "Select in Project View",
            ui::utils::reveal_in_file_manager_label(false),
            "Jump to Navigation Bar",
            "Declaration or Usages",
            "Declaration",
            "Implementations",
            "Type Declaration",
            "File Structure",
            "Next Highlighted Error",
            "Previous Highlighted Error",
        ]
    );
    let bookmarks = submenu(navigate, "Bookmarks");
    assert_eq!(
        shape(bookmarks),
        [
            "editor::ToggleBookmark",
            "editor::ToggleBookmarkWithLabel",
            "editor::EditBookmark",
            "-",
            "editor::GoToNextBookmark",
            "editor::GoToPreviousBookmark",
            "-",
            "editor::ViewBookmarks",
        ]
    );
    assert_eq!(
        labels(bookmarks),
        [
            "Toggle Bookmark",
            "Toggle Bookmark with Label…",
            "Edit Bookmark…",
            "Next Bookmark",
            "Previous Bookmark",
            "Show All Bookmarks",
        ]
    );
    let call_hierarchy = submenu(navigate, "Call Hierarchy");
    assert_eq!(
        shape(call_hierarchy),
        [
            "call_hierarchy::ShowIncomingCalls",
            "call_hierarchy::ShowOutgoingCalls"
        ]
    );
    assert_eq!(labels(call_hierarchy), ["Incoming Calls", "Outgoing Calls"]);
    // Each claimed upstream row appears once, under its PhpStorm label.
    for name in [
        "pane::GoBack",
        "pane::GoForward",
        "go_to_line::Toggle",
        "outline::Toggle",
        "editor::GoToDefinition",
        "editor::GoToDeclaration",
        "editor::GoToTypeDefinition",
        "call_hierarchy::ShowIncomingCalls",
        "call_hierarchy::ShowOutgoingCalls",
        "editor::GoToDiagnostic",
        "editor::GoToPreviousDiagnostic",
        "editor::FindAllReferences",
    ] {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
    }
    assert_eq!(count_of(&arranged, "file_finder::Toggle"), 0);
    // Ours lead; every upstream Run row is claimed, so none trails.
    assert_eq!(shape(find(&arranged, "Run")), RUN_SHAPE);
}

const WINDOW_SHAPE_FULL: [&str; 11] = [
    "zed::Minimize",
    "zed::Zoom",
    "-",
    "[Editor Tabs]",
    "[Active Tool Window]",
    "-",
    "workspace::ActivateNextWindow",
    "workspace::ActivatePreviousWindow",
    "window::MergeAllWindows",
    "-",
    "workspace::CloseWindow",
];

const FILE_SHAPE_HEAD: [&str; 13] = [
    "[New]",
    "workspace::Open",
    "[Open Recent]",
    "workspace::AddFolderToProject",
    "workspace::CloseProject",
    "-",
    "projects::OpenRemote",
    "-",
    "[Local History]",
    "-",
    "workspace::SaveAll",
    "workspace::Save",
    "workspace::SaveAs",
];

const EDITOR_TABS_SHAPE: [&str; 17] = [
    "pane::ActivateNextItem",
    "pane::ActivatePreviousItem",
    "-",
    "pane::TogglePinTab",
    "pane::CloseActiveItem",
    "pane::CloseOtherItems",
    "pane::CloseAllItems",
    "pane::CloseCleanItems",
    "pane::ReopenClosedItem",
    "-",
    "pane::SplitRight",
    "pane::SplitDown",
    "pane::SplitLeft",
    "pane::SplitUp",
    "pane::JoinAll",
    "-",
    "workspace::ToggleEditorZoom",
];

const ACTIVE_TOOL_WINDOW_SHAPE: [&str; 6] = [
    "workspace::CloseActiveDock",
    "workspace::ToggleAllDocks",
    "-",
    "workspace::ToggleLeftDock",
    "workspace::ToggleRightDock",
    "workspace::ToggleBottomDock",
];

#[test]
fn test_window_menu_has_project_window_items() {
    let arranged = with_extras(extras_where(|_| true, false));
    // The upstream Minimize row is claimed; ours follow it, Close Window ends the menu.
    assert_eq!(shape(find(&arranged, "Window")), WINDOW_SHAPE_FULL);
    assert_eq!(
        labels(find(&arranged, "Window")),
        [
            "Minimize",
            "Zoom",
            "Next Project Window",
            "Previous Project Window",
            "Merge All Project Windows",
            "Close Window",
        ]
    );
}

#[test]
fn window_menu_shape_and_labels() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    let window = find(&arranged, "Window");
    assert_eq!(shape(window), WINDOW_SHAPE_FULL);
    assert_eq!(
        labels(window),
        [
            "Minimize",
            "Zoom",
            "Next Project Window",
            "Previous Project Window",
            "Merge All Project Windows",
            "Close Window",
        ]
    );
    let tabs = submenu(window, "Editor Tabs");
    assert_eq!(shape(tabs), EDITOR_TABS_SHAPE);
    assert_eq!(
        labels(tabs),
        [
            "Select Next Tab",
            "Select Previous Tab",
            "Pin Tab",
            "Close Tab",
            "Close Other Tabs",
            "Close All Tabs",
            "Close Unmodified Tabs",
            "Reopen Closed Tab",
            "Split Right",
            "Split Down",
            "Split Left",
            "Split Up",
            "Unsplit All",
            "Maximize Editor",
        ]
    );
    let docks = submenu(window, "Active Tool Window");
    assert_eq!(shape(docks), ACTIVE_TOOL_WINDOW_SHAPE);
    assert_eq!(
        labels(docks),
        [
            "Hide Active Tool Window",
            "Hide All Tool Windows",
            "Toggle Left Dock",
            "Toggle Right Dock",
            "Toggle Bottom Dock",
        ]
    );
}

/// The upstream rows Window takes (Minimize, Zoom, Close Editor, the four splits, the four
/// docks, Close Window) each end up once, in Window, none left behind in File or View.
#[test]
fn window_claims_every_upstream_row_once() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    let claimed = [
        "zed::Minimize",
        "zed::Zoom",
        "pane::CloseActiveItem",
        "pane::SplitUp",
        "pane::SplitDown",
        "pane::SplitLeft",
        "pane::SplitRight",
        "workspace::ToggleLeftDock",
        "workspace::ToggleRightDock",
        "workspace::ToggleBottomDock",
        "workspace::ToggleAllDocks",
        "workspace::CloseWindow",
    ];
    for name in claimed {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
        assert_eq!(
            count_of(std::slice::from_ref(find(&arranged, "Window")), name),
            1,
            "{name} is not in Window"
        );
        for other in ["File", "View"] {
            assert_eq!(
                count_of(std::slice::from_ref(find(&arranged, other)), name),
                0,
                "{name} is still in {other}"
            );
        }
    }
    // File loses Close Editor and Close Window and nothing else; View loses its docks and
    // Editor Layout and keeps upstream's remaining Inspector row.
    let file = shape(find(&arranged, "File"));
    assert_eq!(file[..FILE_SHAPE_HEAD.len()], FILE_SHAPE_HEAD);
    // Off macOS upstream's own "Open File..." row trails; on macOS nothing does.
    if cfg!(target_os = "macos") {
        assert_eq!(file, FILE_SHAPE_HEAD, "File keeps an upstream leftover");
    }
    let view = shape(find(&arranged, "View"));
    assert!(!view.contains(&"[Editor Layout]".to_string()), "{view:?}");
}

/// Upstream's arguments survive the claim: the splits keep their `mode`. Close Tab is the
/// exception: it drops upstream's `close_pinned: true` so that it is the cmd-w action.
#[test]
fn window_claims_keep_upstream_args() {
    let upstream = vec![
        menu("Zed", vec![item("About Zed", "zed::About")]),
        menu(
            "File",
            vec![
                MenuItem::action("Close Editor", Valued("pane::CloseActiveItem", 7)),
                MenuItem::action("Close Window", Valued("workspace::CloseWindow", 8)),
            ],
        ),
        menu(
            "View",
            vec![MenuItem::submenu(menu(
                "Editor Layout",
                vec![MenuItem::action("Split Up", Valued("pane::SplitUp", 9))],
            ))],
        ),
    ];
    let arranged = arrange_with(upstream, tools(), extras_where(|_| true, false));
    let window = find(&arranged, "Window");
    let tabs = submenu(window, "Editor Tabs");
    for (menu, name, value) in [
        (tabs, "pane::SplitUp", 9),
        (window, "workspace::CloseWindow", 8),
    ] {
        let found = menu.items.iter().any(|item| match item {
            MenuItem::Action { action, .. } => action.partial_eq(&Valued(name, value)),
            _ => false,
        });
        assert!(found, "{name} lost its upstream value");
    }
    let close_tab = tabs.items.iter().find_map(|item| match item {
        MenuItem::Action { name, action, .. } if name.as_ref() == "Close Tab" => Some(action),
        _ => None,
    });
    let close_tab = close_tab.expect("Close Tab is in Editor Tabs");
    assert_eq!(close_tab.name(), "pane::CloseActiveItem");
    assert!(
        !close_tab.partial_eq(&Valued("pane::CloseActiveItem", 7)),
        "Close Tab took upstream's args, which have no shortcut"
    );
}

/// With no Zenith actions at all the upstream rows stay where upstream put them.
#[test]
fn window_rows_stay_upstream_without_extras() {
    let arranged = arrange_with(full_upstream(), tools(), Vec::new());
    assert_eq!(
        shape(find(&arranged, "Window")),
        ["zed::Minimize", "zed::Zoom"]
    );
    for name in ["pane::CloseActiveItem", "workspace::CloseWindow"] {
        assert_eq!(
            count_of(std::slice::from_ref(find(&arranged, "File")), name),
            1
        );
    }
    assert_eq!(
        count_of(
            std::slice::from_ref(find(&arranged, "View")),
            "pane::SplitUp"
        ),
        1
    );
}

/// Without the Zenith crates Window is still the whole PhpStorm Window menu: none of its rows
/// belongs to a Zenith crate.
#[test]
fn window_is_complete_without_zenith_actions() {
    let arranged = arrange_with(
        full_upstream(),
        tools(),
        extras_where(|name| !name.starts_with("zenith"), false),
    );
    let window = find(&arranged, "Window");
    assert_eq!(shape(window), WINDOW_SHAPE_FULL);
    assert_eq!(shape(submenu(window, "Editor Tabs")), EDITOR_TABS_SHAPE);
}

const RUN_SHAPE: [&str; 15] = [
    "zenith_run::RunSelected",
    "zenith_run::DebugSelected",
    "task::Spawn",
    "debugger::Start",
    "-",
    "zenith_run::RerunLast",
    "zenith_run::StopRun",
    "-",
    "[Edit Configurations]",
    "[Debugging Actions]",
    "[Breakpoints]",
    "-",
    "zenith_scratches::RunScratch",
    "zenith_http::RunRequest",
    "zenith_http::RunAllRequests",
];

const RUN_SHAPE_NO_ZENITH: [&str; 6] = [
    "task::Spawn",
    "debugger::Start",
    "-",
    "[Edit Configurations]",
    "[Debugging Actions]",
    "[Breakpoints]",
];

#[test]
fn run_menu_shape_and_labels() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    let run = find(&arranged, "Run");
    assert_eq!(shape(run), RUN_SHAPE);
    assert_eq!(
        labels(run),
        [
            "Run Selected Configuration",
            "Debug Selected Configuration",
            "Run…",
            "Debug…",
            "Rerun Last",
            "Stop",
            "Run Scratch File",
            "Run HTTP Request",
            "Run All HTTP Requests",
        ]
    );
    let configurations = submenu(run, "Edit Configurations");
    assert_eq!(
        shape(configurations),
        ["zed::OpenProjectTasks", "debugger::OpenProjectDebugTasks"]
    );
    assert_eq!(labels(configurations), ["tasks.json…", "debug.json…"]);
    let debugging = submenu(run, "Debugging Actions");
    assert_eq!(
        shape(debugging),
        [
            "debugger::Continue",
            "debugger::Pause",
            "-",
            "debugger::StepOver",
            "debugger::StepInto",
            "debugger::StepOut",
            "debugger::RunToCursor",
            "-",
            "debugger::EvaluateSelectedText",
            "-",
            "debugger::Restart",
            "debugger::Stop",
        ]
    );
    assert_eq!(
        labels(debugging),
        [
            "Resume Program",
            "Pause Program",
            "Step Over",
            "Step Into",
            "Step Out",
            "Run to Cursor",
            "Evaluate Selection",
            "Restart Debug Session",
            "Stop Debug Session",
        ]
    );
    let breakpoints = submenu(run, "Breakpoints");
    assert_eq!(
        shape(breakpoints),
        [
            "editor::ToggleBreakpoint",
            "editor::EnableBreakpoint",
            "editor::DisableBreakpoint",
            "editor::EditLogBreakpoint",
            "-",
            "debugger::ClearAllBreakpoints",
            "debugger::FocusBreakpointList",
        ]
    );
    assert_eq!(
        labels(breakpoints),
        [
            "Toggle Line Breakpoint",
            "Enable Breakpoint",
            "Disable Breakpoint",
            "Edit Breakpoint…",
            "Remove All Breakpoints",
            "View Breakpoints…",
        ]
    );
}

/// The eleven upstream Run rows each end up once, in the Run menu, none left behind.
#[test]
fn run_claims_every_upstream_run_row_once() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    for name in [
        "task::Spawn",
        "debugger::Start",
        "zed::OpenProjectTasks",
        "debugger::OpenProjectDebugTasks",
        "debugger::Continue",
        "debugger::StepOver",
        "debugger::StepInto",
        "debugger::StepOut",
        "editor::ToggleBreakpoint",
        "editor::EditLogBreakpoint",
        "debugger::ClearAllBreakpoints",
    ] {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
        assert_eq!(
            count_of(std::slice::from_ref(find(&arranged, "Run")), name),
            1,
            "{name} is not in Run"
        );
    }
}

#[test]
fn run_falls_back_to_upstream_rows_without_zenith_actions() {
    let arranged = arrange_with(
        full_upstream(),
        tools(),
        extras_where(|name| !name.starts_with("zenith"), false),
    );
    let run = find(&arranged, "Run");
    assert_eq!(shape(run), RUN_SHAPE_NO_ZENITH);
    assert_eq!(labels(run), ["Run…", "Debug…"]);
}

/// The Zenith (app) menu rows of `full_upstream()` when the Zenith actions are on: About stays
/// upstream's, Check for Updates follows it, Settings… and Settings Files › replace upstream's
/// Settings ›, Extensions… and Install CLI lead the tail; Services, Hide, Hide Others, Show All
/// and Quit stay as upstream has them (the macOS-only rows by `cfg`, as in upstream).
fn app_shape(with_zenith: bool) -> Vec<&'static str> {
    let mut shape = vec!["zed::About"];
    // Without Check for Updates the separator after it leads the Zenith rows and is dropped.
    if with_zenith {
        shape.extend(["zenith_about::CheckForUpdates", "-"]);
    }
    shape.extend([
        "zed::OpenSettings",
        "[Settings Files]",
        "-",
        "zed::Extensions",
        "cli::InstallCliBinary",
        "-",
    ]);
    if cfg!(target_os = "macos") {
        shape.extend([
            "system",
            "-",
            "zed::Hide",
            "zed::HideOthers",
            "zed::ShowAll",
            "-",
        ]);
    }
    shape.push("zed::Quit");
    shape
}

const SETTINGS_FILES_SHAPE: [&str; 8] = [
    "zed::OpenSettingsFile",
    "zed::OpenProjectSettings",
    "zed::OpenProjectSettingsFile",
    "zed::OpenDefaultSettings",
    "-",
    "zed::OpenKeymap",
    "zed::OpenKeymapFile",
    "zed::OpenDefaultKeymap",
];

#[test]
fn app_menu_shape_and_labels() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    let app = find(&arranged, "Zenith");
    assert_eq!(shape(app), app_shape(true));
    let mut expected = vec![
        "About Zenith",
        "Check for Updates…",
        "Settings…",
        "Extensions…",
        "Install CLI",
    ];
    if cfg!(target_os = "macos") {
        expected.extend(["Hide Zenith", "Hide Others", "Show All"]);
    }
    expected.push("Quit Zenith");
    assert_eq!(labels(app), expected);
    let files = submenu(app, "Settings Files");
    assert_eq!(shape(files), SETTINGS_FILES_SHAPE);
    assert_eq!(
        labels(files),
        [
            "Settings File",
            "Project Settings",
            "Project Settings File",
            "Default Settings",
            "Keymap",
            "Keymap File",
            "Default Key Bindings",
        ]
    );
}

/// Upstream's Settings › rows, Extensions and Install CLI are each in the app menu once and
/// nowhere else; upstream's own Settings › submenu is gone (its theme rows go to View).
#[test]
fn app_menu_claims_every_upstream_row_once() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    let app = std::slice::from_ref(find(&arranged, "Zenith"));
    for name in [
        "zed::OpenSettings",
        "zed::OpenSettingsFile",
        "zed::OpenProjectSettings",
        "zed::OpenProjectSettingsFile",
        "zed::OpenDefaultSettings",
        "zed::OpenKeymap",
        "zed::OpenKeymapFile",
        "zed::OpenDefaultKeymap",
        "zed::Extensions",
        "cli::InstallCliBinary",
    ] {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
        assert_eq!(count_of(app, name), 1, "{name} is not in the app menu");
    }
    for name in ["zed::About", "zed::Quit"] {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
    }
    for menu in &arranged {
        assert!(
            !shape(menu).contains(&"[Settings]".to_string()),
            "an upstream Settings submenu is left in {}",
            menu.name
        );
    }
    // The theme rows left Settings › for View, so nothing is left to keep it.
    assert_eq!(count_of(&arranged, "theme_selector::Toggle"), 1);
    assert_eq!(
        count_of(
            std::slice::from_ref(find(&arranged, "View")),
            "theme_selector::Toggle"
        ),
        1
    );
}

/// The claim keeps upstream's arguments (Extensions carries a category filter and an id), also
/// for rows in upstream's Settings › submenu, which Settings Files › takes.
#[test]
fn app_menu_claims_keep_upstream_args() {
    let upstream = vec![menu(
        "Zed",
        vec![
            item("About Zed", "zed::About"),
            MenuItem::submenu(menu(
                "Settings",
                vec![
                    MenuItem::action("Open Settings", Valued("zed::OpenSettings", 1)),
                    MenuItem::action("Open Keymap File", Valued("zed::OpenKeymapFile", 2)),
                    MenuItem::separator(),
                    MenuItem::action(
                        "Open Project Settings",
                        Valued("zed::OpenProjectSettings", 3),
                    ),
                ],
            )),
            MenuItem::action("Extensions", Valued("zed::Extensions", 4)),
            MenuItem::action("Install CLI", Valued("cli::InstallCliBinary", 5)),
            MenuItem::action("Quit Zed", Valued("zed::Quit", 6)),
        ],
    )];
    let arranged = arrange_with(upstream, tools(), extras_where(|_| true, false));
    let app = find(&arranged, "Zenith");
    let files = submenu(app, "Settings Files");
    let has = |menu: &Menu, name: &'static str, value: u32| {
        menu.items.iter().any(|item| match item {
            MenuItem::Action { action, .. } => action.partial_eq(&Valued(name, value)),
            _ => false,
        })
    };
    assert!(has(app, "zed::OpenSettings", 1), "Settings… lost its value");
    assert!(has(app, "zed::Extensions", 4), "Extensions… lost its value");
    assert!(
        has(app, "cli::InstallCliBinary", 5),
        "Install CLI lost its value"
    );
    assert!(
        has(files, "zed::OpenKeymapFile", 2),
        "Keymap File lost its value"
    );
    assert!(
        has(files, "zed::OpenProjectSettings", 3),
        "Project Settings lost its value"
    );
    assert!(has(app, "zed::Quit", 6), "Quit was touched");
    assert_eq!(count_of(&arranged, "zed::OpenSettings"), 1);
    assert!(!shape(app).contains(&"[Settings]".to_string()));
}

/// About is upstream's own row, never claimed: a claim would take the row the Zenith items are
/// inserted after (`app_menu::ABOUT`) and the extras would be dropped. It stays first, once, with
/// its upstream value and relabelled by `rename_zed` only.
#[test]
fn app_menu_about_stays_the_upstream_item() {
    assert!(
        !bar_items::bar_action_names().contains(&"zed::About"),
        "a spec row claims zed::About"
    );
    let upstream = vec![menu(
        "Zed",
        vec![
            MenuItem::action("About Zed", Valued("zed::About", 9)),
            MenuItem::action("Quit Zed", Valued("zed::Quit", 6)),
        ],
    )];
    let arranged = arrange_with(upstream, tools(), extras_where(|_| true, false));
    let app = find(&arranged, "Zenith");
    match app.items.first() {
        Some(MenuItem::Action { name, action, .. }) => {
            assert_eq!(name.as_ref(), "About Zenith");
            assert!(action.partial_eq(&Valued("zed::About", 9)));
        }
        _ => panic!("the app menu does not lead with About"),
    }
    assert_eq!(count_of(&arranged, "zed::About"), 1);
    // The Zenith rows still follow it.
    assert_eq!(shape(app)[1], "zenith_about::CheckForUpdates");
}

/// Without the Zenith crates the app menu keeps every row but Check for Updates, and with no
/// Zenith rows at all upstream's menu stays as it was (Settings › included).
#[test]
fn app_menu_falls_back_without_zenith_actions() {
    let arranged = arrange_with(
        full_upstream(),
        tools(),
        extras_where(|name| !name.starts_with("zenith"), false),
    );
    let app = find(&arranged, "Zenith");
    assert_eq!(shape(app), app_shape(false));
    assert_eq!(shape(submenu(app, "Settings Files")), SETTINGS_FILES_SHAPE);
    let bare = arrange_with(full_upstream(), tools(), Vec::new());
    let app = find(&bare, "Zenith");
    assert!(
        shape(app).contains(&"[Settings]".to_string()),
        "{:?}",
        shape(app)
    );
    assert!(!shape(app).contains(&"[Settings Files]".to_string()));
    assert_eq!(
        labels(app)[..3],
        ["About Zenith", "Extensions", "Install CLI"]
    );
}

const HELP_SHAPE: [&str; 7] = [
    "command_palette::Toggle",
    "zed::ShowWelcome",
    "zenith_about::WhatsNew",
    "-",
    "[Diagnostic Tools]",
    "-",
    "zed::OpenLicenses",
];

const DIAGNOSTIC_TOOLS_SHAPE: [&str; 3] = [
    "zed::OpenTelemetryLog",
    "zed::OpenLog",
    "dev::ToggleInspector",
];

/// Every label in a menu, submenu names and submenu rows included.
fn all_labels(items: &[MenuItem], out: &mut Vec<String>) {
    for item in items {
        match item {
            MenuItem::Action { name, .. } => out.push(name.to_string()),
            MenuItem::Submenu(submenu) => {
                out.push(submenu.name.to_string());
                all_labels(&submenu.items, out);
            }
            _ => {}
        }
    }
}

fn help_of(extras: Extras) -> Menu {
    arrange_with(full_upstream(), tools(), extras)
        .into_iter()
        .find(|menu| menu.name == "Help")
        .expect("a Help menu")
}

#[test]
fn help_menu_shape_and_labels() {
    let help = help_of(extras_where(|_| true, false));
    assert_eq!(shape(&help), HELP_SHAPE);
    assert_eq!(
        labels(&help),
        ["Find Action…", "Welcome Screen", "What’s New", "Licenses"]
    );
    let tools = submenu(&help, "Diagnostic Tools");
    assert_eq!(shape(tools), DIAGNOSTIC_TOOLS_SHAPE);
    assert_eq!(
        labels(tools),
        ["View Telemetry Log", "Show Log", "Toggle GPUI Inspector"]
    );
}

/// Command Palette, Show Welcome, View Telemetry, View Dependency Licenses and the dev-only GPUI
/// Inspector are upstream's rows, taken once into Help. Show Log is new. Keyboard Shortcuts is not
/// added: Keymap already lives in the app menu's Settings Files › (D6: one place per action).
#[test]
fn help_claims_every_upstream_row_once() {
    let arranged = arrange_with(full_upstream(), tools(), extras_where(|_| true, false));
    let help = std::slice::from_ref(find(&arranged, "Help"));
    for name in [
        "command_palette::Toggle",
        "zed::ShowWelcome",
        "zed::OpenTelemetryLog",
        "zed::OpenLicenses",
        "dev::ToggleInspector",
        "zed::OpenLog",
    ] {
        assert_eq!(count_of(&arranged, name), 1, "{name}");
        assert_eq!(count_of(help, name), 1, "{name} is not in Help");
    }
    // The spec lists them all, so a typo fails the name check in `zenith`.
    let listed = bar_items::bar_action_names();
    for name in HELP_SHAPE.iter().chain(&DIAGNOSTIC_TOOLS_SHAPE) {
        assert!(
            *name == "-" || name.starts_with('[') || listed.contains(name),
            "{name}"
        );
    }
    assert_eq!(count_of(&arranged, "zed::OpenKeymap"), 1);
    assert_eq!(count_of(help, "zed::OpenKeymap"), 0);
    assert_eq!(
        count_of(
            std::slice::from_ref(find(&arranged, "Zenith")),
            "zed::OpenKeymap"
        ),
        1
    );
    // Nothing upstream-only is left in Help: the release notes, feedback and zed.dev rows are dropped.
    for name in DROPPED {
        assert_eq!(count_of(help, name), 0, "{name}");
    }
}

/// No label in Help says "Zed" (owner rule), with the Zenith rows and without them.
#[test]
fn help_labels_never_say_zed() {
    for extras in [
        extras_where(|_| true, false),
        extras_where(|name| !name.starts_with("zenith"), false),
        extras_where(|_| false, false),
        Vec::new(),
    ] {
        let help = help_of(extras);
        let mut all = Vec::new();
        all_labels(&help.items, &mut all);
        assert!(all.iter().all(|label| !label.contains("Zed")), "{all:?}");
    }
}

#[test]
fn help_claims_keep_upstream_args() {
    let upstream = vec![
        menu(
            "Go",
            vec![MenuItem::action(
                "Command Palette...",
                Valued("command_palette::Toggle", 1),
            )],
        ),
        menu(
            "View",
            vec![MenuItem::action(
                "Toggle GPUI Inspector",
                Valued("dev::ToggleInspector", 2),
            )],
        ),
        menu(
            "Help",
            vec![
                MenuItem::action("View Telemetry", Valued("zed::OpenTelemetryLog", 3)),
                MenuItem::action("View Dependency Licenses", Valued("zed::OpenLicenses", 4)),
                MenuItem::action("Show Welcome", Valued("zed::ShowWelcome", 5)),
            ],
        ),
    ];
    let arranged = arrange_with(upstream, tools(), extras_where(|_| true, false));
    let help = find(&arranged, "Help");
    let has = |menu: &Menu, name: &'static str, value: u32| {
        menu.items.iter().any(|item| match item {
            MenuItem::Action { action, .. } => action.partial_eq(&Valued(name, value)),
            _ => false,
        })
    };
    assert!(has(help, "command_palette::Toggle", 1), "Find Action…");
    assert!(has(help, "zed::ShowWelcome", 5), "Welcome Screen");
    assert!(has(help, "zed::OpenLicenses", 4), "Licenses");
    let tools = submenu(help, "Diagnostic Tools");
    assert!(has(tools, "zed::OpenTelemetryLog", 3), "View Telemetry Log");
    assert!(has(tools, "dev::ToggleInspector", 2), "GPUI Inspector");
    assert_eq!(count_of(&arranged, "dev::ToggleInspector"), 1);
}

/// Without the Zenith crates Help only loses What's New (its other rows are all upstream's); with no Zenith rows
/// at all upstream's three rows stay, led by the relabelled Command Palette.
#[test]
fn help_falls_back_without_zenith_actions() {
    let help = help_of(extras_where(|name| !name.starts_with("zenith"), false));
    let upstream = HELP_SHAPE.map(String::from);
    let upstream = upstream.iter().filter(|name| !name.starts_with("zenith"));
    assert!(shape(&help).iter().eq(upstream), "{:?}", shape(&help));
    let bare = help_of(Vec::new());
    assert_eq!(
        shape(&bare),
        [
            "command_palette::Toggle",
            "-",
            "zed::OpenTelemetryLog",
            "zed::OpenLicenses",
            "zed::ShowWelcome",
        ]
    );
    assert_eq!(
        labels(&bare),
        [
            "Find Action…",
            "View Telemetry",
            "View Dependency Licenses",
            "Show Welcome",
        ]
    );
}

fn full_upstream_dev(_: &mut App) -> Vec<Menu> {
    full_upstream()
}

/// A release build's upstream has no GPUI Inspector row.
fn full_upstream_release(_: &mut App) -> Vec<Menu> {
    let mut menus = full_upstream();
    for menu in &mut menus {
        menu.items.retain(|item| match item {
            MenuItem::Action { action, .. } => action.name() != "dev::ToggleInspector",
            _ => true,
        });
    }
    menus
}

#[gpui::test]
fn gpui_inspector_shows_in_dev_builds_only(cx: &mut TestAppContext) {
    let inspector_in_help = |channel, upstream: fn(&mut App) -> Vec<Menu>, cx: &mut App| {
        release_channel::init_test("0.0.0".parse().expect("version"), channel, cx);
        let menus = crate::app_menus(upstream, cx);
        let all = count_of(&menus, "dev::ToggleInspector");
        let in_help = count_of(
            std::slice::from_ref(find(&menus, "Help")),
            "dev::ToggleInspector",
        );
        (
            all,
            in_help,
            shape(submenu(find(&menus, "Help"), "Diagnostic Tools")),
        )
    };
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let dev = inspector_in_help(release_channel::ReleaseChannel::Dev, full_upstream_dev, cx);
        assert_eq!(dev.0, 1);
        assert_eq!(dev.1, 1);
        assert_eq!(dev.2, DIAGNOSTIC_TOOLS_SHAPE);
        for channel in [
            release_channel::ReleaseChannel::Nightly,
            release_channel::ReleaseChannel::Preview,
            release_channel::ReleaseChannel::Stable,
        ] {
            let release = inspector_in_help(channel, full_upstream_release, cx);
            assert_eq!(release.0, 0, "{channel:?}");
            assert_eq!(release.2, ["zed::OpenTelemetryLog", "zed::OpenLog"]);
        }
    });
}

/// Names of one menu's spec rows, with every action resolving.
fn spec_names_of(menu: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (name, items) in bar_items::build(|name| Some(fake(name)), false) {
        if name == menu {
            all_action_names(&[Menu::new(name).items(items)], &mut out);
        }
    }
    out
}

/// Upstream View rows still in View after the claims, i.e. rows no spec row took.
fn view_leftovers(extras: Extras) -> Vec<String> {
    let arranged = arrange_with(full_upstream(), tools(), extras);
    let mut now = Vec::new();
    all_action_names(std::slice::from_ref(find(&arranged, "View")), &mut now);
    let upstream = full_upstream();
    let mut before = Vec::new();
    all_action_names(std::slice::from_ref(find(&upstream, "View")), &mut before);
    let spec = spec_names_of("View");
    before
        .into_iter()
        .filter(|name| now.contains(name) && !spec.contains(name))
        .collect()
}

/// After the R1-R4 claims and the Inspector's move to Help, View keeps no upstream-only row;
/// without the Problems panel its Diagnostics twin stays, and without the Inspector spec row
/// (a dev gate that is off) upstream's row would stay.
#[test]
fn view_keeps_no_upstream_leftovers() {
    assert_eq!(
        view_leftovers(extras_where(|_| true, false)),
        Vec::<String>::new()
    );
    assert_eq!(
        view_leftovers(extras_where(|name| !name.starts_with("zenith"), false)),
        ["diagnostics::Deploy"]
    );
    assert_eq!(
        view_leftovers(extras_where(
            |name| name != "zenith_problems::ToggleFocus",
            false
        )),
        ["diagnostics::Deploy"]
    );
    assert_eq!(
        view_leftovers(extras_where(|name| name != "dev::ToggleInspector", false)),
        ["dev::ToggleInspector"]
    );
}

#[gpui::test]
fn test_system_window_tabs_default_on(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        assert!(workspace::WorkspaceSettings::get_global(cx).use_system_window_tabs);
    });
}

#[test]
fn upstream_items_the_bar_items_repeat_stay_single_and_keep_their_place() {
    let arranged = with_extras(extras_where(|_| true, false));
    let mut all = Vec::new();
    all_action_names(&arranged, &mut all);
    for name in [
        "editor::ToggleComments",
        "editor::MoveLineUp",
        "editor::MoveLineDown",
    ] {
        assert_eq!(all.iter().filter(|n| *n == name).count(), 1, "{name}");
    }
    // The upstream item carries on, under PhpStorm's label.
    assert_eq!(
        labels(find(&arranged, "Code"))[3..5],
        ["Comment with Line Comment", "Comment with Block Comment"]
    );
}

/// Every action but the Tools switches shows up once across the arranged bar, however the
/// features are switched: a second row would be a duplicate the user sees in two menus.
#[test]
fn each_action_appears_once_outside_tools() {
    for keep_zenith in [true, false] {
        for ai_disabled in [true, false] {
            for search_on in [true, false] {
                let extras = extras_where(
                    |name| {
                        (keep_zenith || !name.starts_with("zenith"))
                            && (search_on || !name.starts_with("zenith_search::"))
                    },
                    ai_disabled,
                );
                let arranged = arrange_with(full_upstream(), tools(), extras);
                let mut all = Vec::new();
                all_action_names(
                    &arranged
                        .into_iter()
                        .filter(|menu| menu.name != "Tools")
                        .collect::<Vec<_>>(),
                    &mut all,
                );
                all.sort();
                let duplicates: Vec<&String> = all
                    .windows(2)
                    .filter(|pair| pair[0] == pair[1])
                    .map(|pair| &pair[0])
                    .collect();
                assert!(
                    duplicates.is_empty(),
                    "action(s) listed twice outside Tools {duplicates:?} \
                     (keep_zenith={keep_zenith}, ai_disabled={ai_disabled}, search_on={search_on})"
                );
            }
        }
    }
}

fn count_of(menus: &[Menu], name: &str) -> usize {
    let mut all = Vec::new();
    all_action_names(menus, &mut all);
    all.iter().filter(|n| *n == name).count()
}

#[test]
fn spec_claims_upstream_item_with_its_args() {
    let upstream = vec![
        menu("Zed", vec![item("About Zed", "zed::About")]),
        menu("Edit", vec![item("Undo", "editor::Undo")]),
        menu(
            "Go",
            vec![
                item("Back", "pane::GoBack"),
                MenuItem::os_action(
                    "Select All",
                    Valued("editor::SelectAll", 7),
                    gpui::OsAction::SelectAll,
                ),
            ],
        ),
    ];
    let extras: Extras = vec![(
        "Edit",
        vec![bar_items::action(
            "Select Everything",
            Box::new(Valued("editor::SelectAll", 0)),
        )],
    )];
    let arranged = arrange_with(upstream, Menu::new("Tools"), extras);
    assert_eq!(count_of(&arranged, "editor::SelectAll"), 1);
    match find(&arranged, "Edit").items.first() {
        Some(MenuItem::Action {
            name,
            action,
            os_action,
            ..
        }) => {
            assert_eq!(name.as_ref(), "Select Everything");
            assert!(action.partial_eq(&Valued("editor::SelectAll", 7)));
            assert!(matches!(os_action, Some(gpui::OsAction::SelectAll)));
        }
        _ => panic!("Edit does not lead with the claimed item"),
    }
    assert_eq!(shape(find(&arranged, "Navigate")), ["pane::GoBack"]);
}

#[test]
fn claims_reach_submenus_and_drop_an_emptied_one() {
    let upstream = vec![
        menu("Zed", vec![item("About Zed", "zed::About")]),
        menu(
            "View",
            vec![
                item("Project Panel", "project_panel::ToggleFocus"),
                MenuItem::submenu(menu(
                    "Editor Layout",
                    vec![
                        MenuItem::action("Split Up", Valued("workspace::SplitUp", 1)),
                        MenuItem::separator(),
                    ],
                )),
            ],
        ),
    ];
    let extras: Extras = vec![(
        "Window",
        vec![MenuItem::submenu(menu(
            "Editor Tabs",
            vec![bar_items::action(
                "Split Up",
                Box::new(Valued("workspace::SplitUp", 0)),
            )],
        ))],
    )];
    let arranged = arrange_with(upstream, Menu::new("Tools"), extras);
    assert_eq!(count_of(&arranged, "workspace::SplitUp"), 1);
    assert_eq!(
        shape(find(&arranged, "View")),
        ["project_panel::ToggleFocus"]
    );
    match find(&arranged, "Window").items.first() {
        Some(MenuItem::Submenu(tabs)) => match tabs.items.first() {
            Some(MenuItem::Action { action, .. }) => {
                assert!(action.partial_eq(&Valued("workspace::SplitUp", 1)));
            }
            _ => panic!("Editor Tabs holds no action"),
        },
        _ => panic!("Window does not lead with Editor Tabs"),
    }
}

/// The submenu named `name` among `menu`'s items.
fn submenu<'a>(menu: &'a Menu, name: &str) -> &'a Menu {
    menu.items
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu(sub) if sub.name == name => Some(sub),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {name} submenu in {:?}", shape(menu)))
}

#[test]
fn submenu_separators_are_tidied() {
    // A spec submenu: SEP rows collapse like top-level separators (none leads, trails or
    // doubles, none stands where an unresolved item was), and one with nothing left is dropped.
    let spec = [
        Spec::Menu(
            "Mine",
            vec![
                SEP,
                ("A", "x::A"),
                SEP,
                SEP,
                ("Gone", "x::Gone"),
                SEP,
                ("B", "x::B"),
                SEP,
            ],
        ),
        Spec::Menu("Empty", vec![("Gone", "x::Gone"), SEP, ("Gone", "x::Gone")]),
    ];
    let direct = entries(&spec, |name| (name != "x::Gone").then(|| name.to_string()));
    assert_eq!(
        direct,
        [Entry::Menu(
            "Mine",
            vec![
                Sub::Item("A", "x::A".to_string()),
                Sub::Separator,
                Sub::Item("B", "x::B".to_string()),
            ]
        )]
    );
    let rows = entries(&spec, |name| (name != "x::Gone").then(|| fake(name)));
    // An upstream submenu with items taken out by claims leaves stray separators behind.
    let upstream = vec![
        menu("Zed", vec![item("About Zed", "zed::About")]),
        menu(
            "View",
            vec![MenuItem::submenu(menu(
                "Editor Layout",
                vec![
                    item("Up", "workspace::SplitUp"),
                    MenuItem::separator(),
                    item("Down", "workspace::SplitDown"),
                    MenuItem::separator(),
                    item("Left", "workspace::SplitLeft"),
                    MenuItem::separator(),
                    item("Right", "workspace::SplitRight"),
                ],
            ))],
        ),
    ];
    let moved = [
        "workspace::SplitUp",
        "workspace::SplitDown",
        "workspace::SplitRight",
    ];
    let extras: Extras = vec![
        ("Window", rows.into_iter().map(bar_items::item).collect()),
        (
            "Edit",
            moved
                .into_iter()
                .map(|name| bar_items::action("Moved", fake(name)))
                .collect(),
        ),
    ];
    let arranged = arrange_with(upstream, Menu::new("Tools"), extras);
    assert_eq!(shape(find(&arranged, "Window")), ["[Mine]"]);
    assert_eq!(
        shape(submenu(find(&arranged, "Window"), "Mine")),
        ["x::A", "-", "x::B"]
    );
    assert_eq!(
        shape(submenu(find(&arranged, "View"), "Editor Layout")),
        ["workspace::SplitLeft"]
    );
}

/// Edit as `arrange` leaves it with `Find in Files…` on the Zenith action (or, unlinked, its
/// upstream twin) and upstream's own `pane::DeploySearch` carrying a value.
fn edit_with_find_in_files(zenith_linked: bool) -> Vec<Menu> {
    let spec = [Spec::Item("Find in Files…", "zenith_search::FindInFiles")];
    let rows = entries(&spec, |name| {
        (zenith_linked || name != "zenith_search::FindInFiles").then(|| fake(name))
    });
    let upstream = vec![
        menu("Zed", vec![item("About Zed", "zed::About")]),
        menu(
            "Edit",
            vec![MenuItem::action(
                "Find in Project",
                Valued("pane::DeploySearch", 7),
            )],
        ),
    ];
    let extras: Extras = vec![("Edit", rows.into_iter().map(bar_items::item).collect())];
    arrange_with(upstream, Menu::new("Tools"), extras)
}

#[test]
fn alternate_prefers_zenith_then_upstream() {
    let linked = edit_with_find_in_files(true);
    assert_eq!(shape(find(&linked, "Edit")), ["zenith_search::FindInFiles"]);
    assert_eq!(count_of(&linked, "pane::DeploySearch"), 0);

    let unlinked = edit_with_find_in_files(false);
    let edit = find(&unlinked, "Edit");
    assert_eq!(shape(edit), ["pane::DeploySearch"]);
    assert_eq!(labels(edit), ["Find in Files…"]);
    match edit.items.first() {
        Some(MenuItem::Action { action, .. }) => {
            assert!(action.partial_eq(&Valued("pane::DeploySearch", 7)));
        }
        _ => panic!("Edit holds no action"),
    }
}

/// Twins whose crate this one does not link (`diagnostics`); `diagnostics::Deploy` is checked
/// by `zenith`'s `every_menu_action_name_resolves`, which `bar_action_names` feeds every twin.
const UNLINKED_TWINS: &[&str] = &["diagnostics::"];

#[gpui::test]
fn alternate_twins_are_registered_action_names(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let missing: Vec<&str> = ALTERNATES
            .iter()
            .map(|(_, twin, _)| *twin)
            .filter(|twin| !UNLINKED_TWINS.iter().any(|prefix| twin.starts_with(prefix)))
            .filter(|twin| cx.build_action(twin, None).is_err())
            .collect();
        assert!(missing.is_empty(), "no such action: {missing:?}");
    });
}

/// Stands in for the action `zenith_search` registers, which this crate does not link.
mod search_actions {
    gpui::actions!(
        zenith_search,
        [
            /// Test-only twin of the real action.
            FindInFiles
        ]
    );
}

/// Edit as the real resolver (`live_action`) and `arrange` leave it, with the search feature
/// on (its marker global set, as `zenith_search::init` does) or off.
fn edit_with_search(search_on: bool, cx: &mut TestAppContext) -> Vec<Menu> {
    cx.update(|cx| {
        if search_on {
            cx.set_global(zed_actions::zenith_search::Active);
        }
        let spec = [Spec::Item("Find in Files…", "zenith_search::FindInFiles")];
        let rows = entries(&spec, |name| live_action(name, cx));
        let upstream = vec![
            menu("Zed", vec![item("About Zed", "zed::About")]),
            menu(
                "Edit",
                vec![MenuItem::action(
                    "Find in Project",
                    Valued("pane::DeploySearch", 7),
                )],
            ),
        ];
        let extras: Extras = vec![("Edit", rows.into_iter().map(bar_items::item).collect())];
        arrange_with(upstream, Menu::new("Tools"), extras)
    })
}

#[gpui::test]
fn a_disabled_feature_keeps_the_upstream_twin(cx: &mut TestAppContext) {
    // The action resolves, but with the feature off nothing handles it.
    cx.update(|cx| assert!(cx.build_action("zenith_search::FindInFiles", None).is_ok()));
    let off = edit_with_search(false, cx);
    assert_eq!(shape(find(&off, "Edit")), ["pane::DeploySearch"]);
    assert_eq!(count_of(&off, "zenith_search::FindInFiles"), 0);
}

#[gpui::test]
fn an_enabled_feature_drops_the_upstream_twin(cx: &mut TestAppContext) {
    let on = edit_with_search(true, cx);
    assert_eq!(shape(find(&on, "Edit")), ["zenith_search::FindInFiles"]);
    assert_eq!(count_of(&on, "pane::DeploySearch"), 0);
}

#[test]
fn spec_names_list_the_twin_of_an_alternate() {
    let names = spec_names(vec![
        Spec::Item("Find in Files…", "zenith_search::FindInFiles"),
        Spec::Menu("M", vec![("File…", "zenith_search::GoToFile")]),
    ]);
    assert_eq!(
        names,
        [
            "zenith_search::FindInFiles",
            "pane::DeploySearch",
            "zenith_search::GoToFile",
            "file_finder::Toggle"
        ]
    );
}

#[test]
fn unresolved_bar_items_are_skipped() {
    // Nothing from the Zenith crates is linked: Refactor keeps only Rename, and the
    // submenus that held only Zenith actions are gone.
    let arranged = with_extras(extras_where(|name| !name.starts_with("zenith_"), false));
    assert_eq!(shape(find(&arranged, "Refactor")), ["editor::Rename"]);
    assert_eq!(
        shape(find(&arranged, "Code")),
        [
            "[Code Completion]",
            "editor::ToggleCodeActions",
            "-",
            "[Folding]",
            "-",
            "editor::ToggleComments",
            "editor::ToggleBlockComments",
            "-",
            "editor::Format",
            "editor::FormatSelections",
            "editor::AutoIndent",
            "editor::OrganizeImports",
            "-",
            "editor::MoveLineUp",
            "editor::MoveLineDown",
        ]
    );
    assert_eq!(shape(find(&arranged, "Run")), RUN_SHAPE_NO_ZENITH);
    // Nothing resolves: Code, Refactor and Git are left out; Edit keeps its upstream items.
    let none = with_extras(extras_where(|_| false, false));
    assert_eq!(
        names(&none),
        [
            "Zenith", "File", "Edit", "View", "Navigate", "Run", "Tools", "Plugins", "Window",
            "Help"
        ]
    );
    assert_eq!(
        shape(find(&none, "Edit")),
        [
            "editor::Undo",
            "-",
            "editor::ToggleComments",
            "-",
            "editor::SelectAll",
            "-",
            "editor::MoveLineUp",
            "editor::MoveLineDown",
            "editor::DuplicateLineDown"
        ]
    );
}

#[test]
fn commit_message_is_hidden_without_ai() {
    let has = |ai_disabled| {
        let arranged = with_extras(extras_where(|_| true, ai_disabled));
        shape(find(&arranged, "Git")).contains(&bar_items::COMMIT_MESSAGE.to_string())
    };
    assert!(has(false));
    assert!(!has(true));
}

#[test]
fn agent_tool_window_is_hidden_without_ai() {
    let count = |ai_disabled| {
        count_of(
            &with_extras(extras_where(|_| true, ai_disabled)),
            bar_items::AGENT_PANEL,
        )
    };
    assert_eq!(count(false), 1);
    assert_eq!(count(true), 0);
}

#[test]
fn code_menu_has_send_to_claude_code_unless_ai_is_off() {
    let row = |ai_disabled| {
        let arranged = with_extras(extras_where(|_| true, ai_disabled));
        find(&arranged, "Code")
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Action { name, action, .. }
                    if action.name() == bar_items::SEND_TO_CLAUDE_CODE =>
                {
                    Some(name.to_string())
                }
                _ => None,
            })
    };
    assert_eq!(row(false).as_deref(), Some("Send to Claude Code"));
    assert_eq!(row(true), None);
}

#[test]
fn navigate_falls_back_to_upstream_finders_without_search() {
    let arranged = with_extras(extras_where(|n| !n.starts_with("zenith_search::"), false));
    let navigate = find(&arranged, "Navigate");
    let shape = shape(navigate);
    for name in ["file_finder::Toggle", "project_symbols::Toggle"] {
        assert!(shape.contains(&name.to_string()), "{name} in {shape:?}");
    }
    let labels = labels(navigate);
    for label in ["File…", "Symbol…"] {
        assert!(labels.contains(&label.to_string()), "{label} in {labels:?}");
    }
    assert!(!labels.contains(&"Go to File...".to_string()), "{labels:?}");
    // Each label sits at its own action's row (a swapped pair would pass the checks above).
    for (label, name) in [
        ("File…", "file_finder::Toggle"),
        ("Symbol…", "project_symbols::Toggle"),
    ] {
        // Submenus ("[Name]") have no row in `labels`, so they don't count either.
        let rows: Vec<&String> = shape
            .iter()
            .filter(|x| *x != "-" && !x.starts_with('['))
            .collect();
        let row = rows.iter().position(|x| *x == name);
        assert_eq!(
            labels.iter().position(|x| x == label),
            row,
            "{label} vs {name}"
        );
    }
    assert_eq!(count_of(&arranged, "file_finder::Toggle"), 1);
    assert_eq!(count_of(&arranged, "project_symbols::Toggle"), 1);
    assert_eq!(count_of(&arranged, "zenith_search::GoToFile"), 0);
}

fn depth(item: &MenuItem) -> usize {
    match item {
        MenuItem::Submenu(menu) => 1 + menu.items.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

#[test]
fn bar_menus_nest_one_level_and_are_never_empty() {
    for keep_zenith in [true, false] {
        for ai_disabled in [true, false] {
            let arranged = with_extras(extras_where(
                |name| keep_zenith || !name.starts_with("zenith_"),
                ai_disabled,
            ));
            for menu in &arranged {
                assert!(!menu.items.is_empty(), "{} is empty", menu.name);
                assert!(
                    menu.items.iter().all(|item| depth(item) <= 1),
                    "{} nests deeper than one level",
                    menu.name
                );
                let shown = shape(menu);
                assert_ne!(
                    shown.first().map(String::as_str),
                    Some("-"),
                    "{}",
                    menu.name
                );
                assert_ne!(shown.last().map(String::as_str), Some("-"), "{}", menu.name);
                assert!(
                    shown.windows(2).all(|w| w[0] != "-" || w[1] != "-"),
                    "{}",
                    menu.name
                );
                for item in &menu.items {
                    if let MenuItem::Submenu(sub) = item {
                        assert!(!sub.items.is_empty(), "{} has an empty submenu", sub.name);
                    }
                }
            }
        }
    }
}

/// Every action name the bar items use.
fn bar_item_names() -> Vec<String> {
    let mut all = Vec::new();
    all_action_names(
        &bar_items::build(|name| Some(fake(name)), false)
            .into_iter()
            .map(|(name, items)| Menu::new(name).items(items))
            .collect::<Vec<_>>(),
        &mut all,
    );
    all
}

/// Names whose crate this one does not link, so `build_action` cannot see them here.
const UNLINKED: &[&str] = &[
    "zenith_about::",
    "zenith_postfix::",
    "zenith_inspections::",
    "zenith_problems::",
    "zenith_refactor::",
    "zenith_run::",
    "window::",
    "zenith_scratches::",
    "zenith_templates::",
    "zenith_http::",
    "outline_panel::",
    "terminal_panel::",
    "zenith_todo::",
    "zenith_deploy::",
    "zenith_wordpress::",
    "zenith_laravel::",
    "zenith_nextjs::",
    "zenith_agent_review::",
    "zenith_ide_server::",
    "git::DiffBranch",
    // `zenith_search` is not linked; `FindInFiles` is covered by `search_actions` below.
    "zenith_search::ReplaceInFiles",
    "zenith_search::ShowUsages",
    "zenith_search::RecentLocations",
    "zenith_search::GoToClass",
    "zenith_search::GoToSymbol",
    "zenith::JumpToNavigationBar",
    // Defined in the `zed` binary crate; Window claims upstream's rows.
    "zed::Minimize",
    "zed::Zoom",
    // Defined in the `zed` binary crate; the app menu's Settings Files › claims upstream's rows.
    "zed::OpenProjectSettingsFile",
    "zed::OpenDefaultSettings",
    // Defined in `debugger_ui`, which this crate does not link; checked by grep and render only.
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
];

#[gpui::test]
fn linked_bar_item_actions_exist(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let missing: Vec<String> = bar_item_names()
            .into_iter()
            .filter(|name| !UNLINKED.iter().any(|prefix| name.starts_with(prefix)))
            .filter(|name| cx.build_action(name, None).is_err())
            .collect();
        assert!(missing.is_empty(), "no such action: {missing:?}");
    });
}

// Every row's unit action, dispatched like a keypress, flips that setting and nothing else, and
// asks for a restart exactly when the menu item would. templates and agent_review are left to
// `restart_notice_follows_the_setting`: app notifications live in a process-wide store.
#[gpui::test]
async fn unit_actions_toggle_like_the_menu(cx: &mut TestAppContext) {
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        app_state
    });
    let project = Project::test(app_state.fs.clone(), [], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    cx.run_until_parked();

    for (index, feature) in FEATURES.iter().enumerate() {
        if ["templates", "agent_review"].contains(&feature.key) {
            continue;
        }
        let before = cx.update(|_, cx| crate::FeatureToggles::get_global(cx).0.clone());
        assert!(before[index], "{} starts on", feature.key);
        cx.update(|window, cx| window.dispatch_action((feature.toggle)(), cx));
        cx.run_until_parked();
        let after = cx.update(|_, cx| crate::FeatureToggles::get_global(cx).0.clone());
        let flipped: Vec<usize> = (0..before.len())
            .filter(|i| before[*i] != after[*i])
            .collect();
        assert_eq!(
            flipped,
            [index],
            "{} flips its own setting only",
            feature.key
        );
        assert_eq!(
            has_notice(feature.key, &workspace, cx),
            feature.restart,
            "{} restart notice",
            feature.key
        );
    }
}

fn minimap_checked(menus: &[Menu]) -> Option<bool> {
    view_checked(menus, "Minimap")
}

#[gpui::test]
fn view_menu_minimap_follows_the_setting(cx: &mut TestAppContext) {
    use editor::ShowMinimap;
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.editor.minimap.get_or_insert_default().show = Some(ShowMinimap::Always);
            });
        });
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        assert_eq!(minimap_checked(&cx.get_menus().expect("menus")), Some(true));
    });
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.editor.minimap.get_or_insert_default().show = Some(ShowMinimap::Never);
            });
        });
    });
    cx.update(|cx| {
        assert_eq!(
            minimap_checked(&cx.get_menus().expect("menus")),
            Some(false)
        );
    });
    assert_eq!(crate::minimap::next_show(true), ShowMinimap::Never);
    assert_eq!(crate::minimap::next_show(false), ShowMinimap::Always);
}

/// The check mark of the View item `label`, in a submenu or flattened off macOS ("Parent: label").
fn view_checked(menus: &[Menu], label: &str) -> Option<bool> {
    fn walk(items: &[MenuItem], label: &str) -> Option<bool> {
        let flattened = format!(": {label}");
        items.iter().find_map(|item| match item {
            MenuItem::Action { name, checked, .. }
                if name == label || name.ends_with(&flattened) =>
            {
                Some(*checked)
            }
            MenuItem::Submenu(menu) => walk(&menu.items, label),
            _ => None,
        })
    }
    walk(&menus.iter().find(|menu| menu.name == "View")?.items, label)
}

#[gpui::test]
fn view_menu_sticky_items_follow_their_own_settings(cx: &mut TestAppContext) {
    const LINES: &str = "Sticky Lines in Editor";
    const FOLDERS: &str = "Sticky Folders in Project";
    let checked = |cx: &mut gpui::App| {
        let menus = cx.get_menus().expect("menus");
        (view_checked(&menus, LINES), view_checked(&menus, FOLDERS))
    };
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        // Zed's defaults: both on.
        assert_eq!(checked(cx), (Some(true), Some(true)));
    });
    cx.update(|cx| {
        // Turning the editor's off leaves the project's on...
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.editor.sticky_scroll.get_or_insert_default().enabled = Some(false);
            });
        });
    });
    cx.update(|cx| assert_eq!(checked(cx), (Some(false), Some(true))));
    cx.update(|cx| {
        // ...and the other way round.
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.editor.sticky_scroll.get_or_insert_default().enabled = Some(true);
                content.project_panel.get_or_insert_default().sticky_scroll = Some(false);
            });
        });
    });
    cx.update(|cx| assert_eq!(checked(cx), (Some(true), Some(false))));
}

/// The constant must be the real action's name: the `cli` namespace, not the crate's name.
#[cfg(not(target_os = "windows"))]
#[gpui::test]
fn install_cli_name_is_the_real_actions(cx: &mut TestAppContext) {
    assert_eq!(
        crate::tools::INSTALL_CLI,
        <install_cli::InstallCliBinary as Action>::name_for_type()
    );
    cx.update(|cx| {
        let built = cx.build_action(crate::tools::INSTALL_CLI, None).unwrap();
        assert!(built.partial_eq(&install_cli::InstallCliBinary));
    });
}

/// The path the app takes: `app_menus` with upstream's real "Install CLI" item (the real
/// action, not a fake) must keep it in the Zenith menu, and the item must resolve to the
/// registered action.
#[cfg(not(target_os = "windows"))]
#[gpui::test]
fn app_menus_keeps_the_real_install_cli_action(cx: &mut TestAppContext) {
    fn upstream_with_real_action(_: &mut App) -> Vec<Menu> {
        vec![Menu::new("Zed").items([
            MenuItem::action("About Zed", Fake("zed::About")),
            MenuItem::action("Install CLI", install_cli::InstallCliBinary),
        ])]
    }
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let menus = crate::app_menus(upstream_with_real_action, cx);
        let app = find(&menus, "Zenith");
        let installer = app.items.iter().find_map(|item| match item {
            MenuItem::Action { name, action, .. } if &**name == "Install CLI" => Some(action),
            _ => None,
        });
        let installer = installer.expect("Install CLI is in the Zenith menu");
        assert!(installer.partial_eq(&install_cli::InstallCliBinary));
        assert!(
            cx.build_action(installer.name(), None).is_ok(),
            "{}",
            installer.name()
        );
    });
}

#[test]
fn install_cli_stays_in_the_app_menu_and_tools_has_the_launcher() {
    let arranged = arrange(upstream(), tools_with(&[]));
    let app = find(&arranged, "Zenith");
    assert!(
        shape(app).contains(&crate::tools::INSTALL_CLI.to_string()),
        "{:?}",
        shape(app)
    );
    assert!(labels(app).contains(&"Install CLI".to_string()));
    assert!(
        labels(find(&arranged, "Tools")).contains(&"Create Command Line Launcher…".to_string())
    );
}

#[test]
fn check_for_updates_follows_about() {
    let arranged = with_extras(extras_where(|_| true, false));
    let app = find(&arranged, "Zenith");
    assert_eq!(
        shape(app)[..2],
        ["zed::About", "zenith_about::CheckForUpdates"]
    );
    assert_eq!(labels(app)[..2], ["About Zenith", "Check for Updates…"]);
    // The row is not repeated as a menu of its own, and without the action it is just left out.
    assert_eq!(
        names(&arranged)
            .iter()
            .filter(|n| n.as_str() == "Zenith")
            .count(),
        1
    );
    let bare = with_extras(extras_where(
        |name| name != "zenith_about::CheckForUpdates",
        false,
    ));
    assert_eq!(shape(find(&bare, "Zenith"))[0], "zed::About");
    assert!(!shape(find(&bare, "Zenith")).contains(&"zenith_about::CheckForUpdates".to_string()));
}

#[gpui::test]
fn appearance_navbar_check_follows_the_setting(cx: &mut TestAppContext) {
    let checked = |cx: &mut gpui::App| {
        view_checked(&cx.get_menus().expect("menus"), "Navigation Bar (restart)")
    };
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        assert_eq!(checked(cx), Some(true));
    });
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                set_feature(content, "navbar", false);
            });
        });
    });
    cx.update(|cx| assert_eq!(checked(cx), Some(false)));
}

/// `(action name, disabled)` of every action in `items`, submenus included.
fn disabled_flags(items: &[MenuItem], out: &mut Vec<(String, bool)>) {
    for item in items {
        match item {
            MenuItem::Action {
                action, disabled, ..
            } => out.push((action.name().to_string(), *disabled)),
            MenuItem::Submenu(menu) => disabled_flags(&menu.items, out),
            _ => {}
        }
    }
}

fn disabled_names(extras: &Extras) -> Vec<String> {
    let mut flags = Vec::new();
    for (_, items) in extras {
        disabled_flags(items, &mut flags);
    }
    flags
        .into_iter()
        .filter_map(|(name, disabled)| disabled.then_some(name))
        .collect()
}

#[test]
fn disable_marks_exact_and_prefix_names_in_submenus() {
    let mut items = vec![
        item("A", "x::A"),
        item("B", "x::B"),
        MenuItem::submenu(Menu::new("Sub").items([item("C", "y::C"), item("D", "x::D")])),
    ];
    bar_items::disable(&mut items, &["x::B", "y::*"]);
    let mut flags = Vec::new();
    disabled_flags(&items, &mut flags);
    assert_eq!(
        flags,
        [
            ("x::A".to_string(), false),
            ("x::B".to_string(), true),
            ("y::C".to_string(), true),
            ("x::D".to_string(), false),
        ]
    );
}

#[test]
fn gate_greys_search_and_navbar_rows_only_when_their_feature_is_off() {
    let mut extras = extras_where(|_| true, false);
    for (_, items) in &mut extras {
        bar_items::gate(items, true, true);
    }
    assert_eq!(disabled_names(&extras), Vec::<String>::new());
    for (_, items) in &mut extras {
        bar_items::gate(items, false, false);
    }
    let disabled = disabled_names(&extras);
    assert!(disabled.contains(&"zenith_search::Toggle".to_string()));
    assert!(disabled.contains(&"zenith_search::RecentFiles".to_string()));
    assert!(disabled.contains(&"zenith::JumpToNavigationBar".to_string()));
    assert!(
        disabled.iter().all(
            |name| name.starts_with("zenith_search::") || name == "zenith::JumpToNavigationBar"
        ),
        "only search and navbar rows are greyed: {disabled:?}"
    );
    let mut search_only = extras_where(|_| true, false);
    for (_, items) in &mut search_only {
        bar_items::gate(items, false, true);
    }
    assert!(!disabled_names(&search_only).contains(&"zenith::JumpToNavigationBar".to_string()));
}

/// The `disabled` flag of the menu-bar row `label` (any menu, submenus included).
fn row_disabled(menus: &[Menu], label: &str) -> Option<bool> {
    fn walk(items: &[MenuItem], label: &str) -> Option<bool> {
        items.iter().find_map(|item| match item {
            MenuItem::Action { name, disabled, .. } if name == label => Some(*disabled),
            MenuItem::Submenu(menu) => walk(&menu.items, label),
            _ => None,
        })
    }
    menus.iter().find_map(|menu| walk(&menu.items, label))
}

#[gpui::test]
fn menu_bar_greys_search_rows_until_search_is_on(cx: &mut TestAppContext) {
    let disabled =
        |cx: &mut gpui::App| row_disabled(&cx.get_menus().expect("menus"), "Search Everywhere");
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        assert_eq!(disabled(cx), Some(true));
    });
    // The marker appears without any toggle changing: the next settings change must still
    // rebuild the bar.
    cx.update(|cx| {
        cx.set_global(zed_actions::zenith_search::Active);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.editor.cursor_blink = Some(false);
            });
        });
    });
    cx.update(|cx| assert_eq!(disabled(cx), Some(false)));
}

#[test]
fn flatten_keeps_a_disabled_row() {
    let mut items = vec![MenuItem::submenu(
        Menu::new("Sub").items([item("On", "x::On"), item("Off", "x::Off")]),
    )];
    bar_items::disable(&mut items, &["x::Off"]);
    let flat = for_platform(vec![menu("M", items)], false);
    let mut flags = Vec::new();
    disabled_flags(&flat[0].items, &mut flags);
    assert_eq!(
        flags,
        [("x::On".to_string(), false), ("x::Off".to_string(), true)]
    );
}

fn upstream_with_find(_: &mut App) -> Vec<Menu> {
    vec![Menu::new("Edit").items([MenuItem::action(
        "Find",
        zed_actions::buffer_search::Deploy::find(),
    )])]
}

/// The action of the first bar row called `label` (submenus included).
fn row_action<'a>(items: &'a [MenuItem], label: &str) -> Option<&'a dyn Action> {
    items.iter().find_map(|item| match item {
        MenuItem::Action { name, action, .. } if name == label => Some(action.as_ref()),
        MenuItem::Submenu(menu) => row_action(&menu.items, label),
        _ => None,
    })
}

// ⌘R under the JetBrains keymap is `Deploy { replace_enabled: true }`, not `DeployReplace`: the
// row must carry the bound action for macOS to draw the key, while Find… keeps upstream's args
// and is not mistaken for it when the claim looks for `buffer_search::Deploy`.
#[gpui::test]
fn replace_row_is_the_replace_deploy_and_find_keeps_its_own(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        let menus = crate::app_menus(upstream_with_find, cx);
        let items: Vec<MenuItem> = menus.into_iter().flat_map(|menu| menu.items).collect();
        let find = row_action(&items, "Find…").expect("Find… row");
        let replace = row_action(&items, "Replace…").expect("Replace… row");
        assert!(find.partial_eq(&zed_actions::buffer_search::Deploy::find()));
        assert!(replace.partial_eq(&zed_actions::buffer_search::Deploy::replace()));
    });
}

fn lists(projects: &[&str]) -> Vec<PathList> {
    projects.iter().map(|path| PathList::new(&[path])).collect()
}

#[test]
fn recent_list_caps_at_ten() {
    let session = lists(&["/a", "/b", "/c"]);
    let stored = lists(&[
        "/d", "/b", "/e", "/f", "/g", "/h", "/i", "/j", "/k", "/l", "/m", "/n",
    ]);
    assert_eq!(
        recent::visible(&session, &stored),
        lists(&["/a", "/b", "/c", "/d", "/e", "/f", "/g", "/h", "/i", "/j"])
    );
    assert_eq!(recent::MAX_RECENT, 10);
}

#[test]
fn labels_disambiguate_duplicates() {
    let shown = [
        PathList::new(&["/x/one/app"]),
        PathList::new(&["/y/two/app"]),
        PathList::new(&["/z/site"]),
    ];
    assert_eq!(
        recent::labels(&shown),
        ["app — /x/one/app", "app — /y/two/app", "site"]
    );
    assert_eq!(
        recent::labels(&[PathList::new(&["/p/a", "/p/b"])]),
        ["a, b"]
    );
}

fn file_with_recent(list: &[PathList]) -> Vec<Menu> {
    let mut extras = extras_where(|_| true, false);
    recent::fill(&mut extras, list);
    with_extras(extras)
}

#[test]
fn open_recent_submenu_lists_projects_then_manage() {
    let list = [
        PathList::new(&["/x/one/app"]),
        PathList::new(&["/z/site", "/z/lib"]),
    ];
    let arranged = file_with_recent(&list);
    let open_recent = submenu(find(&arranged, "File"), "Open Recent");
    assert_eq!(
        shape(open_recent),
        [
            "zenith_menus::OpenRecentProject",
            "zenith_menus::OpenRecentProject",
            "-",
            "projects::OpenRecent",
        ]
    );
    assert_eq!(
        labels(open_recent),
        ["app", "site, lib", "Manage Projects…"]
    );
    let first = row_action(&open_recent.items, "app").expect("first project row");
    let opens = OpenRecentProject {
        paths: vec!["/x/one/app".into()],
    };
    assert!(first.partial_eq(&opens));
    // The multi-folder entry opens all its folders, in the order they were opened.
    let second = row_action(&open_recent.items, "site, lib").expect("second project row");
    assert!(second.partial_eq(&OpenRecentProject {
        paths: vec!["/z/site".into(), "/z/lib".into()],
    }));
    assert!(!bar_items::bar_action_names().contains(&"zenith_menus::OpenRecentProject"));
}

#[test]
fn open_recent_without_projects_is_manage_only() {
    let arranged = file_with_recent(&[]);
    let open_recent = submenu(find(&arranged, "File"), "Open Recent");
    assert_eq!(shape(open_recent), ["projects::OpenRecent"]);
}

#[test]
fn open_recent_is_created_after_open_when_the_manage_row_is_missing() {
    let mut extras = extras_where(|name| name != "projects::OpenRecent", false);
    recent::fill(&mut extras, &lists(&["/z/site"]));
    let arranged = with_extras(extras);
    let file = find(&arranged, "File");
    assert_eq!(
        shape(file)[..3],
        ["[New]", "workspace::Open", "[Open Recent]"]
    );
    assert_eq!(
        shape(submenu(file, "Open Recent")),
        ["zenith_menus::OpenRecentProject"]
    );
}

fn open_recent_rows(cx: &mut App) -> Vec<String> {
    let menus = cx.get_menus().expect("menus");
    let file = menus
        .iter()
        .find(|menu| menu.name == "File")
        .expect("File menu");
    let recent = file
        .items
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu(menu) if menu.name == "Open Recent" => Some(menu),
            _ => None,
        })
        .expect("Open Recent submenu");
    recent
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { name, action, .. }
                if action.name() == "zenith_menus::OpenRecentProject" =>
            {
                Some(name.to_string())
            }
            _ => None,
        })
        .collect()
}

fn recent_app(cx: &mut TestAppContext) -> std::sync::Arc<AppState> {
    cx.update(|cx| {
        let app_state = AppState::test(cx);
        workspace::init(app_state.clone(), cx);
        zenith_welcome::open_choice::init(cx);
        crate::init(cx);
        let menus = crate::app_menus(fake_upstream, cx);
        cx.set_menus(menus);
        app_state
    })
}

fn paths(list: &[&str]) -> Vec<PathList> {
    lists(list)
}

#[gpui::test]
fn stored_list_fills_open_recent(cx: &mut TestAppContext) {
    recent_app(cx);
    cx.update(|cx| {
        crate::recents::seed(paths(&["/root/a", "/root/b"]), cx);
        assert_eq!(open_recent_rows(cx), ["a", "b"]);
    });
}

#[gpui::test]
async fn opening_a_workspace_moves_it_to_the_top(cx: &mut TestAppContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}, "b": {}}))
        .await;
    cx.update(|cx| {
        crate::recents::seed(paths(&["/root/a", "/root/b"]), cx);
        assert_eq!(open_recent_rows(cx), ["a", "b"]);
    });
    let project = Project::test(app_state.fs.clone(), ["/root/b".as_ref()], cx).await;
    let (_multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(open_recent_rows(cx), ["b", "a"]));
}

#[gpui::test]
async fn missing_folder_leaves_the_menu(cx: &mut TestAppContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}}))
        .await;
    let project = Project::test(app_state.fs.clone(), [], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    cx.update(|_, cx| {
        crate::recents::seed(paths(&["/root/a", "/root/gone"]), cx);
        assert_eq!(open_recent_rows(cx), ["a", "gone"]);
        crate::recents::open_recent_project(
            &OpenRecentProject {
                paths: vec!["/root/gone".into()],
            },
            cx,
        );
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(open_recent_rows(cx), ["a"]));
    let id = crate::recents::missing_notice_id(std::path::Path::new("/root/gone"));
    assert!(workspace.read_with(cx, |workspace, _| workspace.has_notification(&id)));
}

#[gpui::test]
fn open_recent_project_builds_from_json(cx: &mut TestAppContext) {
    let built = cx.update(|cx| {
        cx.build_action(
            "zenith_menus::OpenRecentProject",
            Some(serde_json::json!({"paths": ["/a", "/b"]})),
        )
    });
    let expected = OpenRecentProject {
        paths: vec!["/a".into(), "/b".into()],
    };
    assert!(built.expect("action builds").partial_eq(&expected));
}

#[test]
fn empty_pathlist_is_skipped() {
    let empty = PathList::new::<&str>(&[]);
    assert_eq!(
        recent::visible(
            &[empty.clone(), empty.clone()],
            &[empty, PathList::new(&["/a"])]
        ),
        lists(&["/a"])
    );
}

static COUNTED_BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn counted_upstream(cx: &mut App) -> Vec<Menu> {
    COUNTED_BUILDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    fake_upstream(cx)
}

#[gpui::test]
fn the_bar_is_rebuilt_only_when_the_list_changes(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering::SeqCst;
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        crate::init(cx);
        let menus = crate::app_menus(counted_upstream, cx);
        cx.set_menus(menus);
        let built = COUNTED_BUILDS.load(SeqCst);
        crate::recents::seed(paths(&["/root/a"]), cx);
        assert_eq!(COUNTED_BUILDS.load(SeqCst), built + 1);
        crate::recents::seed(paths(&["/root/a"]), cx);
        assert_eq!(COUNTED_BUILDS.load(SeqCst), built + 1);
        crate::recents::seed(paths(&["/root/a", "/root/b"]), cx);
        assert_eq!(COUNTED_BUILDS.load(SeqCst), built + 2);
    });
}

fn windows_open(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| cx.windows().len())
}

#[gpui::test]
async fn each_opened_workspace_moves_to_the_top_in_turn(cx: &mut TestAppContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}, "b": {}, "c": {}}))
        .await;
    cx.update(|cx| crate::recents::seed(paths(&["/root/a", "/root/b", "/root/c"]), cx));
    let first = Project::test(app_state.fs.clone(), ["/root/b".as_ref()], cx).await;
    let (_first_window, cx1) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(first.clone(), window, cx));
    cx1.run_until_parked();
    cx1.update(|_, cx| assert_eq!(open_recent_rows(cx), ["b", "a", "c"]));
    let second = Project::test(app_state.fs.clone(), ["/root/c".as_ref()], cx).await;
    let (_second_window, cx2) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(second.clone(), window, cx));
    cx2.run_until_parked();
    cx2.update(|_, cx| assert_eq!(open_recent_rows(cx), ["c", "b", "a"]));
}

#[gpui::test]
async fn a_single_file_workspace_is_not_added(cx: &mut TestAppContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}, "note.txt": "hi"}))
        .await;
    cx.update(|cx| crate::recents::seed(paths(&["/root/a"]), cx));
    let project = Project::test(app_state.fs.clone(), ["/root/note.txt".as_ref()], cx).await;
    let (_multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(open_recent_rows(cx), ["a"]));
}

#[gpui::test]
async fn opening_a_recent_folder_creates_its_workspace(cx: &mut TestAppContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}, "b": {}}))
        .await;
    cx.update(|cx| {
        AppState::set_global(app_state.clone(), cx);
        crate::recents::seed(paths(&["/root/a", "/root/b"]), cx);
        crate::recents::open_recent_project(
            &OpenRecentProject {
                paths: vec!["/root/b".into()],
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(windows_open(cx), 1);
    let opened = cx.update(|cx| {
        let window = cx.windows()[0]
            .downcast::<MultiWorkspace>()
            .expect("workspace window");
        window
            .read_with(cx, |multi, cx| multi.workspace().read(cx).root_paths(cx))
            .expect("window reads")
    });
    assert_eq!(
        opened,
        [std::sync::Arc::from(std::path::Path::new("/root/b"))]
    );
    cx.update(|cx| assert_eq!(open_recent_rows(cx), ["b", "a"]));
}

#[gpui::test]
async fn opening_a_recent_folder_reuses_an_empty_window(cx: &mut TestAppContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}}))
        .await;
    cx.update(|cx| {
        AppState::set_global(app_state.clone(), cx);
        project::DisableAiSettings::override_global(
            project::DisableAiSettings { disable_ai: true },
            cx,
        );
    });
    let empty = Project::test(app_state.fs.clone(), [], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(empty.clone(), window, cx));
    cx.update(|_, cx| {
        crate::recents::open_recent_project(
            &OpenRecentProject {
                paths: vec!["/root/a".into()],
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
    assert!(!asks_which_window(&multi_workspace, cx));
    cx.update(|_, cx| assert_eq!(open_recent_rows(cx), ["a"]));
    let opened =
        multi_workspace.read_with(cx, |multi, cx| multi.workspace().read(cx).root_paths(cx));
    assert_eq!(
        opened,
        [std::sync::Arc::from(std::path::Path::new("/root/a"))]
    );
}

/// With the agent off the window holds one workspace, and replacing it must ask about unsaved
/// work first: the prompt shows, and answering Cancel leaves the workspace and its item as they were.
#[gpui::test]
async fn opening_a_recent_folder_asks_before_dropping_unsaved_work(cx: &mut TestAppContext) {
    use gpui::AppContext as _;
    use workspace::item::test::TestItem;
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}, "b": {}}))
        .await;
    cx.update(|cx| {
        AppState::set_global(app_state.clone(), cx);
        project::DisableAiSettings::override_global(
            project::DisableAiSettings { disable_ai: true },
            cx,
        );
    });
    let project = Project::test(app_state.fs.clone(), ["/root/a".as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    let item = cx.new(|cx| TestItem::new(cx).with_dirty(true));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(item.clone()), None, true, window, cx);
    });
    cx.update(|_, cx| {
        remember_this_window(cx);
        crate::recents::open_recent_project(
            &OpenRecentProject {
                paths: vec!["/root/b".into()],
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert!(cx.has_pending_prompt(), "no save prompt for the dirty item");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(windows_open(cx), 1);
    let (kept, roots) = multi_workspace.read_with(cx, |multi, cx| {
        let workspace = multi.workspace();
        (workspace.clone(), workspace.read(cx).root_paths(cx))
    });
    assert_eq!(kept, workspace);
    assert_eq!(
        roots,
        [std::sync::Arc::from(std::path::Path::new("/root/a"))]
    );
    assert!(item.read_with(cx, |item, _| item.is_dirty));
}

fn remember_this_window(cx: &mut App) {
    ZenithOpenProjectSettings::override_global(
        ZenithOpenProjectSettings {
            window: Some(Choice::ThisWindow),
        },
        cx,
    );
}

fn asks_which_window(
    multi_workspace: &gpui::Entity<MultiWorkspace>,
    cx: &mut VisualTestContext,
) -> bool {
    multi_workspace.read_with(cx, |multi, cx| {
        multi.workspaces().any(|workspace| {
            workspace
                .read(cx)
                .active_modal::<OpenProjectDialog>(cx)
                .is_some()
        })
    })
}

/// A window on `/root/a`, with `/root/b` as the other recent project.
async fn window_on_a(
    cx: &mut TestAppContext,
) -> (gpui::Entity<MultiWorkspace>, &mut VisualTestContext) {
    let app_state = recent_app(cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/root", serde_json::json!({"a": {}, "b": {}}))
        .await;
    cx.update(|cx| AppState::set_global(app_state.clone(), cx));
    let project = Project::test(app_state.fs.clone(), ["/root/a".as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    cx.run_until_parked();
    (multi_workspace, cx)
}

fn click_recent(path: &str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        crate::recents::open_recent_project(
            &OpenRecentProject {
                paths: vec![path.into()],
            },
            cx,
        );
    });
    cx.run_until_parked();
}

fn shown_roots(
    multi_workspace: &gpui::Entity<MultiWorkspace>,
    cx: &mut VisualTestContext,
) -> Vec<std::sync::Arc<std::path::Path>> {
    multi_workspace.read_with(cx, |multi, cx| multi.workspace().read(cx).root_paths(cx))
}

#[gpui::test]
async fn opening_another_recent_folder_asks_which_window(cx: &mut TestAppContext) {
    let (multi_workspace, cx) = window_on_a(cx).await;
    click_recent("/root/b", cx);
    assert!(asks_which_window(&multi_workspace, cx));
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
    assert_eq!(
        shown_roots(&multi_workspace, cx),
        [std::sync::Arc::from(std::path::Path::new("/root/a"))]
    );
}

#[gpui::test]
async fn a_remembered_this_window_opens_without_asking(cx: &mut TestAppContext) {
    let (multi_workspace, cx) = window_on_a(cx).await;
    cx.update(|_, cx| remember_this_window(cx));
    click_recent("/root/b", cx);
    assert!(!asks_which_window(&multi_workspace, cx));
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
    assert_eq!(
        shown_roots(&multi_workspace, cx),
        [std::sync::Arc::from(std::path::Path::new("/root/b"))]
    );
}

#[gpui::test]
async fn a_recent_folder_already_in_this_window_is_not_asked_about(cx: &mut TestAppContext) {
    let (multi_workspace, cx) = window_on_a(cx).await;
    click_recent("/root/a", cx);
    assert!(!asks_which_window(&multi_workspace, cx));
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
    assert_eq!(
        shown_roots(&multi_workspace, cx),
        [std::sync::Arc::from(std::path::Path::new("/root/a"))]
    );
}
