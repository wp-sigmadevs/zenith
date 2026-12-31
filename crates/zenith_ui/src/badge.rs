use std::rc::Rc;

use gpui::{ClickEvent, ElementId, FontWeight, Hsla, Role, SharedString, Toggled};
use theme::Theme;
use ui::prelude::*;

use crate::{FocusRingExt as _, motion, tokens, tokens::contrast};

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
        let (bg, fg) = match self {
            Tone::Ok => (s.success_background, s.success),
            Tone::Error => (s.error_background, s.error),
            Tone::Warn => (s.warning_background, s.warning),
            Tone::Info => (s.info_background, c.text_accent),
            Tone::Agent => (tokens::agent_bg_for(theme), tokens::agent_for(theme)),
            Tone::Neutral => (s.hint_background, c.text_muted),
        };
        (bg, tokens::readable_on_wash(theme, fg, bg))
    }

    /// [`Self::colors`] for a badge on a tool-window row, whose fill lies under its wash.
    pub fn colors_on_row(self, theme: &Theme, selected: bool) -> (Hsla, Hsla) {
        let (bg, fg) = self.colors(theme);
        (bg, tokens::readable_on_row(theme, fg, bg, selected))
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
            Tone::Agent => tokens::agent_for(theme),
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

/// The debug selector of a badge: its text and the colour that is drawn in, so that a test can
/// read the colour back. Only test builds evaluate it.
pub fn badge_ink(label: &str, ink: Hsla) -> String {
    format!("zenith-badge-ink-{label}-{ink:?}")
}

#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: Tone,
    icon: Option<IconName>,
    /// Whether the tool-window row it is on is selected; `None` off such a row.
    row: Option<bool>,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>, tone: Tone) -> Self {
        Self {
            label: label.into(),
            tone,
            icon: None,
            row: None,
        }
    }

    /// The badge sits on a `tool_row`: its text reads over the row's fill too.
    pub fn on_row(mut self, selected: bool) -> Self {
        self.row = Some(selected);
        self
    }

    /// Leading 12 px icon in the badge's text colour.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (bg, fg) = match self.row {
            Some(selected) => self.tone.colors_on_row(cx.theme(), selected),
            None => self.tone.colors(cx.theme()),
        };
        let label = self.label.clone();
        h_flex()
            .debug_selector(move || badge_ink(&label, fg))
            .h(rems(18. / 16.))
            .px(px(6.))
            .rounded(tokens::R_BADGE)
            .bg(bg)
            .gap(px(4.))
            .when_some(self.icon, |d, i| {
                d.child(Icon::new(i).size(IconSize::XSmall).color(Color::Custom(fg)))
            })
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

/// Black or white, whichever reads better on `bg` (at least 4.58:1 on any colour).
fn legible_on(bg: Hsla) -> Hsla {
    let (black, white) = (gpui::black(), gpui::white());
    if contrast(black, bg) >= contrast(white, bg) {
        black
    } else {
        white
    }
}

fn neutral_count_colours(theme: &Theme) -> (Hsla, Hsla) {
    (tokens::bg_field_for(theme), theme.colors().text)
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
    neutral: bool,
}

impl Count {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            accent: false,
            neutral: false,
        }
    }

    /// The quiet chip of a tab or a file row (boards 32, 33): field fill, plain text.
    pub fn neutral(mut self) -> Self {
        self.neutral = true;
        self
    }

    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }
}

impl RenderOnce for Count {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let ((bg, fg), side, weight) = if self.neutral {
            (
                neutral_count_colours(cx.theme()),
                px(6.),
                FontWeight::SEMIBOLD,
            )
        } else {
            (
                count_colours(self.accent, cx.theme()),
                px(4.),
                FontWeight::BOLD,
            )
        };
        h_flex()
            .justify_center()
            .h(rems(1.))
            .min_w(rems(1.))
            .px(side)
            .rounded(px(8.))
            .bg(bg)
            .child(
                Label::new(count_text(self.count))
                    .size(LabelSize::Custom(tokens::FS_CAPS))
                    .weight(weight)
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

    struct Chips;

    impl Render for Chips {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            v_flex()
                .items_start()
                .child(
                    div()
                        .debug_selector(|| "one".into())
                        .child(Count::new(5).neutral()),
                )
                .child(
                    div()
                        .debug_selector(|| "plain".into())
                        .child(Count::new(88)),
                )
                .child(
                    div()
                        .debug_selector(|| "wide".into())
                        .child(Count::new(88).neutral()),
                )
        }
    }

    #[gpui::test]
    fn test_neutral_count_is_the_boards(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Chips);
        cx.run_until_parked();
        let one = cx.debug_bounds("one").expect("one digit");
        let plain = cx.debug_bounds("plain").expect("plain");
        let wide = cx.debug_bounds("wide").expect("two digits");
        assert_eq!(one.size.height, px(16.));
        assert!(one.size.width >= px(16.), "{:?}", one.size.width);
        // 6 px each side, against 4 px on the other counts.
        assert_eq!(wide.size.width - plain.size.width, px(4.));
        cx.update(|_, cx| {
            let theme = ThemeRegistry::global(cx)
                .get("Zenith Dark")
                .expect("Zenith Dark bundled");
            let (bg, fg) = neutral_count_colours(&theme);
            assert_eq!(bg, tokens::rgb(0x31343a));
            assert_eq!(fg, tokens::rgb(0xdfe1e5));
        });
    }

    /// The wash of a badge is translucent, so the row's own fill shows through it.
    #[gpui::test]
    fn test_badge_text_reads_on_selected_hovered_and_plain_rows(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let mut low = Vec::new();
            for name in ["Zenith Dark", "Zenith Dark High Contrast", "One Light"] {
                let theme = ThemeRegistry::global(cx).get(name).expect(name);
                let colors = theme.colors();
                for tone in [
                    Tone::Neutral,
                    Tone::Info,
                    Tone::Ok,
                    Tone::Warn,
                    Tone::Error,
                    Tone::Agent,
                ] {
                    let fills = [
                        ("plain", false, gpui::transparent_black()),
                        ("hovered", false, colors.ghost_element_hover),
                        ("selected", true, colors.ghost_element_selected),
                    ];
                    for (state, selected, fill) in fills {
                        let (bg, fg) = tone.colors_on_row(&theme, selected);
                        let row = tokens::composite(fill, colors.panel_background);
                        let ratio = contrast(fg, tokens::composite(bg, row));
                        if ratio < 4.5 {
                            low.push(format!("{name} {tone:?} {state} {ratio:.2}"));
                        }
                    }
                    // An unselected badge that passed keeps its colours.
                    let (bg, fg) = tone.colors(&theme);
                    let passed = [gpui::transparent_black(), colors.ghost_element_hover]
                        .into_iter()
                        .all(|fill| {
                            let row = tokens::composite(fill, colors.panel_background);
                            contrast(fg, tokens::composite(bg, row)) >= 4.5
                        });
                    if passed {
                        assert_eq!(
                            tone.colors_on_row(&theme, false),
                            (bg, fg),
                            "{name} {tone:?}"
                        );
                    }
                }
            }
            assert!(low.is_empty(), "{low:#?}");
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
