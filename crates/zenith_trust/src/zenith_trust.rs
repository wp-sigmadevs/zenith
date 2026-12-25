//! The trust dialog (board 14): draws `workspace::security_modal::SecurityModal` with the
//! Zenith kit. The modal's state and every trust decision stay in `workspace`; this crate
//! only reads it and calls `zenith_trust` / `zenith_stay`.
mod banner;
mod git_banner;
#[cfg(all(test, target_os = "macos"))]
mod git_banner_tests;
mod modal;
#[cfg(test)]
mod restricted_tests;
mod run_gate;
#[cfg(test)]
mod run_gate_tests;
mod status;

pub use git_banner::{needs_approval, show_git_error};
pub use status::RestrictedStatus;

pub fn init(cx: &mut gpui::App) {
    cx.set_global(workspace::security_modal::SecurityModalRenderer(
        modal::render,
    ));
    run_gate::init(cx);
    banner::init(cx);
    git_banner::init(cx);
    status::init(cx);
}
