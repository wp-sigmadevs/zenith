use std::rc::Rc;

use gpui::{ClickEvent, ElementId, FocusHandle, FontWeight, Hsla, Role, SharedString};
use theme::Theme;
use ui::prelude::*;

use crate::{FocusRingExt as _, ZTooltip, tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZButtonVariant {
    Primary,
    Secondary,
    Ghost,
    /// Accent text with an underline and no box, fill, border or padding in any state: the board's
    /// inline link (About licences). Hover changes the text colour only; focus draws the ring.
    Link,
    Danger,
}

pub(crate) struct ButtonColours {
    pub bg: Hsla,
    pub border: Hsla,
    pub hover_bg: Hsla,
    pub hover_border: Hsla,
    pub active_bg: Hsla,
    pub fg: Hsla,
    pub icon: Hsla,
}

pub(crate) fn colours(variant: ZButtonVariant, theme: &Theme) -> ButtonColours {
    let c = theme.colors();
    let s = theme.status();
    let transparent = gpui::transparent_black();
    match variant {
        ZButtonVariant::Primary => ButtonColours {
            bg: tokens::rgb(tokens::PRIMARY),
            border: tokens::rgb(tokens::PRIMARY),
            hover_bg: tokens::rgb(tokens::PRIMARY_HOVER),
            hover_border: tokens::rgb(tokens::PRIMARY_HOVER),
            active_bg: tokens::rgb(tokens::PRIMARY_ACTIVE),
            fg: tokens::rgb(tokens::ON_PRIMARY),
            icon: tokens::rgb(tokens::ON_PRIMARY),
        },
        ZButtonVariant::Secondary => ButtonColours {
            bg: c.background,
            border: c.border_variant,
            hover_bg: c.element_hover,
            hover_border: c.text_placeholder,
            active_bg: c.border,
            fg: c.text,
            icon: c.text,
        },
        ZButtonVariant::Ghost => ButtonColours {
            bg: transparent,
            border: transparent,
            hover_bg: c.ghost_element_hover,
            hover_border: transparent,
            active_bg: tokens::active_ghost_for(theme),
            fg: c.text,
            icon: c.text,
        },
        ZButtonVariant::Link => {
            // The accent text must read at rest and on the hover wash.
            let rest = tokens::readable_on(c.text_accent, c.background);
            let hover = tokens::composite(c.ghost_element_hover, c.background);
            let link = tokens::readable_on(rest, hover);
            ButtonColours {
                bg: transparent,
                border: transparent,
                hover_bg: c.ghost_element_hover,
                hover_border: transparent,
                active_bg: tokens::active_ghost_for(theme),
                fg: link,
                icon: link,
            }
        }
        ZButtonVariant::Danger => ButtonColours {
            bg: transparent,
            border: s.error_border,
            hover_bg: s.error_background,
            hover_border: s.error_border,
            active_bg: tokens::rgba(tokens::ACTIVE_DANGER),
            fg: c.text,
            icon: s.error_border,
        },
    }
}

/// The link's text colour while the pointer is over it: the rest colour mixed toward the theme's
/// text colour (brighter on a dark theme, darker on a light one), kept at 4.5:1 on the page.
/// A link has no hover wash, so this and the underline are all that change.
pub(crate) fn link_hover(theme: &Theme) -> Hsla {
    let c = theme.colors();
    let rest = colours(ZButtonVariant::Link, theme).fg;
    let (a, b): (gpui::Rgba, gpui::Rgba) = (rest.into(), c.text.into());
    let mix = |a: f32, b: f32| a + (b - a) * 0.4;
    let hover: Hsla = gpui::Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: 1.,
    }
    .into();
    tokens::readable_on(hover, c.background)
}

/// The opacity each button drew its key hint at, by button id (tests only).
#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
pub struct HintOpacity(pub std::collections::HashMap<String, f32>);

#[cfg(any(test, feature = "test-support"))]
impl gpui::Global for HintOpacity {}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What each button was drawn with, by button id (tests only).
#[cfg(test)]
#[derive(Default)]
struct ButtonLooks(std::collections::HashMap<String, ButtonLook>);

#[cfg(test)]
impl gpui::Global for ButtonLooks {}

#[cfg(test)]
#[derive(Clone, Copy)]
struct ButtonLook {
    bg: Hsla,
    icon: Hsla,
    opacity: f32,
}

#[derive(IntoElement)]
pub struct ZButton {
    id: ElementId,
    label: SharedString,
    aria_label: Option<SharedString>,
    aria_description: Option<SharedString>,
    variant: ZButtonVariant,
    height: Rems,
    icon: Option<IconName>,
    /// An embedded `icons/*.svg` path, for icons that are not an `IconName`.
    icon_path: Option<SharedString>,
    icon_only: bool,
    key_hint: Option<SharedString>,
    key_hint_hidden: bool,
    disabled: bool,
    error: bool,
    tab_index: isize,
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
    wash: Option<Hsla>,
    toolbar: bool,
    icon_color: Option<Color>,
}

impl ZButton {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        variant: ZButtonVariant,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            aria_label: None,
            aria_description: None,
            variant,
            height: tokens::H_BTN,
            icon: None,
            icon_path: None,
            icon_only: false,
            key_hint: None,
            key_hint_hidden: false,
            disabled: false,
            error: false,
            tab_index: 0,
            focus: None,
            on_click: None,
            wash: None,
            toolbar: false,
            icon_color: None,
        }
    }

    /// The colour a link is drawn on when that isn't the page, to keep it readable there.
    pub fn on_wash(mut self, wash: Hsla) -> Self {
        self.wash = Some(wash);
        self
    }

    pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label, ZButtonVariant::Primary)
    }

    pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label, ZButtonVariant::Secondary)
    }

    pub fn ghost(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label, ZButtonVariant::Ghost)
    }

    pub fn link(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label, ZButtonVariant::Link)
    }

    pub fn danger(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label, ZButtonVariant::Danger)
    }

    /// Icon only; `label` becomes the accessible name and the tooltip (board 55 "Test connection").
    pub fn icon_only(
        id: impl Into<ElementId>,
        icon: IconName,
        label: impl Into<SharedString>,
        variant: ZButtonVariant,
    ) -> Self {
        Self::new(id, label, variant).icon(icon).set_icon_only()
    }

    fn set_icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// Accessible name when the visible label is not enough (seven "Install" buttons).
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// What the button does, read after its name (the three Open Project choices).
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.aria_description = Some(description.into());
        self
    }

    /// The name a screen reader speaks; a disabled button says so, as opacity alone does not.
    fn accessible_name(&self) -> SharedString {
        let name = self
            .aria_label
            .clone()
            .unwrap_or_else(|| self.label.clone());
        if self.disabled {
            format!("{name}, unavailable").into()
        } else {
            name
        }
    }

    /// 32 px height (`tokens::H_BTN_LG`) for dialog footers and primary actions, with 13 px
    /// text and 12 px side padding.
    pub fn large(mut self) -> Self {
        self.height = tokens::H_BTN_LG;
        self
    }

    /// 28 px height (`tokens::H_BTN_MD`): the prompt and alert footers (owner feedback 2026-12-05).
    pub fn medium(mut self) -> Self {
        self.height = tokens::H_BTN_MD;
        self
    }

    /// A tool window's toolbar button (board 32): 8 px sides, a 13 px icon, no resting fill
    /// (a primary button keeps its own) and 50 % opacity while disabled.
    pub fn toolbar(mut self) -> Self {
        self.toolbar = true;
        self
    }

    /// Colour of the leading icon in place of the variant's, adjusted to stay at 3:1 on the
    /// button's fill (the green wrench of "Fix All").
    pub fn icon_color(mut self, color: Color) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Leading icon.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Leading icon from an embedded svg (`"icons/zenith_shield_check.svg"`); drawn after
    /// `icon` if both are set.
    pub fn icon_path(mut self, path: impl Into<SharedString>) -> Self {
        self.icon_path = Some(path.into());
        self
    }

    /// Trailing shortcut hint (e.g. `"⌘↩"`).
    pub fn key_hint(mut self, keys: impl Into<SharedString>) -> Self {
        self.key_hint = Some(keys.into());
        self
    }

    /// Keeps the hint's space but does not draw it, so a hint that comes and goes (the "↵" on a
    /// dialog's default button while Enter answers it) never changes the button's width or
    /// moves its neighbours. The hint text is not part of the accessible name either way.
    pub fn key_hint_hidden(mut self, hidden: bool) -> Self {
        self.key_hint_hidden = hidden;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }

    /// Track `handle` on the button, so the host can focus it (a dialog's default button).
    /// A disabled button does not track it: never focus the handle of a disabled button.
    /// Tab order comes from `ZButton::tab_index`, not from the handle: the button stamps its own
    /// tab index and tab stop onto the handle each render.
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

/// The resting and hover border: the error colour stays on both while the button is in error.
fn error_borders(error: bool, border: Hsla, hover: Hsla, error_border: Hsla) -> (Hsla, Hsla) {
    if error {
        (error_border, error_border)
    } else {
        (border, hover)
    }
}

impl RenderOnce for ZButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let group: SharedString = format!("zbtn-{:?}", self.id).into();
        let ButtonColours {
            bg,
            border,
            hover_bg,
            hover_border,
            active_bg,
            fg,
            icon: icon_fg,
        } = colours(self.variant, cx.theme());
        let is_primary = self.variant == ZButtonVariant::Primary;
        let bg = if self.toolbar && !is_primary {
            gpui::transparent_black()
        } else {
            bg
        };
        let icon_fg = match self.icon_color {
            Some(color) => tokens::readable_on_min(
                color.color(cx),
                tokens::composite(bg, cx.theme().colors().background),
                tokens::MIN_ICON_CONTRAST,
            ),
            None => icon_fg,
        };
        let height = self.height;
        let large = height == tokens::H_BTN_LG;
        let (label_size, side) = if large {
            (tokens::FS_BASE, px(12.))
        } else {
            (tokens::FS_SMALL, px(10.))
        };
        let side = if self.toolbar { px(8.) } else { side };
        let icon_size = if self.toolbar {
            IconSize::Custom(rems(13. / 16.))
        } else {
            IconSize::Small
        };
        let disabled_opacity = if self.toolbar { 0.5 } else { 0.4 };
        #[cfg(test)]
        cx.default_global::<ButtonLooks>().0.insert(
            self.id.to_string(),
            ButtonLook {
                bg,
                icon: icon_fg,
                opacity: if self.disabled { disabled_opacity } else { 1. },
            },
        );
        let (border, hover_border) = error_borders(
            self.error,
            border,
            hover_border,
            cx.theme().status().error_border,
        );
        // A link is plain accent text: no box, padding, fill or border in any state.
        let link = self.variant == ZButtonVariant::Link;
        let link_hover = link_hover(cx.theme());
        let (fg, link_hover) = match self.wash {
            Some(wash) if link => (
                tokens::readable_on(fg, wash),
                tokens::readable_on(link_hover, wash),
            ),
            _ => (fg, link_hover),
        };
        let muted = cx.theme().colors().text_muted;

        // A hidden hint keeps its space and is drawn at no opacity.
        let hint_opacity = if self.key_hint_hidden { 0. } else { 1. };
        let hint_id = self.id.clone();
        #[cfg(any(test, feature = "test-support"))]
        if self.key_hint.is_some() {
            cx.default_global::<HintOpacity>()
                .0
                .insert(self.id.to_string(), hint_opacity);
        }
        // The button's content row. `hint`: `None` draws no hint, `Some(opacity)` draws it at that
        // opacity (opacity 0 still takes its space). `label_sel` / `hint_sel` stamp the test selectors
        // of the label and of the hint.
        let icon = self.icon;
        let icon_path = self.icon_path.clone();
        let label = self.label.clone();
        let key_hint = self.key_hint.clone();
        let (icon_only, disabled) = (self.icon_only, self.disabled);
        let content_group = group.clone();
        let content = move |hint: Option<f32>, label_sel: bool, hint_sel: bool| {
            h_flex()
                .gap(px(6.))
                .when_some(icon, |d, i| {
                    let id = hint_id.clone();
                    d.child(
                        div()
                            .debug_selector(|| format!("{id}-icon"))
                            .child(Icon::new(i).size(icon_size).color(Color::Custom(icon_fg))),
                    )
                })
                .when_some(icon_path.clone(), |d, path| {
                    let id = hint_id.clone();
                    d.child(
                        div().debug_selector(|| format!("{id}-icon")).child(
                            Icon::from_path(path)
                                .size(icon_size)
                                .color(Color::Custom(icon_fg)),
                        ),
                    )
                })
                .when(!icon_only && link, |d| {
                    d.child(
                        div()
                            .debug_selector(|| format!("{hint_id}-link-text"))
                            .text_size(tokens::FS_BASE)
                            .text_color(fg)
                            .underline()
                            .when(!disabled, |t| {
                                t.group_hover(content_group.clone(), move |s| {
                                    s.text_color(link_hover)
                                })
                            })
                            .child(label.clone()),
                    )
                })
                .when(!icon_only && !link, |d| {
                    d.child(
                        div()
                            .when(label_sel, |t| {
                                t.debug_selector(|| format!("{hint_id}-label"))
                            })
                            .child(
                                Label::new(label.clone())
                                    .size(LabelSize::Custom(label_size))
                                    .weight(FontWeight::MEDIUM)
                                    .color(Color::Custom(fg)),
                            ),
                    )
                })
                .when_some(hint.zip(key_hint.clone()), |d, (opacity, k)| {
                    d.child(
                        h_flex()
                            .when(hint_sel, |t| t.debug_selector(|| format!("{hint_id}-hint")))
                            .opacity(opacity)
                            .child(if is_primary {
                                h_flex()
                                    .h(rems(1.))
                                    .px(px(4.))
                                    .rounded(tokens::R_KEY)
                                    .bg(tokens::rgba(tokens::KBD_ON_PRIMARY_BG))
                                    .border_1()
                                    .border_color(tokens::rgba(tokens::KBD_ON_PRIMARY_LINE))
                                    .child(
                                        Label::new(k)
                                            .size(LabelSize::Custom(tokens::FS_CAPS))
                                            .color(Color::Custom(fg)),
                                    )
                                    .into_any_element()
                            } else {
                                Label::new(k)
                                    .size(LabelSize::Custom(tokens::FS_CAPS))
                                    .color(Color::Custom(muted))
                                    .into_any_element()
                            }),
                    )
                })
        };
        let visual = h_flex()
            .id((self.id.clone(), "visual"))
            .relative()
            .justify_center()
            .when(!link, |d| {
                d.h(height)
                    .px(side)
                    .rounded(tokens::R_CTL)
                    .border_1()
                    .bg(bg)
                    .border_color(border)
            })
            .when(!self.disabled && !link, |d| {
                d.group_hover(group.clone(), move |s| {
                    s.bg(hover_bg).border_color(hover_border)
                })
                .group_active(group.clone(), move |s| s.bg(active_bg))
            })
            .when(self.icon_only, |d| d.w(height).px_0().justify_center());
        let visual = if self.key_hint.is_some() && !self.icon_only && !link {
            // The width always holds the label and the hint (an unseen copy, in flow); what is seen
            // sits on top, centred in that box: label and hint as a group while the hint applies,
            // the label alone, exactly centred, while it does not.
            visual
                .child(content(Some(0.), false, true).opacity(0.))
                .child(
                    content((!self.key_hint_hidden).then_some(1.), true, false)
                        .absolute()
                        .inset_0()
                        .justify_center(),
                )
        } else {
            visual.child(content(
                self.key_hint.is_some().then_some(hint_opacity),
                true,
                true,
            ))
        };

        let on_click = self.on_click.clone();
        let accessible_name = self.accessible_name();
        let description = self.aria_description.clone();
        let focus = self.focus.clone();
        div()
            .id(self.id)
            .group(group)
            .role(Role::Button)
            .aria_label(accessible_name)
            .when_some(description, |d, t| d.aria_description(t))
            .when(self.disabled, |d| d.opacity(disabled_opacity))
            .when(!self.disabled, |d| {
                d.when_some(focus, |d, handle| {
                    // gpui applies the div's tab settings only to a handle it made itself.
                    d.track_focus(&handle.tab_index(self.tab_index).tab_stop(true))
                })
                .tab_index(self.tab_index)
                .focus_ring(if link { tokens::R_KEY } else { tokens::R_CTL }, cx)
                .cursor_pointer()
                .when_some(on_click.clone(), |d, f| {
                    d.on_click(move |e, w, cx| f(e, w, cx))
                })
                // Enter also dispatches the base keymap's menu::Confirm;
                // handle it here so a parent dialog does not confirm too.
                .when_some(on_click, |d, f| {
                    d.on_action(move |_: &menu::Confirm, w, cx| f(&ClickEvent::default(), w, cx))
                })
            })
            .when(self.icon_only, |d| {
                d.tooltip(ZTooltip::text(self.label.clone()))
            })
            .child(visual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use theme::ThemeRegistry;

    #[test]
    fn test_error_border_is_kept_on_hover() {
        let (border, hover, error) = (gpui::red(), gpui::green(), gpui::blue());
        assert_eq!(error_borders(true, border, hover, error), (error, error));
        assert_eq!(error_borders(false, border, hover, error), (border, hover));
    }

    struct ButtonHost {
        buttons: Vec<(SharedString, ZButtonVariant, bool, Rc<Cell<usize>>)>,
    }

    impl Render for ButtonHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut row = h_flex();
            for (id, variant, disabled, count) in &self.buttons {
                let c = count.clone();
                row = row.child(
                    ZButton::new(id.clone(), id.clone(), *variant)
                        .disabled(*disabled)
                        .on_click(move |_, _, _| c.set(c.get() + 1)),
                );
            }
            row
        }
    }

    #[test]
    fn aria_label_overrides_the_visible_label() {
        let plain = ZButton::secondary("install", "Install");
        assert_eq!(plain.accessible_name(), "Install");
        let named = ZButton::secondary("install", "Install").aria_label("Install PHP");
        assert_eq!(named.accessible_name(), "Install PHP");
    }

    #[test]
    fn disabled_button_name_says_unavailable() {
        let off = ZButton::secondary("install", "Install").disabled(true);
        assert_eq!(off.accessible_name(), "Install, unavailable");
        let named = ZButton::secondary("i", "Install")
            .aria_label("Install PHP")
            .disabled(true);
        assert_eq!(named.accessible_name(), "Install PHP, unavailable");
        let on = ZButton::secondary("install", "Install").disabled(false);
        assert_eq!(on.accessible_name(), "Install");
    }

    #[gpui::test]
    fn test_link_reads_at_rest_and_on_hover(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let registry = ThemeRegistry::global(cx);
            let names = registry.list_names();
            for name in names {
                let theme = registry.get(&name).unwrap();
                let c = theme.colors();
                let fg = colours(ZButtonVariant::Link, &theme).fg;
                for under in [
                    c.background,
                    tokens::composite(c.ghost_element_hover, c.background),
                ] {
                    let ratio = tokens::contrast(fg, under);
                    // A theme whose accent cannot reach 4.5 either way (hue clipped at white or
                    // black) is out of this check; every bundled theme can.
                    assert!(ratio >= tokens::MIN_TEXT_CONTRAST - 0.05, "{name}: {ratio}");
                }
            }
        });
    }

    #[gpui::test]
    fn test_link_hover_changes_the_colour_and_still_reads(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let registry = ThemeRegistry::global(cx);
            for name in registry.list_names() {
                let theme = registry.get(&name).unwrap();
                let ratio = tokens::contrast(link_hover(&theme), theme.colors().background);
                assert!(ratio >= tokens::MIN_TEXT_CONTRAST - 0.05, "{name}: {ratio}");
            }
            let dark = registry.get("Zenith Dark").unwrap();
            assert_ne!(
                link_hover(&dark),
                colours(ZButtonVariant::Link, &dark).fg,
                "hover brightens the text"
            );
        });
    }

    struct LinkHost;

    impl Render for LinkHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            h_flex()
                .child(
                    div()
                        .debug_selector(|| "link".into())
                        .child(ZButton::link("l", "Licences")),
                )
                .child(
                    div()
                        .debug_selector(|| "secondary".into())
                        .child(ZButton::secondary("s", "Licences")),
                )
        }
    }

    /// A link is plain text: its box is its text's box, and no button-high frame.
    #[gpui::test]
    fn test_link_has_no_box_around_its_text(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| LinkHost);
        cx.run_until_parked();
        let link = cx.debug_bounds("link").expect("link");
        let text = cx.debug_bounds("l-link-text").expect("link text");
        assert_eq!(link.size, text.size);
        let secondary = cx.debug_bounds("secondary").expect("secondary");
        assert_eq!(secondary.size.height, px(24.), "the button keeps its box");
        assert!(link.size.height < secondary.size.height);
    }

    #[gpui::test]
    fn test_enter_on_focused_button_clicks_once(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let count = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| ButtonHost {
            buttons: vec![("save".into(), ZButtonVariant::Primary, false, count.clone())],
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(count.get(), 1);
    }

    #[gpui::test]
    fn test_space_clicks(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let count = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| ButtonHost {
            buttons: vec![(
                "save".into(),
                ZButtonVariant::Secondary,
                false,
                count.clone(),
            )],
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        assert_eq!(count.get(), 1);
    }

    #[gpui::test]
    fn test_disabled_button_is_not_focusable(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let disabled_count = Rc::new(Cell::new(0));
        let enabled_count = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| ButtonHost {
            buttons: vec![
                (
                    "off".into(),
                    ZButtonVariant::Primary,
                    true,
                    disabled_count.clone(),
                ),
                (
                    "on".into(),
                    ZButtonVariant::Secondary,
                    false,
                    enabled_count.clone(),
                ),
            ],
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(disabled_count.get(), 0);
        assert_eq!(enabled_count.get(), 1);
    }

    struct HintHost {
        hidden: bool,
    }

    impl Render for HintHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(
                h_flex()
                    .child(
                        div().debug_selector(|| "primary".into()).child(
                            ZButton::primary("p", "Save")
                                .medium()
                                .key_hint("\u{21b5}")
                                .key_hint_hidden(self.hidden),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "secondary".into()).child(
                            ZButton::secondary("s", "Open")
                                .key_hint("\u{21b5}")
                                .key_hint_hidden(self.hidden),
                        ),
                    ),
            )
        }
    }

    #[gpui::test]
    fn test_hidden_key_hint_keeps_the_width_and_medium_is_28_px(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (host, cx) = cx.add_window_view(|_, _| HintHost { hidden: false });
        cx.run_until_parked();
        let sizes = |cx: &mut gpui::VisualTestContext| {
            ["primary", "secondary"].map(|s| cx.debug_bounds(s).expect(s).size)
        };
        let shown = sizes(cx);
        // The hint is laid out and drawn at full opacity while it applies.
        let opacity = |cx: &mut gpui::VisualTestContext, id: &str| {
            let selector: &'static str = if id == "p" { "p-hint" } else { "s-hint" };
            assert!(cx.debug_bounds(selector).is_some(), "{id} hint laid out");
            cx.update(|_, app| app.global::<HintOpacity>().0[id])
        };
        assert_eq!((opacity(cx, "p"), opacity(cx, "s")), (1., 1.));
        assert_eq!(shown[0].height, px(28.));
        assert_eq!(shown[1].height, px(24.));
        host.update(cx, |h, cx| {
            h.hidden = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(sizes(cx), shown);
        // Hidden: still laid out (same space, same sizes) but drawn at opacity 0.
        assert_eq!((opacity(cx, "p"), opacity(cx, "s")), (0., 0.));
    }

    /// A button whose hint is not drawn centres its label exactly; with the hint drawn, label and
    /// hint are centred as a group; the button never changes size either way (owner, 2026-12-06).
    #[gpui::test]
    fn test_label_is_centred_when_the_hint_is_hidden(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (host, cx) = cx.add_window_view(|_, _| HintHost { hidden: true });
        cx.run_until_parked();
        let centre_offset =
            |cx: &mut gpui::VisualTestContext, button: &'static str, label: &'static str| {
                let button = cx.debug_bounds(button).expect(button);
                let label = cx.debug_bounds(label).expect(label);
                (label.center().x - button.center().x).abs()
            };
        let hidden_sizes = ["primary", "secondary"].map(|s| cx.debug_bounds(s).unwrap().size);
        for (button, label) in [("primary", "p-label"), ("secondary", "s-label")] {
            let off = centre_offset(cx, button, label);
            assert!(off <= px(1.), "{label} is {off:?} from the centre");
        }
        host.update(cx, |h, cx| {
            h.hidden = false;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            ["primary", "secondary"].map(|s| cx.debug_bounds(s).unwrap().size),
            hidden_sizes,
            "the button does not resize when the hint appears"
        );
        for (button, label, hint) in [
            ("primary", "p-label", "p-hint"),
            ("secondary", "s-label", "s-hint"),
        ] {
            let (button, label, hint) = (
                cx.debug_bounds(button).unwrap(),
                cx.debug_bounds(label).unwrap(),
                cx.debug_bounds(hint).unwrap(),
            );
            let group = (label.left().min(hint.left()) + label.right().max(hint.right())) / 2.;
            assert!((group - button.center().x).abs() <= px(1.), "group centred");
            assert!(
                label.center().x < button.center().x,
                "the label gives way to the hint"
            );
        }
    }

    #[gpui::test]
    fn test_variant_colours(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let zd = ThemeRegistry::global(cx)
                .get("Zenith Dark")
                .expect("Zenith Dark bundled");
            assert_eq!(
                gpui::Rgba::from(colours(ZButtonVariant::Danger, &zd).border),
                gpui::Rgba::from(tokens::rgb(0xf44747))
            );
            assert_eq!(
                gpui::Rgba::from(colours(ZButtonVariant::Primary, &zd).bg),
                gpui::Rgba::from(tokens::rgb(tokens::PRIMARY))
            );
            assert_eq!(
                gpui::Rgba::from(colours(ZButtonVariant::Secondary, &zd).bg),
                gpui::Rgba::from(tokens::rgb(0x2b2d30))
            );
        });
    }

    struct TrackHost {
        handle: FocusHandle,
        count: Rc<Cell<usize>>,
    }

    impl Render for TrackHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let c = self.count.clone();
            ZButton::primary("track", "Track")
                .track_focus(&self.handle)
                .on_click(move |_, _, _| c.set(c.get() + 1))
        }
    }

    #[gpui::test]
    fn test_zbutton_track_focus(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let count = Rc::new(Cell::new(0));
        let (view, cx) = cx.add_window_view(|_, cx| TrackHost {
            handle: cx.focus_handle(),
            count: count.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, app| view.read(app).handle.clone().focus(window, app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(count.get(), 1);
    }

    struct ToolbarHost;

    impl Render for ToolbarHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = |name: &'static str, button: ZButton| {
                div().debug_selector(move || name.into()).child(button)
            };
            h_flex()
                .child(button(
                    "plain",
                    ZButton::secondary("p", "Run").icon(IconName::PlayFilled),
                ))
                .child(button(
                    "tool",
                    ZButton::secondary("t", "Run")
                        .icon(IconName::PlayFilled)
                        .toolbar(),
                ))
                .child(button(
                    "plain-off",
                    ZButton::secondary("po", "Stop").disabled(true),
                ))
                .child(button(
                    "tool-off",
                    ZButton::secondary("to", "Stop").toolbar().disabled(true),
                ))
                .child(button("primary", ZButton::primary("pr", "Run").toolbar()))
                .child(button(
                    "green",
                    ZButton::secondary("g", "Fix All")
                        .icon(IconName::ZenithWrench)
                        .icon_color(Color::Success)
                        .toolbar(),
                ))
        }
    }

    #[gpui::test]
    fn test_toolbar_button_is_the_boards_and_a_default_button_is_unchanged(
        cx: &mut gpui::TestAppContext,
    ) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| ToolbarHost);
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        // 1 px border, then the side padding.
        let (plain, icon) = (bounds("plain"), bounds("p-icon"));
        assert_eq!(icon.left() - plain.left(), px(11.));
        assert_eq!(icon.size.width, px(14.));
        assert_eq!(plain.size.height, px(24.));
        let (tool, icon) = (bounds("tool"), bounds("t-icon"));
        assert_eq!(icon.left() - tool.left(), px(9.));
        assert_eq!(icon.size.width, px(13.));
        assert_eq!(tool.size.height, px(24.));
        assert_eq!(bounds("t-label").left() - icon.right(), px(6.));

        cx.update(|_, app| {
            let background = app.theme().colors().background;
            let text = app.theme().colors().text;
            let success = app.theme().status().success;
            let looks = &app.global::<ButtonLooks>().0;
            assert_eq!(looks["p"].bg, background);
            assert_eq!(looks["t"].bg, gpui::transparent_black());
            assert_eq!(looks["pr"].bg, tokens::rgb(tokens::PRIMARY));
            assert_eq!(looks["po"].opacity, 0.4);
            assert_eq!(looks["to"].opacity, 0.5);
            assert_eq!(looks["p"].icon, text);
            let under = tokens::composite(gpui::transparent_black(), background);
            assert_eq!(
                looks["g"].icon,
                tokens::readable_on_min(success, under, 3.0)
            );
        });
    }
}
