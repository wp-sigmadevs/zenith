//! The top of the Settings Sync dialog while sync is off or signed out (plan UI-56 item 4, 4a):
//! the hero (a GitHub tile, the heading and a subtitle), the three rows that say what sync does,
//! and the signed-out banner that replaces the status row in the sign-in state.
use gpui::{FontWeight, Role, Window};
use ui::prelude::*;
use zenith_ui::{FocusRingExt as _, Tone, ZBanner, tokens};

use super::{OFF_HINT, SettingsSyncModal, paragraph};
use crate::{NeedsYou, Status};

pub(super) const TITLE: &str = "Sync your settings with GitHub";
pub(super) const SUBTITLE: &str = "Same editor on every Mac.";
/// What sync does, one row each: a decorative icon and the words.
pub(super) const ROWS: [(IconName, &str); 3] = [
    (IconName::Lock, "Encrypted with your passphrase first"),
    (
        IconName::Eye,
        "Kept in a secret gist: unlisted, not private",
    ),
    (
        IconName::FileCode,
        "Zenith only touches the gist it creates",
    ),
];
pub(super) const SIGNED_OUT: &str = "Sync is on but signed out. Sign in to keep syncing.";

/// The tile's side and the mark's side, in pixels (the mark is the GitHub outline, drawn in the
/// text colour).
const TILE: f32 = 44.;
const MARK: f32 = 32.;

/// The status asks for a sign-in and no account is known: the banner says it, the status row
/// would only repeat the button.
pub(super) fn is_signed_out(status: &Status, account: Option<&str>) -> bool {
    account.is_none()
        && matches!(
            status,
            Status::NeedsYou(NeedsYou::SignIn | NeedsYou::SignInAgain)
        )
}

/// The GitHub mark in a tile. The tile sits on the field background; the mark is an outline, so
/// "full colour" is the default text colour.
pub(super) fn github_tile(window: &Window, cx: &App) -> impl IntoElement {
    // The mark is exactly `MARK` px whatever the window's rem size is.
    let mark = rems(MARK / f32::from(window.rem_size()));
    h_flex()
        .debug_selector(|| "zenith-settings-sync-tile".into())
        .flex_none()
        .justify_center()
        .size(px(TILE))
        .rounded(tokens::R_ISLAND)
        .bg(tokens::bg_field(cx))
        .child(
            div()
                .debug_selector(|| "zenith-settings-sync-mark".into())
                .child(
                    Icon::new(IconName::Github)
                        .size(IconSize::Custom(mark))
                        .color(Color::Default),
                ),
        )
}

/// The hero and the three rows, in the container the dialog's body text has always had. While
/// sync is off the hint that says what the button does closes it.
pub(super) fn hero(off: bool, window: &Window, cx: &App) -> impl IntoElement {
    let colors = cx.theme().colors();
    let (text, muted) = (colors.text, colors.text_muted);
    v_flex()
        .debug_selector(|| "zenith-settings-sync-body".into())
        .id("zenith-settings-sync-body")
        .gap(px(14.))
        .child(
            h_flex()
                .debug_selector(|| "zenith-settings-sync-header".into())
                .gap(px(14.))
                .child(github_tile(window, cx))
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .gap(px(2.))
                        .child(
                            div()
                                .debug_selector(|| "zenith-settings-sync-title".into())
                                .id("zenith-settings-sync-title")
                                .role(Role::Heading)
                                .aria_level(2)
                                .aria_label(TITLE)
                                .text_size(tokens::FS_BASE)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text)
                                .child(TITLE),
                        )
                        .child(paragraph("zenith-settings-sync-subtitle", SUBTITLE, muted)),
                ),
        )
        .child({
            let mut style = window.text_style();
            style.font_size = tokens::FS_BASE.into();
            let row_line = style.line_height_in_pixels(window.rem_size());
            v_flex()
                .gap(px(8.))
                .children(ROWS.into_iter().enumerate().map(|(i, (icon, words))| {
                    h_flex()
                        .items_start()
                        .gap(px(10.))
                        .child(
                            div()
                                .debug_selector(move || {
                                    format!("zenith-settings-sync-row-icon-{i}")
                                })
                                // As tall as one line of the row text, so the icon sits on its first line.
                                .h(row_line)
                                .flex()
                                .items_center()
                                .child(Icon::new(icon).size(IconSize::Small).color(Color::Default)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(paragraph(ROW_IDS[i], words, text)),
                        )
                }))
        })
        .when(off, |body| {
            body.child(paragraph("zenith-settings-sync-hint", OFF_HINT, muted))
        })
}

/// The ids of the three rows' text, in `ROWS` order.
pub(super) const ROW_IDS: [&str; 3] = [
    "zenith-settings-sync-row-0",
    "zenith-settings-sync-row-1",
    "zenith-settings-sync-row-2",
];

/// The signed-out banner. The wrapper is the dialog's status stop: it takes focus, is announced
/// as the status and reads the same text, so the sign-in state keeps what the status row gave.
pub(super) fn signed_out(modal: &SettingsSyncModal, unclear: bool, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| "zenith-settings-sync-signed-out".into())
        .id("zenith-settings-sync-signed-out")
        .track_focus(&modal.status_focus)
        .role(Role::Status)
        .aria_label(SIGNED_OUT)
        .when(unclear, |wrapper| wrapper.aria_description(super::UNCLEAR))
        // The ring is inset and the banner paints over the wrapper: the wrapper pads the ring's
        // width and a negative margin gives the room back.
        .m(px(-3.))
        .p(px(3.))
        .rounded(tokens::R_CARD)
        .focus_ring_inset(cx)
        .child(ZBanner::new(Tone::Warn, SIGNED_OUT))
}
