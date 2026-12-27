use std::sync::Arc;

use gpui::{
    BoxShadow, ClickEvent, CursorStyle, Div, ElementId, FocusHandle, Focusable, Role, SharedString,
};
use ui::{Clickable, Toggleable, prelude::*};
use ui_input::{ERASED_EDITOR_FACTORY, ErasedEditor};

use crate::{FocusRingExt as _, Tone, focus::ring_accent, tokens};

/// Board 52 `.inp`: 26 px, `bg-field`, focus border + halo. An Entity (owns its editor).
pub struct TextField {
    editor: Arc<dyn ErasedEditor>,
    label: Option<SharedString>,
    icon: Option<IconName>,
    error: Option<SharedString>,
    tab_index: Option<isize>,
    /// The text is drawn as bullets and the field is a password input to a screen reader.
    masked: bool,
    /// Spoken after the label when there is no error.
    description: Option<SharedString>,
}

impl TextField {
    pub fn new(window: &mut Window, cx: &mut App, placeholder: &str) -> Self {
        let editor_factory = ERASED_EDITOR_FACTORY
            .get()
            .expect("ErasedEditorFactory to be initialized");
        let editor = (editor_factory)(window, cx);
        editor.set_placeholder_text(placeholder, window, cx);
        Self {
            editor,
            label: None,
            icon: None,
            error: None,
            tab_index: None,
            masked: false,
            description: None,
        }
    }

    pub fn search(window: &mut Window, cx: &mut App, placeholder: &str) -> Self {
        let mut this = Self::new(window, cx, placeholder);
        this.icon = Some(IconName::MagnifyingGlass);
        this
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = Some(index);
        self
    }

    pub fn text(&self, cx: &App) -> String {
        self.editor.text(cx)
    }

    pub fn set_text(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.editor.set_text(text, window, cx);
    }

    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }

    pub fn editor(&self) -> &Arc<dyn ErasedEditor> {
        &self.editor
    }

    /// Masks the text (bullets) and makes the field a password input to a screen reader. The
    /// field never exposes its text as an accessible value.
    pub fn set_masked(&mut self, masked: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.masked = masked;
        self.editor.set_masked(masked, window, cx);
        cx.notify();
    }

    pub fn is_masked(&self) -> bool {
        self.masked
    }

    pub fn description(&self) -> Option<&SharedString> {
        self.description.as_ref()
    }

    /// Extra text a screen reader speaks after the label; an error takes its place.
    pub fn set_aria_description(
        &mut self,
        description: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if self.description != description {
            self.description = description;
            cx.notify();
        }
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors();
        let s = cx.theme().status();
        let focus_handle = self.editor.focus_handle(cx);
        let is_focused = focus_handle.contains_focused(window, cx);
        let has_error = self.error.is_some();

        let configured_handle = if let Some(tab_index) = self.tab_index {
            focus_handle.tab_index(tab_index).tab_stop(true)
        } else {
            focus_handle
        };

        let hover_border = c.text_placeholder;
        // The box is the field's node for a screen reader: a label, the error or the description,
        // and never the value of a masked field.
        let spoken = self.error.clone().or_else(|| self.description.clone());
        let box_el = h_flex()
            .id(("zenith-text-field", cx.entity_id()))
            .role(if self.masked {
                Role::PasswordInput
            } else {
                Role::TextInput
            })
            .when_some(self.label.clone(), |d, label| d.aria_label(label))
            .when_some(spoken, |d, text| d.aria_description(text))
            .track_focus(&configured_handle)
            .h(tokens::H_INPUT)
            .w_full()
            .px(px(8.))
            .gap(px(6.))
            .rounded(tokens::R_CTL)
            .bg(tokens::bg_field(cx))
            .border_1()
            .border_color(c.border_variant)
            .when(!is_focused && !has_error, |d| {
                d.hover(move |st| st.border_color(hover_border))
            })
            .when(is_focused, |d| {
                d.border_color(c.border_focused).shadow(vec![
                    BoxShadow::new(px(0.), px(0.), tokens::rgba(tokens::FOCUS_HALO))
                        .spread_radius(px(2.)),
                ])
            })
            .when(has_error, |d| d.border_color(s.error_border))
            .when_some(self.icon, |d, i| {
                d.child(Icon::new(i).size(IconSize::Small).color(Color::Muted))
            })
            .child(self.editor.render(window, cx));

        let mut col = if let Some(label) = self.label.clone() {
            field(label, box_el)
        } else {
            v_flex().w_full().gap(px(4.)).child(box_el)
        };

        if let Some(err) = self.error.clone() {
            col = col.child(
                div()
                    .debug_selector(|| "zenith-field-error".into())
                    .child(InlineMessage::new(Tone::Error, err)),
            );
        }

        col
    }
}

/// Dropdown trigger for `ui::PopoverMenu`.
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    value: SharedString,
    label: SharedString,
    open: bool,
    disabled: bool,
    description: Option<SharedString>,
    tab_index: isize,
    min_width: Pixels,
    on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    a11y_actions: Vec<(gpui::accesskit::Action, A11yListener)>,
}

type A11yListener =
    Box<dyn FnMut(Option<&gpui::accesskit::ActionData>, &mut Window, &mut App) + 'static>;

/// A longer value is cut with an ellipsis.
const SELECT_MAX_WIDTH: Pixels = px(320.);

impl Select {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            label: label.into(),
            open: false,
            disabled: false,
            description: None,
            tab_index: 0,
            min_width: px(150.),
            on_click: None,
            a11y_actions: Vec::new(),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Spoken after the name and the value.
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn tab_index(mut self, tab_index: isize) -> Self {
        self.tab_index = tab_index;
        self
    }

    pub fn min_width(mut self, min_width: Pixels) -> Self {
        self.min_width = min_width;
        self
    }

    /// For Expand and Collapse sent by assistive technology. Ignored while disabled.
    pub fn on_a11y_action(
        mut self,
        action: gpui::accesskit::Action,
        listener: impl FnMut(Option<&gpui::accesskit::ActionData>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.a11y_actions.push((action, Box::new(listener)));
        self
    }
}

impl Clickable for Select {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    fn cursor_style(self, _: CursorStyle) -> Self {
        self
    }
}

impl Toggleable for Select {
    fn toggle_state(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
}

impl RenderOnce for Select {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let hover_border = c.text_placeholder;
        let visual = h_flex()
            .id((self.id.clone(), "visual"))
            .h(tokens::H_INPUT)
            .min_w(self.min_width)
            .max_w(SELECT_MAX_WIDTH)
            .px(px(8.))
            .gap(px(10.))
            .justify_between()
            .rounded(tokens::R_CTL)
            .bg(tokens::bg_field(cx))
            .border_1()
            .border_color(if self.open {
                ring_accent(c)
            } else {
                c.border_variant
            })
            .when(!self.disabled && !self.open, |d| {
                d.hover(move |st| st.border_color(hover_border))
            })
            .child(
                div()
                    .min_w_0()
                    .debug_selector(|| "zenith-select-value".into())
                    .child(
                        Label::new(self.value.clone())
                            .size(LabelSize::Custom(tokens::FS_BASE))
                            .color(Color::Default)
                            .truncate(),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "zenith-select-chevron".into())
                    .child(
                        Icon::new(if self.open {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .size(IconSize::XSmall)
                        .color(Color::Default),
                    ),
            );

        div()
            .id(self.id)
            .role(Role::ComboBox)
            .aria_label(self.label)
            .aria_expanded(self.open)
            .aria_value(self.value)
            .when_some(self.description, |d, text| d.aria_description(text))
            .when(self.disabled, |d| d.opacity(0.4).aria_disabled(true))
            .when(!self.disabled, |d| {
                self.a11y_actions
                    .into_iter()
                    .fold(d, |d, (action, listener)| {
                        d.on_a11y_action(action, listener)
                    })
                    .tab_index(self.tab_index)
                    .focus_ring(tokens::R_CTL, cx)
                    .cursor_pointer()
                    // Enter and Space click on release. A key still held after it chose an entry
                    // in the menu must not count as a new press here, or the menu opens again.
                    .capture_key_down(|event, window, _| {
                        if event.is_held {
                            window.prevent_default();
                        }
                    })
                    .when_some(self.on_click, |d, f| d.on_click(f))
            })
            .child(visual)
    }
}

pub fn field(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(
            Label::new(label)
                .size(LabelSize::Custom(tokens::FS_SMALL))
                .color(Color::Muted),
        )
        .child(control)
}

#[derive(IntoElement)]
pub struct InlineMessage {
    tone: Tone,
    text: SharedString,
}

impl InlineMessage {
    pub fn new(tone: Tone, text: impl Into<SharedString>) -> Self {
        Self {
            tone,
            text: text.into(),
        }
    }
}

/// Icon and text colour of an inline message of this tone.
pub(crate) fn inline_colors(tone: Tone, theme: &theme::Theme) -> (IconName, gpui::Hsla) {
    let c = theme.colors();
    let s = theme.status();
    let (icon, color) = match tone {
        Tone::Error => (IconName::XCircle, s.error),
        Tone::Warn => (IconName::Warning, s.warning),
        Tone::Ok => (IconName::Check, s.success),
        Tone::Info | Tone::Neutral => (IconName::Info, c.text_accent),
        Tone::Agent => (IconName::Info, tokens::agent_for(theme)),
    };
    (icon, tokens::readable_on(color, theme.colors().background))
}

/// What a screen reader gets for an inline message: an alert for errors and warnings, a status
/// for the rest, and the text as the label (a `Label` inside is not in the accessibility tree).
pub(crate) fn inline_a11y(tone: Tone, text: &SharedString) -> (Role, SharedString) {
    let role = if matches!(tone, Tone::Error | Tone::Warn) {
        Role::Alert
    } else {
        Role::Status
    };
    (role, text.clone())
}

impl RenderOnce for InlineMessage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (icon, color) = inline_colors(self.tone, cx.theme());
        let (role, label) = inline_a11y(self.tone, &self.text);

        let row = h_flex()
            .id(SharedString::from(format!("inline-msg-{}", self.text)))
            .gap(px(4.))
            .role(role)
            .aria_label(label)
            .child(
                Icon::new(icon)
                    .size(IconSize::XSmall)
                    .color(Color::Custom(color)),
            )
            .child(
                Label::new(self.text)
                    .size(LabelSize::Custom(tokens::FS_SMALL))
                    .color(Color::Custom(color)),
            );
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inline_message_role_and_label() {
        let text = SharedString::from("The passphrases do not match");
        for (tone, role) in [
            (Tone::Error, Role::Alert),
            (Tone::Warn, Role::Alert),
            (Tone::Info, Role::Status),
            (Tone::Ok, Role::Status),
            (Tone::Neutral, Role::Status),
            (Tone::Agent, Role::Status),
        ] {
            assert_eq!(
                inline_a11y(tone, &text),
                (role, SharedString::from("The passphrases do not match")),
                "{tone:?}"
            );
        }
    }
    use crate::{DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, move_focus};
    use gpui::{Entity, KeyBinding};

    struct FieldHost {
        field: Entity<TextField>,
    }

    impl Render for FieldHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(self.field.clone())
        }
    }

    struct SelectHost;

    impl Render for SelectHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let long = "a value that is far too long for the widest select there can be";
            div().child(Select::new("select", "Font", long))
        }
    }

    /// The board's `.drop`: a 12 px chevron, 10 px after the value.
    #[gpui::test]
    fn test_select_chevron_is_the_boards(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            cx.update_global(|store: &mut settings::SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"ui_font_size": 16}"#, cx);
            });
        });
        let (_, cx) = cx.add_window_view(|_, _| SelectHost);
        cx.run_until_parked();
        let value = cx.debug_bounds("zenith-select-value").expect("the value");
        let chevron = cx
            .debug_bounds("zenith-select-chevron")
            .expect("the chevron");
        assert_eq!(chevron.size, gpui::size(px(12.), px(12.)));
        assert_eq!(chevron.left() - value.right(), px(10.));
    }

    #[gpui::test]
    fn test_text_field_round_trip(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|window, cx| FieldHost {
            field: cx.new(|cx| TextField::new(window, cx, "Host")),
        });
        cx.update(|window, app| {
            let f = view.read(app).field.clone();
            let ed = f.read(app).editor().clone();
            ed.set_text("example.com", window, app);
            assert_eq!(f.read(app).text(app), "example.com");
        });
    }

    #[gpui::test]
    fn test_set_error_shows_message(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|window, cx| FieldHost {
            field: cx.new(|cx| TextField::new(window, cx, "Host")),
        });
        cx.run_until_parked();
        cx.update(|_, app| {
            let f = view.read(app).field.clone();
            f.update(app, |this, cx| {
                this.set_error(Some("Required".into()), cx);
            });
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-field-error").is_some());
    }

    #[gpui::test]
    fn test_masked_and_description_state(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|window, cx| FieldHost {
            field: cx.new(|cx| TextField::new(window, cx, "Host")),
        });
        let field = view.read_with(cx, |host, _| host.field.clone());
        assert!(!field.read_with(cx, |field, _| field.is_masked()));
        assert_eq!(
            field.read_with(cx, |field, _| field.description().cloned()),
            None
        );
        cx.update(|window, app| {
            field.update(app, |field, cx| {
                field.set_masked(true, window, cx);
                field.set_aria_description(Some("At least 12 characters".into()), cx);
            });
        });
        cx.run_until_parked();
        assert!(field.read_with(cx, |field, _| field.is_masked()));
        assert_eq!(
            field
                .read_with(cx, |field, _| field.description().cloned())
                .as_deref(),
            Some("At least 12 characters")
        );
    }

    struct DialogFieldProbe {
        dialog: FocusHandle,
        f1: Entity<TextField>,
        f2: Entity<TextField>,
    }

    impl Render for DialogFieldProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let h = self.dialog.clone();
            let h2 = h.clone();
            v_flex()
                .key_context(DIALOG_CONTEXT)
                .tab_group()
                .track_focus(&self.dialog)
                .on_action(move |_: &FocusNextControl, w, cx| move_focus(&h, true, w, cx))
                .on_action(move |_: &FocusPreviousControl, w, cx| move_focus(&h2, false, w, cx))
                .child(self.f1.clone())
                .child(self.f2.clone())
        }
    }

    #[gpui::test]
    fn test_tab_leaves_field_inside_dialog(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            cx.bind_keys([KeyBinding::new(
                "tab",
                FocusNextControl,
                Some("ZenithDialog > Editor"),
            )]);
        });
        let (view, cx) = cx.add_window_view(|window, cx| DialogFieldProbe {
            dialog: cx.focus_handle(),
            f1: cx.new(|cx| TextField::new(window, cx, "First").tab_index(0)),
            f2: cx.new(|cx| TextField::new(window, cx, "Second").tab_index(1)),
        });
        cx.run_until_parked();

        cx.update(|window, app| {
            let f1 = view.read(app).f1.clone();
            let ed = f1.read(app).editor().clone();
            ed.set_text("abc", window, app);
            f1.focus_handle(app).focus(window, app);
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("tab");
        cx.update(|window, app| {
            let p = view.read(app);
            assert!(p.f2.focus_handle(app).is_focused(window));
            assert_eq!(p.f1.read(app).text(app), "abc");
        });
    }
}
