//! The settings page's frame and the file switch above it, as on the design boards (81 to 96).

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, Hsla, Role, SharedString, Toggled, Window,
};
use ui::{Tooltip, prelude::*};
use zenith_ui::{FocusRingExt as _, tokens};

const MAX_NAME: Pixels = px(180.);
/// Longer names may be cut, by [`MAX_NAME`] or in a narrow window, so they get a tooltip.
const LONG_NAME: usize = 10;

fn page_fill(cx: &App) -> Hsla {
    let colors = cx.theme().colors();
    if cx.theme().appearance().is_light() {
        colors.editor_background
    } else {
        colors.background
    }
}

/// Fill and outer padding of the page. With the 32 px gutters inside it the content starts at
/// 40 px.
pub(crate) fn page_frame<E: Styled>(page: E, cx: &App) -> E {
    page.bg(page_fill(cx)).pt(px(16.)).px(px(8.))
}

/// The dark trough that holds the segments.
pub(crate) fn file_trough(row: Div, cx: &App) -> Div {
    row.debug_selector(|| "zenith-settings-files".into())
        .min_w_0()
        .p(px(1.))
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().colors().border_variant)
        .bg(tokens::bg_ring_for(cx.theme()))
}

/// One settings file. Takes the place of upstream's `Button` with the same methods.
#[derive(IntoElement)]
pub(crate) struct Segment {
    id: ElementId,
    name: SharedString,
    selected: bool,
    focus_handle: Option<FocusHandle>,
    on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
}

impl Segment {
    pub(crate) fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            selected: false,
            focus_handle: None,
            on_click: None,
        }
    }

    pub(crate) fn toggle_state(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub(crate) fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
        self.focus_handle = Some(focus_handle.clone());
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

impl RenderOnce for Segment {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let hover = colors.element_hover;
        // In high contrast the fills are too close to tell the segments apart.
        let border = if tokens::is_high_contrast(cx) {
            colors.text_muted
        } else {
            colors.border_variant
        };
        let name = self.name;
        let is_long = name.chars().count() > LONG_NAME;
        h_flex()
            .id(self.id)
            .debug_selector({
                let name = name.clone();
                move || format!("zenith-settings-file-{name}")
            })
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_toggled(if self.selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .cursor_pointer()
            .map(|this| {
                if is_long {
                    this.min_w_0()
                } else {
                    this.flex_none()
                }
            })
            .h(rems_from_px(22_f32))
            .max_w(MAX_NAME)
            .px(px(10.))
            .rounded(px(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_ring_inset(cx)
            .map(|this| {
                if self.selected {
                    this.bg(page_fill(cx)).border_color(border)
                } else {
                    this.hover(move |style| style.bg(hover))
                }
            })
            .when(is_long, |this| this.tooltip(Tooltip::text(name.clone())))
            .when_some(self.focus_handle, |this, handle| this.track_focus(&handle))
            .when_some(self.on_click, |this, on_click| this.on_click(on_click))
            .child(
                Label::new(name)
                    .size(LabelSize::Custom(tokens::FS_SMALL))
                    .weight(gpui::FontWeight::MEDIUM)
                    .when(!self.selected, |this| this.color(Color::Muted))
                    .truncate(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SettingsUiFile, SettingsWindow};
    use gpui::{Context, Entity, Modifiers, TestAppContext, VisualTestContext};
    use project::WorktreeId;
    use settings::SettingsStore;
    use util::rel_path::RelPath;

    const LONG: &str = "a-very-long-folder-name-for-a-storefront-theme";

    struct Header(Entity<SettingsWindow>);

    impl Render for Header {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |settings_window, cx| {
                let header = settings_window
                    .render_files_header(window, cx)
                    .into_any_element();
                let page = v_flex().size_full().child(div().px_8().child(header));
                page_frame(page, cx)
            })
        }
    }

    /// The header with the user file and one file per project folder.
    fn header<'a>(
        cx: &'a mut TestAppContext,
        folders: &[&str],
    ) -> (Entity<SettingsWindow>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
        });
        let (view, cx) = cx.add_window_view(|window, cx| {
            Header(cx.new(|cx| {
                let mut settings_window = SettingsWindow::test(window, cx);
                let mut add = |file, cx: &mut Context<SettingsWindow>| {
                    let handle = cx.focus_handle().tab_index(0).tab_stop(true);
                    settings_window.files.push((file, handle));
                };
                add(SettingsUiFile::User, cx);
                for (ix, _) in folders.iter().enumerate() {
                    let root = RelPath::empty().into();
                    add(
                        SettingsUiFile::Project((WorktreeId::from_usize(ix), root)),
                        cx,
                    );
                }
                settings_window.worktree_root_dirs = folders
                    .iter()
                    .enumerate()
                    .map(|(ix, name)| (WorktreeId::from_usize(ix), name.to_string()))
                    .collect();
                settings_window
            }))
        });
        cx.run_until_parked();
        (view.read_with(cx, |view, _| view.0.clone()), cx)
    }

    fn tree(cx: &mut VisualTestContext) -> serde_json::Value {
        cx.simulate_accessibility_activation();
        let json = cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        serde_json::from_str(&json.expect("an accessibility tree")).expect("valid JSON")
    }

    fn toggled<'a>(node: &'a serde_json::Value, label: &str) -> Option<&'a str> {
        match node {
            serde_json::Value::Object(map) => {
                if map.get("label").and_then(|l| l.as_str()) == Some(label) {
                    return map.get("toggled").and_then(|t| t.as_str());
                }
                map.values().find_map(|value| toggled(value, label))
            }
            serde_json::Value::Array(values) => {
                values.iter().find_map(|value| toggled(value, label))
            }
            _ => None,
        }
    }

    fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    #[gpui::test]
    fn test_one_segment_per_file_up_to_two(cx: &mut TestAppContext) {
        let (_, cx) = header(cx, &["shop", "blog", "docs"]);
        assert!(shown(cx, "zenith-settings-file-User"));
        assert!(shown(cx, "zenith-settings-file-shop"));
        assert!(!shown(cx, "zenith-settings-file-blog"), "behind +2");
    }

    /// A folder chosen from "+N" takes the second place.
    #[gpui::test]
    fn test_the_chosen_folder_is_the_second_segment(cx: &mut TestAppContext) {
        let (settings_window, cx) = header(cx, &["shop", "blog", "docs"]);
        cx.update(|window, cx| {
            settings_window.update(cx, |view, cx| view.change_file(3, window, cx));
            window.refresh();
        });
        cx.run_until_parked();
        assert!(shown(cx, "zenith-settings-file-User"));
        assert!(shown(cx, "zenith-settings-file-docs"));
        assert!(!shown(cx, "zenith-settings-file-shop"));
        let tree = tree(cx);
        assert_eq!(toggled(&tree, "docs"), Some("True"), "{tree:#}");
        assert_eq!(toggled(&tree, "User"), Some("False"), "{tree:#}");
        assert!(tree.to_string().contains("\"+2\""), "{tree:#}");
    }

    /// Tab reaches a segment, and the next and previous file count from the focused one.
    #[gpui::test]
    fn test_segments_take_the_focus(cx: &mut TestAppContext) {
        let (settings_window, cx) = header(cx, &["shop"]);
        let focused = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                settings_window.update(cx, |view, cx| view.focused_file_index(window, cx))
            })
        };
        let user = settings_window.read_with(cx, |view, _| view.files[0].1.clone());
        cx.update(|window, cx| user.focus(window, cx));
        cx.run_until_parked();
        assert_eq!(focused(cx), 0);
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        assert_eq!(focused(cx), 1);
        // What "next file" and "previous file" call.
        cx.update(|window, cx| {
            settings_window.update(cx, |view, cx| view.focus_file_at_index(0, window, cx))
        });
        cx.run_until_parked();
        assert_eq!(focused(cx), 0);
    }

    #[gpui::test]
    fn test_only_the_user_file(cx: &mut TestAppContext) {
        let (_, cx) = header(cx, &[]);
        let user = cx.debug_bounds("zenith-settings-file-User").unwrap();
        let trough = cx.debug_bounds("zenith-settings-files").unwrap();
        assert_eq!(trough.right() - user.right(), px(2.), "nothing after it");
        assert_eq!(trough.left(), px(40.), "the page's gutter");
        assert_eq!(trough.top(), px(16.));
    }

    #[gpui::test]
    fn test_a_click_changes_the_file(cx: &mut TestAppContext) {
        let (settings_window, cx) = header(cx, &["shop"]);
        let shop = cx.debug_bounds("zenith-settings-file-shop").unwrap();
        cx.simulate_click(shop.center(), Modifiers::none());
        cx.run_until_parked();
        settings_window.read_with(cx, |settings_window, _| {
            assert!(settings_window.current_file == settings_window.files[1].0);
        });
        let handle = settings_window.read_with(cx, |view, _| view.files[1].1.clone());
        assert!(cx.update(|window, _| handle.is_focused(window)));
    }

    #[gpui::test]
    fn test_a_long_name_stays_within_its_width(cx: &mut TestAppContext) {
        let (_, cx) = header(cx, &[LONG]);
        let selector = "zenith-settings-file-a-very-long-folder-name-for-a-storefront-theme";
        let segment = cx.debug_bounds(selector).unwrap();
        assert!(segment.size.width <= MAX_NAME, "{segment:?}");

        // The page at the window's minimum width: the name gives way.
        cx.simulate_resize(gpui::size(crate::CONTENT_MIN_WIDTH, px(400.)));
        cx.run_until_parked();
        let narrow = cx.debug_bounds(selector).unwrap();
        assert!(narrow.size.width < segment.size.width, "{narrow:?}");
        let user = cx.debug_bounds("zenith-settings-file-User").unwrap();
        assert!(user.right() <= narrow.left(), "{user:?} {narrow:?}");
    }

    #[gpui::test]
    fn test_segments_say_which_is_on(cx: &mut TestAppContext) {
        let (_, cx) = header(cx, &["shop"]);
        let tree = tree(cx);
        assert_eq!(toggled(&tree, "User"), Some("True"), "{tree:#}");
        assert_eq!(toggled(&tree, "shop"), Some("False"), "{tree:#}");
    }
}
