//! The setting row, page title and section header of the design boards (81 to 96).

use gpui::{AnyElement, App, ElementId, FontWeight, Role, SharedString, Window, relative};
use ui::{Tooltip, prelude::*};
use workspace::AccessibleMode as _;
use zenith_ui::{Badge, Tone, tokens};

use crate::NonFocusableHandle;

/// The text column never gets narrower than this: the control moves below it instead.
const MIN_TEXT: Pixels = px(200.);
const MAX_DESCRIPTION: Pixels = px(780.);
/// With less room than this beside the title, the key gets its own line.
const MIN_KEY: Pixels = px(120.);

/// Whether the JSON key shows without the mouse over the row. The keyboard and accessible mode
/// have no hover; a click into the control does not bring the key up.
pub(super) fn key_visible(focus_inside: bool, keyboard: bool, accessible_mode: bool) -> bool {
    accessible_mode || (focus_inside && keyboard)
}

/// Board: 16 px semibold.
pub(crate) fn page_title(title: impl Into<SharedString>) -> impl IntoElement {
    let title = title.into();
    div()
        .id((ElementId::from(title.clone()), "page-title"))
        .debug_selector(|| "zenith-settings-page-title".into())
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(title.clone())
        .mt_2()
        .mb_3()
        .child(
            Label::new(title)
                .size(LabelSize::Custom(tokens::FS_TITLE))
                .weight(FontWeight::SEMIBOLD),
        )
}

/// Board `h3`: 14 px semibold in the text colour.
pub(crate) fn section_label(label: SharedString, _: &App) -> Label {
    Label::new(label)
        .size(LabelSize::Custom(tokens::FS_HEAD))
        .weight(FontWeight::SEMIBOLD)
}

/// What is inside a row: the text on the left; the control and the reset slot on the right, or
/// below when the window is narrow.
#[derive(IntoElement)]
pub(super) struct SettingRow {
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    pub(super) badges: Vec<(&'static str, Tone)>,
    pub(super) modified_in: Option<String>,
    pub(super) key: Option<&'static str>,
    pub(super) control: AnyElement,
    pub(super) reset_slot: AnyElement,
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Knows when focus is inside the row. It passes focus on, so a click on the text still
        // ends in the control.
        let focus = window.use_keyed_state(
            (ElementId::from(self.title), "row-focus"),
            cx,
            |window, cx| NonFocusableHandle::new(0, false, window, cx),
        );
        let focus = focus.read(cx).read(cx).handle.clone();
        let shown = key_visible(
            focus.contains_focused(window, cx),
            window.last_input_was_keyboard(),
            cx.accessible_mode(),
        );
        let title_line = h_flex()
            .w_full()
            .min_w_0()
            // Badges and the key go below a long title, never under the control.
            .flex_wrap()
            .gap_x_2()
            .child(
                div()
                    .min_w_0()
                    .debug_selector(|| "zenith-settings-title".into())
                    .child(Label::new(self.title).size(LabelSize::Custom(tokens::FS_BASE))),
            )
            .children(self.badges.into_iter().map(|(label, tone)| {
                div()
                    .flex_none()
                    .debug_selector(move || format!("zenith-settings-badge-{label}"))
                    .child(Badge::new(label, tone))
            }))
            .when_some(self.modified_in, |this, modified_in| {
                this.child(
                    div()
                        .min_w_0()
                        .debug_selector(|| "zenith-settings-modified-in".into())
                        .child(
                            Label::new(format!("\u{2014}  Modified in {modified_in}"))
                                .color(Color::Muted)
                                .size(LabelSize::Small),
                        ),
                )
            })
            .when_some(self.key, |this, key| {
                this.child(
                    div()
                        .id((ElementId::from(self.title), "key"))
                        .role(Role::Label)
                        .aria_label(format!("Setting key: {key}"))
                        .debug_selector(|| "zenith-settings-key".into())
                        .flex_1()
                        .min_w(MIN_KEY)
                        .tooltip(Tooltip::text(key))
                        // Always laid out, so nothing moves when it shows.
                        .map(|this| {
                            if shown {
                                this.debug_selector(|| "zenith-settings-key-shown".into())
                            } else {
                                this.opacity(0.)
                                    .group_hover("setting-item", |style| style.opacity(1.))
                            }
                        })
                        .child(
                            Label::new(key)
                                .buffer_font(cx)
                                .size(LabelSize::Custom(tokens::FS_PILL))
                                .color(tokens::SETTINGS_KEY_COLOR)
                                .truncate(),
                        ),
                )
            });
        let title = self.title;
        h_flex()
            .id((ElementId::from(self.title), "row"))
            .track_focus(&focus)
            .w_full()
            .flex_wrap()
            .justify_between()
            .gap_x(px(24.))
            .gap_y_2()
            .child(
                v_flex()
                    .debug_selector(|| "zenith-settings-text".into())
                    .flex_1()
                    .min_w(MIN_TEXT)
                    .gap(px(2.))
                    .child(title_line)
                    .child(
                        div()
                            .max_w(MAX_DESCRIPTION)
                            .line_height(relative(1.45))
                            .child(
                                Label::new(self.description)
                                    .size(LabelSize::Small)
                                    .color(Color::Muted)
                                    .render_code_spans(),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .max_w_full()
                    .gap_2()
                    .child(
                        // Named for the tests that measure and click the control.
                        h_flex()
                            .debug_selector(move || format!("zenith-settings-control-{title}"))
                            .child(self.control),
                    )
                    .child(self.reset_slot),
            )
    }
}
