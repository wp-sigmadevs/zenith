use std::rc::Rc;

use gpui::{ClickEvent, ElementId, FontWeight, Hsla, Role, SharedString, Toggled};
use theme::Theme;
use ui::prelude::*;

use crate::{FocusRingExt as _, motion, tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Info,
    Ok,
    Warn,
    Error,
    Agent,
}

impl Tone {
    /// `(background, foreground)` per UI-01 §4 Badge row.
    pub fn colors(self, theme: &Theme) -> (Hsla, Hsla) {
        let c = theme.colors();
        let s = theme.status();
        match self {
            Tone::Ok => (s.success_background, s.success),
            Tone::Error => (s.error_background, s.error),
            Tone::Warn => (s.warning_background, s.warning),
            Tone::Info => (s.info_background, c.text_accent),
            Tone::Agent => (tokens::rgba(tokens::AGENT_BG), tokens::rgb(tokens::AGENT)),
            Tone::Neutral => (s.hint_background, c.text_muted),
        }
    }

    /// Solid mark colour (dot, toast bar, progress fill).
    pub fn mark(self, theme: &Theme) -> Hsla {
        let c = theme.colors();
        let s = theme.status();
        match self {
            Tone::Info => c.icon_accent,
            Tone::Ok => s.success,
            Tone::Warn => s.warning,
            Tone::Error => s.error_border,
            Tone::Agent => tokens::rgb(tokens::AGENT),
            Tone::Neutral => c.text_muted,
        }
    }
}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Pill {
    id: ElementId,
    label: SharedString,
    selected: bool,
    error: bool,
    icon: Option<IconName>,
    on_click: Option<OnClick>,
}

impl Pill {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected: false,
            error: false,
            icon: None,
            on_click: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Pill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let s = cx.theme().status();
        let (bg, border, fg) = if self.error {
            (s.error_background, s.error_border, s.error)
        } else if self.selected {
            (c.element_selected, c.icon_accent, c.text)
        } else {
            (s.hint_background, c.border_transparent, c.text_muted)
        };

        let visual = h_flex()
            .id((self.id.clone(), "visual"))
            .h(tokens::H_PILL)
            .px(px(8.))
            .gap(px(4.))
            .rounded(tokens::R_PILL)
            .border_1()
            .bg(bg)
            .border_color(border)
            .when_some(self.icon, |d, i| {
                d.child(Icon::new(i).size(IconSize::XSmall).color(Color::Custom(fg)))
            })
            .child(
                Label::new(self.label.clone())
                    .size(LabelSize::Custom(tokens::FS_PILL))
                    .weight(FontWeight::MEDIUM)
                    .color(Color::Custom(fg)),
            );

        if let Some(on_click) = self.on_click {
            div()
                .id(self.id)
                .role(Role::Button)
                .aria_label(self.label)
                .aria_toggled(if self.selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .tab_index(0)
                .focus_ring(tokens::R_PILL, cx)
                .cursor_pointer()
                .on_click({
                    let f = on_click.clone();
                    move |e, w, cx| f(e, w, cx)
                })
                .on_action(move |_: &menu::Confirm, w, cx| {
                    on_click(&ClickEvent::default(), w, cx);
                })
                .child(visual)
                .into_any_element()
        } else {
            div().id(self.id).child(visual).into_any_element()
        }
    }
}

#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: Tone,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>, tone: Tone) -> Self {
        Self {
            label: label.into(),
            tone,
        }
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (bg, fg) = self.tone.colors(cx.theme());
        h_flex()
            .h(rems(18. / 16.))
            .px(px(6.))
            .rounded(tokens::R_BADGE)
            .bg(bg)
            .child(
                Label::new(self.label)
                    .size(LabelSize::Custom(tokens::FS_CAPS))
                    .weight(FontWeight::SEMIBOLD)
                    .color(Color::Custom(fg)),
            )
    }
}

pub fn count_text(count: usize) -> SharedString {
    if count > 99 {
        "99+".into()
    } else {
        count.to_string().into()
    }
}

/// WCAG relative luminance of `colour`.
fn luminance(colour: Hsla) -> f32 {
    let rgb = gpui::Rgba::from(colour);
    let linear = |c: f32| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

/// WCAG contrast ratio of two colours, 1.0..=21.0.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever reads better on `bg` (at least 4.58:1 on any colour).
fn legible_on(bg: Hsla) -> Hsla {
    let (black, white) = (gpui::black(), gpui::white());
    if contrast(black, bg) >= contrast(white, bg) {
        black
    } else {
        white
    }
}

/// The count's background and text colour.
fn count_colours(accent: bool, theme: &Theme) -> (Hsla, Hsla) {
    if accent {
        (
            tokens::rgb(tokens::PRIMARY),
            tokens::rgb(tokens::ON_PRIMARY),
        )
    } else {
        let bg = theme.status().error_border;
        (bg, legible_on(bg))
    }
}

#[derive(IntoElement)]
pub struct Count {
    count: usize,
    accent: bool,
}

impl Count {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            accent: false,
        }
    }

    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }
}

impl RenderOnce for Count {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (bg, fg) = count_colours(self.accent, cx.theme());
        h_flex()
            .justify_center()
            .h(rems(1.))
            .min_w(rems(1.))
            .px(px(4.))
            .rounded(px(8.))
            .bg(bg)
            .child(
                Label::new(count_text(self.count))
                    .size(LabelSize::Custom(tokens::FS_CAPS))
                    .weight(FontWeight::BOLD)
                    .color(Color::Custom(fg)),
            )
    }
}

#[derive(IntoElement)]
pub struct StatusDot {
    id: ElementId,
    tone: Tone,
    running: bool,
}

impl StatusDot {
    pub fn new(id: impl Into<ElementId>, tone: Tone) -> Self {
        Self {
            id: id.into(),
            tone,
            running: false,
        }
    }

    pub fn running(mut self) -> Self {
        self.running = true;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.tone.mark(cx.theme());
        let dot = div().size(px(8.)).rounded_full().bg(color);
        if self.running {
            motion::pulse(dot, self.id, tokens::DUR_PULSE, 0.6).into_any_element()
        } else {
            dot.id(self.id).into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Rgba;
    use theme::ThemeRegistry;

    #[test]
    fn test_count_text_caps_at_99() {
        assert_eq!(count_text(0), SharedString::from("0"));
        assert_eq!(count_text(99), SharedString::from("99"));
        assert_eq!(count_text(100), SharedString::from("99+"));
    }

    #[gpui::test]
    fn test_count_text_meets_aa_on_the_error_background(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            for name in ["Zenith Dark", "Zenith Dark High Contrast"] {
                let theme = ThemeRegistry::global(cx).get(name).expect(name);
                let (bg, fg) = count_colours(false, &theme);
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{name}: {ratio}");
            }
        });
    }

    #[gpui::test]
    fn test_tone_colors_match_zenith_dark(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let zd = ThemeRegistry::global(cx)
                .get("Zenith Dark")
                .expect("Zenith Dark bundled");
            let (err_bg, err_fg) = Tone::Error.colors(&zd);
            assert_eq!(Rgba::from(err_bg), Rgba::from(tokens::rgba(0xf4474724)));
            assert_eq!(Rgba::from(err_fg), Rgba::from(tokens::rgb(0xff7b72)));

            let (agent_bg, agent_fg) = Tone::Agent.colors(&zd);
            assert_eq!(Rgba::from(agent_bg), Rgba::from(tokens::rgba(0xff7a3d24)));
            assert_eq!(Rgba::from(agent_fg), Rgba::from(tokens::rgb(0xff8b55)));

            assert_eq!(
                Rgba::from(Tone::Warn.mark(&zd)),
                Rgba::from(tokens::rgb(0xe2b13c))
            );
        });
    }
}
