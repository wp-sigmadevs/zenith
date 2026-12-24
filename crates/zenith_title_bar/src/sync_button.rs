//! The Settings Sync button in the title bar (plan UI-56 item 3, 2026-12-21).
//!
//! `zenith_settings_sync` is an optional feature this crate must not depend on. The umbrella
//! installs a function that says what to draw ([`set_sync_source`]); it is called while the title
//! bar renders, so gpui repaints the bar when the sync status the function reads changes. The
//! click sends the action named [`SYNC_OPEN_ACTION`], found by name as the search button's is.
use gpui::{AnyElement, App, Global, IntoElement as _};
use settings::Settings as _;
use ui::{ButtonLike, Tooltip, prelude::*};
use zenith_ui::StatusIcon;

use crate::{BUTTON_ICON, ZenithTitleBarSettings, dispatch};

/// What the button shows now; `None` draws no button (no sync session in this build).
pub type SyncSource = fn(&App) -> Option<StatusIcon>;

/// The action a click sends: it opens the Settings Sync dialog.
pub const SYNC_OPEN_ACTION: &str = "zenith_settings_sync::Open";

const OPEN_HINT: &str = "Click to open Settings Sync";

struct SyncSourceGlobal(SyncSource);

impl Global for SyncSourceGlobal {}

/// Installs the source. Without one the title bar has no sync button.
pub fn set_sync_source(source: SyncSource, cx: &mut App) {
    cx.set_global(SyncSourceGlobal(source));
}

/// The button, or `None` with Zenith's title bar off, no source, no session or no `Open` action.
pub(crate) fn sync_button(cx: &App) -> Option<AnyElement> {
    if !ZenithTitleBarSettings::get_global(cx).enabled {
        return None;
    }
    button_for(SYNC_OPEN_ACTION, cx)
}

/// The button whose click sends the action `name`; `None` when no action has that name.
pub(crate) fn button_for(name: &str, cx: &App) -> Option<AnyElement> {
    let source = cx.try_global::<SyncSourceGlobal>()?.0;
    let status = source(cx)?;
    let action = cx.build_action(name, None).ok()?;
    let label = status.label.clone();
    Some(
        div()
            .debug_selector(|| "zenith-title-sync".into())
            .child(
                ButtonLike::new("zenith-title-sync")
                    // The one style ButtonLike gives a focus border (`border_focused`); the border
                    // is transparent until the button is focused with the keyboard. It is inside
                    // the 24 px (`width`), like the gear's box, so the two line up.
                    .style(ButtonStyle::OutlinedCustom(
                        cx.theme().colors().border_transparent,
                    ))
                    .width(px(24.))
                    .tab_index(0isize)
                    .aria_label(label.clone())
                    .aria_description(OPEN_HINT)
                    .child(status.render(BUTTON_ICON))
                    .tooltip(move |_, cx| Tooltip::with_meta(label.clone(), None, OPEN_HINT, cx))
                    .on_click(dispatch(action)),
            )
            .into_any_element(),
    )
}
