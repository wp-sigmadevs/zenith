use std::rc::Rc;

use gpui::{
    AnyElement, ElementId, FocusHandle, FontWeight, Hsla, ParentElement, Pixels, Role, SharedString,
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
        }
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
        let width = dialog_width(window.viewport_size().width, window.rem_size());
        let focus_next = self.focus.clone();
        let focus_prev = self.focus.clone();

        let header = h_flex()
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
            .pt(px(6.))
            .px(px(18.))
            .pb(px(16.))
            .gap(px(12.))
            .children(self.body);

        let has_footer = !self.footer.is_empty();
        let footer = h_flex()
            .py(px(12.))
            .px(px(18.))
            .gap(px(8.))
            .justify_end()
            .bg(c.border)
            .border_t_1()
            .border_color(c.border_variant)
            .rounded_b(tokens::R_MODAL)
            .children(self.footer);

        let frame = v_flex()
            .id(self.id.clone())
            .key_context(DIALOG_CONTEXT)
            .track_focus(&self.focus)
            .tab_group()
            .role(Role::Dialog)
            .aria_label(self.title)
            .w(width)
            .bg(c.background)
            .rounded(tokens::R_MODAL)
            .border_1()
            .border_color(c.border_variant)
            .shadow(tokens::shadow_float())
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

#[derive(IntoElement)]
pub struct ZBanner {
    tone: Tone,
    message: SharedString,
    title: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl ZBanner {
    pub fn new(tone: Tone, message: impl Into<SharedString>) -> Self {
        Self {
            tone,
            message: message.into(),
            title: None,
            actions: Vec::new(),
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

impl RenderOnce for ZBanner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (bg, border, icon, icon_color) = banner_colors(self.tone, cx.theme());
        let role = if matches!(self.tone, Tone::Warn | Tone::Error) {
            Role::Alert
        } else {
            Role::Status
        };

        h_flex()
            .id(SharedString::from(format!("zbanner-{}", self.message)))
            .role(role)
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
                        Label::new(self.message)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(Color::Muted),
                    ),
            )
            .when(!self.actions.is_empty(), |d| {
                d.child(h_flex().gap(px(6.)).children(self.actions))
            })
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
            .shadow(tokens::shadow_pop())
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
}

impl EmptyState {
    pub fn new(icon: IconName, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            actions: Vec::new(),
        }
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
        v_flex()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .p(px(24.))
            .child(
                h_flex()
                    .justify_center()
                    .size(px(40.))
                    .rounded(tokens::R_ISLAND)
                    .bg(tokens::bg_field(cx))
                    .child(
                        Icon::new(self.icon)
                            .size(IconSize::Custom(rems(22. / 16.)))
                            .color(Color::Muted),
                    ),
            )
            .child(
                Label::new(self.title)
                    .size(LabelSize::Custom(tokens::FS_BASE))
                    .weight(FontWeight::SEMIBOLD)
                    .color(Color::Default),
            )
            .when_some(self.description, |d, desc| {
                d.child(
                    div().max_w(px(240.)).child(
                        Label::new(desc)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(Color::Muted),
                    ),
                )
            })
            .when(!self.actions.is_empty(), |d| {
                d.child(h_flex().gap(px(8.)).pt(px(2.)).children(self.actions))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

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
}
