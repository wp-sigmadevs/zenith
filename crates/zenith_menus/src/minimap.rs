//! View → Minimap: shows or hides the minimap in every editor, saved as `minimap.show` in the
//! user settings. The editor's own ⋮ menu toggles it for one editor only.

use editor::{EditorSettings, ShowMinimap};
use gpui::{App, MenuItem, actions};
use settings::Settings as _;

actions!(
    zenith_menus,
    [
        /// Shows or hides the minimap in every editor (the `minimap.show` setting).
        ToggleMinimap
    ]
);

pub(crate) fn init(cx: &mut App) {
    cx.on_action(|_: &ToggleMinimap, cx| {
        let show = next_show(is_shown(cx));
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |content, _| {
            content.editor.minimap.get_or_insert_default().show = Some(show);
        });
    });
}

pub(crate) fn is_shown(cx: &App) -> bool {
    EditorSettings::get_global(cx).minimap.minimap_enabled()
}

/// "auto" counts as shown, so the first toggle hides it.
pub(crate) fn next_show(shown: bool) -> ShowMinimap {
    if shown {
        ShowMinimap::Never
    } else {
        ShowMinimap::Always
    }
}

pub(crate) fn menu_item(cx: &App) -> MenuItem {
    crate::bar_items::action("Minimap", Box::new(ToggleMinimap)).checked(is_shown(cx))
}
