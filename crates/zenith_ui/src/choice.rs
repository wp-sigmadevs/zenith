use std::rc::Rc;

use gpui::{ClickEvent, ElementId, FocusHandle, FontWeight, Hsla, Role, SharedString, Toggled};
use ui::{ToggleState, prelude::*};

use crate::{FocusRingExt as _, ZTooltip, tokens};

type OnToggle = Rc<dyn Fn(&ToggleState, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ZCheckbox {
    id: ElementId,
    state: ToggleState,
    label: Option<SharedString>,
    aria_label: Option<SharedString>,
    disabled: bool,
    tab_index: isize,
    on_click: Option<OnToggle>,
}

impl ZCheckbox {
    pub fn new(id: impl Into<ElementId>, state: ToggleState) -> Self {
        Self {
            id: id.into(),
            state,
            label: None,
            aria_label: None,
            disabled: false,
            tab_index: 0,
            on_click: None,
        }
    }

    /// The accessible name when the checkbox has no visible [`label`](Self::label).
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    fn accessible_name(&self) -> Option<SharedString> {
        self.aria_label.clone().or_else(|| self.label.clone())
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }

    /// Receives the NEW state (`state.inverse()`), like `ui::Switch`.
    pub fn on_click(mut self, f: impl Fn(&ToggleState, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ZCheckbox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let next = self.state.inverse();
        let checked = self.state != ToggleState::Unselected;
        let toggled = match self.state {
            ToggleState::Selected => Toggled::True,
            ToggleState::Unselected => Toggled::False,
            ToggleState::Indeterminate => Toggled::Mixed,
        };
        let (bg, border) = if checked {
            (tokens::rgb(tokens::PRIMARY), tokens::rgb(tokens::PRIMARY))
        } else {
            (tokens::bg_field(cx), c.text_placeholder)
        };
        let icon = match self.state {
            ToggleState::Selected => Some(IconName::Check),
            ToggleState::Indeterminate => Some(IconName::Dash),
            ToggleState::Unselected => None,
        };

        let box_visual = h_flex()
            .justify_center()
            .size(px(16.))
            .rounded(tokens::R_KEY)
            .border_1()
            .bg(bg)
            .border_color(border)
            .when_some(icon, |d, i| {
                d.child(
                    Icon::new(i)
                        .size(IconSize::XSmall)
                        .color(Color::Custom(tokens::rgb(tokens::ON_PRIMARY))),
                )
            });

        let on_click = self.on_click.clone();
        let box_host = div()
            .id(self.id.clone())
            .role(Role::CheckBox)
            .aria_toggled(toggled)
            .when_some(self.accessible_name(), |d, l| d.aria_label(l))
            .when(!self.disabled, |d| {
                d.tab_index(self.tab_index)
                    .focus_ring(tokens::R_KEY, cx)
                    .cursor_pointer()
                    .when_some(on_click.clone(), |d, f| {
                        d.on_click(move |_, w, cx| f(&next, w, cx))
                    })
                    .when_some(on_click, |d, f| {
                        d.on_action(move |_: &menu::Confirm, w, cx| f(&next, w, cx))
                    })
            })
            .child(box_visual);

        let label_click = self.on_click;
        h_flex()
            .gap(px(8.))
            .when(self.disabled, |d| d.opacity(0.4))
            .child(box_host)
            .when_some(self.label, |d, l| {
                d.child(
                    div()
                        .id((self.id, "label"))
                        .when(!self.disabled, |d| {
                            d.cursor_pointer().when_some(label_click, |d, f| {
                                d.on_click(move |_, w, cx| f(&next, w, cx))
                            })
                        })
                        .child(
                            Label::new(l)
                                .size(LabelSize::Custom(tokens::FS_BASE))
                                .color(Color::Default),
                        ),
                )
            })
    }
}

#[derive(IntoElement)]
pub struct ZRadio {
    id: ElementId,
    selected: bool,
    label: SharedString,
    disabled: bool,
    tab_index: isize,
    tab_stop: bool,
    focus: Option<FocusHandle>,
    on_select: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl ZRadio {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Self {
        Self {
            id: id.into(),
            selected,
            label: label.into(),
            disabled: false,
            tab_index: 0,
            tab_stop: true,
            focus: None,
            on_select: None,
        }
    }

    /// Track `handle` on the radio, so the host can focus it (arrow keys inside a group). The
    /// radio stamps its tab index and `tab_stop` onto the handle each render, as `ZButton` does.
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// Whether Tab stops here (default yes). A group of radios is one Tab stop: only the selected
    /// radio sets this; it takes effect on the handle given to `track_focus`.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }

    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ZRadio {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let border = if self.selected {
            tokens::rgb(tokens::PRIMARY)
        } else {
            c.text_placeholder
        };

        let circle = h_flex()
            .justify_center()
            .size(px(16.))
            .rounded_full()
            .border_1()
            .bg(tokens::bg_field(cx))
            .border_color(border)
            .when(self.selected, |d| {
                d.child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .bg(tokens::rgb(tokens::PRIMARY)),
                )
            });

        let on_select = self.on_select.clone();
        let host = div()
            .id(self.id.clone())
            .role(Role::RadioButton)
            .aria_label(self.label.clone())
            .aria_toggled(if self.selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .when(!self.disabled, |d| {
                // gpui applies the div's tab settings only to a handle it made itself.
                match self.focus {
                    Some(handle) => {
                        d.track_focus(&handle.tab_index(self.tab_index).tab_stop(self.tab_stop))
                    }
                    None => d.tab_index(self.tab_index),
                }
                .focus_ring(px(8.), cx)
                .cursor_pointer()
                .when_some(on_select.clone(), |d, f| {
                    d.on_click(move |_, w, cx| f(w, cx))
                })
                .when_some(on_select, |d, f| {
                    d.on_action(move |_: &menu::Confirm, w, cx| f(w, cx))
                })
            })
            .child(circle);

        let label_select = self.on_select;
        h_flex()
            .gap(px(8.))
            .when(self.disabled, |d| d.opacity(0.4))
            .child(host)
            .child(
                div()
                    .id((self.id, "label"))
                    .when(!self.disabled, |d| {
                        d.cursor_pointer()
                            .when_some(label_select, |d, f| d.on_click(move |_, w, cx| f(w, cx)))
                    })
                    .child(
                        Label::new(self.label)
                            .size(LabelSize::Custom(tokens::FS_BASE))
                            .color(Color::Default),
                    ),
            )
    }
}

/// The segment an arrow key moves to from `idx` of `count`, wrapping at both ends.
fn arrow_target(key: &str, idx: usize, count: usize) -> Option<usize> {
    match key {
        "right" | "down" => Some((idx + 1) % count),
        "left" | "up" => Some((idx + count - 1) % count),
        _ => None,
    }
}

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    options: Vec<SharedString>,
    selected: usize,
    label: SharedString,
    check: bool,
    wrap: bool,
    on_select: Option<Rc<dyn Fn(usize, &mut Window, &mut App)>>,
}

impl Segmented {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().map(Into::into).collect(),
            selected,
            label: label.into(),
            check: false,
            wrap: false,
            on_select: None,
        }
    }

    /// A 12 px accent tick on the selected segment (board 33).
    pub fn check(mut self) -> Self {
        self.check = true;
        self
    }

    /// Where the host is narrower than the segments, they go onto further lines.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_select = self.on_select;
        let check = self.check;
        let wrap = self.wrap;
        let count = self.options.len();
        // One focus handle per segment, so arrow keys can move focus and only the selected
        // segment is a tab stop (a radio group is one stop, arrows move inside it).
        let handles = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| {
            (0..count)
                .map(|_| cx.focus_handle())
                .collect::<Vec<FocusHandle>>()
        });
        // Options can be added after the first render.
        handles.update(cx, |handles, cx| {
            while handles.len() < count {
                handles.push(cx.focus_handle());
            }
        });
        let handles = handles.read(cx).clone();
        // With no valid selection the first segment stays reachable.
        let tab_stop_at = if self.selected < count {
            self.selected
        } else {
            0
        };
        let unselected = Color::Custom(tokens::muted_on(cx.theme(), cx.theme().colors().border));
        let c = cx.theme().colors();
        h_flex()
            .id(self.id.clone())
            .when(wrap, |d| d.flex_wrap().max_w_full())
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .p(px(2.))
            .gap(px(2.))
            .rounded(tokens::R_CARD)
            .bg(c.border)
            .border_1()
            .border_color(c.border_variant)
            .children(self.options.into_iter().enumerate().map(|(idx, opt)| {
                let is_selected = idx == self.selected;
                let cb = on_select.clone();
                let handle = handles[idx]
                    .clone()
                    .tab_index(0)
                    .tab_stop(idx == tab_stop_at);
                let neighbours = handles.clone();
                let on_arrow = on_select.clone();
                let selector = opt.clone();
                h_flex()
                    .id((self.id.clone(), idx.to_string()))
                    .debug_selector(move || format!("zenith-segmented-{selector}"))
                    .when(wrap, |d| d.whitespace_nowrap())
                    .role(Role::RadioButton)
                    .aria_label(opt.clone())
                    .aria_toggled(if is_selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .track_focus(&handle)
                    .focus_ring_inset(cx)
                    .on_key_down(move |event, window, cx| {
                        let Some(next) = arrow_target(event.keystroke.key.as_str(), idx, count)
                        else {
                            return;
                        };
                        cx.stop_propagation();
                        window.focus(&neighbours[next], cx);
                        if let Some(f) = &on_arrow {
                            f(next, window, cx);
                        }
                    })
                    .cursor_pointer()
                    .h(rems(22. / 16.))
                    .px(px(10.))
                    .gap(px(4.))
                    .rounded(tokens::R_CTL)
                    .border_1()
                    .when(is_selected, |d| {
                        d.bg(c.background).border_color(c.border_variant)
                    })
                    .when(!is_selected, |d| d.border_color(c.border_transparent))
                    .when_some(cb.clone(), |d, f| d.on_click(move |_, w, cx| f(idx, w, cx)))
                    .when_some(cb, |d, f| {
                        d.on_action(move |_: &menu::Confirm, w, cx| f(idx, w, cx))
                    })
                    .when(check && is_selected, |d| {
                        let tick = Icon::new(IconName::Check)
                            .size(IconSize::XSmall)
                            .color(Color::Accent);
                        d.child(
                            div()
                                .flex_none()
                                .debug_selector(|| "zenith-segment-check".into())
                                .child(tick),
                        )
                    })
                    .child(
                        Label::new(opt)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .weight(FontWeight::MEDIUM)
                            .color(if is_selected {
                                Color::Default
                            } else {
                                unselected
                            }),
                    )
            }))
    }
}

#[derive(IntoElement)]
pub struct ZTab {
    id: ElementId,
    label: SharedString,
    selected: bool,
    error: bool,
    count: Option<usize>,
    tab_index: isize,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl ZTab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected,
            error: false,
            count: None,
            tab_index: 0,
            on_click: None,
        }
    }

    /// A muted 11 px number after the label; spoken "Routes, 42".
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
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

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ZTab {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let s = cx.theme().status();
        let on_click = self.on_click;
        let underline = if self.selected {
            c.icon_accent
        } else {
            c.border_transparent
        };
        let fg = if self.error {
            Color::Custom(s.error)
        } else if self.selected {
            Color::Default
        } else {
            Color::Muted
        };

        h_flex()
            .id(self.id)
            .role(Role::Tab)
            .aria_label(match self.count {
                Some(count) => format!("{}, {count}", self.label).into(),
                None => self.label.clone(),
            })
            .aria_selected(self.selected)
            .tab_index(self.tab_index)
            .focus_ring_inset(cx)
            .cursor_pointer()
            .h(tokens::H_TAB)
            .px(px(14.))
            .gap(px(6.))
            .border_b_2()
            .border_color(underline)
            .when(self.selected, |d| d.bg(c.tab_active_background))
            .when(!self.selected, |d| {
                let hover = c.element_hover;
                d.hover(move |s| s.bg(hover))
            })
            .when_some(on_click.clone(), |d, f| {
                d.on_click(move |e, w, cx| f(e, w, cx))
            })
            .when_some(on_click, |d, f| {
                d.on_action(move |_: &menu::Confirm, w, cx| f(&ClickEvent::default(), w, cx))
            })
            .child(
                Label::new(self.label)
                    .size(LabelSize::Custom(tokens::FS_BASE))
                    .color(fg),
            )
            .when_some(self.count, |d, count| {
                let number = Label::new(count.to_string())
                    .size(LabelSize::Custom(tokens::FS_CAPS))
                    .color(Color::Muted);
                let slot = div().debug_selector(|| "zenith-tab-count".into());
                d.child(slot.child(number))
            })
    }
}

/// `(background, border)` of a switch: the selection fill when on, a line when off.
fn switch_colors(on: bool, theme: &theme::Theme) -> (Hsla, Hsla) {
    let c = theme.colors();
    if on {
        (c.element_selected, c.border_transparent)
    } else {
        (c.border_transparent, c.border_variant)
    }
}

/// A switch that is off because there is nothing to show is dimmed (board 33, `XXX 0`).
fn switch_opacity(on: bool, count: Option<usize>) -> f32 {
    if !on && count == Some(0) { 0.65 } else { 1. }
}

/// A switch's mark on `fill`. A colour that has the 3:1 graphics need there keeps the board's;
/// a paler one is darkened on a light fill and lightened on a dark one.
fn mark_on(mark: Hsla, fill: Hsla) -> Hsla {
    tokens::readable_on_min(mark, fill, tokens::MIN_ICON_CONTRAST)
}

/// A panel toolbar switch (boards 32, 33): 24 px, a 14 px icon or an 8 px swatch, a name and a
/// count.
#[derive(IntoElement)]
pub struct ToolSwitch {
    id: ElementId,
    on: bool,
    icon: Option<(IconName, Color)>,
    swatch: Option<Hsla>,
    label: Option<SharedString>,
    count: Option<usize>,
    aria_label: Option<SharedString>,
    tooltip: Option<SharedString>,
    tab_index: isize,
    on_toggle: Option<Rc<dyn Fn(bool, &mut Window, &mut App)>>,
}

impl ToolSwitch {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self {
            id: id.into(),
            on,
            icon: None,
            swatch: None,
            label: None,
            count: None,
            aria_label: None,
            tooltip: None,
            tab_index: 0,
            on_toggle: None,
        }
    }

    pub fn icon(mut self, icon: IconName, color: Color) -> Self {
        self.icon = Some((icon, color));
        self
    }

    pub fn swatch(mut self, color: Hsla) -> Self {
        self.swatch = Some(color);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Muted after a label, in the text colour after an icon.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// The whole spoken name, as "Errors: 4". Without it: the label and the count.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// What the pointer reads on a switch that shows no name.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }

    /// Receives the NEW state.
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    fn accessible_name(&self) -> SharedString {
        if let Some(name) = &self.aria_label {
            return name.clone();
        }
        let label = self.label.clone().unwrap_or_default();
        match self.count {
            Some(count) => format!("{label} {count}").into(),
            None => label,
        }
    }
}

impl RenderOnce for ToolSwitch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (bg, border) = switch_colors(self.on, theme);
        let fill = tokens::composite(bg, theme.colors().panel_background);
        let swatch = self.swatch.map(|color| mark_on(color, fill));
        let icon = self.icon.map(|(icon, color)| {
            let color = mark_on(color.color(cx), fill);
            (icon, Color::Custom(color))
        });
        let count_color = match self.label {
            Some(_) => Color::Custom(tokens::muted_on(theme, bg)),
            None => Color::Default,
        };
        let next = !self.on;
        let name = self.accessible_name();
        let text = |text: SharedString, color: Color| {
            Label::new(text)
                .size(LabelSize::Custom(tokens::FS_SMALL))
                .weight(FontWeight::MEDIUM)
                .color(color)
        };
        let visual = h_flex()
            .id((self.id.clone(), "visual"))
            .h(tokens::H_BTN)
            .px(px(8.))
            .gap(px(6.))
            .rounded(tokens::R_CTL)
            .border_1()
            .bg(bg)
            .border_color(border)
            .when_some(icon, |d, (icon, color)| {
                d.child(Icon::new(icon).size(IconSize::Small).color(color))
            })
            .when_some(swatch, |d, color| {
                let swatch = div().flex_none().size(px(8.)).rounded(tokens::R_HAIR);
                d.child(
                    swatch
                        .debug_selector(|| "zenith-switch-swatch".into())
                        .bg(color),
                )
            })
            .when_some(self.label, |d, label| d.child(text(label, Color::Default)))
            .when_some(self.count, |d, count| {
                d.child(text(count.to_string().into(), count_color))
            });

        let on_toggle = self.on_toggle;
        let toggled = if self.on {
            Toggled::True
        } else {
            Toggled::False
        };
        div()
            .id(self.id)
            .role(Role::Switch)
            .aria_label(name)
            .aria_toggled(toggled)
            .opacity(switch_opacity(self.on, self.count))
            .tab_index(self.tab_index)
            .focus_ring(tokens::R_CTL, cx)
            .cursor_pointer()
            .when_some(self.tooltip, |d, text| d.tooltip(ZTooltip::text(text)))
            .when_some(on_toggle.clone(), |d, f| {
                d.on_click(move |_, w, cx| f(next, w, cx))
            })
            .when_some(on_toggle, |d, f| {
                d.on_action(move |_: &menu::Confirm, w, cx| f(next, w, cx))
            })
            .child(visual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct CheckboxHost {
        got: Rc<RefCell<Option<ToggleState>>>,
        parent_confirm: Rc<Cell<usize>>,
    }

    impl Render for CheckboxHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let got = self.got.clone();
            let parent = self.parent_confirm.clone();
            div()
                .on_action(move |_: &menu::Confirm, _, _| parent.set(parent.get() + 1))
                .child(
                    ZCheckbox::new("cb", ToggleState::Unselected)
                        .label("Verify host key")
                        .on_click(move |state, _, _| *got.borrow_mut() = Some(*state)),
                )
        }
    }

    #[gpui::test]
    fn test_checkbox_space_toggles_to_selected(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let got = Rc::new(RefCell::new(None));
        let parent = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| CheckboxHost {
            got: got.clone(),
            parent_confirm: parent,
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        assert_eq!(*got.borrow(), Some(ToggleState::Selected));
    }

    #[gpui::test]
    fn test_checkbox_enter_does_not_reach_parent(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let got = Rc::new(RefCell::new(None));
        let parent = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| CheckboxHost {
            got: got.clone(),
            parent_confirm: parent.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(*got.borrow(), Some(ToggleState::Selected));
        assert_eq!(parent.get(), 0);
    }

    struct SegmentedHost {
        selected: Rc<Cell<Option<usize>>>,
    }

    impl Render for SegmentedHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let sel = self.selected.clone();
            v_flex()
                .child(
                    Segmented::new("proto", "Protocol", ["FTPS", "FTP", "SFTP"], 0)
                        .on_select(move |idx, _, _| sel.set(Some(idx))),
                )
                .child(div().id("after").tab_index(0).child("after"))
        }
    }

    fn segmented_window(
        cx: &mut gpui::TestAppContext,
    ) -> (Rc<Cell<Option<usize>>>, &mut gpui::VisualTestContext) {
        crate::test_support::init(cx);
        let selected = Rc::new(Cell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| SegmentedHost {
            selected: selected.clone(),
        });
        cx.run_until_parked();
        (selected, cx)
    }

    #[gpui::test]
    fn test_segmented_arrows_move_and_enter_selects_focused_item(cx: &mut gpui::TestAppContext) {
        let (selected, cx) = segmented_window(cx);
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("right right");
        assert_eq!(selected.get(), Some(2));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(selected.get(), Some(2));
        cx.simulate_keystrokes("left");
        assert_eq!(selected.get(), Some(1));
    }

    #[gpui::test]
    fn test_segmented_is_one_tab_stop(cx: &mut gpui::TestAppContext) {
        let (selected, cx) = segmented_window(cx);
        cx.update(|window, app| {
            window.focus_next(app);
            window.focus_next(app);
        });
        // Tab left the group after its one stop: Enter reaches no segment.
        cx.simulate_keystrokes("enter");
        assert_eq!(selected.get(), None);
    }

    struct VariableSegmented {
        count: usize,
        selected: usize,
        picked: Rc<Cell<Option<usize>>>,
    }

    impl Render for VariableSegmented {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let picked = self.picked.clone();
            Segmented::new(
                "variable",
                "Variable",
                (0..self.count).map(|i| format!("option {i}")),
                self.selected,
            )
            .on_select(move |idx, _, _| picked.set(Some(idx)))
        }
    }

    #[gpui::test]
    fn test_segmented_survives_gaining_options(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let picked = Rc::new(Cell::new(None));
        let (host, cx) = cx.add_window_view(|_, _| VariableSegmented {
            count: 2,
            selected: 0,
            picked: picked.clone(),
        });
        cx.run_until_parked();
        host.update(cx, |host, cx| {
            host.count = 3;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("right right");
        assert_eq!(picked.get(), Some(2));
    }

    #[gpui::test]
    fn test_segmented_with_no_valid_selection_keeps_its_first_segment_focusable(
        cx: &mut gpui::TestAppContext,
    ) {
        crate::test_support::init(cx);
        let picked = Rc::new(Cell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| VariableSegmented {
            count: 3,
            selected: 5,
            picked: picked.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("right");
        assert_eq!(picked.get(), Some(1));
    }

    struct ToolbarParts {
        toggled: Rc<RefCell<Vec<bool>>>,
        check: bool,
    }

    impl Render for ToolbarParts {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let toggled = self.toggled.clone();
            let segmented = Segmented::new("scope", "Scope", ["File", "Project"], 1);
            let todo = ToolSwitch::new("todo", false)
                .swatch(tokens::rgb(0x8fb6ff))
                .label("TODO")
                .count(8)
                .on_toggle(move |on, _, _| toggled.borrow_mut().push(on));
            let errors = ToolSwitch::new("errors", true)
                .icon(IconName::XCircle, Color::Error)
                .count(4)
                .aria_label("Errors: 4");
            let tab = ZTab::new("routes", "Routes", true).count(42);
            v_flex()
                .items_start()
                .child(div().debug_selector(|| "switch".into()).child(todo))
                .child(errors)
                .child(if self.check {
                    segmented.check()
                } else {
                    segmented
                })
                .child(div().debug_selector(|| "tab".into()).child(tab))
        }
    }

    fn toolbar_parts(
        check: bool,
        cx: &mut gpui::TestAppContext,
    ) -> (Rc<RefCell<Vec<bool>>>, &mut gpui::VisualTestContext) {
        crate::test_support::init(cx);
        let toggled = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, _| ToolbarParts {
            toggled: toggled.clone(),
            check,
        });
        cx.run_until_parked();
        (toggled, cx)
    }

    fn a11y_tree(cx: &mut gpui::VisualTestContext) -> String {
        cx.simulate_accessibility_activation();
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        tree.expect("the tree")
    }

    #[gpui::test]
    fn test_tool_switch_is_the_boards(cx: &mut gpui::TestAppContext) {
        let (_, cx) = toolbar_parts(false, cx);
        let switch = cx.debug_bounds("switch").expect("the switch");
        let swatch = cx.debug_bounds("zenith-switch-swatch").expect("the swatch");
        assert_eq!(switch.size.height, px(24.));
        assert_eq!(swatch.size, gpui::size(px(8.), px(8.)));
        // 1 px border and 8 px padding.
        assert_eq!(swatch.left() - switch.left(), px(9.));
    }

    #[gpui::test]
    fn test_tool_switch_toggles_once_on_enter(cx: &mut gpui::TestAppContext) {
        let (toggled, cx) = toolbar_parts(false, cx);
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(*toggled.borrow(), vec![true]);
    }

    #[gpui::test]
    fn test_tool_switch_is_spoken_with_its_count(cx: &mut gpui::TestAppContext) {
        let (_, cx) = toolbar_parts(false, cx);
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"Errors: 4\""), "{tree}");
        assert!(tree.contains("\"TODO 8\""), "{tree}");
        assert!(tree.contains("\"Switch\""), "{tree}");
    }

    #[gpui::test]
    fn test_tool_switch_colours_and_dimming(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let theme = theme::ThemeRegistry::global(cx)
                .get("Zenith Dark")
                .expect("Zenith Dark bundled");
            let (on_bg, on_border) = switch_colors(true, &theme);
            assert_eq!(on_bg, tokens::rgb(0x2a4371));
            assert_eq!(on_border.a, 0.);
            let (off_bg, off_border) = switch_colors(false, &theme);
            assert_eq!(off_bg.a, 0.);
            assert_eq!(off_border, tokens::rgb(0x393b40));
        });
        assert_eq!(switch_opacity(false, Some(0)), 0.65);
        assert_eq!(switch_opacity(false, Some(2)), 1.);
        assert_eq!(switch_opacity(true, Some(0)), 1.);
    }

    #[gpui::test]
    fn test_segmented_check_is_12_px_and_opt_in(cx: &mut gpui::TestAppContext) {
        let (_, cx) = toolbar_parts(true, cx);
        let check = cx.debug_bounds("zenith-segment-check").expect("the check");
        assert_eq!(check.size, gpui::size(px(12.), px(12.)));
    }

    #[gpui::test]
    fn test_segmented_has_no_check_unless_asked(cx: &mut gpui::TestAppContext) {
        let (_, cx) = toolbar_parts(false, cx);
        assert!(cx.debug_bounds("zenith-segment-check").is_none());
    }

    #[gpui::test]
    fn test_tab_count_is_drawn_and_spoken(cx: &mut gpui::TestAppContext) {
        let (_, cx) = toolbar_parts(false, cx);
        let tab = cx.debug_bounds("tab").expect("the tab");
        assert_eq!(tab.size.height, px(36.));
        assert!(cx.debug_bounds("zenith-tab-count").is_some());
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"Routes, 42\""), "{tree}");
    }

    struct NarrowSegmented;

    impl Render for NarrowSegmented {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let options = ["Current File", "Project", "Changed Files"];
            div()
                .w(px(150.))
                .debug_selector(|| "host".into())
                .child(Segmented::new("scope", "Scope", options, 0).wrap())
        }
    }

    #[gpui::test]
    fn test_a_wrapping_segmented_stays_in_a_narrow_host(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| NarrowSegmented);
        cx.run_until_parked();
        let host = cx.debug_bounds("host").expect("the host");
        for selector in [
            "zenith-segmented-Current File",
            "zenith-segmented-Project",
            "zenith-segmented-Changed Files",
        ] {
            let segment = cx.debug_bounds(selector).expect(selector);
            assert!(segment.right() <= host.right(), "{selector}: {segment:?}");
        }
        let first = cx.debug_bounds("zenith-segmented-Current File");
        let last = cx.debug_bounds("zenith-segmented-Changed Files");
        assert!(last.expect("the last").top() > first.expect("the first").top());
    }

    struct PaleSwitch;

    impl Render for PaleSwitch {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mark = cx.theme().status().error_border;
            v_flex()
                .items_start()
                .child(ToolSwitch::new("fixme", true).swatch(mark).label("FIXME"))
        }
    }

    #[gpui::test]
    fn test_a_pale_swatch_is_darkened_on_a_pressed_light_switch(cx: &mut gpui::TestAppContext) {
        assert_a_pale_swatch_reads("One Light", cx);
    }

    #[gpui::test]
    fn test_a_faint_swatch_is_lightened_on_a_pressed_dark_switch(cx: &mut gpui::TestAppContext) {
        assert_a_pale_swatch_reads("One Dark", cx);
        cx.update(|cx| {
            let colors = cx.theme().colors();
            let fill = tokens::composite(colors.element_selected, colors.panel_background);
            // The error icon is about 2.7:1 there; the warning already reads and is kept.
            let (error, warning) = (cx.theme().status().error, cx.theme().status().warning);
            assert!(tokens::contrast(mark_on(error, fill), fill) >= 3.0);
            assert_eq!(mark_on(warning, fill), warning);
        });
    }

    /// Paints [`PaleSwitch`] in `theme` and checks its swatch against the pressed fill.
    fn assert_a_pale_swatch_reads(theme: &str, cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let registry = theme::ThemeRegistry::global(cx);
            let theme = registry.get(theme).expect("a bundled theme");
            theme::GlobalTheme::update_theme(cx, theme);
        });
        let (_, cx) = cx.add_window_view(|_, _| PaleSwitch);
        cx.run_until_parked();
        let swatch = cx.debug_bounds("zenith-switch-swatch").expect("the swatch");
        cx.update(|window, cx| {
            let scale = window.scale_factor();
            let painted = window
                .painted_quads()
                .into_iter()
                .find(|quad| {
                    (quad.bounds.origin.x.0 / scale - f32::from(swatch.origin.x)).abs() < 0.5
                        && (quad.bounds.origin.y.0 / scale - f32::from(swatch.origin.y)).abs() < 0.5
                        && (quad.bounds.size.width.0 / scale - 8.).abs() < 0.5
                })
                .expect("the swatch is painted")
                .background
                .as_solid()
                .expect("a solid colour");
            let colors = cx.theme().colors();
            let fill = tokens::composite(colors.element_selected, colors.panel_background);
            assert!(tokens::contrast(painted, fill) >= 3.0, "{painted:?}");
            // The theme's own colour is about 1.07:1 (light) and 1.4:1 (dark) there.
            assert!(tokens::contrast(cx.theme().status().error_border, fill) < 1.5);
        });
    }

    #[test]
    fn test_arrow_target_wraps() {
        assert_eq!(arrow_target("right", 2, 3), Some(0));
        assert_eq!(arrow_target("left", 0, 3), Some(2));
        assert_eq!(arrow_target("a", 0, 3), None);
    }

    #[test]
    fn test_checkbox_aria_label_names_a_label_less_checkbox() {
        let plain = ZCheckbox::new("c", ToggleState::Unselected);
        assert_eq!(plain.accessible_name(), None);
        let named = ZCheckbox::new("c", ToggleState::Unselected).aria_label("Remember me");
        assert_eq!(named.accessible_name(), Some("Remember me".into()));
        let labelled = ZCheckbox::new("c", ToggleState::Unselected).label("Visible");
        assert_eq!(labelled.accessible_name(), Some("Visible".into()));
    }

    struct TabHost {
        tab2_clicks: Rc<Cell<usize>>,
        parent_confirm: Rc<Cell<usize>>,
    }

    impl Render for TabHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t2 = self.tab2_clicks.clone();
            let parent = self.parent_confirm.clone();
            div()
                .on_action(move |_: &menu::Confirm, _, _| parent.set(parent.get() + 1))
                .child(
                    h_flex()
                        .id("tabs")
                        .role(Role::TabList)
                        .child(ZTab::new("t1", "General", true))
                        .child(
                            ZTab::new("t2", "Mappings", false)
                                .on_click(move |_, _, _| t2.set(t2.get() + 1)),
                        ),
                )
        }
    }

    #[gpui::test]
    fn test_tab_enter_selects_and_does_not_reach_parent(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let tab2 = Rc::new(Cell::new(0));
        let parent = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| TabHost {
            tab2_clicks: tab2.clone(),
            parent_confirm: parent.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, app| {
            window.focus_next(app);
            window.focus_next(app);
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(tab2.get(), 1);
        assert_eq!(parent.get(), 0);
    }
}
