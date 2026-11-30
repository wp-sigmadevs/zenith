//! Zenith's design tokens (UI-00) and shared UI kit (UI-01).
//! Colours with a theme key come from `cx.theme()`; this crate holds the rest.
pub mod button;
pub mod focus;
pub mod keycaps;
pub mod motion;
pub mod tokens;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod theme_tests;

pub use button::{ZButton, ZButtonVariant};
pub use focus::{
    DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, FocusRingExt, move_focus,
};
pub use keycaps::{KeyCap, KeyCaps};

/// Called from `zenith::init`. `zed.rs` unwraps `zenith.json`, which binds this
/// crate's actions; these global fallbacks keep the crate linked so the actions exist.
pub fn init(cx: &mut gpui::App) {
    cx.on_action(|_: &FocusNextControl, _| {});
    cx.on_action(|_: &FocusPreviousControl, _| {});
}
