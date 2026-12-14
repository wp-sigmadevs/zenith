//! UI-07b B6: the shortcut a menu bar row shows must be one that runs that row's action.
//!
//! macOS draws a row's shortcut from the keymap, choosing a binding the way
//! `gpui_macos::platform` does (the first one whose context matches Workspace > Pane > Editor,
//! else the first one of any context). This loads the real bar and the real keymaps and sends
//! each shown shortcut down the same path a keypress takes, so a binding that shadows another
//! shows up here.

use super::{DEFAULT_KEYMAP_PATH, app_menus};
use gpui::{Action, App, KeyContext, Keymap, Menu, MenuItem, TestAppContext};
use itertools::Itertools as _;
use settings::{KeybindSource, KeymapFile};
use std::collections::BTreeSet;

/// Why a row's shown shortcut does not run its action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// The shown binding's context does not match Workspace > Pane > Editor; macOS shows it
    /// anyway (no binding matched, so it takes the first). Needs the `gpui_macos` fallback (Q5).
    OtherContext,
    /// The shown binding matches, but a higher-precedence binding for the same keys wins.
    Shadowed,
}

/// `(scenario, row, keys)` the bar shows although the keys run another action in an editor.
/// Plan UI-07b Q5. The test fails when a row leaves this list (fixed) or joins it (new), so the
/// list can only shrink on purpose.
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "macOS default",
        "Zenith > Settings Files > Keymap File",
        "cmd-e",
    ), // OtherContext: runs zenith_search::RecentFiles
    ("macOS default", "File > New > Window", "cmd-shift-n"), // Shadowed: runs zenith_scratches::NewScratchFile
    ("macOS default", "File > Open…", "cmd-o"), // Shadowed: runs zenith_search::GoToClass
    (
        "macOS default",
        "File > Open Recent > Manage Projects…",
        "alt-cmd-o",
    ), // Shadowed: runs zenith_search::GoToSymbol
    (
        "macOS default",
        "File > Add Folder to Project…",
        "cmd-shift-a",
    ), // OtherContext: runs zenith_search::FindAction
    (
        "macOS default",
        "Edit > Copy Path/Reference > Path From Content Root",
        "alt-cmd-shift-c",
    ), // OtherContext: runs (nothing)
    (
        "macOS default",
        "View > Tool Windows > Project",
        "cmd-shift-e",
    ), // Shadowed: runs zenith_search::RecentLocations
    (
        "macOS default",
        "Navigate > Select in Project View",
        "cmd-shift-e",
    ), // OtherContext: runs zenith_search::RecentLocations
    ("macOS default", "Navigate > File Structure", "cmd-shift-o"), // OtherContext: runs zenith_search::GoToFile
    ("macOS default", "Code > Reformat Code", "cmd-shift-i"), // Shadowed: runs assistant::InlineAssist
    ("macOS default", "Run > Run…", "cmd-shift-r"), // Shadowed: runs zenith_search::ReplaceInFiles
    (
        "macOS default",
        "Run > Debugging Actions > Resume Program",
        "f5",
    ), // OtherContext: runs debugger::Rerun
    (
        "macOS default",
        "Run > Debugging Actions > Pause Program",
        "f6",
    ), // OtherContext: runs workspace::FocusNextPart
    ("macOS default", "Run > Debugging Actions > Step Over", "f7"), // OtherContext: runs (nothing)
    (
        "macOS default",
        "Run > Debugging Actions > Step Into",
        "f11",
    ), // OtherContext: runs (nothing)
    (
        "macOS default",
        "Run > Debugging Actions > Step Out",
        "shift-f11",
    ), // OtherContext: runs (nothing)
    (
        "macOS default",
        "Run > Debugging Actions > Stop Debug Session",
        "shift-f5",
    ), // OtherContext: runs (nothing)
    ("macOS default", "Run > Run Scratch File", "ctrl-r"), // OtherContext: runs projects::OpenRecent
    ("macOS default", "Run > Run HTTP Request", "ctrl-enter"), // OtherContext: runs assistant::InlineAssist
    (
        "macOS default",
        "Tools > AI > Revert Agent Turn",
        "alt-shift-r",
    ), // OtherContext: runs (nothing)
    ("macOS default", "Tools > Laravel > Show Routes", "left"), // OtherContext: runs editor::MoveLeft
    ("macOS default", "Tools > Laravel > Show Views", "right"), // OtherContext: runs editor::MoveRight
    (
        "macOS default",
        "Tools > HTTP Client > Run Request",
        "ctrl-enter",
    ), // OtherContext: runs assistant::InlineAssist
    ("macOS default", "Git > Commit…", "cmd-enter"), // OtherContext: runs editor::NewlineBelow
    ("macOS default", "Git > Amend Commit", "cmd-shift-enter"), // OtherContext: runs editor::NewlineAbove
    ("macOS default", "Git > Push…", "ctrl-g up"),              // OtherContext: runs (nothing)
    ("macOS default", "Git > Force Push", "ctrl-g shift-up"),   // OtherContext: runs (nothing)
    ("macOS default", "Git > Pull", "ctrl-g down"),             // OtherContext: runs (nothing)
    ("macOS default", "Git > Fetch", "ctrl-g ctrl-g"),          // OtherContext: runs (nothing)
    (
        "macOS default",
        "Git > Current File > Rollback…",
        "backspace",
    ), // OtherContext: runs editor::Backspace
    ("macOS default", "Git > Generate Commit Message", "alt-tab"), // OtherContext: runs editor::ShowEditPrediction
    (
        "macOS default",
        "Window > Editor Tabs > Select Next Tab",
        "alt-cmd-right",
    ), // Shadowed: runs pane::GoForward
    (
        "macOS default",
        "Window > Editor Tabs > Select Previous Tab",
        "alt-cmd-left",
    ), // Shadowed: runs pane::GoBack
    (
        "macOS default",
        "Window > Active Tool Window > Hide All Tool Windows",
        "alt-cmd-y",
    ), // Shadowed: runs git::ToggleStaged
    (
        "JetBrains",
        "Zenith > Settings Files > Keymap File",
        "cmd-e",
    ), // OtherContext: runs zenith_search::RecentFiles
    ("JetBrains", "File > New > File", "cmd-n"), // Shadowed: runs project_symbols::Toggle
    ("JetBrains", "File > New > Window", "cmd-shift-n"), // Shadowed: runs zenith_scratches::NewScratchFile
    (
        "JetBrains",
        "File > Open Recent > Manage Projects…",
        "alt-cmd-o",
    ), // Shadowed: runs zenith_search::GoToSymbol
    ("JetBrains", "File > Add Folder to Project…", "cmd-shift-a"), // OtherContext: runs zenith_search::FindAction
    (
        "JetBrains",
        "Edit > Copy Path/Reference > Path From Content Root",
        "alt-cmd-shift-c",
    ), // OtherContext: runs (nothing)
    (
        "JetBrains",
        "Edit > Find > Add Selection for Next Occurrence",
        "cmd-d",
    ), // Shadowed: runs editor::DuplicateSelection
    (
        "JetBrains",
        "Edit > Duplicate Line or Selection",
        "alt-shift-down",
    ), // Shadowed: runs editor::MoveLineDown
    ("JetBrains", "View > Tool Windows > Project", "cmd-shift-e"), // Shadowed: runs zenith_search::RecentLocations
    ("JetBrains", "View > Tool Windows > Problems", "cmd-6"), // Shadowed: runs diagnostics::Deploy
    (
        "JetBrains",
        "View > Tool Windows > Structure",
        "cmd-shift-b",
    ), // Shadowed: runs editor::GoToTypeDefinition
    ("JetBrains", "View > Tool Windows > Git", "ctrl-shift-g"), // Shadowed: runs editor::UndoSelection
    ("JetBrains", "View > Appearance > Zoom Out", "cmd--"),     // Shadowed: runs editor::Fold
    ("JetBrains", "View > Appearance > Reset Zoom", "cmd-0"), // Shadowed: runs git_panel::ToggleFocus
    (
        "JetBrains",
        "Navigate > Select in Project View",
        "cmd-shift-e",
    ), // OtherContext: runs zenith_search::RecentLocations
    ("JetBrains", "Navigate > Type Declaration", "cmd-f12"),  // Shadowed: runs outline::Toggle
    ("JetBrains", "Navigate > File Structure", "cmd-shift-o"), // OtherContext: runs zenith_search::GoToFile
    ("JetBrains", "Navigate > Next Highlighted Error", "f8"), // Shadowed: runs debugger::StepOver; handled only inside the debug panel (debugger_ui.rs:188-206), so outside it the key falls through to the editor binding
    (
        "JetBrains",
        "Navigate > Previous Highlighted Error",
        "shift-f8",
    ), // Shadowed: runs debugger::StepOut; handled only inside the debug panel (debugger_ui.rs:188-206), so outside it the key falls through to the editor binding
    ("JetBrains", "Code > Comment with Line Comment", "cmd-/"), // Shadowed: runs editor::ToggleComments
    ("JetBrains", "Code > Reformat Code", "cmd-shift-i"), // Shadowed: runs assistant::InlineAssist
    ("JetBrains", "Code > Move Line Up", "alt-up"), // Shadowed: runs editor::SelectLargerSyntaxNode
    ("JetBrains", "Code > Move Line Down", "alt-down"), // Shadowed: runs editor::SelectSmallerSyntaxNode
    ("JetBrains", "Refactor > Rename…", "f2"),          // Shadowed: runs editor::GoToDiagnostic
    ("JetBrains", "Run > Run…", "cmd-shift-r"), // Shadowed: runs zenith_search::ReplaceInFiles
    (
        "JetBrains",
        "Run > Breakpoints > Toggle Line Breakpoint",
        "f9",
    ), // Shadowed: runs debugger::Continue; handled only inside the debug panel (debugger_ui.rs:188-206), so outside it the key falls through to the editor binding
    (
        "JetBrains",
        "Run > Breakpoints > Edit Breakpoint…",
        "shift-f9",
    ), // Shadowed: runs debugger::Start Real: workspace handler (debugger_ui.rs:125) opens the start modal
    ("JetBrains", "Run > Run Scratch File", "ctrl-r"), // OtherContext: runs projects::OpenRecent
    ("JetBrains", "Run > Run HTTP Request", "ctrl-enter"), // OtherContext: runs assistant::InlineAssist
    ("JetBrains", "Tools > AI > Revert Agent Turn", "alt-shift-r"), // OtherContext: runs (nothing)
    ("JetBrains", "Tools > Laravel > Show Routes", "left"), // OtherContext: runs editor::MoveLeft
    ("JetBrains", "Tools > Laravel > Show Views", "right"), // OtherContext: runs editor::MoveRight
    (
        "JetBrains",
        "Tools > HTTP Client > Run Request",
        "ctrl-enter",
    ), // OtherContext: runs assistant::InlineAssist
    ("JetBrains", "Git > Commit…", "cmd-enter"), // OtherContext: runs editor::NewlineBelow
    ("JetBrains", "Git > Amend Commit", "cmd-shift-enter"), // OtherContext: runs editor::NewlineAbove
    ("JetBrains", "Git > Force Push", "ctrl-g shift-up"),   // OtherContext: runs (nothing)
    ("JetBrains", "Git > Pull", "ctrl-g down"),             // OtherContext: runs (nothing)
    ("JetBrains", "Git > Fetch", "ctrl-g ctrl-g"),          // OtherContext: runs (nothing)
    ("JetBrains", "Git > Current File > Rollback…", "backspace"), // OtherContext: runs editor::Backspace
    ("JetBrains", "Git > Generate Commit Message", "alt-tab"), // OtherContext: runs editor::ShowEditPrediction
    (
        "JetBrains",
        "Window > Editor Tabs > Select Next Tab",
        "alt-cmd-right",
    ), // Shadowed: runs pane::GoForward
    (
        "JetBrains",
        "Window > Editor Tabs > Select Previous Tab",
        "alt-cmd-left",
    ), // Shadowed: runs pane::GoBack
    ("JetBrains", "Window > Editor Tabs > Split Right", "cmd-\\"), // Shadowed: runs assistant::InlineAssist
    (
        "JetBrains",
        "Window > Active Tool Window > Hide All Tool Windows",
        "alt-cmd-y",
    ), // Shadowed: runs git::ToggleStaged
    (
        "JetBrains",
        "Window > Active Tool Window > Toggle Left Dock",
        "cmd-b",
    ), // Shadowed: runs editor::GoToDefinition
    (
        "JetBrains",
        "Window > Active Tool Window > Toggle Right Dock",
        "alt-cmd-b",
    ), // Shadowed: runs editor::GoToImplementation
    (
        "JetBrains",
        "Window > Active Tool Window > Toggle Bottom Dock",
        "cmd-j",
    ), // Shadowed: runs editor::Hover
];

/// Rows that must show a shortcut in every scenario.
const MUST_HAVE_GLYPH: &[&str] = &[
    "editor::ToggleBookmark",
    "editor::ToggleBookmarkWithLabel",
    "editor::ViewBookmarks",
    "zenith_run::RunSelected",
    "zenith_run::DebugSelected",
    "zenith_run::StopRun",
    "zenith_run::RerunLast",
];

const SCENARIOS: &[(&str, Option<&str>)] = &[
    ("macOS default", None),
    ("JetBrains", Some("keymaps/macos/jetbrains.json")),
];

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        client::init(&app_state.client, cx);
        workspace::init(app_state, cx);
        onboarding::init(cx);
        cx.set_global(zed_actions::zenith_search::Active);
    });
}

/// The keymap the app builds in `load_default_keymap`, with `base` as the base keymap.
fn keymap(base: Option<&str>, cx: &App) -> Keymap {
    let mut bindings =
        KeymapFile::load_asset(DEFAULT_KEYMAP_PATH, Some(KeybindSource::Default), cx)
            .expect("default keymap");
    if let Some(base) = base {
        bindings.extend(
            KeymapFile::load_asset(base, Some(KeybindSource::Base), cx).expect("base keymap"),
        );
    }
    for (path, source) in [
        (settings::ZENITH_KEYMAP_PATH, KeybindSource::Default),
        (
            settings::SPECIFIC_OVERRIDES_KEYMAP_PATH,
            KeybindSource::Default,
        ),
    ] {
        bindings.extend(KeymapFile::load_asset(path, Some(source), cx).expect("keymap"));
    }
    Keymap::new(bindings)
}

fn rows(menus: &[Menu]) -> Vec<(String, Box<dyn Action>)> {
    fn walk(items: &[MenuItem], path: &str, out: &mut Vec<(String, Box<dyn Action>)>) {
        for item in items {
            match item {
                MenuItem::Action { name, action, .. } => {
                    out.push((format!("{path} > {name}"), action.boxed_clone()))
                }
                MenuItem::Submenu(menu) => {
                    walk(&menu.items, &format!("{path} > {}", menu.name), out)
                }
                MenuItem::Separator | MenuItem::SystemMenu(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    for menu in menus {
        walk(&menu.items, &menu.name, &mut out);
    }
    out
}

/// The context macOS evaluates a row's binding against: one context holding all three names.
fn glyph_context() -> KeyContext {
    let os = gpui::OperatingSystem::Mac;
    let mut workspace = KeyContext::new_with_defaults(os);
    workspace.add("Workspace");
    let mut pane = KeyContext::new_with_defaults(os);
    pane.add("Pane");
    let mut editor = KeyContext::new_with_defaults(os);
    editor.add("Editor");
    pane.extend(&editor);
    workspace.extend(&pane);
    workspace
}

/// What a keypress sees with the cursor in a full editor: Workspace > Pane > Editor.
fn dispatch_stack() -> Vec<KeyContext> {
    let os = gpui::OperatingSystem::Mac;
    let mut workspace = KeyContext::new_with_defaults(os);
    workspace.add("Workspace");
    let mut pane = KeyContext::new_with_defaults(os);
    pane.add("Pane");
    let mut editor = KeyContext::new_with_defaults(os);
    editor.add("Editor");
    editor.set("mode", "full");
    vec![workspace, pane, editor]
}

/// Rows whose shown shortcut dispatches to a different action: `(row, keys, runs, kind)`.
fn shadowed(menus: &[Menu], keymap: &Keymap) -> Vec<(String, String, String, Kind)> {
    let glyph = glyph_context();
    let stack = dispatch_stack();
    let mut bad = Vec::new();
    for (label, action) in rows(menus) {
        let matches = |binding: &&gpui::KeyBinding| {
            binding
                .predicate()
                .is_none_or(|predicate| predicate.eval(std::slice::from_ref(&glyph)))
        };
        let Some(binding) = keymap
            .bindings_for_action(action.as_ref())
            .find_or_first(|binding| matches(&binding))
        else {
            continue;
        };
        let kind = if matches(&binding) {
            Kind::Shadowed
        } else {
            Kind::OtherContext
        };
        let keys = binding.keystrokes().to_vec();
        let (hit, _) = keymap.bindings_for_input(&keys, &stack);
        let shown = keys
            .iter()
            .map(|key| key.inner().unparse(gpui::OperatingSystem::Mac))
            .join(" ");
        match hit.first() {
            Some(first) if first.action().partial_eq(action.as_ref()) => {}
            Some(first) => bad.push((label, shown, first.action().name().to_string(), kind)),
            None => bad.push((label, shown, "(nothing)".to_string(), kind)),
        }
    }
    bad
}

fn bar(cx: &mut App) -> Vec<Menu> {
    zenith::app_menus(app_menus, cx)
}

#[gpui::test]
fn bar_shortcuts_run_the_action_they_sit_beside(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        let menus = bar(cx);
        let mut found = BTreeSet::new();
        for (scenario, base) in SCENARIOS {
            let keymap = keymap(*base, cx);
            for (label, keys, runs, kind) in shadowed(&menus, &keymap) {
                eprintln!("GLYPH|{scenario}|{kind:?}|{label}|{keys}|{runs}");
                found.insert((scenario.to_string(), label, keys));
            }
        }
        let known: BTreeSet<_> = KNOWN
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        let new: Vec<_> = found.difference(&known).collect();
        assert!(
            new.is_empty(),
            "a shown shortcut runs another action (scenario, row, keys): {new:#?}"
        );
        let fixed: Vec<_> = known.difference(&found).collect();
        assert!(
            fixed.is_empty(),
            "no longer wrong, drop from KNOWN: {fixed:#?}"
        );
    });
}

#[gpui::test]
fn bookmark_and_run_rows_show_a_shortcut(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        for (scenario, base) in SCENARIOS {
            let keymap = keymap(*base, cx);
            let unbound: Vec<_> = MUST_HAVE_GLYPH
                .iter()
                .filter(|name| {
                    cx.build_action(name, None).map_or(true, |action| {
                        keymap.bindings_for_action(action.as_ref()).next().is_none()
                    })
                })
                .collect();
            assert!(unbound.is_empty(), "{scenario}: no binding for {unbound:?}");
        }
    });
}

#[gpui::test]
fn replace_row_shows_the_replace_shortcut_under_jetbrains(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        let menus = bar(cx);
        let keymap = keymap(Some("keymaps/macos/jetbrains.json"), cx);
        let shown = rows(&menus)
            .iter()
            .find(|(label, _)| label.ends_with("> Replace…"))
            .is_some_and(|(_, action)| {
                keymap.bindings_for_action(action.as_ref()).next().is_some()
            });
        assert!(
            shown,
            "Edit > Find > Replace… has no shortcut under JetBrains"
        );
    });
}
