//! The trust dialog (board 14): draws `workspace::security_modal::SecurityModal` with the
//! Zenith kit. The modal's state and every trust decision stay in `workspace`; this crate
//! only reads it and calls `zenith_trust` / `zenith_stay`.
mod banner;
mod modal;
#[cfg(test)]
mod restricted_tests;
mod run_gate;
#[cfg(test)]
mod run_gate_tests;
mod status;

pub use status::RestrictedStatus;

pub fn init(cx: &mut gpui::App) {
    cx.set_global(workspace::security_modal::SecurityModalRenderer(
        modal::render,
    ));
    run_gate::init(cx);
    banner::init(cx);
    status::init(cx);
}
