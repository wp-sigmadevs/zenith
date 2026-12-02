//! Empty editor pane (board 12, plan 44 R1): logo, title, hint rows, drop tip.

use std::rc::Rc;

use gpui::{Action, ElementId, FontWeight, Role, SharedString};
use ui::{Icon, IconName, IconSize, prelude::*};

use crate::{FocusRingExt as _, KeyCaps, LogoMark, keycaps::keystroke_glyphs, tokens as T};

pub struct HintRow {
    pub label: SharedString,
    pub icon: IconName,
    pub action: Box<dyn Action>,
    /// Glyphs shown when the action has no binding, e.g. `["⇧", "⇧"]`.
    pub fallback: Vec<SharedString>,
}

#[derive(IntoElement)]
pub struct EmptyEditor {
    no_project: bool,
    rows: Vec<HintRow>,
}

impl EmptyEditor {
    pub fn new(rows: Vec<HintRow>) -> Self {
        Self {
            no_project: false,
            rows,
        }
    }

    /// `"No project open"`; the caller leaves Go to File out of `rows`.
    pub fn no_project(mut self, no_project: bool) -> Self {
        self.no_project = no_project;
        self
    }
}

/// Every keystroke of the action's binding as glyphs (`shift shift` → `⇧ ⇧`).
pub fn binding_glyphs(action: &dyn Action, window: &Window) -> Option<Vec<SharedString>> {
    let binding = window.highest_precedence_binding_for_action(action)?;
    Some(
        binding
            .keystrokes()
            .iter()
            .flat_map(keystroke_glyphs)
            .collect(),
    )
}

/// The keys as a screen reader should say them, from the glyphs actually shown, so a
/// Ctrl binding is never spoken as Command (`["⇧", "⌘", "O"]` → `"Shift Command O"`).
pub fn spoken_keys(keys: &[SharedString]) -> String {
    keys.iter()
        .map(|key| match key.as_ref() {
            "⇧" => "Shift",
            "⌘" => "Command",
            "⌥" => "Option",
            "⌃" => "Control",
            "↩" => "Enter",
            "⇥" => "Tab",
            "⌫" => "Backspace",
            "⌦" => "Delete",
            "esc" => "Escape",
            "↑" => "Up",
            "↓" => "Down",
            "←" => "Left",
            "→" => "Right",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl RenderOnce for EmptyEditor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let hover_bg = colors.element_hover;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(22.))
            .child(LogoMark::new(56.))
            .child(
                div().debug_selector(|| "zenith-empty-title".into()).child(
                    Label::new(if self.no_project {
                        "No project open"
                    } else {
                        "No file is open"
                    })
                    .size(LabelSize::Custom(T::FS_TITLE))
                    .weight(FontWeight::SEMIBOLD),
                ),
            )
            .child(
                v_flex()
                    .id("zenith-empty-hint-list")
                    .w(px(420.))
                    .gap(px(4.))
                    .role(Role::List)
                    .children(self.rows.into_iter().enumerate().map(|(ix, row)| {
                        let keys =
                            binding_glyphs(row.action.as_ref(), window).unwrap_or(row.fallback);
                        let spoken = spoken_keys(&keys);
                        let action: Rc<dyn Action> = Rc::from(row.action);
                        let on_click = {
                            let a = action.clone();
                            move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
                                w.dispatch_action(a.boxed_clone(), cx);
                            }
                        };
                        let on_confirm = {
                            let a = action;
                            move |_: &menu::Confirm, w: &mut Window, cx: &mut App| {
                                w.dispatch_action(a.boxed_clone(), cx);
                            }
                        };
                        h_flex()
                            .id(ElementId::from(("zenith-empty-hint", ix)))
                            .debug_selector(move || format!("zenith-empty-hint-{ix}"))
                            .role(Role::Button)
                            .aria_label(format!("{}, {}", row.label, spoken))
                            .tab_index(0isize)
                            .focus_ring_inset(cx)
                            .h(px(36.))
                            .px(px(10.))
                            .gap(px(12.))
                            .rounded(T::R_CTL)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(on_click)
                            .on_action(on_confirm)
                            .child(
                                Icon::new(row.icon)
                                    .size(IconSize::Small)
                                    .color(Color::Placeholder),
                            )
                            .child(
                                div().flex_1().child(
                                    Label::new(row.label)
                                        .size(LabelSize::Custom(T::FS_BASE))
                                        .color(Color::Muted),
                                ),
                            )
                            .child(KeyCaps::new(keys))
                    })),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(
                        Icon::new(IconName::Info)
                            .size(IconSize::XSmall)
                            .color(Color::Placeholder),
                    )
                    .child(
                        Label::new("Drop a file here to open it")
                            .size(LabelSize::Custom(T::FS_SMALL))
                            .color(Color::Placeholder),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{FocusHandle, KeyBinding, KeyUpEvent, Keystroke, Modifiers};
    use std::cell::Cell;

    gpui::actions!(empty_editor_test, [A, B, C, D]);

    fn sample_rows() -> Vec<HintRow> {
        vec![
            HintRow {
                label: "Search Everywhere".into(),
                icon: IconName::MagnifyingGlass,
                action: Box::new(A),
                fallback: vec!["⇧".into(), "⇧".into()],
            },
            HintRow {
                label: "Go to File".into(),
                icon: IconName::File,
                action: Box::new(B),
                fallback: vec!["⇧".into(), "⌘".into(), "O".into()],
            },
            HintRow {
                label: "Recent Files".into(),
                icon: IconName::HistoryRerun,
                action: Box::new(C),
                fallback: vec!["⌘".into(), "E".into()],
            },
            HintRow {
                label: "Open Project".into(),
                icon: IconName::Folder,
                action: Box::new(D),
                fallback: vec!["⌘".into(), "O".into()],
            },
        ]
    }

    struct Probe {
        sibling: FocusHandle,
        no_project: bool,
        rows_empty: bool,
        b_count: Rc<Cell<usize>>,
        c_count: Rc<Cell<usize>>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let b_count = self.b_count.clone();
            let c_count = self.c_count.clone();
            let rows = if self.rows_empty {
                Vec::new()
            } else {
                sample_rows()
            };
            v_flex()
                .size_full()
                .on_action(move |_: &B, _, _| b_count.set(b_count.get() + 1))
                .on_action(move |_: &C, _, _| c_count.set(c_count.get() + 1))
                .child(div().id("sibling").track_focus(&self.sibling))
                .child(EmptyEditor::new(rows).no_project(self.no_project))
        }
    }

    #[gpui::test]
    fn test_rows_render_in_order(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, cx| Probe {
            sibling: cx.focus_handle().tab_stop(true),
            no_project: false,
            rows_empty: false,
            b_count: Rc::new(Cell::new(0)),
            c_count: Rc::new(Cell::new(0)),
        });
        cx.run_until_parked();
        let ys: Vec<Pixels> = [
            "zenith-empty-hint-0",
            "zenith-empty-hint-1",
            "zenith-empty-hint-2",
            "zenith-empty-hint-3",
        ]
        .into_iter()
        .map(|sel| cx.debug_bounds(sel).expect("hint row rendered").origin.y)
        .collect();
        for pair in ys.windows(2) {
            assert_eq!(pair[1] - pair[0], px(40.), "36 px rows, 4 px apart");
        }
    }

    #[gpui::test]
    fn test_click_dispatches_the_row_action(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let b_count = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, cx| Probe {
            sibling: cx.focus_handle().tab_stop(true),
            no_project: false,
            rows_empty: false,
            b_count: b_count.clone(),
            c_count: Rc::new(Cell::new(0)),
        });
        cx.run_until_parked();
        let bounds = cx
            .debug_bounds("zenith-empty-hint-1")
            .expect("row 1 rendered");
        cx.simulate_click(bounds.center(), Modifiers::default());
        assert_eq!(b_count.get(), 1);
    }

    #[gpui::test]
    fn test_enter_on_focused_row_dispatches_once(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let c_count = Rc::new(Cell::new(0));
        let (view, cx) = cx.add_window_view(|_, cx| Probe {
            sibling: cx.focus_handle().tab_stop(true),
            no_project: false,
            rows_empty: false,
            b_count: Rc::new(Cell::new(0)),
            c_count: c_count.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, app| {
            let sibling = view.read(app).sibling.clone();
            sibling.focus(window, app);
            window.focus_next(app);
            window.focus_next(app);
            window.focus_next(app);
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(c_count.get(), 1);
    }

    #[gpui::test]
    fn test_no_project_title(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, cx| Probe {
            sibling: cx.focus_handle().tab_stop(true),
            no_project: true,
            rows_empty: true,
            b_count: Rc::new(Cell::new(0)),
            c_count: Rc::new(Cell::new(0)),
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-empty-title").is_some());
    }

    #[test]
    fn test_spoken_keys_spell_out_the_shown_glyphs() {
        let keys = |glyphs: &[&str]| {
            glyphs
                .iter()
                .map(|g| SharedString::from(g.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(spoken_keys(&keys(&["⇧", "⇧"])), "Shift Shift");
        assert_eq!(spoken_keys(&keys(&["⇧", "⌘", "O"])), "Shift Command O");
        assert_eq!(spoken_keys(&keys(&["Ctrl", "E"])), "Ctrl E");
    }

    #[gpui::test]
    fn test_spoken_label_follows_the_binding(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            cx.bind_keys([KeyBinding::new("ctrl-e", C, None)]);
        });
        let (_, cx) = cx.add_window_view(|_, cx| Probe {
            sibling: cx.focus_handle().tab_stop(true),
            no_project: false,
            rows_empty: false,
            b_count: Rc::new(Cell::new(0)),
            c_count: Rc::new(Cell::new(0)),
        });
        cx.update(|window, _| {
            let keys = binding_glyphs(&C, window).expect("bound");
            assert_eq!(spoken_keys(&keys), "Control E");
        });
    }

    #[gpui::test]
    fn test_binding_glyphs_double_shift(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            cx.bind_keys([KeyBinding::new("shift shift", A, None)]);
        });
        let (_, cx) = cx.add_window_view(|_, cx| Probe {
            sibling: cx.focus_handle().tab_stop(true),
            no_project: false,
            rows_empty: false,
            b_count: Rc::new(Cell::new(0)),
            c_count: Rc::new(Cell::new(0)),
        });
        cx.update(|window, _| {
            assert_eq!(
                binding_glyphs(&A, window),
                Some(vec![SharedString::from("⇧"), "⇧".into()])
            );
        });
    }
}
