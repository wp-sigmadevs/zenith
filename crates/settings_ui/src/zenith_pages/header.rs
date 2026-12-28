//! The settings page's frame and the file switch above it, as on the design boards (81 to 96).

use std::rc::Rc;

use gpui::{
    AnyView, App, ClickEvent, CursorStyle, Div, ElementId, FocusHandle, FontWeight, Hsla, Role,
    SharedString, Toggled, Window, accesskit::Action,
};
use ui::{Clickable, ContextMenu, PopoverMenuHandle, Toggleable, Tooltip, prelude::*};
use zenith_ui::{FocusRingExt as _, tokens};

use super::{ignore_held_key, page_title, select::DropdownMenu};
use crate::{PROJECT, SERVER, SettingsUiFile, SettingsWindow, USER};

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

/// The "+N" at the end of the file switch: a segment that opens a menu (board 52 `.seg`).
#[derive(IntoElement)]
pub(super) struct MenuSegment {
    pub(super) id: ElementId,
    pub(super) value: SharedString,
    pub(super) label: SharedString,
    pub(super) description: Option<SharedString>,
    pub(super) icon: IconName,
    pub(super) tab_index: isize,
    pub(super) disabled: bool,
    pub(super) tooltip: Option<Rc<dyn Fn(&mut Window, &mut App) -> AnyView>>,
    pub(super) handle: PopoverMenuHandle<ContextMenu>,
    pub(super) open: bool,
    pub(super) on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
}

impl Clickable for MenuSegment {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    fn cursor_style(self, _: CursorStyle) -> Self {
        self
    }
}

impl Toggleable for MenuSegment {
    fn toggle_state(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
}

impl RenderOnce for MenuSegment {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let (hover, text, muted) = (colors.element_hover, colors.text, colors.text_muted);
        let show = self.handle.clone();
        let hide = self.handle;
        let tooltip = self.tooltip.filter(|_| !self.open);
        h_flex()
            .id(self.id)
            .debug_selector(|| "zenith-settings-more-files".into())
            .role(Role::ComboBox)
            .aria_label(self.label)
            .aria_value(self.value.clone())
            .aria_expanded(self.open)
            .when_some(self.description, |this, description| {
                this.aria_description(description)
            })
            .flex_none()
            .h(rems_from_px(22_f32))
            .gap(px(4.))
            .px(px(10.))
            .rounded(px(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(tokens::FS_SMALL)
            .font_weight(FontWeight::MEDIUM)
            .map(|this| {
                if self.open {
                    this.bg(tokens::bg_field(cx)).text_color(text)
                } else {
                    this.text_color(muted)
                        .hover(move |style| style.bg(hover).text_color(text))
                }
            })
            .when(self.disabled, |this| this.opacity(0.4).aria_disabled(true))
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .tab_index(self.tab_index)
                    .focus_ring_inset(cx)
                    .capture_key_down(ignore_held_key)
                    .on_a11y_action(Action::Expand, move |_, window, cx| show.show(window, cx))
                    .on_a11y_action(Action::Collapse, move |_, _, cx| hide.hide(cx))
                    .when_some(self.on_click, |this, on_click| this.on_click(on_click))
            })
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| tooltip(window, cx))
            })
            .child(self.value)
            .child(
                Icon::new(self.icon)
                    .size(IconSize::XSmall)
                    .color(if self.open {
                        Color::Default
                    } else {
                        Color::Muted
                    }),
            )
    }
}

/// The file switch of a sub-page, laid out as the one above a page: the first file, the chosen
/// or next one, and "+N" for the rest. Only the files that every open sub-page allows, and
/// always the current one.
pub(crate) fn sub_page_switch(
    settings_window: &SettingsWindow,
    window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> impl IntoElement {
    let allowed = settings_window
        .sub_page_stack
        .iter()
        .fold(USER | PROJECT | SERVER, |mask, sub_page| {
            mask & sub_page.link.files
        });
    let mut shown: Vec<usize> = settings_window
        .files
        .iter()
        .enumerate()
        .filter(|(_, (file, _))| {
            allowed.contains(file.mask()) || *file == settings_window.current_file
        })
        .map(|(ix, _)| ix)
        .collect();
    let mut rest = shown.split_off(shown.len().min(1));
    if !rest.is_empty() {
        let chosen = rest
            .iter()
            .position(|&ix| settings_window.files[ix].0 == settings_window.current_file)
            .unwrap_or(0);
        shown.push(rest.remove(chosen));
    }

    let name = |ix: usize| {
        let (file, _) = &settings_window.files[ix];
        settings_window.display_name(file).unwrap_or_default()
    };
    let segments: Vec<Segment> = shown
        .into_iter()
        .map(|ix| {
            let (file, focus_handle) = &settings_window.files[ix];
            Segment::new(ix, name(ix))
                .toggle_state(*file == settings_window.current_file)
                .track_focus(focus_handle)
                .on_click(cx.listener({
                    let focus_handle = focus_handle.clone();
                    move |this, _: &ClickEvent, window, cx| {
                        this.change_file_in_sub_page(ix, window, cx);
                        focus_handle.focus(window, cx);
                    }
                }))
        })
        .collect();

    let more = (!rest.is_empty()).then(|| {
        let entries: Vec<(SettingsUiFile, String)> = rest
            .into_iter()
            .map(|ix| (settings_window.files[ix].0.clone(), name(ix)))
            .collect();
        let count = format!("+{}", entries.len());
        let this = cx.entity();
        let menu = ContextMenu::build(window, cx, move |mut menu, _, _| {
            for (file, name) in entries {
                let this = this.clone();
                menu = menu.entry(name, None, move |window, cx| {
                    this.update(cx, |this, cx| {
                        // The list may have been rebuilt since the menu opened.
                        let Some(ix) = this.files.iter().position(|(other, _)| *other == file)
                        else {
                            return;
                        };
                        let focus_handle = this.files[ix].1.clone();
                        this.change_file_in_sub_page(ix, window, cx);
                        focus_handle.focus(window, cx);
                    });
                });
            }
            menu
        });
        DropdownMenu::new("more-sub-page-files", count, menu)
            .style(ui::DropdownStyle::Subtle)
            .trigger_tooltip(Tooltip::text("View Other Projects"))
    });

    file_trough(h_flex(), cx)
        .id("settings-ui-sub-page-files")
        .role(Role::Group)
        .aria_label("Settings File")
        .children(segments)
        .children(more)
}

/// The heading of a sub-page, such as "Languages & Tools \u{203a} PHP".
pub(crate) fn sub_page_title(settings_window: &SettingsWindow) -> Option<impl IntoElement> {
    if settings_window.sub_page_stack.is_empty() {
        return None;
    }
    let mut title = settings_window.current_page().title.to_string();
    for sub_page in &settings_window.sub_page_stack {
        title.push_str(" \u{203a} ");
        title.push_str(&sub_page.link.title);
    }
    Some(page_title(title))
}

#[cfg(test)]
pub(super) mod tests {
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
    pub(super) fn header<'a>(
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

    pub(super) fn tree(cx: &mut VisualTestContext) -> serde_json::Value {
        cx.simulate_accessibility_activation();
        let json = cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        serde_json::from_str(&json.expect("an accessibility tree")).expect("valid JSON")
    }

    pub(super) fn toggled<'a>(node: &'a serde_json::Value, label: &str) -> Option<&'a str> {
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

    pub(super) fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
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

#[cfg(test)]
mod switch_tests {
    use super::tests::*;
    use super::*;
    use crate::{SettingsUiFile, SettingsWindow};
    use gpui::{Context, Entity, Modifiers, TestAppContext, VisualTestContext};
    use project::WorktreeId;
    use settings::SettingsStore;
    use util::rel_path::RelPath;

    fn menu_shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        shown(cx, selector)
    }

    fn press(cx: &mut VisualTestContext, is_held: bool) {
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held,
            prefer_character_input: false,
        });
        cx.run_until_parked();
    }

    fn release(cx: &mut VisualTestContext) {
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn test_the_rest_is_a_segment(cx: &mut TestAppContext) {
        let (_, cx) = header(cx, &["shop", "blog"]);
        cx.update(|window, cx| {
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"ui_font_size": 16}"#, cx);
            });
            window.refresh();
        });
        cx.run_until_parked();
        let more = cx.debug_bounds("zenith-settings-more-files").expect("+1");
        let trough = cx.debug_bounds("zenith-settings-files").unwrap();
        assert_eq!(more.size.height, px(22.));
        assert_eq!(trough.right() - more.right(), px(2.));
    }

    #[gpui::test]
    fn test_the_rest_opens_on_release(cx: &mut TestAppContext) {
        let (settings_window, cx) = header(cx, &["shop", "blog"]);
        let shop = settings_window.read_with(cx, |view, _| view.files[1].1.clone());
        cx.update(|window, cx| {
            cx.bind_keys([gpui::KeyBinding::new("enter", menu::Confirm, None)]);
            window.activate_window();
            shop.focus(window, cx);
            window.focus_next(cx);
        });
        cx.run_until_parked();
        press(cx, false);
        press(cx, true);
        assert!(!menu_shows(cx, "MENU_ITEM-blog"), "not before the release");
        release(cx);
        assert!(menu_shows(cx, "MENU_ITEM-blog"), "the menu");
        for _ in 0..2 {
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
        press(cx, false);
        for _ in 0..3 {
            press(cx, true);
        }
        release(cx);
        assert!(!menu_shows(cx, "MENU_ITEM-blog"), "closed");
        settings_window.read_with(cx, |view, _| {
            assert!(view.current_file == view.files[2].0);
        });
    }

    struct SubPageView(Entity<SettingsWindow>);

    impl Render for SubPageView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |settings_window, cx| {
                settings_window.render_page(window, cx).into_any_element()
            })
        }
    }

    /// The Skills sub-page of an "AI" page that allows `allowed`, with one file per folder.
    fn sub_page<'a>(
        cx: &'a mut TestAppContext,
        allowed: crate::FileMask,
        folders: &[&str],
    ) -> (Entity<SettingsWindow>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            crate::test::register_settings(cx);
            workspace::AppState::set_global(workspace::AppState::test(cx), cx);
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"ui_font_size": 16}"#, cx);
            });
        });
        let (view, cx) = cx.add_window_view(|window, cx| {
            SubPageView(cx.new(|cx| {
                let mut settings_window = SettingsWindow::test(window, cx);
                let link = crate::SubPageLink {
                    title: "Skills".into(),
                    r#type: Default::default(),
                    description: None,
                    search_aliases: &[],
                    json_path: Some(zed_actions::AGENT_SKILLS_SETTINGS_PATH),
                    in_json: false,
                    files: allowed,
                    render: |_, _, _, _| div().into_any_element(),
                };
                let items = vec![
                    crate::SettingsPageItem::SectionHeader("Skills"),
                    crate::SettingsPageItem::SubPageLink(link.clone()),
                ];
                settings_window.pages = vec![crate::SettingsPage {
                    title: "AI",
                    items: items.into_boxed_slice(),
                }];
                settings_window.build_filter_table();
                settings_window.build_navbar(cx);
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
                    .sub_page_stack
                    .push(crate::SubPage::new(link, "Skills".into()));
                settings_window
            }))
        });
        cx.run_until_parked();
        (view.read_with(cx, |view, _| view.0.clone()), cx)
    }

    fn level(node: &serde_json::Value, label: &str) -> Option<u64> {
        match node {
            serde_json::Value::Object(map) => {
                if map.get("label").and_then(|l| l.as_str()) == Some(label) {
                    return map.get("level").and_then(|level| level.as_u64());
                }
                map.values().find_map(|value| level(value, label))
            }
            serde_json::Value::Array(values) => values.iter().find_map(|value| level(value, label)),
            _ => None,
        }
    }

    fn assert_open(
        cx: &mut VisualTestContext,
        settings_window: &Entity<SettingsWindow>,
        ix: usize,
    ) {
        settings_window.read_with(cx, |view, _| {
            assert_eq!(view.sub_page_stack.len(), 1, "the sub-page stays open");
            assert!(view.current_file == view.files[ix].0, "file {ix}");
        });
    }

    #[gpui::test]
    fn test_a_sub_page_has_the_switch_and_its_title(cx: &mut TestAppContext) {
        let (settings_window, cx) = sub_page(cx, crate::USER | crate::PROJECT, &["shop"]);
        assert!(shown(cx, "zenith-settings-file-User"));
        let shop = cx.debug_bounds("zenith-settings-file-shop").expect("shop");
        let trough = cx.debug_bounds("zenith-settings-files").unwrap();
        let title = cx
            .debug_bounds("zenith-settings-page-title")
            .expect("title");
        assert_eq!(title.top() - trough.bottom(), px(16.));
        let tree = tree(cx);
        assert_eq!(level(&tree, "AI \u{203a} Skills"), Some(1), "{tree:#}");

        cx.simulate_click(shop.center(), Modifiers::none());
        cx.run_until_parked();
        assert_open(cx, &settings_window, 1);
        assert!(menu_shows(cx, "zenith-settings-page-title"));
    }

    #[gpui::test]
    fn test_a_user_only_sub_page_offers_only_the_user_file(cx: &mut TestAppContext) {
        let (_, cx) = sub_page(cx, crate::USER, &["shop"]);
        assert!(shown(cx, "zenith-settings-file-User"));
        assert!(!shown(cx, "zenith-settings-file-shop"));
        assert!(!shown(cx, "zenith-settings-more-files"));
    }

    /// A search or a link can open a user-only sub-page while a project file is current.
    #[gpui::test]
    fn test_the_current_file_is_always_a_segment(cx: &mut TestAppContext) {
        let (settings_window, cx) = sub_page(cx, crate::USER, &["shop", "blog"]);
        cx.update(|window, cx| {
            settings_window.update(cx, |view, cx| {
                view.current_file = view.files[2].0.clone();
                cx.notify();
            });
            window.refresh();
        });
        cx.run_until_parked();
        let tree = tree(cx);
        assert_eq!(toggled(&tree, "blog"), Some("True"), "{tree:#}");
        assert_eq!(toggled(&tree, "User"), Some("False"), "{tree:#}");
        assert!(!shown(cx, "zenith-settings-more-files"));
    }

    /// Opens "+3", removes the file at `removed` under the menu and clicks "docs". Returns
    /// whether the current file is then the docs file, and whether it is the user file.
    fn choose_docs_after_removing(cx: &mut TestAppContext, removed: usize) -> (bool, bool) {
        let folders = ["shop", "blog", "docs", "logs"];
        let (settings_window, cx) = sub_page(cx, crate::USER | crate::PROJECT, &folders);
        let docs = settings_window.read_with(cx, |view, _| view.files[3].0.clone());
        let more = cx.debug_bounds("zenith-settings-more-files").expect("+3");
        cx.simulate_click(more.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(menu_shows(cx, "MENU_ITEM-docs"));
        settings_window.update(cx, |view, cx| {
            view.files.remove(removed);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(menu_shows(cx, "MENU_ITEM-docs"), "still open");
        let entry = cx.debug_bounds("MENU_ITEM-docs").unwrap();
        cx.simulate_click(entry.center(), Modifiers::none());
        cx.run_until_parked();
        settings_window.read_with(cx, |view, _| {
            (
                view.current_file == docs,
                view.current_file == SettingsUiFile::User,
            )
        })
    }

    #[gpui::test]
    fn test_a_folder_in_the_menu_stays_that_folder(cx: &mut TestAppContext) {
        assert_eq!(choose_docs_after_removing(cx, 2), (true, false));
    }

    #[gpui::test]
    fn test_a_folder_that_is_gone_is_not_replaced(cx: &mut TestAppContext) {
        assert_eq!(choose_docs_after_removing(cx, 3), (false, true));
    }

    #[gpui::test]
    fn test_a_sub_page_keeps_more_folders_behind_the_count(cx: &mut TestAppContext) {
        let folders = ["shop", "blog", "docs"];
        let (settings_window, cx) = sub_page(cx, crate::USER | crate::PROJECT, &folders);
        assert!(shown(cx, "zenith-settings-file-shop"));
        assert!(!shown(cx, "zenith-settings-file-blog"));
        let more = cx.debug_bounds("zenith-settings-more-files").expect("+2");
        cx.simulate_click(more.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(menu_shows(cx, "MENU_ITEM-docs"));
        let docs = cx.debug_bounds("MENU_ITEM-docs").unwrap();
        cx.simulate_click(docs.center(), Modifiers::none());
        cx.run_until_parked();
        assert_open(cx, &settings_window, 3);
        assert!(menu_shows(cx, "zenith-settings-file-docs"));
        assert!(!shown(cx, "zenith-settings-file-shop"));
    }
}
