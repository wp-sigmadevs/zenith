//! The settings sidebar of the design boards (81 to 96): its fill, the search box and the rows.

use gpui::{App, ClickEvent, Div, ElementId, FocusHandle, Role, SharedString, Stateful, Window};
use ui::{Disclosure, prelude::*};
use workspace::AccessibleMode as _;
use zenith_ui::{FocusRingExt as _, focus::ring_accent, tokens};

/// The board's `.nav`: the deepest chrome colour, with a quiet line to the page.
pub(crate) fn nav_frame(nav: Div, cx: &App) -> Div {
    nav.debug_selector(|| "zenith-settings-nav".into())
        .bg(tokens::bg_ring_for(cx.theme()))
        .border_color(cx.theme().colors().border_variant)
}

/// The board's search field: 26 px, with an accent border while it has the focus.
pub(crate) fn search_box(field: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let focused = ring_accent(cx.theme().colors());
    field
        .debug_selector(|| "zenith-settings-search".into())
        .h(rems_from_px(26_f32))
        .mb(px(10.))
        .rounded(px(6.))
        .bg(tokens::bg_field(cx))
        .focus(move |style| style.border_color(focused))
}

/// The boards have no footer: its "Focus Navbar" hint is drawn only for the keyboard and in
/// accessible mode. Its space stays, so it never covers the last row when it shows.
pub(crate) fn nav_footer(footer: Div, window: &Window, cx: &App) -> Div {
    let footer = footer.debug_selector(|| "zenith-settings-nav-footer".into());
    if window.last_input_was_keyboard() || cx.accessible_mode() {
        footer.child(div().debug_selector(|| "zenith-settings-nav-hint".into()))
    } else {
        footer.opacity(0.)
    }
}

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A page or a section in the sidebar. Takes the place of upstream's `TreeViewItem` with the
/// same methods and the same accessibility output.
#[derive(IntoElement)]
pub(crate) struct NavRow {
    id: ElementId,
    label: SharedString,
    root: bool,
    selected: bool,
    expanded: bool,
    focus_handle: Option<FocusHandle>,
    on_toggle: Option<Handler>,
    on_click: Option<Handler>,
}

impl NavRow {
    pub(crate) fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            root: false,
            selected: false,
            expanded: false,
            focus_handle: None,
            on_toggle: None,
            on_click: None,
        }
    }

    pub(crate) fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
        self.focus_handle = Some(focus_handle.clone());
        self
    }

    pub(crate) fn root_item(mut self, root: bool) -> Self {
        self.root = root;
        self
    }

    pub(crate) fn toggle_state(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub(crate) fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub(crate) fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for NavRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let (fill, hover) = (colors.element_selected, colors.element_hover);
        let label = Label::new(self.label.clone());
        let row = h_flex()
            .id("inner_tree_view_item")
            .debug_selector({
                let label = self.label.clone();
                move || format!("zenith-settings-nav-{label}")
            })
            .role(Role::TreeItem)
            .aria_label(self.label)
            .aria_selected(self.selected)
            .aria_level(if self.root { 1 } else { 2 })
            .when(self.root, |this| this.aria_expanded(self.expanded))
            .cursor_pointer()
            .w_full()
            .rounded(px(6.))
            .focus_ring_inset(cx)
            .map(|this| {
                if self.selected {
                    this.bg(fill)
                } else {
                    this.hover(move |style| style.bg(hover))
                }
            })
            .when_some(self.focus_handle, |this, handle| this.track_focus(&handle))
            .when_some(self.on_click, |this, on_click| this.on_click(on_click));
        // The list needs equal heights, so a section is a 24 px row in a 28 px slot.
        h_flex()
            .id(self.id)
            .w_full()
            .h(rems_from_px(28_f32))
            .child(if self.root {
                row.h_full()
                    .pl(px(6.))
                    .pr(px(10.))
                    .gap(px(2.))
                    .child(
                        Disclosure::new("toggle", self.expanded)
                            .when_some(self.on_toggle, |this, on_toggle| this.on_click(on_toggle)),
                    )
                    .child(label.size(LabelSize::Custom(tokens::FS_BASE)).truncate())
            } else {
                row.h(rems_from_px(24_f32)).pl(px(32.)).pr(px(10.)).child(
                    label
                        .size(LabelSize::Custom(tokens::FS_SMALL))
                        .when(!self.selected, |this| this.color(Color::Muted))
                        .truncate(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SettingsWindow;
    use gpui::{Context, Entity, Modifiers, TestAppContext, VisualTestContext, point, size};
    use serde_json::Value;
    use settings::SettingsStore;
    use std::{cell::RefCell, rc::Rc};
    use workspace::AppState;

    fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
        });
    }

    struct Rows(Rc<RefCell<Vec<&'static str>>>, Option<FocusHandle>);

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = |entry: &'static str| {
                let log = self.0.clone();
                move |_: &ClickEvent, _: &mut Window, _: &mut App| log.borrow_mut().push(entry)
            };
            v_flex()
                .w(px(230.))
                .child(
                    NavRow::new("general", "General")
                        .root_item(true)
                        .expanded(true)
                        .on_toggle(log("toggle"))
                        .on_click(log("page")),
                )
                .child(
                    NavRow::new("security", "Security")
                        .when_some(self.1.as_ref(), |row, handle| row.track_focus(handle))
                        .toggle_state(true)
                        .on_click(log("section")),
                )
        }
    }

    fn tree(cx: &mut VisualTestContext) -> Value {
        let json = cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        serde_json::from_str(&json.expect("an accessibility tree")).expect("valid JSON")
    }

    fn node<'a>(tree: &'a Value, label: &str) -> Option<&'a serde_json::Map<String, Value>> {
        match tree {
            Value::Object(map) => {
                if map.get("label").and_then(Value::as_str) == Some(label) {
                    return Some(map);
                }
                map.values().find_map(|value| node(value, label))
            }
            Value::Array(values) => values.iter().find_map(|value| node(value, label)),
            _ => None,
        }
    }

    #[gpui::test]
    fn test_rows_are_tree_items(cx: &mut TestAppContext) {
        init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Rows(Default::default(), None));
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        let tree = tree(cx);
        let expect = [
            ("General", 1, false, Some(true)),
            ("Security", 2, true, None),
        ];
        for (label, level, selected, expanded) in expect {
            let node = node(&tree, label).unwrap_or_else(|| panic!("{label} in {tree:#}"));
            let get = |key: &str| node.get(key);
            assert_eq!(
                get("role").and_then(Value::as_str),
                Some("TreeItem"),
                "{node:?}"
            );
            assert_eq!(
                get("level").and_then(Value::as_u64),
                Some(level),
                "{node:?}"
            );
            let is_selected = get("selected").and_then(Value::as_bool);
            assert_eq!(is_selected, Some(selected), "{node:?}");
            assert_eq!(
                get("expanded").and_then(Value::as_bool),
                expanded,
                "{node:?}"
            );
        }
    }

    #[gpui::test]
    fn test_chevron_toggles_and_the_row_opens(cx: &mut TestAppContext) {
        init(cx);
        let log = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, cx| Rows(log.clone(), Some(cx.focus_handle())));
        cx.run_until_parked();
        let general = cx.debug_bounds("zenith-settings-nav-General").unwrap();
        let security = cx.debug_bounds("zenith-settings-nav-Security").unwrap();
        assert_eq!(
            (general.size.height, security.size.height),
            (px(28.), px(24.))
        );
        assert_eq!(
            security.top() - general.bottom(),
            px(2.),
            "a 24 px row in a 28 px slot"
        );

        let middle = general.center().y;
        cx.simulate_click(point(general.left() + px(15.), middle), Modifiers::none());
        assert_eq!(log.borrow_mut().split_off(0), ["toggle"]);
        cx.simulate_click(general.center(), Modifiers::none());
        assert_eq!(log.borrow_mut().split_off(0), ["page"]);
        cx.simulate_click(security.center(), Modifiers::none());
        assert_eq!(log.borrow_mut().split_off(0), ["section"]);
        let handle = view.read_with(cx, |view, _| view.1.clone()).unwrap();
        assert!(
            cx.update(|window, _| handle.is_focused(window)),
            "a click focuses the row"
        );
    }

    fn settings_window(
        cx: &mut TestAppContext,
    ) -> (Entity<SettingsWindow>, &mut VisualTestContext) {
        init(cx);
        cx.update(|cx| {
            let app_state = AppState::test(cx);
            AppState::set_global(app_state, cx);
            language_model::init(cx);
            crate::init(cx);
            // The boards' sizes are for a 16 px interface font.
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"ui_font_size": 16}"#, cx);
            });
        });
        let (view, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(None, window, cx));
        cx.simulate_resize(size(px(900.), px(750.)));
        cx.run_until_parked();
        (view, cx)
    }

    /// The boards have no footer. The hint stays for people who use the keyboard.
    #[gpui::test]
    fn test_sidebar_sizes_and_footer(cx: &mut TestAppContext) {
        let (_, cx) = settings_window(cx);
        let bounds = |cx: &mut VisualTestContext, name| cx.debug_bounds(name);
        assert_eq!(
            bounds(cx, "zenith-settings-nav").unwrap().size.width,
            px(250.)
        );
        assert_eq!(
            bounds(cx, "zenith-settings-search").unwrap().size.height,
            px(26.)
        );

        cx.simulate_mouse_move(point(px(500.), px(500.)), None, Modifiers::none());
        cx.run_until_parked();
        let footer = bounds(cx, "zenith-settings-nav-footer").unwrap();
        assert!(bounds(cx, "zenith-settings-nav-hint").is_none());
        cx.simulate_keystrokes("shift-right");
        cx.run_until_parked();
        assert!(bounds(cx, "zenith-settings-nav-hint").is_some());
        assert_eq!(
            bounds(cx, "zenith-settings-nav-footer"),
            Some(footer),
            "nothing moves"
        );

        cx.update(|_, cx| {
            cx.update_global(|store: &mut SettingsStore, cx| {
                let settings = r#"{"ui_font_size": 16, "accessible_mode": true}"#;
                let _ = store.set_user_settings(settings, cx);
            });
        });
        cx.simulate_mouse_move(point(px(400.), px(500.)), None, Modifiers::none());
        cx.run_until_parked();
        assert!(
            bounds(cx, "zenith-settings-nav-hint").is_some(),
            "accessible mode"
        );
    }
}
