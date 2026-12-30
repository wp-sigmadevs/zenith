use std::rc::Rc;

use gpui::{
    AnyElement, ElementId, FocusHandle, FontWeight, HighlightStyle, Hsla, ParentElement, Pixels,
    Role, ScrollHandle, SharedString, StyledText, relative,
};
use theme::Theme;
use ui::prelude::*;

use crate::{
    DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, Progress, Tone, ZButton,
    ZButtonVariant, motion, move_focus, tokens,
};

/// `min(W_DIALOG, viewport - 32)` in px (board 55).
pub fn dialog_width(viewport_width: Pixels, rem_size: Pixels) -> Pixels {
    let max_w = tokens::W_DIALOG.to_pixels(rem_size);
    (viewport_width - px(32.)).max(px(0.)).min(max_w)
}

/// `min(W_DIALOG_SM, viewport - 32)` in px: the narrow dialog (`DialogFrame::narrow`).
pub fn narrow_width(viewport_width: Pixels, rem_size: Pixels) -> Pixels {
    let max_w = tokens::W_DIALOG_SM.to_pixels(rem_size);
    (viewport_width - px(32.)).max(px(0.)).min(max_w)
}

/// `min(W_ALERT, viewport - 32)` in px: the confirm dialog's width (board 53 `.modal`).
pub fn alert_width(viewport_width: Pixels, rem_size: Pixels) -> Pixels {
    let max_w = tokens::W_ALERT.to_pixels(rem_size);
    (viewport_width - px(32.)).max(px(0.)).min(max_w)
}

/// `min(W_DIALOG_XL, viewport - 32)` in px: the widest dialog (PHP settings, long paths).
pub fn extra_wide_width(viewport_width: Pixels, rem_size: Pixels) -> Pixels {
    let max_w = tokens::W_DIALOG_XL.to_pixels(rem_size);
    (viewport_width - px(32.)).max(px(0.)).min(max_w)
}

/// Board 53 modal. Render inside your `ModalView`'s `render()`; the host owns the `FocusHandle`,
/// handles `menu::Cancel` (emit `DismissEvent`) and sets `ModalView::fade_out_background -> true`.
/// The frame calls `track_focus(&focus)`: the host must NOT `track_focus` the same handle on its root.
#[derive(IntoElement)]
pub struct DialogFrame {
    id: ElementId,
    title: SharedString,
    focus: FocusHandle,
    body: Vec<AnyElement>,
    footer: Vec<AnyElement>,
    on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    width: DialogWidth,
    description: Option<SharedString>,
}

impl DialogFrame {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        focus: &FocusHandle,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            focus: focus.clone(),
            body: Vec::new(),
            footer: Vec::new(),
            on_close: None,
            width: DialogWidth::Wide,
            description: None,
        }
    }

    /// `W_DIALOG_SM` (420) instead of `W_DIALOG` (560); still capped at the viewport minus 32.
    pub fn narrow(mut self) -> Self {
        self.width = DialogWidth::Narrow;
        self
    }

    /// What a screen reader says after the dialog's name (the text the dialog shows).
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add a right-aligned footer item (typically `ZButton::...().large()`).
    pub fn footer(mut self, child: impl IntoElement) -> Self {
        self.footer.push(child.into_any_element());
        self
    }

    /// Header close button.
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl ParentElement for DialogFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for DialogFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let (viewport, rem) = (window.viewport_size().width, window.rem_size());
        let width = match self.width {
            DialogWidth::Narrow => narrow_width(viewport, rem),
            _ => dialog_width(viewport, rem),
        };
        // The body scrolls in a short window; the header and the footer stay.
        let max_height = (window.viewport_size().height - px(32.)).max(px(0.));
        let focus_next = self.focus.clone();
        let focus_prev = self.focus.clone();

        let header = h_flex()
            .flex_none()
            .h(px(44.))
            .pl(px(18.))
            .pr(px(12.))
            .justify_between()
            .child(
                Label::new(self.title.clone())
                    .size(LabelSize::Custom(tokens::FS_HEAD))
                    .weight(FontWeight::SEMIBOLD)
                    .color(Color::Default),
            )
            .when_some(self.on_close, |d, on_close| {
                d.child(
                    ZButton::icon_only(
                        (self.id.clone(), "close"),
                        IconName::Close,
                        "Close",
                        ZButtonVariant::Ghost,
                    )
                    .on_click(move |_, w, cx| on_close(w, cx)),
                )
            });

        let body = v_flex()
            .id((self.id.clone(), "body"))
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(6.))
            .px(px(18.))
            .pb(px(16.))
            .gap(px(12.))
            .children(self.body);

        let has_footer = !self.footer.is_empty();
        let footer = h_flex()
            .flex_none()
            .py(px(12.))
            .px(px(18.))
            .gap(px(8.))
            .flex_wrap()
            .justify_end()
            .bg(c.border)
            .border_t_1()
            .border_color(c.border_variant)
            .rounded_b(tokens::R_MODAL)
            .children(self.footer);

        let frame = v_flex()
            .id(self.id.clone())
            .debug_selector(|| "zenith-dialog-frame".into())
            .key_context(DIALOG_CONTEXT)
            .track_focus(&self.focus)
            .tab_group()
            .role(Role::Dialog)
            .aria_label(self.title)
            .when_some(self.description, |d, text| d.aria_description(text))
            .w(width)
            .max_h(max_height)
            .bg(c.background)
            .rounded(tokens::R_MODAL)
            .border_1()
            .border_color(c.border_variant)
            .shadow(tokens::shadow_popup())
            .on_action(move |_: &FocusNextControl, w, cx| move_focus(&focus_next, true, w, cx))
            .on_action(move |_: &FocusPreviousControl, w, cx| move_focus(&focus_prev, false, w, cx))
            .child(header)
            .child(body)
            .when(has_footer, |d| d.child(footer));

        motion::dialog_in(frame, dialog_animation_id(&self.id))
    }
}

/// One animation id per dialog: the fade state is keyed by it, so two dialogs must not share.
fn dialog_animation_id(id: &ElementId) -> ElementId {
    (id.clone(), "dialog-in").into()
}

/// The tone's icon on an `AlertDialog` tile (UI-55 §4).
pub fn alert_icon(tone: Tone) -> IconName {
    match tone {
        Tone::Warn => IconName::Warning,
        Tone::Error => IconName::XCircle,
        Tone::Ok => IconName::Check,
        Tone::Info | Tone::Neutral | Tone::Agent => IconName::Info,
    }
}

/// The theme colours of an `AlertDialog`.
pub struct AlertColors {
    pub tile_bg: Hsla,
    pub icon: Hsla,
    pub bg: Hsla,
    pub border: Hsla,
    pub message: Hsla,
}

pub fn alert_colors(tone: Tone, theme: &Theme) -> AlertColors {
    let (tile_bg, icon) = tone.colors(theme);
    let c = theme.colors();
    AlertColors {
        tile_bg,
        icon,
        bg: c.background,
        border: c.border_variant,
        message: c.text_muted,
    }
}

/// The board 14 dialog frame (bg, `R_MODAL`, border, shadow) for form dialogs that keep
/// their own layout.
pub fn dialog_surface<E: Styled>(el: E, cx: &App) -> E {
    let c = cx.theme().colors();
    el.bg(c.background)
        .rounded(tokens::R_MODAL)
        .border_1()
        .border_color(c.border_variant)
        .shadow(tokens::shadow_popup())
}

/// Board 14 confirm dialog: tone tile, title, message, extra rows, right-aligned footer.
/// Like `DialogFrame`, it tracks `focus` itself; the host must not track it too.
#[derive(IntoElement)]
pub struct AlertDialog {
    id: ElementId,
    tone: Tone,
    icon: Option<IconName>,
    title: SharedString,
    message: Option<SharedString>,
    scroll: Option<ScrollHandle>,
    width: DialogWidth,
    focus: FocusHandle,
    body: Vec<AnyElement>,
    footer: Vec<AnyElement>,
}

#[derive(Clone, Copy, PartialEq)]
enum DialogWidth {
    Narrow,
    Alert,
    Wide,
    ExtraWide,
}

impl AlertDialog {
    pub fn new(
        id: impl Into<ElementId>,
        tone: Tone,
        title: impl Into<SharedString>,
        focus: &FocusHandle,
    ) -> Self {
        Self {
            id: id.into(),
            tone,
            icon: None,
            title: title.into(),
            message: None,
            scroll: None,
            width: DialogWidth::Alert,
            focus: focus.clone(),
            body: Vec::new(),
            footer: Vec::new(),
        }
    }

    /// The form-dialog width (`W_DIALOG`, 560) instead of the alert width (`W_ALERT`, 440), for a
    /// dialog with rows under the message (Open Project, UI-55 55.6).
    pub fn wide(mut self) -> Self {
        self.width = DialogWidth::Wide;
        self
    }

    /// `W_DIALOG_XL` (768) for rows of long text such as file paths (PHP settings); still capped at
    /// the viewport minus 32.
    pub fn extra_wide(mut self) -> Self {
        self.width = DialogWidth::ExtraWide;
        self
    }

    /// Overrides the tone's icon.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Tracks the scrolling message region, so the host can scroll a long message from the keyboard.
    pub fn scroll_handle(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// Add a right-aligned footer item (typically `ZButton::...().medium()`).
    pub fn footer(mut self, child: impl IntoElement) -> Self {
        self.footer.push(child.into_any_element());
        self
    }
}

/// Rows added with `.child(..)` go between the message and the footer.
impl ParentElement for AlertDialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for AlertDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = alert_colors(self.tone, cx.theme());
        let (viewport, rem) = (window.viewport_size().width, window.rem_size());
        let width = match self.width {
            DialogWidth::Narrow => narrow_width(viewport, rem),
            DialogWidth::Alert => alert_width(viewport, rem),
            DialogWidth::Wide => dialog_width(viewport, rem),
            DialogWidth::ExtraWide => extra_wide_width(viewport, rem),
        };
        let max_height = (window.viewport_size().height - px(32.)).max(px(0.));
        let focus_next = self.focus.clone();
        let focus_prev = self.focus.clone();
        let icon = self.icon.unwrap_or_else(|| alert_icon(self.tone));
        let scroll = self.scroll.clone();

        // Sizes follow board 53's "Unsaved changes" modal (owner feedback 2026-12-05): 14 px
        // semibold title, 13 px muted message, 440 px wide.
        let header = h_flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .pt(px(18.))
            .px(px(20.))
            .pb(px(4.))
            .child(
                h_flex()
                    .flex_none()
                    .size(px(32.))
                    .justify_center()
                    .rounded(tokens::R_CARD)
                    .bg(colors.tile_bg)
                    .child(Icon::new(icon).color(Color::Custom(colors.icon))),
            )
            .child(
                v_flex().min_w_0().flex_1().child(
                    div().debug_selector(|| "zenith-alert-title".into()).child(
                        Label::new(self.title.clone())
                            .size(LabelSize::Custom(tokens::FS_HEAD))
                            .weight(FontWeight::SEMIBOLD),
                    ),
                ),
            );

        let footer = h_flex()
            .flex_none()
            .mt(px(4.))
            .pt(px(12.))
            .px(px(20.))
            .pb(px(16.))
            .gap(px(8.))
            // Many or long buttons wrap to a second row instead of leaving the dialog.
            .flex_wrap()
            .justify_end()
            .children(self.footer);

        let frame = v_flex()
            .id(self.id.clone())
            .debug_selector(|| "zenith-alert-dialog".into())
            .key_context(DIALOG_CONTEXT)
            .track_focus(&self.focus)
            .tab_group()
            .role(Role::AlertDialog)
            .aria_label(self.title)
            .when_some(self.message.clone(), |d, m| d.aria_description(m))
            .w(width)
            .max_h(max_height)
            .bg(colors.bg)
            .rounded(tokens::R_MODAL)
            .border_1()
            .border_color(colors.border)
            .shadow(tokens::shadow_popup())
            .on_action(move |_: &FocusNextControl, w, cx| move_focus(&focus_next, true, w, cx))
            .on_action(move |_: &FocusPreviousControl, w, cx| move_focus(&focus_prev, false, w, cx))
            .child(header)
            .when_some(self.message, |d, message| {
                d.child(
                    div()
                        .id((self.id.clone(), "message"))
                        .min_h_0()
                        .overflow_y_scroll()
                        .when_some(scroll, |d, handle| d.track_scroll(&handle))
                        .px(px(20.))
                        .pt(px(8.))
                        .pb(px(4.))
                        .text_size(tokens::FS_BASE)
                        .text_color(colors.message)
                        .child(message),
                )
            })
            .when(!self.body.is_empty(), |d| {
                d.child(v_flex().flex_none().px(px(20.)).children(self.body))
            })
            .child(footer);

        motion::dialog_in(frame, dialog_animation_id(&self.id))
    }
}

#[derive(IntoElement)]
pub struct ZBanner {
    tone: Tone,
    message: SharedString,
    title: Option<SharedString>,
    actions: Vec<AnyElement>,
    strip: bool,
    icon: Option<IconName>,
    detail: Option<SharedString>,
    below: bool,
}

impl ZBanner {
    pub fn new(tone: Tone, message: impl Into<SharedString>) -> Self {
        Self {
            tone,
            message: message.into(),
            title: None,
            actions: Vec::new(),
            strip: false,
            icon: None,
            detail: None,
            below: false,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The panel banner (boards 32, 33) in place of the card: full width, a 3 px left bar and
    /// the title in line with the message.
    pub fn strip(mut self) -> Self {
        self.strip = true;
        self
    }

    /// In place of the tone's icon. `strip` only.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A second, muted 12 px line. `strip` only.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The buttons under the text, 6 px below it, in place of beside it; they wrap in a narrow
    /// panel (boards 27 to 29). The card look only, not `strip`.
    pub fn below(mut self) -> Self {
        self.below = true;
        self
    }
}

/// `(background, border, icon, icon colour)` of a banner of this tone.
pub(crate) fn banner_colors(tone: Tone, theme: &Theme) -> (Hsla, Hsla, IconName, Hsla) {
    let c = theme.colors();
    let s = theme.status();
    let (bg, border, icon, icon_color) = match tone {
        Tone::Info => (
            s.info_background,
            s.info_border,
            IconName::Info,
            c.icon_accent,
        ),
        Tone::Warn => (
            s.warning_background,
            s.warning_border,
            IconName::Warning,
            s.warning,
        ),
        Tone::Error => (
            s.error_background,
            s.error_border,
            IconName::XCircle,
            s.error,
        ),
        Tone::Ok => (s.success_background, s.success, IconName::Check, s.success),
        Tone::Agent => (
            tokens::agent_bg_for(theme),
            tokens::agent_for(theme),
            IconName::Sparkle,
            tokens::agent_for(theme),
        ),
        Tone::Neutral => (
            s.hint_background,
            c.border_variant,
            IconName::Info,
            c.text_muted,
        ),
    };
    // An icon needs 3:1 (WCAG 1.4.11). A dark theme keeps the theme's colour.
    let icon_color = if theme.appearance().is_light() {
        let wash = tokens::composite(bg, theme.colors().background);
        tokens::readable_on_min(icon_color, wash, tokens::MIN_ICON_CONTRAST)
    } else {
        icon_color
    };
    (bg, border, icon, icon_color)
}

/// What a screen reader says for a banner: "title: message", or the message alone. A `Label`
/// inside it is not in the accessibility tree, so without this the node would be empty.
pub(crate) fn banner_label(title: Option<&str>, message: &str) -> String {
    match title {
        Some(title) => format!("{title}: {message}"),
        None => message.to_owned(),
    }
}

/// `(background, left bar, icon, icon colour)` of a strip banner: the boards' `.ban`.
fn strip_colors(tone: Tone, theme: &Theme) -> (Hsla, Hsla, IconName, Hsla) {
    let c = theme.colors();
    let s = theme.status();
    let (wash, border, icon, icon_color) = banner_colors(tone, theme);
    let (bg, bar) = match tone {
        Tone::Info => (c.tab_active_background, c.icon_accent),
        Tone::Warn => (s.warning_background, s.warning),
        Tone::Error => (tokens::rgba(tokens::ERR_BG_2), s.error_border),
        Tone::Ok | Tone::Agent | Tone::Neutral => (wash, border),
    };
    // The boards draw the info icon in the accent text colour and the error icon in the bar's.
    let icon_color = match tone {
        Tone::Info => c.text_accent,
        Tone::Error if !theme.appearance().is_light() => s.error_border,
        _ => icon_color,
    };
    (bg, bar, icon, icon_color)
}

/// What a screen reader says for a strip: the title, the message and the second line.
fn strip_label(title: Option<&str>, message: &str, detail: Option<&str>) -> String {
    let parts = [title, Some(message), detail];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

impl ZBanner {
    fn render_strip(self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (bg, bar, default_icon, icon_color) = strip_colors(self.tone, theme);
        let muted = theme.colors().text_muted;
        let role = if matches!(self.tone, Tone::Warn | Tone::Error) {
            Role::Alert
        } else {
            Role::Status
        };
        let label = strip_label(self.title.as_deref(), &self.message, self.detail.as_deref());
        let bold = self.title.as_ref().map_or(0, |title| title.len());
        let text: SharedString = match &self.title {
            Some(title) => format!("{title} {}", self.message).into(),
            None => self.message.clone(),
        };
        let highlights = (bold > 0).then(|| (0..bold, HighlightStyle::from(FontWeight::SEMIBOLD)));
        h_flex()
            .id(SharedString::from(format!("zbanner-{}", self.message)))
            .role(role)
            .aria_label(label)
            .relative()
            .flex_none()
            .w_full()
            .py(px(8.))
            .px(px(12.))
            .gap(px(10.))
            .bg(bg)
            .child(
                div()
                    .debug_selector(|| "zenith-banner-bar".into())
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.))
                    .bg(bar),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-banner-icon".into())
                    .flex_none()
                    .child(
                        Icon::new(self.icon.unwrap_or(default_icon))
                            .size(IconSize::Medium)
                            .color(Color::Custom(icon_color)),
                    ),
            )
            .child(
                v_flex()
                    .debug_selector(|| "zenith-banner-text".into())
                    .flex_1()
                    .min_w_0()
                    .text_size(tokens::FS_BASE)
                    .line_height(relative(1.35))
                    .child(StyledText::new(text).with_highlights(highlights))
                    .when_some(self.detail, |d, detail| {
                        let line = div().text_size(tokens::FS_SMALL).text_color(muted);
                        d.child(line.child(detail))
                    }),
            )
            .children(self.actions)
            .into_any_element()
    }
}

impl RenderOnce for ZBanner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.strip {
            return self.render_strip(cx);
        }
        let (bg, border, icon, icon_color) = banner_colors(self.tone, cx.theme());
        let role = if matches!(self.tone, Tone::Warn | Tone::Error) {
            Role::Alert
        } else {
            Role::Status
        };

        let (under, beside) = if self.below {
            (self.actions, Vec::new())
        } else {
            (Vec::new(), self.actions)
        };

        h_flex()
            .id(SharedString::from(format!("zbanner-{}", self.message)))
            .role(role)
            .aria_label(banner_label(self.title.as_deref(), &self.message))
            .min_h(px(36.))
            .w_full()
            .py(px(8.))
            .px(px(12.))
            .gap(px(10.))
            .items_start()
            .rounded(tokens::R_CARD)
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(
                div().pt(px(2.)).child(
                    Icon::new(icon)
                        .size(IconSize::Small)
                        .color(Color::Custom(icon_color)),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    // Without it the column is as wide as its longest line and the text never wraps.
                    .min_w_0()
                    .gap(px(2.))
                    .when_some(self.title, |d, t| {
                        d.child(
                            Label::new(t)
                                .size(LabelSize::Custom(tokens::FS_BASE))
                                .weight(FontWeight::SEMIBOLD)
                                .color(Color::Default),
                        )
                    })
                    .child(
                        div()
                            .debug_selector(|| "zenith-banner-message".into())
                            .child(
                                Label::new(self.message)
                                    .size(LabelSize::Custom(tokens::FS_SMALL))
                                    .color(Color::Muted),
                            ),
                    )
                    .when(!under.is_empty(), |d| {
                        // 4 px and the column's 2 px gap are the 6 px above the buttons.
                        d.child(h_flex().flex_wrap().gap(px(8.)).mt(px(4.)).children(under))
                    }),
            )
            .when(!beside.is_empty(), |d| {
                d.child(h_flex().gap(px(6.)).children(beside))
            })
            .into_any_element()
    }
}

#[derive(IntoElement)]
pub struct ToastCard {
    id: ElementId,
    tone: Tone,
    title: SharedString,
    message: Option<SharedString>,
    progress: Option<f32>,
    actions: Vec<AnyElement>,
    on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl ToastCard {
    pub fn new(id: impl Into<ElementId>, tone: Tone, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            tone,
            title: title.into(),
            message: None,
            progress: None,
            actions: Vec::new(),
            on_close: None,
        }
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    pub fn progress(mut self, value: f32) -> Self {
        self.progress = Some(value);
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ToastCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let bar = self.tone.mark(cx.theme());
        let role = if self.tone == Tone::Error {
            Role::Alert
        } else {
            Role::Status
        };

        h_flex()
            .id(self.id.clone())
            .role(role)
            .aria_label(self.title.clone())
            .w(px(360.))
            .py(px(10.))
            .pr(px(10.))
            .pl(px(12.))
            .gap(px(10.))
            .items_stretch()
            .rounded(tokens::R_CARD)
            .bg(c.background)
            .border_1()
            .border_color(c.border_variant)
            .shadow(tokens::shadow_popup())
            .child(div().w(px(3.)).rounded(tokens::R_HAIR).bg(bar))
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(4.))
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                Label::new(self.title.clone())
                                    .size(LabelSize::Custom(tokens::FS_BASE))
                                    .weight(FontWeight::SEMIBOLD)
                                    .color(Color::Default),
                            )
                            .when_some(self.on_close, |d, on_close| {
                                d.child(
                                    ZButton::icon_only(
                                        (self.id.clone(), "close"),
                                        IconName::Close,
                                        "Dismiss",
                                        ZButtonVariant::Ghost,
                                    )
                                    .on_click(move |_, w, cx| on_close(w, cx)),
                                )
                            }),
                    )
                    .when_some(self.message, |d, m| {
                        d.child(
                            Label::new(m)
                                .size(LabelSize::Custom(tokens::FS_SMALL))
                                .color(Color::Muted),
                        )
                    })
                    .when_some(self.progress, |d, v| {
                        d.child(Progress::new((self.id, "progress"), v, self.title))
                    })
                    .when(!self.actions.is_empty(), |d| {
                        d.child(h_flex().gap(px(6.)).pt(px(2.)).children(self.actions))
                    }),
            )
    }
}

#[derive(IntoElement)]
pub struct EmptyState {
    icon: IconName,
    title: SharedString,
    description: Option<SharedString>,
    actions: Vec<AnyElement>,
    look: EmptyLook,
}

#[derive(Clone, Copy, PartialEq)]
enum EmptyLook {
    Plain,
    Success,
    Tool,
}

/// The success state's circle fill and the colour of the icon on it, at 3:1 or better.
fn success_mark(theme: &theme::Theme) -> (Hsla, Hsla) {
    let success = theme.status().success;
    let wash = success.opacity(0.16);
    let under = tokens::composite(wash, theme.colors().background);
    (
        wash,
        tokens::readable_on_min(success, under, tokens::MIN_ICON_CONTRAST),
    )
}

impl EmptyState {
    pub fn new(icon: IconName, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            actions: Vec::new(),
            look: EmptyLook::Plain,
        }
    }

    /// The "nothing to report" look (board 32): a round 44 px success-green mark with a 24 px
    /// icon, a 14 px title and a wider description.
    pub fn success(mut self) -> Self {
        self.look = EmptyLook::Success;
        self
    }

    /// The tool window look (boards 27 to 29): a 44 px box with the window radius and a 22 px
    /// icon, the title and the text at base size, no width limit, buttons that wrap.
    pub fn tool(mut self) -> Self {
        self.look = EmptyLook::Tool;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let success = look == EmptyLook::Success;
        let tool = look == EmptyLook::Tool;
        let (gap, padding_y, padding_x) = match look {
            EmptyLook::Plain => (10., 24., 24.),
            EmptyLook::Success => (8., 20., 20.),
            EmptyLook::Tool => (8., 24., 28.),
        };
        let (mark, glyph) = match look {
            EmptyLook::Plain => (40., 22.),
            EmptyLook::Success => (44., 24.),
            EmptyLook::Tool => (44., 22.),
        };
        let radius = match look {
            EmptyLook::Plain => Some(tokens::R_ISLAND),
            EmptyLook::Success => None,
            EmptyLook::Tool => Some(tokens::R_WINDOW),
        };
        let (wash, icon_color) = if success {
            let (wash, icon) = success_mark(cx.theme());
            (wash, Color::Custom(icon))
        } else {
            (tokens::bg_field(cx), Color::Muted)
        };
        let (title_size, description_size) = match look {
            EmptyLook::Plain => (tokens::FS_BASE, tokens::FS_SMALL),
            EmptyLook::Success => (tokens::FS_HEAD, tokens::FS_BASE),
            EmptyLook::Tool => (tokens::FS_BASE, tokens::FS_BASE),
        };
        let (description_width, actions_top) = match look {
            EmptyLook::Plain => (Some(240.), 2.),
            EmptyLook::Success => (Some(280.), 6.),
            EmptyLook::Tool => (None, 6.),
        };
        v_flex()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .py(px(padding_y))
            .px(px(padding_x))
            .child(
                h_flex()
                    .debug_selector(|| "empty-state-mark".into())
                    .justify_center()
                    .size(px(mark))
                    .map(|d| match radius {
                        Some(radius) => d.rounded(radius),
                        None => d.rounded_full(),
                    })
                    .bg(wash)
                    .child(
                        Icon::new(self.icon)
                            .size(IconSize::Custom(rems(glyph / 16.)))
                            .color(icon_color),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "empty-state-title".into())
                    .when(tool, |d| {
                        d.w_full().text_center().line_height(relative(1.5))
                    })
                    .child(
                        Label::new(self.title)
                            .size(LabelSize::Custom(title_size))
                            .weight(FontWeight::SEMIBOLD)
                            .color(Color::Default),
                    ),
            )
            .when_some(self.description, |d, desc| {
                d.child(
                    div()
                        .debug_selector(|| "empty-state-description".into())
                        // A wrapped text is as wide as its longest line; the board's box is 280.
                        .when(success || tool, |d| d.w_full())
                        .when(tool, |d| d.line_height(relative(1.5)))
                        .when_some(description_width, |d, width| d.max_w(px(width)))
                        .text_center()
                        .child(
                            Label::new(desc)
                                .size(LabelSize::Custom(description_size))
                                .color(Color::Muted),
                        ),
                )
            })
            .when(!self.actions.is_empty(), |d| {
                d.child(
                    h_flex()
                        .when(tool, |d| d.w_full().flex_wrap().justify_center())
                        .gap(px(8.))
                        .pt(px(actions_top))
                        .children(self.actions),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Strip;

    impl Render for Strip {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let banner = ZBanner::new(Tone::Info, "10 problems on changed lines.")
                .strip()
                .icon(IconName::GitBranch)
                .title("New since branch:")
                .detail("Baseline applied");
            let slot = div().w(px(600.)).debug_selector(|| "strip".into());
            div().child(slot.child(banner))
        }
    }

    #[gpui::test]
    fn test_banner_strip_is_the_boards(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Strip);
        cx.run_until_parked();
        let strip = cx.debug_bounds("strip").expect("the strip");
        let bar = cx.debug_bounds("zenith-banner-bar").expect("the bar");
        let icon = cx.debug_bounds("zenith-banner-icon").expect("the icon");
        let text = cx.debug_bounds("zenith-banner-text").expect("the text");
        assert_eq!(bar.size.width, px(3.));
        assert_eq!(bar.left(), strip.left());
        assert_eq!(bar.size.height, strip.size.height);
        assert_eq!(icon.size, gpui::size(px(16.), px(16.)));
        assert_eq!(icon.left() - strip.left(), px(12.));
        assert_eq!(text.left() - icon.right(), px(10.));
        assert_eq!(text.top() - strip.top(), px(8.));
        assert_eq!(strip.right() - text.right(), px(12.));

        cx.simulate_accessibility_activation();
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        let tree = tree.expect("the tree");
        let spoken = "\"New since branch: 10 problems on changed lines. Baseline applied\"";
        assert!(tree.contains(spoken), "{tree}");
    }

    #[gpui::test]
    fn test_banner_strip_colours(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        // Hex, as the theme parser and `tokens::rgb` round a hue differently.
        let hex = |colour: Hsla| {
            let c = gpui::Rgba::from(colour);
            let byte = |v: f32| (v * 255.).round() as u8;
            format!(
                "{:02x}{:02x}{:02x}{:02x}",
                byte(c.r),
                byte(c.g),
                byte(c.b),
                byte(c.a)
            )
        };
        cx.update(|cx| {
            let theme = theme::ThemeRegistry::global(cx)
                .get("Zenith Dark")
                .expect("Zenith Dark bundled");
            let colours = |tone| {
                let (bg, bar, _, icon) = strip_colors(tone, &theme);
                [hex(bg), hex(bar), hex(icon)]
            };
            assert_eq!(colours(Tone::Info), ["233558ff", "538af9ff", "8fb6ffff"]);
            assert_eq!(colours(Tone::Warn), ["3d3420ff", "e2b13cff", "e2b13cff"]);
            assert_eq!(colours(Tone::Error), ["f4474729", "f44747ff", "f44747ff"]);
        });
    }

    #[test]
    fn test_banner_label_speaks_title_and_message() {
        assert_eq!(banner_label(None, "Signed out."), "Signed out.");
        assert_eq!(
            banner_label(Some("Notice"), "Signed out."),
            "Notice: Signed out."
        );
    }

    #[test]
    fn test_each_dialog_has_its_own_animation_id() {
        assert_ne!(
            dialog_animation_id(&"deploy".into()),
            dialog_animation_id(&"templates".into())
        );
    }

    #[test]
    fn test_dialog_width_clamps_to_viewport() {
        assert_eq!(dialog_width(px(1200.), px(16.)), px(560.));
        assert_eq!(dialog_width(px(500.), px(16.)), px(468.));
        assert_eq!(dialog_width(px(900.), px(16.)), px(560.));
    }

    struct DialogProbe {
        focus: FocusHandle,
        outside: FocusHandle,
        root_confirm: Rc<Cell<usize>>,
        btn_clicks: [Rc<Cell<usize>>; 3],
    }

    impl Render for DialogProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rc = self.root_confirm.clone();
            let b0 = self.btn_clicks[0].clone();
            let b1 = self.btn_clicks[1].clone();
            let b2 = self.btn_clicks[2].clone();
            div()
                .on_action(move |_: &menu::Confirm, _, _| rc.set(rc.get() + 1))
                .child(
                    DialogFrame::new("probe", "Add server", &self.focus)
                        .child(
                            ZButton::secondary("b0", "Test")
                                .on_click(move |_, _, _| b0.set(b0.get() + 1)),
                        )
                        .footer(
                            ZButton::secondary("b1", "Cancel")
                                .large()
                                .on_click(move |_, _, _| b1.set(b1.get() + 1)),
                        )
                        .footer(
                            ZButton::primary("b2", "OK")
                                .large()
                                .on_click(move |_, _, _| b2.set(b2.get() + 1)),
                        ),
                )
                .child(div().id("outside").track_focus(&self.outside).tab_index(0))
        }
    }

    #[gpui::test]
    fn test_dialog_tab_wraps(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|_, cx| DialogProbe {
            focus: cx.focus_handle(),
            outside: cx.focus_handle().tab_stop(true),
            root_confirm: Rc::new(Cell::new(0)),
            btn_clicks: Default::default(),
        });
        cx.run_until_parked();

        // Focus first, second, third button inside the dialog.
        cx.update(|window, app| {
            let d = view.read(app).focus.clone();
            d.focus(window, app);
            window.focus_next(app);
            window.focus_next(app);
            window.focus_next(app);
        });
        cx.run_until_parked();

        // Tab from last wraps to first (b0), never out to the control beside the dialog.
        cx.simulate_keystrokes("tab");
        cx.update(|window, app| assert!(!view.read(app).outside.is_focused(window)));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.update(|_, app| {
            assert_eq!(view.read(app).btn_clicks[0].get(), 1);
        });

        // Shift-Tab from first wraps back to last (b2).
        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, app| assert!(!view.read(app).outside.is_focused(window)));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.update(|_, app| {
            assert_eq!(view.read(app).btn_clicks[2].get(), 1);
        });
    }

    #[gpui::test]
    fn test_dialog_enter_on_button_does_not_confirm_dialog(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|_, cx| DialogProbe {
            focus: cx.focus_handle(),
            outside: cx.focus_handle().tab_stop(true),
            root_confirm: Rc::new(Cell::new(0)),
            btn_clicks: Default::default(),
        });
        cx.run_until_parked();

        // Focus footer button b2 (third tab stop).
        cx.update(|window, app| {
            let d = view.read(app).focus.clone();
            d.focus(window, app);
            window.focus_next(app);
            window.focus_next(app);
            window.focus_next(app);
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.update(|_, app| {
            let p = view.read(app);
            assert_eq!(p.btn_clicks[2].get(), 1);
            assert_eq!(p.root_confirm.get(), 0);
        });
    }
    fn theme_named(cx: &App, name: &str) -> std::sync::Arc<Theme> {
        theme::ThemeRegistry::global(cx)
            .get(name)
            .unwrap_or_else(|_| panic!("{name} bundled"))
    }

    const LIGHT: &str = "One Light";
    const DARK: &str = "Zenith Dark";

    #[test]
    fn test_alert_icon_per_tone() {
        assert_eq!(alert_icon(Tone::Info), IconName::Info);
        assert_eq!(alert_icon(Tone::Warn), IconName::Warning);
        assert_eq!(alert_icon(Tone::Error), IconName::XCircle);
        assert_eq!(alert_icon(Tone::Ok), IconName::Check);
        assert_eq!(alert_icon(Tone::Neutral), IconName::Info);
    }

    #[gpui::test]
    fn test_alert_colors_follow_theme(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let [light, dark] = [LIGHT, DARK].map(|n| theme_named(cx, n));
            for theme in [&light, &dark] {
                let a = alert_colors(Tone::Warn, theme);
                assert_eq!(a.bg, theme.colors().background);
                assert_eq!(a.tile_bg, theme.status().warning_background);
                assert_eq!(a.border, theme.colors().border_variant);
            }
            for theme in [&light, &dark] {
                let a = alert_colors(Tone::Warn, theme);
                assert!(tokens::contrast(a.message, a.bg) >= 4.5);
            }
            assert_ne!(
                alert_colors(Tone::Warn, &light).bg,
                alert_colors(Tone::Warn, &dark).bg
            );
        });
    }

    #[gpui::test]
    fn test_dialog_surface_colors(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let mut bgs = Vec::new();
            for name in [LIGHT, DARK] {
                theme::GlobalTheme::update_theme(cx, theme_named(cx, name));
                let c = cx.theme().colors().clone();
                let mut frame = dialog_surface(div(), cx);
                let style = frame.style();
                assert_eq!(style.background, Some(c.background.into()), "{name}");
                assert_eq!(style.border_color, Some(c.border_variant), "{name}");
                let want = Some(gpui::AbsoluteLength::Pixels(tokens::R_MODAL));
                assert_eq!(style.corner_radii.top_left, want, "{name}");
                assert_eq!(style.corner_radii.bottom_right, want, "{name}");
                assert_eq!(style.box_shadow, Some(tokens::shadow_popup()), "{name}");
                bgs.push(c.background);
            }
            assert_ne!(bgs[0], bgs[1]);
        });
    }

    struct AlertProbe {
        focus: FocusHandle,
        outside: FocusHandle,
        /// The host's own handle for the Discard button (plan 55.6 passes a plain `cx.focus_handle()`).
        default: FocusHandle,
        lines: usize,
        btn_clicks: [Rc<Cell<usize>>; 3],
    }

    impl AlertProbe {
        fn new(lines: usize, cx: &mut Context<Self>) -> Self {
            Self {
                focus: cx.focus_handle(),
                outside: cx.focus_handle().tab_stop(true),
                default: cx.focus_handle(),
                lines,
                btn_clicks: Default::default(),
            }
        }
    }

    impl Render for AlertProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let [b0, b1, b2] = self.btn_clicks.clone();
            let message = (1..=self.lines)
                .map(|i| format!("Line {i} of the message"))
                .collect::<Vec<_>>()
                .join("\n");
            div()
                .child(
                    AlertDialog::new("probe", Tone::Warn, "Discard changes?", &self.focus)
                        .message(message)
                        .child(
                            ZButton::secondary("b0", "Row")
                                .on_click(move |_, _, _| b0.set(b0.get() + 1)),
                        )
                        .footer(
                            ZButton::secondary("b1", "Cancel")
                                .large()
                                .on_click(move |_, _, _| b1.set(b1.get() + 1)),
                        )
                        .footer(
                            div().debug_selector(|| "probe-footer-button".into()).child(
                                ZButton::primary("b2", "Discard")
                                    .track_focus(&self.default)
                                    .large()
                                    .key_hint("\u{21b5}")
                                    .on_click(move |_, _, _| b2.set(b2.get() + 1)),
                            ),
                        ),
                )
                .child(div().id("outside").track_focus(&self.outside).tab_index(0))
        }
    }

    #[gpui::test]
    fn test_alert_dialog_size_at_real_windows(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, cx| AlertProbe::new(3, cx));
        for name in [LIGHT, DARK] {
            cx.update(|_, app| {
                let theme = theme_named(app, name);
                theme::GlobalTheme::update_theme(app, theme);
            });
            for (w, h) in [(1000., 700.), (1400., 900.), (1000., 420.)] {
                cx.simulate_resize(gpui::size(px(w), px(h)));
                cx.run_until_parked();
                let b = cx
                    .debug_bounds("zenith-alert-dialog")
                    .expect("dialog rendered");
                assert_eq!(b.size.width, px(440.), "{name} {w}x{h}");
                assert!(b.size.height <= px(h - 32.), "{name} {w}x{h}: {:?}", b.size);
                let window =
                    gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(w), px(h)));
                assert!(window.contains(&b.origin) && window.contains(&b.bottom_right()));
            }
        }
    }

    struct WidthProbe {
        focus: FocusHandle,
    }

    impl Render for WidthProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            AlertDialog::new("probe-xl", Tone::Info, "PHP", &self.focus).extra_wide()
        }
    }

    /// 768 px (48 rem) in a large window, the viewport minus 32 in a small one.
    #[gpui::test]
    fn test_extra_wide_dialog_is_768_and_clamps_to_the_viewport(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, cx| WidthProbe {
            focus: cx.focus_handle(),
        });
        for (w, expected) in [(1400., 768.), (900., 768.), (600., 568.)] {
            cx.simulate_resize(gpui::size(px(w), px(700.)));
            cx.run_until_parked();
            let b = cx.debug_bounds("zenith-alert-dialog").expect("dialog");
            assert_eq!(b.size.width, px(expected), "{w}");
        }
    }

    #[test]
    fn test_alert_width_is_440_and_clamps_to_the_viewport() {
        assert_eq!(alert_width(px(1200.), px(16.)), px(440.));
        assert_eq!(alert_width(px(472.), px(16.)), px(440.));
        assert_eq!(alert_width(px(400.), px(16.)), px(368.));
        assert_eq!(alert_width(px(20.), px(16.)), px(0.));
    }

    #[test]
    fn narrow_width_is_420_and_clamps() {
        assert_eq!(narrow_width(px(1200.), px(16.)), px(420.));
        assert_eq!(narrow_width(px(452.), px(16.)), px(420.));
        assert_eq!(narrow_width(px(400.), px(16.)), px(368.));
        assert_eq!(narrow_width(px(20.), px(16.)), px(0.));
    }

    struct TallProbe {
        focus: FocusHandle,
        lines: usize,
    }

    impl Render for TallProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let lines = (1..=self.lines).map(|i| div().child(format!("Line {i}")));
            DialogFrame::new("tall", "Tall", &self.focus)
                .narrow()
                .children(lines)
                .footer(
                    div()
                        .debug_selector(|| "tall-footer-button".into())
                        .child(ZButton::primary("tall-ok", "OK").large()),
                )
        }
    }

    /// A body taller than the window scrolls; the header and the footer stay on screen.
    #[gpui::test]
    fn dialog_frame_body_scrolls_in_a_short_window(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, cx| TallProbe {
            focus: cx.focus_handle(),
            lines: 40,
        });
        cx.simulate_resize(gpui::size(px(1000.), px(300.)));
        cx.run_until_parked();
        let frame = cx.debug_bounds("zenith-dialog-frame").expect("the frame");
        assert_eq!(frame.size.width, px(420.));
        assert!(frame.size.height <= px(268.), "{:?}", frame.size);
        let button = cx.debug_bounds("tall-footer-button").expect("the footer");
        assert!(button.bottom() <= px(300.), "footer on screen: {button:?}");
        assert!(
            frame.contains(&button.bottom_right()),
            "{frame:?} {button:?}"
        );
    }

    #[gpui::test]
    fn test_alert_dialog_long_message_fits_1000x420(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, cx| AlertProbe::new(60, cx));
        cx.simulate_resize(gpui::size(px(1000.), px(420.)));
        cx.run_until_parked();
        let dialog = cx
            .debug_bounds("zenith-alert-dialog")
            .expect("dialog rendered");
        assert!(dialog.size.height <= px(388.), "{:?}", dialog.size);
        let window =
            gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(1000.), px(420.)));
        let button = cx
            .debug_bounds("probe-footer-button")
            .expect("footer button rendered");
        assert!(window.contains(&button.origin) && window.contains(&button.bottom_right()));
        assert!(window.contains(&dialog.bottom_right()));
    }

    #[gpui::test]
    fn test_tracked_default_button_stays_a_tab_stop(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|_, cx| AlertProbe::new(3, cx));
        cx.run_until_parked();
        cx.update(|window, app| {
            view.read(app).focus.clone().focus(window, app);
            for _ in 0..3 {
                window.focus_next(app);
            }
        });
        cx.update(|window, app| assert!(view.read(app).default.is_focused(window)));
    }

    #[gpui::test]
    fn test_alert_dialog_tab_wraps(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|_, cx| AlertProbe::new(3, cx));
        cx.run_until_parked();

        cx.update(|window, app| {
            let d = view.read(app).focus.clone();
            d.focus(window, app);
            window.focus_next(app);
            window.focus_next(app);
            window.focus_next(app);
        });
        cx.run_until_parked();

        // Tab from the last button wraps to the first, never out to the control beside it.
        cx.simulate_keystrokes("tab");
        cx.update(|window, app| assert!(!view.read(app).outside.is_focused(window)));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.update(|_, app| assert_eq!(view.read(app).btn_clicks[0].get(), 1));

        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, app| assert!(!view.read(app).outside.is_focused(window)));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.update(|_, app| assert_eq!(view.read(app).btn_clicks[2].get(), 1));
    }

    struct Empty {
        success: bool,
    }

    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = div()
                .debug_selector(|| "empty-action".into())
                .child(ZButton::secondary("again", "Run again"));
            let state = EmptyState::new(IconName::Check, "No problems since main")
                .description(
                    "38 changed files checked in 6.2 s with PHPStan and PHPCS. \
                     23 older problems are hidden.",
                )
                .action(button);
            let state = if self.success { state.success() } else { state };
            let slot = div().w(px(600.)).debug_selector(|| "empty".into());
            div().child(slot.child(state))
        }
    }

    /// Circle size, top padding, circle-to-title gap, description-to-button gap, and the
    /// description's width.
    fn empty_sizes(success: bool, cx: &mut gpui::TestAppContext) -> ([Pixels; 4], Pixels) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Empty { success });
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let (host, mark) = (bounds("empty"), bounds("empty-state-mark"));
        let description = bounds("empty-state-description");
        let sizes = [
            mark.size.width,
            mark.top() - host.top(),
            bounds("empty-state-title").top() - mark.bottom(),
            bounds("empty-action").top() - description.bottom(),
        ];
        (sizes, description.size.width)
    }

    #[gpui::test]
    fn test_success_empty_state_is_the_boards(cx: &mut gpui::TestAppContext) {
        let (sizes, description) = empty_sizes(true, cx);
        assert_eq!(sizes, [px(44.), px(20.), px(8.), px(14.)]);
        assert_eq!(description, px(280.));
    }

    #[gpui::test]
    fn test_default_empty_state_is_unchanged(cx: &mut gpui::TestAppContext) {
        let (sizes, description) = empty_sizes(false, cx);
        assert_eq!(sizes, [px(40.), px(24.), px(10.), px(12.)]);
        assert!(description <= px(240.), "{description:?}");
    }

    #[gpui::test]
    fn test_success_mark_reads_on_every_theme(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let registry = theme::ThemeRegistry::global(cx);
            for name in registry.list_names() {
                let theme = registry.get(&name).unwrap();
                let (wash, icon) = success_mark(&theme);
                let under = tokens::composite(wash, theme.colors().background);
                let ratio = tokens::contrast(icon, under);
                assert!(ratio >= 2.95, "{name}: {ratio}");
            }
        });
    }

    struct Tool;

    impl Render for Tool {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            // Fixed boxes in place of buttons: their widths do not hang on the test font.
            let button = |name: &'static str| {
                div()
                    .debug_selector(move || name.into())
                    .w(px(150.))
                    .h(px(20.))
            };
            let state = EmptyState::new(IconName::Check, "No hooks indexed yet")
                .tool()
                .description("Add a route.")
                .action(button("tool-action"));
            let slot = div().w(px(600.)).debug_selector(|| "tool".into());
            div().child(slot.child(state))
        }
    }

    #[gpui::test]
    fn test_tool_empty_state_is_the_boards(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Tool);
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let host = bounds("tool");
        let mark = bounds("empty-state-mark");
        let title = bounds("empty-state-title");
        let description = bounds("empty-state-description");
        assert_eq!(mark.size, gpui::size(px(44.), px(44.)));
        assert_eq!(mark.top() - host.top(), px(24.));
        assert_eq!(title.top() - mark.bottom(), px(8.));
        assert_eq!(description.left() - host.left(), px(28.));
        // 600 less the 28 px padding on each side: no width limit of its own.
        assert_eq!(description.size.width, px(544.));
        assert_eq!(bounds("tool-action").top() - description.bottom(), px(14.));
    }

    struct NarrowTool;

    impl Render for NarrowTool {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = |name: &'static str| {
                div()
                    .debug_selector(move || name.into())
                    .w(px(150.))
                    .h(px(20.))
            };
            let state = EmptyState::new(IconName::Check, "No hooks indexed yet")
                .tool()
                .action(button("first"))
                .action(button("second"));
            div().child(
                div()
                    .w(px(240.))
                    .debug_selector(|| "narrow".into())
                    .child(state),
            )
        }
    }

    #[gpui::test]
    fn test_tool_empty_state_buttons_wrap_in_a_narrow_panel(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| NarrowTool);
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let (host, first, second) = (bounds("narrow"), bounds("first"), bounds("second"));
        assert_eq!(second.top() - first.bottom(), px(8.));
        for button in [first, second] {
            assert!(button.left() >= host.left(), "{button:?} {host:?}");
            assert!(button.right() <= host.right(), "{button:?} {host:?}");
        }
    }

    struct Card {
        below: bool,
        width: f32,
    }

    impl Render for Card {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = |name: &'static str, width: f32| {
                div()
                    .debug_selector(move || name.into())
                    .w(px(width))
                    .h(px(20.))
            };
            let banner = ZBanner::new(Tone::Error, "Routes from the other 29 files are shown.")
                .title("Could not read 2 route files")
                .action(button("open-file", 90.))
                .action(button("re-scan", 70.));
            let banner = if self.below { banner.below() } else { banner };
            let slot = div().w(px(self.width)).debug_selector(|| "card".into());
            div().child(slot.child(banner))
        }
    }

    #[gpui::test]
    fn test_banner_below_puts_the_buttons_under_the_text(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Card {
            below: true,
            width: 240.,
        });
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let (card, text) = (bounds("card"), bounds("zenith-banner-message"));
        let (open, scan) = (bounds("open-file"), bounds("re-scan"));
        assert_eq!(open.top() - text.bottom(), px(6.));
        assert_eq!(open.left(), text.left());
        assert_eq!(scan.top(), open.top());
        assert_eq!(scan.left() - open.right(), px(8.));
        assert!(scan.right() <= card.right(), "{scan:?} {card:?}");
    }

    #[gpui::test]
    fn test_banner_below_wraps_the_buttons_in_a_narrow_panel(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Card {
            below: true,
            width: 180.,
        });
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let (card, open, scan) = (bounds("card"), bounds("open-file"), bounds("re-scan"));
        assert_eq!(scan.left(), open.left());
        assert_eq!(scan.top() - open.bottom(), px(8.));
        assert!(scan.right() <= card.right(), "{scan:?} {card:?}");
    }

    #[gpui::test]
    fn test_banner_buttons_stay_beside_the_text(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Card {
            below: false,
            width: 600.,
        });
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let (text, open) = (bounds("zenith-banner-message"), bounds("open-file"));
        assert!(open.left() >= text.right(), "{open:?} {text:?}");
        assert!(open.top() < text.bottom(), "{open:?} {text:?}");
    }
}
