//! The top of the Settings Sync dialog while sync is off or signed out (plan UI-56 option C):
//! the centred welcome (a GitHub tile, the heading and a subtitle), the signed-out pill, and the
//! card with the three rows that say what sync does. The pill is the status stop in the sign-in
//! state, where the status row would only repeat the button.
use gpui::{FontWeight, Role, Window};
use ui::prelude::*;
use zenith_ui::{FocusRingExt as _, StatusDot, Tone, tokens};

use super::{OFF_HINT, SettingsSyncModal, paragraph_sized};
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
/// What the pill shows.
pub(super) const SIGNED_OUT: &str = "Sync paused \u{b7} sign in to resume";
/// What a screen reader says for the pill (no "middle dot").
pub(super) const SIGNED_OUT_SPOKEN: &str = "Sync paused. Sign in to resume.";
/// The footer note beside `Sign in with GitHub` (no node of its own: the button's description
/// says it).
pub(super) const SIGN_IN_NOTE: &str = "Opens github.com";

/// The welcome tile's side and mark, in pixels (the mark is the GitHub outline, drawn in the
/// text colour).
const TILE: f32 = 44.;
const MARK: f32 = 24.;
/// The signed-in header's tile and mark.
pub(super) const ACCOUNT_TILE: f32 = 40.;
pub(super) const ACCOUNT_MARK: f32 = 22.;

/// The status asks for a sign-in and no account is known: the pill says it, the status row
/// would only repeat the button.
pub(super) fn is_signed_out(status: &Status, account: Option<&str>) -> bool {
    account.is_none()
        && matches!(
            status,
            Status::NeedsYou(NeedsYou::SignIn | NeedsYou::SignInAgain)
        )
}

/// An icon in a tile. The tile sits on the field background; the mark is an outline, so "full
/// colour" is the default text colour. The tile has the selector `{sel}-tile` and the mark
/// `{sel}-mark`.
pub(super) fn tile(
    icon: IconName,
    side: f32,
    mark: f32,
    sel: &'static str,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    // The mark is exactly `mark` px whatever the window's rem size is.
    let mark = rems(mark / f32::from(window.rem_size()));
    h_flex()
        .debug_selector(move || format!("{sel}-tile"))
        .flex_none()
        .justify_center()
        .size(px(side))
        .rounded(tokens::R_ISLAND)
        .bg(tokens::bg_field(cx))
        .child(
            div().debug_selector(move || format!("{sel}-mark")).child(
                Icon::new(icon)
                    .size(IconSize::Custom(mark))
                    .color(Color::Default),
            ),
        )
}

/// The GitHub tile of the signed-in header and of the welcome.
pub(super) fn github_tile(side: f32, mark: f32, window: &Window, cx: &App) -> impl IntoElement {
    tile(
        IconName::Github,
        side,
        mark,
        "zenith-settings-sync",
        window,
        cx,
    )
}

/// The welcome (centred), the signed-out pill when `pill` is set, and the card of three rows. While
/// sync is off the hint that says what the button does closes it. `pill` holds what the pill
/// describes for a screen reader (the held sign-out notice, or the passphrase warning).
pub(super) fn hero(
    modal: &SettingsSyncModal,
    off: bool,
    pill: Option<Option<&'static str>>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.theme().colors();
    let (text, muted) = (colors.text, colors.text_muted);
    let field = tokens::bg_field(cx);
    let row_text = tokens::readable_on(muted, field);
    let mut style = window.text_style();
    style.font_size = tokens::FS_SMALL.into();
    let row_line = style.line_height_in_pixels(window.rem_size());
    v_flex()
        .debug_selector(|| "zenith-settings-sync-body".into())
        .id("zenith-settings-sync-body")
        .items_center()
        .px(px(4.))
        .child(
            v_flex()
                .debug_selector(|| "zenith-settings-sync-header".into())
                .items_center()
                .text_center()
                .child(github_tile(TILE, MARK, window, cx))
                .child(
                    div()
                        .debug_selector(|| "zenith-settings-sync-title".into())
                        .id("zenith-settings-sync-title")
                        .mt(px(10.))
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(TITLE)
                        .text_size(tokens::FS_TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(text)
                        .child(TITLE),
                )
                .child(div().mt(px(2.)).child(paragraph_sized(
                    "zenith-settings-sync-subtitle",
                    SUBTITLE,
                    tokens::FS_BASE,
                    muted,
                ))),
        )
        .when_some(pill, |body, description| {
            body.child(
                div()
                    .mt(px(10.))
                    .child(signed_out_pill(modal, description, cx)),
            )
        })
        .child(
            v_flex()
                .debug_selector(|| "zenith-settings-sync-rows".into())
                .mt(px(16.))
                .w_full()
                .bg(field)
                .border_1()
                .border_color(colors.border_variant)
                .rounded(tokens::R_CARD)
                .children(ROWS.into_iter().enumerate().map(|(i, (icon, words))| {
                    h_flex()
                        .items_start()
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(8.))
                        .when(i > 0, |row| {
                            row.border_t_1().border_color(colors.border_variant)
                        })
                        .child(
                            div()
                                .debug_selector(move || {
                                    format!("zenith-settings-sync-row-icon-{i}")
                                })
                                // As tall as one line of the row text, so the icon sits on its first line.
                                .h(row_line)
                                .flex()
                                .items_center()
                                .child(Icon::new(icon).size(IconSize::Medium).color(Color::Muted)),
                        )
                        .child(div().min_w_0().flex_1().child(paragraph_sized(
                            ROW_IDS[i],
                            words,
                            tokens::FS_SMALL,
                            row_text,
                        )))
                })),
        )
        .when(off, |body| {
            body.child(div().mt(px(10.)).text_center().child(paragraph_sized(
                "zenith-settings-sync-hint",
                OFF_HINT,
                tokens::FS_SMALL,
                row_text_on_dialog(cx),
            )))
        })
}

/// Muted text on the dialog's own surface (the hint sits outside the card).
fn row_text_on_dialog(cx: &App) -> gpui::Hsla {
    let colors = cx.theme().colors();
    tokens::readable_on(colors.text_muted, colors.background)
}

/// The ids of the three rows' text, in `ROWS` order.
pub(super) const ROW_IDS: [&str; 3] = [
    "zenith-settings-sync-row-0",
    "zenith-settings-sync-row-1",
    "zenith-settings-sync-row-2",
];

/// The signed-out pill: the dialog's status stop. It takes focus, is announced as the status and
/// says the paused state in words (a dot alone would be colour only).
fn signed_out_pill(
    modal: &SettingsSyncModal,
    description: Option<&'static str>,
    cx: &App,
) -> impl IntoElement {
    let (bg, fg) = Tone::Warn.colors(cx.theme());
    // The outer element is the stop and carries the ring (which takes no layout space); the pill
    // is drawn in its child.
    div()
        .id("zenith-settings-sync-signed-out")
        .track_focus(&modal.status_focus)
        .role(Role::Status)
        .aria_label(SIGNED_OUT_SPOKEN)
        .when_some(description, |stop, text| stop.aria_description(text))
        .focus_ring(tokens::R_PILL, cx)
        .child(
            h_flex()
                .debug_selector(|| "zenith-settings-sync-signed-out".into())
                .h(tokens::H_PILL)
                .px(px(10.))
                .gap(px(6.))
                .rounded(tokens::R_PILL)
                .bg(bg)
                .child(StatusDot::new(
                    "zenith-settings-sync-signed-out-dot",
                    Tone::Warn,
                ))
                .child(
                    div()
                        .text_size(tokens::FS_SMALL)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(SIGNED_OUT),
                ),
        )
}
