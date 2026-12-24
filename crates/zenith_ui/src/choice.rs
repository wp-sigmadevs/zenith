use std::rc::Rc;

use gpui::{ClickEvent, ElementId, FocusHandle, FontWeight, Role, SharedString, Toggled};
use ui::{ToggleState, prelude::*};

use crate::{FocusRingExt as _, tokens};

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
            on_select: None,
        }
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_select = self.on_select;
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
        let c = cx.theme().colors();
        h_flex()
            .id(self.id.clone())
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
                h_flex()
                    .id((self.id.clone(), idx.to_string()))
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
                    .child(
                        Label::new(opt)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .weight(FontWeight::MEDIUM)
                            .color(if is_selected {
                                Color::Default
                            } else {
                                Color::Muted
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
            tab_index: 0,
            on_click: None,
        }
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
            .aria_label(self.label.clone())
            .aria_selected(self.selected)
            .tab_index(self.tab_index)
            .focus_ring_inset(cx)
            .cursor_pointer()
            .h(tokens::H_TAB)
            .px(px(14.))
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
