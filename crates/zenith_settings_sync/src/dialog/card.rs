//! The account card and the "Never synced" line (UI-56 item 4, 4b).
//!
//! The card is the GitHub tile, the account (`@login`), the status line and the `Open gist` link,
//! on one left edge. Only the status line's icon and colour change with the status (`look`); the
//! card has no tinted background, so every colour reads on both themes. While the hero shows (the
//! sign-in state with another account) the hero has the tile and the card has none.
//!
//! "Never synced" shows two lines of its text; the `Details` toggle shows all of it.
use gpui::{AnyElement, FontWeight, Hsla, Pixels, Role, Window};
use ui::prelude::*;
use zenith_ui::{FocusRingExt as _, tokens};

use super::{NEVER_SHORT, NEVER_SYNCED, SettingsSyncModal, section};
use crate::Status;

pub(super) const ACCOUNT_ID: &str = "zenith-settings-sync-account";
pub(super) const NEVER_ID: &str = "zenith-settings-sync-never";
pub(super) const DETAILS_ID: &str = "zenith-settings-sync-never-details";
pub(super) const DETAILS_TEXT_ID: &str = "zenith-settings-sync-never-details-text";
const DETAILS_LABEL: &str = "Details";
const DETAILS_PAD: Pixels = px(4.);
const DETAILS_HINT: &str = "Shows everything that is never synced";

impl SettingsSyncModal {
    /// The card; `None` while sync is off (nothing to say). `tile` is false when the hero shows
    /// the tile. `link_tab` is the gist link's tab index, `None` without a gist.
    pub(super) fn account_card(
        &self,
        status: &Status,
        account: Option<&str>,
        tile: bool,
        link_tab: Option<isize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let status_line = self.status_row_element(status, cx)?;
        let text = cx.theme().colors().text;
        let muted = cx.theme().colors().text_muted;
        let account = account.map(|login| {
            div()
                .debug_selector(|| ACCOUNT_ID.into())
                .id(ACCOUNT_ID)
                .role(Role::Label)
                .aria_label(format!("Signed in to GitHub as @{login}"))
                .px(px(4.))
                .text_size(tokens::FS_HEAD)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text)
                .child(format!("@{login}"))
        });
        let link = link_tab.map(|tab| self.gist_link(tab, cx));
        Some(
            h_flex()
                .debug_selector(|| "zenith-settings-sync-card".into())
                .items_center()
                .gap(px(12.))
                .when(tile, |card| {
                    card.child(section::github_tile(
                        section::ACCOUNT_TILE,
                        section::ACCOUNT_MARK,
                        window,
                        cx,
                    ))
                })
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .gap(px(2.))
                        .children(account)
                        .child(
                            h_flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.))
                                .child(status_line)
                                .when(link.is_some(), |line| {
                                    // Decorative: the status and the link say what they are.
                                    line.child(
                                        div()
                                            .text_size(tokens::FS_SMALL)
                                            .text_color(muted)
                                            .child("\u{b7}"),
                                    )
                                })
                                .children(link),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The "Never synced" paragraph and its `Details` toggle, `tab` being the toggle's tab index.
    /// The paragraph's name is always the whole text; only the drawing is clamped.
    pub(super) fn never_synced(
        &self,
        tab: isize,
        muted: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors();
        let accent = tokens::readable_on(colors.text_accent, colors.background);
        let muted = tokens::readable_on(muted, colors.background);
        let open = self.never_open;
        let toggle = |this: &mut Self, cx: &mut Context<Self>| {
            this.never_open = !this.never_open;
            cx.notify();
        };
        v_flex()
            .gap(px(4.))
            .child(
                div()
                    .debug_selector(|| NEVER_ID.into())
                    .id(NEVER_ID)
                    .role(Role::Label)
                    .aria_label(NEVER_SYNCED)
                    .text_size(tokens::FS_SMALL)
                    .text_color(muted)
                    .when(!open, |text| text.line_clamp(2).text_ellipsis())
                    .child(if open { NEVER_SYNCED } else { NEVER_SHORT }),
            )
            .child(
                h_flex().child(
                    div()
                        .debug_selector(|| DETAILS_ID.into())
                        .id(DETAILS_ID)
                        .role(Role::Button)
                        .aria_label(DETAILS_LABEL)
                        .aria_expanded(open)
                        .aria_description(DETAILS_HINT)
                        // gpui applies the div's tab settings only to a handle it made itself.
                        .track_focus(&self.details_focus.clone().tab_index(tab).tab_stop(true))
                        .tab_index(tab)
                        .focus_ring(tokens::R_CTL, cx)
                        .cursor_pointer()
                        .px(DETAILS_PAD)
                        .py(px(2.))
                        // After `focus_ring`, which sets its own margin: the ring's 2 px border and
                        // this padding hang out to the left, so the words start on the paragraph's
                        // left edge.
                        .ml(-(DETAILS_PAD + tokens::focus_ring_width(cx)))
                        // As the link: Enter also dispatches the base keymap's menu::Confirm, and
                        // Space comes through `on_click`.
                        .on_action(
                            cx.listener(move |this, _: &menu::Confirm, _, cx| toggle(this, cx)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
                        .child(
                            h_flex()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .debug_selector(|| DETAILS_TEXT_ID.into())
                                        .text_size(tokens::FS_SMALL)
                                        .text_color(accent)
                                        // Always underlined, as `Open gist` is: a link must not
                                        // differ from the text around it by colour alone.
                                        .underline()
                                        .child(DETAILS_LABEL),
                                )
                                // Decorative: the button says whether it is open.
                                .child(
                                    Icon::new(if open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(IconSize::XSmall)
                                    .color(Color::Custom(accent)),
                                ),
                        ),
                ),
            )
            .into_any_element()
    }
}
