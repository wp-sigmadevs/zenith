//! The parts of a tool-window list (boards 27-29, 32, 33).

use gpui::{Div, ElementId, FontWeight, Role, SharedString, Stateful};
use ui::prelude::*;

use crate::{KeyCap, tokens as T};

/// Board `.row`: 24 px, 6 px radius, the hover and selection washes.
pub fn tool_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let colors = cx.theme().colors();
    let hover = colors.ghost_element_hover;
    h_flex()
        .id(id)
        .w_full()
        .h(T::H_ROW)
        .gap(px(6.))
        .rounded(T::R_CTL)
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer()
        .aria_selected(selected)
        .when(selected, |row| row.bg(colors.ghost_element_selected))
        .when(!selected, |row| row.hover(move |style| style.bg(hover)))
}

/// The colour of a `tool_row`'s muted text: the selection fill is a grey that a light theme's
/// muted text does not read on.
pub fn tool_row_muted(selected: bool, cx: &App) -> Color {
    if selected {
        let fill = cx.theme().colors().ghost_element_selected;
        Color::Custom(T::muted_on(cx.theme(), fill))
    } else {
        Color::Muted
    }
}

/// Board tree chevron, 12 px.
pub fn tool_chevron(expanded: bool) -> Icon {
    Icon::new(if expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    })
    .size(IconSize::XSmall)
    .color(Color::Muted)
}

/// Board `.tcolh`: the column header above a list. Add one child per column with the same widths
/// as the rows. The board draws the titles in capitals: pass them that way (GPUI has no text
/// transform, and no letter spacing for the board's .06em).
pub fn tool_columns(cx: &App) -> Div {
    let colors = cx.theme().colors();
    h_flex()
        .flex_none()
        .w_full()
        .h(T::H_ROW)
        .gap(px(8.))
        .pl(px(14.))
        .pr(px(16.))
        .text_size(T::FS_CAPS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text_muted)
        .whitespace_nowrap()
        .border_b_1()
        .border_color(colors.border_variant)
}

/// Board 27-29 footer, 30 px: an ok mark (or a warning) and a summary, then key caps and what
/// they do.
#[derive(IntoElement)]
pub struct ToolFooter {
    text: SharedString,
    keys: Vec<SharedString>,
    action: SharedString,
    warning: bool,
}

impl ToolFooter {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            keys: Vec::new(),
            action: SharedString::default(),
            warning: false,
        }
    }

    /// The summary is of incomplete results: a warning mark stands for the check, and it is
    /// said too. The text should name the problem early, so that it survives cutting.
    pub fn warning(mut self, warning: bool) -> Self {
        self.warning = warning;
        self
    }

    /// One cap per entry of `keys`, then `action`: `hint(["↑↓", "⏎"], "jump")`.
    pub fn hint(
        mut self,
        keys: impl IntoIterator<Item = impl Into<SharedString>>,
        action: impl Into<SharedString>,
    ) -> Self {
        self.keys = keys.into_iter().map(Into::into).collect();
        self.action = action.into();
        self
    }
}

impl RenderOnce for ToolFooter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let line = T::separator_for(cx.theme());
        let small = |text: SharedString| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(Color::Muted)
        };
        let mark_size = IconSize::Custom(rems(13. / 16.));
        let mark = if self.warning {
            let color = T::readable_on_min(
                cx.theme().status().warning,
                cx.theme().colors().panel_background,
                T::MIN_ICON_CONTRAST,
            );
            div()
                .debug_selector(|| "zenith-footer-warning".into())
                .child(
                    Icon::new(IconName::Warning)
                        .size(mark_size)
                        .color(Color::Custom(color)),
                )
        } else {
            div().child(
                Icon::from_path("icons/zenith_circle_check.svg")
                    .size(mark_size)
                    .color(Color::Success),
            )
        };
        h_flex()
            .id("zenith-tool-footer")
            // A `Label` is not in the accessibility tree.
            .role(Role::Status)
            .aria_label(self.text.clone())
            .when(self.warning, |footer| {
                footer.aria_description("Warning: the results are incomplete")
            })
            .flex_none()
            .w_full()
            .h(rems(30. / 16.))
            .px(px(12.))
            .gap(px(8.))
            .justify_between()
            .border_t_1()
            .border_color(line)
            .child(
                h_flex()
                    .min_w_0()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(|| "zenith-footer-mark".into())
                            .child(mark),
                    )
                    .child(div().min_w_0().child(small(self.text).truncate())),
            )
            .when(!self.keys.is_empty(), |footer| {
                footer.child(
                    h_flex()
                        .flex_none()
                        .debug_selector(|| "zenith-footer-hint".into())
                        .gap(px(4.))
                        .children(self.keys.into_iter().map(KeyCap::new))
                        .child(small(self.action)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyBinding, KeyContext, Keymap, Keystroke, TestAppContext};
    use settings::{KeymapFile, KeymapFileLoadResult};

    struct Parts;

    impl Render for Parts {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            v_flex()
                .w(px(400.))
                .child(
                    div()
                        .debug_selector(|| "row".into())
                        .child(tool_row("row", false, cx)),
                )
                .child(
                    h_flex().child(
                        div()
                            .debug_selector(|| "chevron".into())
                            .child(tool_chevron(true)),
                    ),
                )
                .child(
                    div().debug_selector(|| "columns".into()).child(
                        tool_columns(cx)
                            .child(div().flex_1().h(px(4.)).debug_selector(|| "first".into()))
                            .child(div().w(px(30.)).h(px(4.)).debug_selector(|| "last".into())),
                    ),
                )
                .child(
                    div()
                        .debug_selector(|| "footer".into())
                        .child(ToolFooter::new("214 hooks · 38 files").hint(["↑↓", "⏎"], "jump")),
                )
        }
    }

    fn parts(cx: &mut TestAppContext) -> &mut gpui::VisualTestContext {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Parts);
        cx.run_until_parked();
        cx
    }

    #[gpui::test]
    fn test_tool_row_is_24_px(cx: &mut TestAppContext) {
        let cx = parts(cx);
        assert_eq!(cx.debug_bounds("row").expect("row").size.height, px(24.));
    }

    #[gpui::test]
    fn test_tool_chevron_is_12_px(cx: &mut TestAppContext) {
        let cx = parts(cx);
        let chevron = cx.debug_bounds("chevron").expect("chevron");
        assert_eq!(chevron.size, gpui::size(px(12.), px(12.)));
    }

    #[gpui::test]
    fn test_tool_columns_are_the_boards(cx: &mut TestAppContext) {
        let cx = parts(cx);
        let columns = cx.debug_bounds("columns").expect("columns");
        let first = cx.debug_bounds("first").expect("first");
        let last = cx.debug_bounds("last").expect("last");
        assert_eq!(columns.size.height, px(24.));
        assert_eq!(first.left() - columns.left(), px(14.));
        assert_eq!(last.left() - first.right(), px(8.));
        assert_eq!(columns.right() - last.right(), px(16.));
    }

    #[gpui::test]
    fn test_tool_footer_is_the_boards(cx: &mut TestAppContext) {
        let cx = parts(cx);
        let footer = cx.debug_bounds("footer").expect("footer");
        let mark = cx.debug_bounds("zenith-footer-mark").expect("mark");
        let hint = cx.debug_bounds("zenith-footer-hint").expect("hint");
        assert_eq!(footer.size.height, px(30.));
        assert_eq!(mark.size, gpui::size(px(13.), px(13.)));
        assert_eq!(mark.left() - footer.left(), px(12.));
        assert_eq!(footer.right() - hint.right(), px(12.));
    }

    /// The keys of `assets/keymaps/zenith.json` over the base keymap's context-less Tab.
    fn keymap_over_base(cx: &mut TestAppContext) -> Vec<KeyBinding> {
        let mut bindings = vec![
            KeyBinding::new("tab", menu::SelectNext, None),
            KeyBinding::new("shift-tab", menu::SelectPrevious, None),
        ];
        cx.update(|cx| {
            let content = include_str!("../../../assets/keymaps/zenith.json");
            match KeymapFile::load(content, cx) {
                KeymapFileLoadResult::Success { key_bindings }
                | KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                    bindings.extend(key_bindings)
                }
                KeymapFileLoadResult::JsonParseFailure { error } => panic!("{error:#}"),
            }
        });
        bindings
    }

    #[gpui::test]
    fn test_panel_keymap_blocks(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let bindings = keymap_over_base(cx);
        let keymap = Keymap::new(bindings);
        let bound = |key: &'static str, contexts: &[&str]| {
            let stack: Vec<KeyContext> = contexts
                .iter()
                .map(|context| KeyContext::parse(context).expect("context"))
                .collect();
            let keystroke = Keystroke::parse(key).expect("keystroke");
            let (found, _) = keymap.bindings_for_input(&[keystroke], &stack);
            found.first().map(|binding| binding.action().name())
        };

        const NEXT: Option<&str> = Some("zenith_ui::FocusNextControl");
        const PREVIOUS: Option<&str> = Some("zenith_ui::FocusPreviousControl");
        for panel in [
            "ProblemsPanel",
            "TodoPanel",
            "WpHooksPanel",
            "LaravelPanel",
            "NextJsPanel",
        ] {
            assert_eq!(bound("tab", &[panel]), NEXT, "{panel}");
            assert_eq!(bound("shift-tab", &[panel]), PREVIOUS, "{panel}");
            assert_eq!(bound("tab", &[panel, "Editor"]), NEXT, "{panel}");
            assert_eq!(bound("shift-tab", &[panel, "Editor"]), PREVIOUS, "{panel}");
        }
        // `secondary` is read from a keymap file, not by `Keystroke::parse`.
        let find = if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        };
        for panel in ["WpHooksPanel", "LaravelPanel", "NextJsPanel"] {
            assert_eq!(
                bound(find, &[panel]),
                Some("zenith_ui::FocusFilter"),
                "{panel}"
            );
        }
        assert_eq!(bound("left", &["TodoPanel"]), Some("menu::SelectParent"));
        assert_eq!(bound("right", &["TodoPanel"]), Some("menu::SelectChild"));
    }
    /// A panel that moves its rows and has no controls of its own to focus.
    struct RowsOnly {
        context: &'static str,
        focus: gpui::FocusHandle,
        moves: Vec<i32>,
    }

    impl Render for RowsOnly {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .key_context(self.context)
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, _: &menu::SelectNext, _, _| this.moves.push(1)))
                .on_action(cx.listener(|this, _: &menu::SelectPrevious, _, _| this.moves.push(-1)))
        }
    }

    /// Tab still moves the row in a panel that does not handle `FocusNextControl`.
    #[gpui::test]
    fn test_tab_moves_the_row_where_no_control_takes_it(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let bindings = keymap_over_base(cx);
        cx.update(|cx| {
            crate::init(cx);
            cx.bind_keys(bindings);
        });
        for context in [
            "ProblemsPanel",
            "WpHooksPanel",
            "LaravelPanel",
            "NextJsPanel",
        ] {
            let (panel, cx) = cx.add_window_view(|window, cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                RowsOnly {
                    context,
                    focus,
                    moves: Vec::new(),
                }
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("tab shift-tab");
            assert_eq!(
                panel.read_with(cx, |panel, _| panel.moves.clone()),
                [1, -1],
                "{context}"
            );
        }
    }
}
