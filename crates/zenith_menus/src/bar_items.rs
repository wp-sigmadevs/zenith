//! Menu-bar items PhpStorm has and upstream's bar lacks: the File and Edit menus, View (Appearance, Tool Windows, Quick Documentation through Active Editor), Navigate (with Bookmarks), most of Code, all of
//! Refactor, Git, Run, Window and Help, and the app menu's Check for Updates (plan 44 item 14, chunk M2).
//!
//! Each menu is a `Spec` resolved by action name, as the editor menu is: an action whose
//! feature is compiled out is skipped, a submenu left empty is dropped, and a submenu holds
//! items and separators only (one level deep). Not built, so not listed: Generate, Override / Implement
//! Methods, Start SSH Session, Run Command.

use gpui::{Action, App, Menu, MenuItem};
use project::DisableAiSettings;
use release_channel::ReleaseChannel;
use settings::Settings as _;

use crate::editor_menu::{ALTERNATES, Entry, SEP, Spec, Sub, entries, live_action, spec_names};

/// Menu name and the items to put at its head.
pub(crate) type Extras = Vec<(&'static str, Vec<MenuItem>)>;

const FOLDING: [(&str, &str); 8] = [
    ("Fold", "editor::Fold"),
    ("Unfold", "editor::UnfoldLines"),
    ("Toggle Fold", "editor::ToggleFold"),
    ("Fold Recursively", "editor::FoldRecursive"),
    ("Unfold Recursively", "editor::UnfoldRecursive"),
    ("Fold Selection", "editor::FoldSelectedRanges"),
    ("Fold All", "editor::FoldAll"),
    ("Unfold All", "editor::UnfoldAll"),
];

fn code() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Menu(
            "Code Completion",
            vec![
                ("Basic", "editor::ShowCompletions"),
                ("Word Completion", "editor::ShowWordCompletions"),
            ],
        ),
        Item("Show Context Actions", "editor::ToggleCodeActions"),
        Separator,
        Item("Surround With…", "zenith_postfix::SurroundWith"),
        Item("Insert Live Template…", "zenith_postfix::LiveTemplates"),
        Menu("Folding", FOLDING.to_vec()),
        Separator,
        Item("Comment with Line Comment", "editor::ToggleComments"),
        Item("Comment with Block Comment", "editor::ToggleBlockComments"),
        Separator,
        Item("Reformat Code", "editor::Format"),
        Item("Reformat Selection", "editor::FormatSelections"),
        Item("Auto-Indent Lines", "editor::AutoIndent"),
        Item("Optimize Imports", "editor::OrganizeImports"),
        Separator,
        Item("Move Line Up", "editor::MoveLineUp"),
        Item("Move Line Down", "editor::MoveLineDown"),
        Separator,
        Menu(
            "Inspect Code",
            vec![
                (
                    "Inspect Current File",
                    "zenith_inspections::InspectCurrentFile",
                ),
                (
                    "Inspect Changed Files",
                    "zenith_inspections::InspectChangedFiles",
                ),
                ("Inspect Project", "zenith_inspections::InspectProject"),
                (
                    "Fix File with PHPCBF",
                    "zenith_inspections::FixFileWithPhpcbf",
                ),
                ("Problems in File", "zenith_problems::ShowFileProblems"),
                ("Project Errors", "zenith_problems::ShowProjectErrors"),
            ],
        ),
        Separator,
        Item("Send to Claude Code", SEND_TO_CLAUDE_CODE),
    ]
}

fn refactor() -> Vec<Spec> {
    use Spec::{Item, Menu};
    vec![
        Item("Refactor This…", "zenith_refactor::RefactorThis"),
        Item("Rename…", "editor::Rename"),
        Item("Change Signature…", "zenith_refactor::ChangeSignature"),
        Item("Move…", "zenith_refactor::MoveClass"),
        Item("Safe Delete…", "zenith_refactor::SafeDelete"),
        Menu(
            "Extract / Introduce",
            vec![
                ("Extract Variable…", "zenith_refactor::ExtractVariable"),
                ("Extract Method…", "zenith_refactor::ExtractMethod"),
            ],
        ),
    ]
}

pub(crate) const COMMIT_MESSAGE: &str = "git::GenerateCommitMessage";
pub(crate) const AGENT_PANEL: &str = "agent::ToggleFocus";
/// Claude Code's mention action, by name: `zenith_ide_server` is not a dependency of this crate.
pub(crate) const SEND_TO_CLAUDE_CODE: &str = "zenith_ide_server::SendToClaudeCode";
/// The actions hidden while AI is disabled.
const AI_ONLY: [&str; 3] = [COMMIT_MESSAGE, AGENT_PANEL, SEND_TO_CLAUDE_CODE];

fn git() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Item("Commit…", "git::Commit"),
        Item("Amend Commit", "git::Amend"),
        Item("Push…", "git::Push"),
        Item("Force Push", "git::ForcePush"),
        Item("Pull", "git::Pull"),
        Item("Fetch", "git::Fetch"),
        Separator,
        Menu(
            "Branches",
            vec![
                ("Branches…", "git::Branch"),
                ("Switch Branch…", "git::Switch"),
                ("Compare with Default Branch", "git::DiffBranch"),
                ("Create Pull Request", "git::CreatePullRequest"),
            ],
        ),
        Separator,
        Menu(
            "Uncommitted Changes",
            vec![
                ("Stash Changes", "git::StashAll"),
                ("Pop Stash", "git::StashPop"),
                ("View Stashes…", "git::ViewStash"),
                ("Open Modified Files", "git::OpenModifiedFiles"),
            ],
        ),
        Menu(
            "Current File",
            vec![
                ("Annotate with Git Blame", "git::Blame"),
                ("Toggle Inline Blame", "editor::ToggleGitBlameInline"),
                ("Show History", "git::FileHistory"),
                ("Rollback…", "git::RestoreFile"),
                ("Next Change", "editor::GoToHunk"),
                ("Previous Change", "editor::GoToPreviousHunk"),
                ("Copy Permalink to Line", "editor::CopyPermalinkToLine"),
            ],
        ),
        Separator,
        Item("Initialize Repository", "git::Init"),
        Item("Clone Repository…", "git::Clone"),
        Item("Generate Commit Message", COMMIT_MESSAGE),
    ]
}

fn view() -> Vec<Spec> {
    use Spec::{Item, Separator};
    vec![
        Spec::Menu(
            "Tool Windows",
            vec![
                ("Project", "project_panel::ToggleFocus"),
                ("Debug", "debug_panel::ToggleFocus"),
                ("Problems", "zenith_problems::ToggleFocus"),
                ("Structure", "outline_panel::ToggleFocus"),
                ("Git", "git_panel::ToggleFocus"),
                ("Terminal", "terminal_panel::Toggle"),
                SEP,
                ("Agent", AGENT_PANEL),
                ("Agent Review", "zenith_agent_review::ToggleFocus"),
                ("Laravel", "zenith_laravel::ToggleLaravelPanel"),
                ("Next.js", "zenith_nextjs::ToggleNextJsPanel"),
                ("Remote Host", "zenith_deploy::ToggleFocus"),
                ("Scratches", "zenith_scratches::ToggleFocus"),
                ("TODO", "zenith_todo::ToggleFocus"),
                ("WordPress Hooks", "zenith_wordpress::ToggleWpHooksPanel"),
            ],
        ),
        Spec::Menu(
            "Appearance",
            vec![
                ("Zoom In", "zed::IncreaseBufferFontSize"),
                ("Zoom Out", "zed::DecreaseBufferFontSize"),
                ("Reset Zoom", "zed::ResetBufferFontSize"),
                ("Reset All Zoom", "zed::ResetAllZoom"),
                SEP,
                ("Centered Layout", "workspace::ToggleCenteredLayout"),
                SEP,
                ("Navigation Bar (restart)", "zenith_features::ToggleNavbar"),
                (
                    "Tool Window Bars (restart)",
                    "zenith_features::ToggleToolWindowRails",
                ),
                ("Islands (restart)", "zenith_features::ToggleIslands"),
                SEP,
                ("Minimap", "zenith_menus::ToggleMinimap"),
                (
                    "Sticky Lines in Editor",
                    "zenith_menus::ToggleStickyLinesInEditor",
                ),
                (
                    "Sticky Folders in Project",
                    "zenith_menus::ToggleStickyFoldersInProject",
                ),
                SEP,
                ("Quick Switch Theme…", "theme_selector::Toggle"),
                ("Icon Theme…", "icon_theme_selector::Toggle"),
            ],
        ),
        Separator,
        Item("Quick Documentation", "editor::Hover"),
        Item("Parameter Info", "editor::ShowSignatureHelp"),
        Separator,
        Item("Recent Files", "zenith_search::RecentFiles"),
        Item("Recent Locations", "zenith_search::RecentLocations"),
        Separator,
        Item(
            "Compare with Clipboard",
            "editor::DiffClipboardWithSelection",
        ),
        Separator,
        Spec::Menu(
            "Active Editor",
            vec![
                ("Soft-Wrap", "editor::ToggleSoftWrap"),
                ("Show Line Numbers", "editor::ToggleLineNumbers"),
                ("Show Indent Guides", "editor::ToggleIndentGuides"),
                ("Show Inlay Hints", "editor::ToggleInlayHints"),
            ],
        ),
    ]
}

fn navigate() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Item("Back", "pane::GoBack"),
        Item("Forward", "pane::GoForward"),
        Item("Last Edit Location", "editor::GoToPreviousChange"),
        Item("Next Edit Location", "editor::GoToNextChange"),
        Separator,
        Menu(
            "Bookmarks",
            vec![
                ("Toggle Bookmark", "editor::ToggleBookmark"),
                (
                    "Toggle Bookmark with Label…",
                    "editor::ToggleBookmarkWithLabel",
                ),
                ("Edit Bookmark…", "editor::EditBookmark"),
                SEP,
                ("Next Bookmark", "editor::GoToNextBookmark"),
                ("Previous Bookmark", "editor::GoToPreviousBookmark"),
                SEP,
                ("Show All Bookmarks", "editor::ViewBookmarks"),
            ],
        ),
        Separator,
        Item("Search Everywhere", "zenith_search::Toggle"),
        Item("Class…", "zenith_search::GoToClass"),
        Item("File…", "zenith_search::GoToFile"),
        Item("Symbol…", "zenith_search::GoToSymbol"),
        Item("Line/Column…", "go_to_line::Toggle"),
        Separator,
        Item("Select in Project View", "pane::RevealInProjectPanel"),
        Item(
            ui::utils::reveal_in_file_manager_label(false),
            "editor::RevealInFileManager",
        ),
        Item("Jump to Navigation Bar", "zenith::JumpToNavigationBar"),
        Separator,
        Item("Declaration or Usages", "editor::GoToDefinition"),
        Item("Declaration", "editor::GoToDeclaration"),
        Item("Implementations", "editor::GoToImplementation"),
        Item("Type Declaration", "editor::GoToTypeDefinition"),
        Separator,
        Item("File Structure", "outline::Toggle"),
        Menu(
            "Call Hierarchy",
            vec![
                ("Incoming Calls", "call_hierarchy::ShowIncomingCalls"),
                ("Outgoing Calls", "call_hierarchy::ShowOutgoingCalls"),
            ],
        ),
        Separator,
        Item("Next Highlighted Error", "editor::GoToDiagnostic"),
        Item(
            "Previous Highlighted Error",
            "editor::GoToPreviousDiagnostic",
        ),
    ]
}

fn run() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Item("Run Selected Configuration", "zenith_run::RunSelected"),
        Item("Debug Selected Configuration", "zenith_run::DebugSelected"),
        // Upstream's "Spawn Task" and "Start Debugger", claimed under PhpStorm's labels.
        Item("Run…", "task::Spawn"),
        Item("Debug…", "debugger::Start"),
        Separator,
        Item("Rerun Last", "zenith_run::RerunLast"),
        Item("Stop", "zenith_run::StopRun"),
        Separator,
        Menu(
            "Edit Configurations",
            vec![
                ("tasks.json…", "zed::OpenProjectTasks"),
                ("debug.json…", "debugger::OpenProjectDebugTasks"),
            ],
        ),
        Menu(
            "Debugging Actions",
            vec![
                ("Resume Program", "debugger::Continue"),
                ("Pause Program", "debugger::Pause"),
                SEP,
                ("Step Over", "debugger::StepOver"),
                ("Step Into", "debugger::StepInto"),
                ("Step Out", "debugger::StepOut"),
                ("Run to Cursor", "debugger::RunToCursor"),
                SEP,
                ("Evaluate Selection", "debugger::EvaluateSelectedText"),
                SEP,
                ("Restart Debug Session", "debugger::Restart"),
                ("Stop Debug Session", "debugger::Stop"),
            ],
        ),
        Menu(
            "Breakpoints",
            vec![
                ("Toggle Line Breakpoint", "editor::ToggleBreakpoint"),
                ("Enable Breakpoint", "editor::EnableBreakpoint"),
                ("Disable Breakpoint", "editor::DisableBreakpoint"),
                ("Edit Breakpoint…", "editor::EditLogBreakpoint"),
                SEP,
                ("Remove All Breakpoints", "debugger::ClearAllBreakpoints"),
                ("View Breakpoints…", "debugger::FocusBreakpointList"),
            ],
        ),
        Separator,
        Item("Run Scratch File", "zenith_scratches::RunScratch"),
        Item("Run HTTP Request", "zenith_http::RunRequest"),
        Item("Run All HTTP Requests", "zenith_http::RunAllRequests"),
    ]
}

/// The Zenith (app) menu rows that follow About. About itself is deliberately not here: the
/// extras are inserted after upstream's About row (`app_menu::ABOUT`), and a claim of
/// `zed::About` would take that row and drop them. Settings…, Settings Files ›, Extensions… and
/// Install CLI claim upstream's rows (args kept), which empties upstream's Settings › (its two
/// theme rows are claimed by View). Services, Hide, Hide Others, Show All and Quit stay upstream.
fn app() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Item("Check for Updates…", "zenith_about::CheckForUpdates"),
        Separator,
        Item("Settings…", "zed::OpenSettings"),
        Menu(
            "Settings Files",
            vec![
                ("Settings File", "zed::OpenSettingsFile"),
                ("Project Settings", "zed::OpenProjectSettings"),
                ("Project Settings File", "zed::OpenProjectSettingsFile"),
                ("Default Settings", "zed::OpenDefaultSettings"),
                SEP,
                ("Keymap", "zed::OpenKeymap"),
                ("Keymap File", "zed::OpenKeymapFile"),
                ("Default Key Bindings", "zed::OpenDefaultKeymap"),
            ],
        ),
        Separator,
        Item("Extensions…", "zed::Extensions"),
        Item("Install CLI", "cli::InstallCliBinary"),
    ]
}

/// Upstream lists this row in dev builds only; the spec row follows it (see `resolve`).
pub(crate) const INSPECTOR: &str = "dev::ToggleInspector";

/// Find Action…, Welcome Screen, Diagnostic Tools › and Licenses claim upstream's Command Palette,
/// Show Welcome, View Telemetry, View Dependency Licenses and (dev builds) GPUI Inspector rows.
/// Show Log and What's New have no upstream row. No Keyboard Shortcuts row: Keymap lives in the app menu's
/// Settings Files ›, and an action appears once (D6).
fn help() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Item("Find Action…", "command_palette::Toggle"),
        Item("Welcome Screen", "zed::ShowWelcome"),
        Item("What’s New", "zenith_about::WhatsNew"),
        Separator,
        Menu(
            "Diagnostic Tools",
            vec![
                ("View Telemetry Log", "zed::OpenTelemetryLog"),
                ("Show Log", "zed::OpenLog"),
                ("Toggle GPUI Inspector", INSPECTOR),
            ],
        ),
        Separator,
        Item("Licenses", "zed::OpenLicenses"),
    ]
}

fn file() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Menu(
            "New",
            vec![
                ("File", "workspace::NewFile"),
                ("Scratch File", "zenith_scratches::NewScratchFile"),
                ("PHP Class…", "zenith_templates::NewPhpClass"),
                ("From Template…", "zenith_templates::NewFromTemplate"),
                SEP,
                ("Window", "workspace::NewWindow"),
            ],
        ),
        Item("Open…", "workspace::Open"),
        Menu(
            "Open Recent",
            vec![("Manage Projects…", "projects::OpenRecent")],
        ),
        Item("Add Folder to Project…", "workspace::AddFolderToProject"),
        Item("Close Project", "workspace::CloseProject"),
        Separator,
        Item("Remote Development…", "projects::OpenRemote"),
        Separator,
        Menu(
            "Local History",
            vec![
                ("Show History", "zenith_local_history::ShowFileHistory"),
                (
                    "Recover Deleted Files…",
                    "zenith_local_history::RecoverDeletedFiles",
                ),
            ],
        ),
        Separator,
        Item("Save All", "workspace::SaveAll"),
        Item("Save", "workspace::Save"),
        Item("Save As…", "workspace::SaveAs"),
    ]
}

fn edit() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        Item("Undo", "editor::Undo"),
        Item("Redo", "editor::Redo"),
        Separator,
        Item("Cut", "editor::Cut"),
        Item("Copy", "editor::Copy"),
        Item("Copy and Trim", "editor::CopyAndTrim"),
        Menu(
            "Copy Path/Reference",
            vec![
                ("Absolute Path", "workspace::CopyPath"),
                ("File Name", "editor::CopyFileName"),
                ("Path From Content Root", "workspace::CopyRelativePath"),
            ],
        ),
        Item("Paste", "editor::Paste"),
        Separator,
        Menu(
            "Find",
            vec![
                ("Find…", "buffer_search::Deploy"),
                ("Replace…", "buffer_search::DeployReplace"),
                SEP,
                ("Select All Occurrences", "editor::SelectAllMatches"),
                ("Add Selection for Next Occurrence", "editor::SelectNext"),
                (
                    "Add Selection for Previous Occurrence",
                    "editor::SelectPrevious",
                ),
                ("Unselect Occurrence", "editor::UndoSelection"),
                SEP,
                ("Find in Files…", "zenith_search::FindInFiles"),
                ("Replace in Files…", "zenith_search::ReplaceInFiles"),
                SEP,
                ("Find Usages", "editor::FindAllReferences"),
                ("Show Usages", "zenith_search::ShowUsages"),
            ],
        ),
        Separator,
        Item("Select All", "editor::SelectAll"),
        Item("Extend Selection", "editor::SelectLargerSyntaxNode"),
        Item("Shrink Selection", "editor::SelectSmallerSyntaxNode"),
        Menu(
            "Multiple Carets",
            vec![
                ("Add Caret Above", "editor::AddSelectionAbove"),
                ("Add Caret Below", "editor::AddSelectionBelow"),
                (
                    "Add Carets to Ends of Selected Lines",
                    "editor::SplitSelectionIntoLines",
                ),
                SEP,
                ("Select Next Sibling", "editor::SelectNextSyntaxNode"),
                (
                    "Select Previous Sibling",
                    "editor::SelectPreviousSyntaxNode",
                ),
            ],
        ),
        Separator,
        Item("Join Lines", "editor::JoinLines"),
        Item("Fill Paragraph", "editor::Rewrap"),
        Item("Duplicate Line or Selection", "editor::DuplicateLineDown"),
        Item("Sort Lines", "editor::SortLinesCaseSensitive"),
        Item("Reverse Lines", "editor::ReverseLines"),
        Item("Toggle Case", "editor::ToggleCase"),
    ]
}

fn window() -> Vec<Spec> {
    use Spec::{Item, Menu, Separator};
    vec![
        // Upstream's Minimize and Zoom, Close Editor, splits, docks and Close Window are claimed.
        Item("Minimize", "zed::Minimize"),
        Item("Zoom", "zed::Zoom"),
        Separator,
        Menu(
            "Editor Tabs",
            vec![
                ("Select Next Tab", "pane::ActivateNextItem"),
                ("Select Previous Tab", "pane::ActivatePreviousItem"),
                SEP,
                ("Pin Tab", "pane::TogglePinTab"),
                ("Close Tab", "pane::CloseActiveItem"),
                ("Close Other Tabs", "pane::CloseOtherItems"),
                ("Close All Tabs", "pane::CloseAllItems"),
                ("Close Unmodified Tabs", "pane::CloseCleanItems"),
                ("Reopen Closed Tab", "pane::ReopenClosedItem"),
                SEP,
                ("Split Right", "pane::SplitRight"),
                ("Split Down", "pane::SplitDown"),
                ("Split Left", "pane::SplitLeft"),
                ("Split Up", "pane::SplitUp"),
                ("Unsplit All", "pane::JoinAll"),
                SEP,
                ("Maximize Editor", "workspace::ToggleEditorZoom"),
            ],
        ),
        Menu(
            "Active Tool Window",
            vec![
                ("Hide Active Tool Window", "workspace::CloseActiveDock"),
                ("Hide All Tool Windows", "workspace::ToggleAllDocks"),
                SEP,
                ("Toggle Left Dock", "workspace::ToggleLeftDock"),
                ("Toggle Right Dock", "workspace::ToggleRightDock"),
                ("Toggle Bottom Dock", "workspace::ToggleBottomDock"),
            ],
        ),
        Separator,
        Item("Next Project Window", "workspace::ActivateNextWindow"),
        Item(
            "Previous Project Window",
            "workspace::ActivatePreviousWindow",
        ),
        Item("Merge All Project Windows", "window::MergeAllWindows"),
        Separator,
        Item("Close Window", "workspace::CloseWindow"),
    ]
}

/// The eleven menus' items, in bar order. `resolve` turns an action name into an action.
pub(crate) fn build(
    mut resolve: impl FnMut(&str) -> Option<Box<dyn Action>>,
    ai_disabled: bool,
) -> Extras {
    let mut resolve = |name: &str| {
        if ai_disabled && AI_ONLY.contains(&name) {
            return None;
        }
        resolve(name)
    };
    [
        ("Zenith", app()),
        ("File", file()),
        ("Edit", edit()),
        ("View", view()),
        ("Navigate", navigate()),
        ("Code", code()),
        ("Refactor", refactor()),
        ("Run", run()),
        ("Git", git()),
        ("Window", window()),
        ("Help", help()),
    ]
    .into_iter()
    .map(|(menu, spec)| {
        let rows = entries(&spec, &mut resolve);
        (menu, rows.into_iter().map(item).collect())
    })
    .collect()
}

/// Every action name the Zenith, File, Edit, View, Navigate, Code, Refactor, Run, Git, Window and Help menus look up, plus every
/// `ALTERNATES` pair, for tests that check they exist.
pub fn bar_action_names() -> Vec<&'static str> {
    let mut names = Vec::new();
    for spec in [
        app(),
        file(),
        edit(),
        view(),
        navigate(),
        code(),
        refactor(),
        run(),
        git(),
        window(),
        help(),
    ] {
        names.extend(spec_names(spec));
    }
    // Every pair, listed in a menu or not, so a typo in one fails the name check now.
    names.extend(
        ALTERNATES
            .iter()
            .flat_map(|(zenith, twin, _)| [*zenith, *twin]),
    );
    names
}

/// `build` with real actions and the live `disable_ai` setting.
pub(crate) fn resolve(cx: &App) -> Extras {
    let ai_disabled = DisableAiSettings::get_global(cx).disable_ai;
    let dev = ReleaseChannel::try_global(cx) == Some(ReleaseChannel::Dev);
    build(
        |name| {
            if name == INSPECTOR && !dev {
                return None;
            }
            live_action(name, cx)
        },
        ai_disabled,
    )
}

pub(crate) fn action(label: &'static str, action: Box<dyn Action>) -> MenuItem {
    MenuItem::Action {
        name: label.into(),
        action,
        os_action: None,
        checked: false,
        disabled: false,
    }
}

pub(crate) fn item(entry: Entry<Box<dyn Action>>) -> MenuItem {
    match entry {
        Entry::Separator => MenuItem::separator(),
        Entry::Item(label, resolved) => action(label, resolved),
        Entry::Menu(label, items) => MenuItem::submenu(Menu::new(label).items(
            items.into_iter().map(|row| match row {
                Sub::Item(label, resolved) => action(label, resolved),
                Sub::Separator => MenuItem::separator(),
            }),
        )),
    }
}

/// Sets the check mark of every action in `items` (submenus included) named in `marks`.
pub(crate) fn check(items: &mut [MenuItem], marks: &[(&str, bool)]) {
    for item in items {
        match item {
            MenuItem::Action {
                action, checked, ..
            } => {
                if let Some((_, on)) = marks.iter().find(|(name, _)| *name == action.name()) {
                    *checked = *on;
                }
            }
            MenuItem::Submenu(menu) => check(&mut menu.items, marks),
            _ => {}
        }
    }
}

/// Greys every action in `items` (submenus included) named in `names`; a name ending in `*` is a
/// prefix (`zenith_search::*`). The Linux and Windows in-window menu shows only this flag, so a
/// row with no handler would look live there (macOS greys such rows itself).
pub(crate) fn disable(items: &mut [MenuItem], names: &[&str]) {
    for item in items {
        match item {
            MenuItem::Action {
                action, disabled, ..
            } => {
                let name = action.name();
                if names.iter().any(|pattern| match pattern.strip_suffix('*') {
                    Some(prefix) => name.starts_with(prefix),
                    None => *pattern == name,
                }) {
                    *disabled = true;
                }
            }
            MenuItem::Submenu(menu) => disable(&mut menu.items, names),
            _ => {}
        }
    }
}

/// Greys the rows whose feature registered no handler: Search Everywhere's `zenith_search::*`
/// while search is off, and Jump to Navigation Bar unless the navbar was on at startup.
pub(crate) fn gate(items: &mut [MenuItem], search: bool, navbar_at_startup: bool) {
    if !search {
        disable(items, &["zenith_search::*"]);
    }
    if !navbar_at_startup {
        disable(items, &["zenith::JumpToNavigationBar"]);
    }
}
