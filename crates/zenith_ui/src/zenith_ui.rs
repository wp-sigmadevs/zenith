//! Zenith's design tokens (UI-00) and shared UI kit (UI-01).
//! Colours with a theme key come from `cx.theme()`; this crate holds the rest.
pub mod avatar;
pub mod badge;
pub mod button;
pub mod choice;
pub mod empty_editor;
pub mod field;
pub mod focus;
pub mod keycaps;
pub mod logo;
pub mod motion;
pub mod progress;
pub mod status_icon;
pub mod surface;
pub mod tokens;
pub mod tool_list;
pub mod tool_window;
pub mod tooltip;

#[cfg(all(test, target_os = "macos"))]
mod font_fallback_tests;
#[cfg(test)]
mod mask_font_tests;
#[cfg(test)]
mod shared_look_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod theme_tests;

pub use badge::{Badge, Count, Pill, StatusDot, Tone, badge_ink};
pub use button::{ZButton, ZButtonVariant};
pub use choice::{Segmented, ToolSwitch, ZCheckbox, ZRadio, ZTab};
pub use empty_editor::{EmptyEditor, HintRow};
pub use field::{InlineMessage, Select, TextField, field};
pub use focus::{
    DIALOG_CONTEXT, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt, move_focus,
};
pub use keycaps::{KeyCap, KeyCaps};
pub use logo::LogoMark;
pub use progress::{Progress, Skeleton, Spinner, tool_skeleton};
pub use status_icon::StatusIcon;
pub use surface::{
    AlertColors, AlertDialog, DialogFrame, EmptyState, ToastCard, ZBanner, alert_colors,
    alert_icon, dialog_surface,
};
pub use tool_list::{ToolFooter, tool_chevron, tool_columns, tool_row, tool_row_muted};
pub use tool_window::{ToolWindowHeader, ToolWindowTab, ToolWindowTabs};
pub use tooltip::{ZTooltip, visible_text};

/// Called from `zenith::init`. `zed.rs` unwraps `zenith.json`, which binds this
/// crate's actions; these global fallbacks keep the crate linked so the actions exist.
/// They pass the key on: where nothing handles the action, the next binding still runs.
pub fn init(cx: &mut gpui::App) {
    cx.on_action(|_: &FocusNextControl, cx| cx.propagate());
    cx.on_action(|_: &FocusPreviousControl, cx| cx.propagate());
    cx.on_action(|_: &FocusFilter, cx| cx.propagate());
}
