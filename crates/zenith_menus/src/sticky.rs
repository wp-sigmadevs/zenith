//! View → Sticky Lines in Editor / Sticky Folders in Project: two separate switches, saved as
//! `sticky_scroll.enabled` and `project_panel.sticky_scroll` in the user settings. Built like
//! the Minimap item.

use editor::EditorSettings;
use gpui::{App, MenuItem, actions};
use settings::{Settings as _, SettingsStore};

actions!(
    zenith_menus,
    [
        /// Shows or hides the scope lines stuck to the top of every editor (the `sticky_scroll.enabled` setting).
        ToggleStickyLinesInEditor,
        /// Shows or hides the parent folders stuck to the top of the Project panel (the `project_panel.sticky_scroll` setting).
        ToggleStickyFoldersInProject
    ]
);

pub(crate) fn init(cx: &mut App) {
    cx.on_action(|_: &ToggleStickyLinesInEditor, cx| {
        let on = !editor_on(cx);
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |content, _| {
            content.editor.sticky_scroll.get_or_insert_default().enabled = Some(on);
        });
    });
    cx.on_action(|_: &ToggleStickyFoldersInProject, cx| {
        let on = !project_on(cx);
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |content, _| {
            content.project_panel.get_or_insert_default().sticky_scroll = Some(on);
        });
    });
}

pub(crate) fn editor_on(cx: &App) -> bool {
    EditorSettings::get_global(cx).sticky_scroll.enabled
}

/// Read from the merged settings: the Project panel's own settings type lives in a crate
/// this one does not depend on.
pub(crate) fn project_on(cx: &App) -> bool {
    cx.global::<SettingsStore>()
        .merged_settings()
        .project_panel
        .as_ref()
        .and_then(|panel| panel.sticky_scroll)
        .unwrap_or(true)
}

pub(crate) fn menu_items(cx: &App) -> Vec<MenuItem> {
    vec![
        crate::bar_items::action(
            "Sticky Lines in Editor",
            Box::new(ToggleStickyLinesInEditor),
        )
        .checked(editor_on(cx)),
        crate::bar_items::action(
            "Sticky Folders in Project",
            Box::new(ToggleStickyFoldersInProject),
        )
        .checked(project_on(cx)),
    ]
}
