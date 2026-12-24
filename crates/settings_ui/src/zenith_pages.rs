//! Zenith's own rows in the settings window. Each section is one function that `page_data.rs`
//! lists in a single line, so upstream's file stays untouched apart from that line.

use crate::{
    SettingField, SettingItem, SettingsPageItem, SettingsUiFile, SettingsWindow, USER,
    render_settings_item_link,
};
use gpui::{AnyElement, App, Context, Div, FontWeight, Stateful, transparent_black};
use ui::{Tooltip, prelude::*};
use zenith_ui::{Badge, Tone, tokens};

/// The badges the board draws after a row's title, in order: "Modified" when the value differs
/// from the default, "Project" when that value lives in the project file, "Using user value"
/// when a project row shows the user file's value.
pub(crate) fn row_badges(
    modified: bool,
    in_project: bool,
    modified_in: Option<&str>,
) -> Vec<(&'static str, Tone)> {
    let mut badges = Vec::new();
    if modified {
        badges.push(("Modified", Tone::Info));
        if in_project {
            badges.push(("Project", Tone::Warn));
        }
    }
    if modified_in == Some("User") {
        badges.push(("Using user value", Tone::Neutral));
    }
    badges
}

/// The board's setting row (v3 board 16): bold title with badges, description, the JSON key in
/// mono, the control, then the reset arrow; a 2 px accent border on the left when modified.
/// `render_settings_item_layout` calls this with its own arguments.
pub(crate) fn item_layout(
    settings_window: &SettingsWindow,
    title: &'static str,
    description: &'static str,
    control: AnyElement,
    reset_fn: Option<Box<dyn Fn(&mut Window, &mut App)>>,
    modified_in: Option<String>,
    json_path: Option<&'static str>,
    sub_field: bool,
    cx: &mut Context<'_, SettingsWindow>,
) -> Stateful<Div> {
    let modified = reset_fn.is_some();
    let in_project = matches!(settings_window.current_file, SettingsUiFile::Project(_));
    let badges = row_badges(modified, in_project, modified_in.as_deref());
    let accent = cx.theme().colors().text_accent;
    // Upstream's muted "Modified in X" text stays for every file the badges do not name.
    let modified_in = modified_in.filter(|file| file != "User");
    let show_key = json_path.filter(|_| !sub_field);

    // Note: the row itself is intentionally not exposed as a labeled group.
    // Each control names and describes itself (via the setting title and
    // description), so adding a group with the same label here would make
    // screen readers announce the setting name twice.
    h_flex()
        .id(title)
        .min_w_0()
        .gap(px(16.))
        .justify_between()
        .when(!sub_field, |this| {
            this.min_h(px(56.))
                .pl(px(22.))
                .border_l_2()
                .border_color(if modified {
                    accent
                } else {
                    transparent_black()
                })
        })
        .child(
            v_flex()
                .relative()
                .w_full()
                .max_w_2_3()
                .min_w_0()
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            Label::new(SharedString::new_static(title))
                                .size(LabelSize::Custom(tokens::FS_BASE))
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .children(badges.into_iter().map(|(label, tone)| {
                            div()
                                .debug_selector(move || format!("zenith-settings-badge-{label}"))
                                .child(Badge::new(label, tone))
                        }))
                        .when_some(modified_in, |this, modified_in| {
                            this.child(
                                Label::new(format!("\u{2014}  Modified in {modified_in}"))
                                    .color(Color::Muted)
                                    .size(LabelSize::Small),
                            )
                        }),
                )
                .child(
                    Label::new(SharedString::new_static(description))
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .render_code_spans(),
                )
                .when_some(show_key, |this, key| {
                    this.child(
                        Label::new(key)
                            .buffer_font(cx)
                            .size(LabelSize::Custom(tokens::FS_PILL))
                            .color(tokens::SETTINGS_KEY_COLOR),
                    )
                }),
        )
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(control)
                .when(!sub_field, |this| {
                    // The 24 px slot stays when there is no reset, so controls line up.
                    this.child(
                        h_flex()
                            .debug_selector(|| "zenith-settings-reset".into())
                            .w(px(24.))
                            .flex_none()
                            .justify_center()
                            .when_some(reset_fn, |this, reset_to_default| {
                                this.child(
                                    IconButton::new("reset-to-default-btn", IconName::Undo)
                                        .icon_color(Color::Muted)
                                        .icon_size(IconSize::Small)
                                        .tab_index(0_isize)
                                        .aria_label(format!("Reset {title} to default"))
                                        .tooltip(Tooltip::text("Reset to Default"))
                                        .on_click(move |_, window, cx| {
                                            reset_to_default(window, cx);
                                        }),
                                )
                            }),
                    )
                }),
        )
        .when(settings_window.sub_page_stack.is_empty(), |this| {
            this.child(render_settings_item_link(
                description,
                json_path,
                sub_field,
                settings_window,
                cx,
            ))
        })
}

/// Window & Layout: the tool window rails' name labels (`zenith.rails.labels`).
pub(crate) fn rails_section() -> [SettingsPageItem; 2] {
    [
        SettingsPageItem::SectionHeader("Tool Window Rails"),
        SettingsPageItem::SettingItem(SettingItem {
            title: "Show names under tool window icons",
            description: "Show each tool window's name under its icon in the rails down the sides of the window. Off by default: icons only, with the name in the tooltip.",
            field: Box::new(SettingField {
                organization_override: None,
                json_path: Some("zenith.rails.labels"),
                pick: |settings_content| {
                    settings_content
                        .zenith
                        .as_ref()?
                        .rails
                        .as_ref()?
                        .labels
                        .as_ref()
                },
                write: |settings_content, value, _| {
                    settings_content
                        .zenith
                        .get_or_insert_default()
                        .rails
                        .get_or_insert_default()
                        .labels = value;
                },
            }),
            metadata: None,
            files: USER,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{render_settings_item, test::register_settings};
    use gpui::{Entity, FocusHandle, Render, TestAppContext, VisualTestContext, point, px, size};
    use project::WorktreeId;
    use settings::{LocalSettingsKind, LocalSettingsPath, SettingsStore};
    use std::{cell::Cell, rc::Rc};
    use util::rel_path::RelPath;
    use workspace::AppState;

    fn labels_item() -> SettingItem {
        match rails_section().into_iter().nth(1) {
            Some(SettingsPageItem::SettingItem(item)) => item,
            _ => panic!("the second row is the setting"),
        }
    }

    /// The row reads the shipped default (off) and writes `zenith.rails.labels`.
    #[gpui::test]
    fn test_rail_labels_row_is_off_by_default_and_writes_its_key(cx: &mut gpui::TestAppContext) {
        let item = labels_item();
        assert_eq!(item.title, "Show names under tool window icons");
        assert_eq!(item.files, USER, "a user-file-only row");
        let field = item.field.as_any().downcast_ref::<SettingField<bool>>();
        let field = field.expect("a bool field");
        assert_eq!(field.json_path, Some("zenith.rails.labels"));
        cx.update(|cx| {
            let store = SettingsStore::new(cx, &settings::default_settings());
            assert_eq!((field.pick)(store.raw_default_settings()), Some(&false));
            let mut content = settings::SettingsContent::default();
            (field.write)(&mut content, Some(true), cx);
            assert_eq!((field.pick)(&content), Some(&true));
        });
    }

    /// A row on a field that project files may set (`hard_tabs`, default off).
    fn hard_tabs_item() -> SettingItem {
        SettingItem {
            title: "Hard Tabs",
            description: "Use tabs, not spaces.",
            field: Box::new(SettingField {
                organization_override: None,
                json_path: Some("hard_tabs"),
                pick: |c| c.project.all_languages.defaults.hard_tabs.as_ref(),
                write: |c, v, _| c.project.all_languages.defaults.hard_tabs = v,
            }),
            metadata: None,
            files: USER,
        }
    }

    struct RowView(Entity<SettingsWindow>);

    impl Render for RowView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |settings_window, cx| {
                let file = settings_window.current_file.clone();
                let control = div()
                    .id("probe-control")
                    .debug_selector(|| "zenith-test-control".into())
                    .w(px(60.))
                    .h(px(20.))
                    .into_any_element();
                render_settings_item(settings_window, &hard_tabs_item(), file, control, false, cx)
            })
        }
    }

    fn init(cx: &mut App) {
        register_settings(cx);
        AppState::set_global(AppState::test(cx), cx);
    }

    fn worktree_file() -> SettingsUiFile {
        SettingsUiFile::Project((WorktreeId::from_usize(1), RelPath::empty_arc()))
    }

    /// Opens a settings window on the user file, or the project file when `project` is set,
    /// and draws one `hard_tabs` row.
    fn draw_row<'a>(
        cx: &'a mut TestAppContext,
        user: &str,
        project: Option<&str>,
        on_project: bool,
    ) -> (&'a mut VisualTestContext, Entity<RowView>) {
        cx.update(|cx| {
            init(cx);
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(user, cx);
                if let Some(project) = project {
                    store
                        .set_local_settings(
                            WorktreeId::from_usize(1),
                            LocalSettingsPath::InWorktree(RelPath::empty_arc()),
                            LocalSettingsKind::Settings,
                            Some(project),
                            cx,
                        )
                        .expect("valid project settings");
                }
            });
        });
        let (settings_window, cx) = cx.add_window_view(|window, cx| {
            let mut settings_window = SettingsWindow::test(window, cx);
            if on_project {
                settings_window.current_file = worktree_file();
            }
            settings_window
        });
        let view = cx.new(|_| RowView(settings_window));
        draw(cx, &view);
        (cx, view)
    }

    fn draw(cx: &mut VisualTestContext, view: &Entity<RowView>) {
        cx.draw(point(px(0.), px(0.)), size(px(900.), px(200.)), |_, _| {
            view.clone().into_any_element()
        });
    }

    fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    #[test]
    fn test_row_badges_by_state() {
        assert_eq!(
            row_badges(true, false, None),
            vec![("Modified", Tone::Info)]
        );
        assert_eq!(
            row_badges(true, true, None),
            vec![("Modified", Tone::Info), ("Project", Tone::Warn)]
        );
        assert_eq!(
            row_badges(false, false, Some("User")),
            vec![("Using user value", Tone::Neutral)]
        );
        assert_eq!(row_badges(false, false, Some("larkspur-shop")), vec![]);
        assert_eq!(row_badges(false, true, None), vec![]);
    }

    /// Modified: the badge, and the reset slot sits after (right of) the control.
    #[gpui::test]
    fn test_modified_row_shows_badge_and_reset_after_control(cx: &mut TestAppContext) {
        let (cx, _view) = draw_row(cx, r#"{"hard_tabs": true}"#, None, false);
        assert!(has(cx, "zenith-settings-badge-Modified"));
        assert!(!has(cx, "zenith-settings-badge-Project"));
        let control = cx.debug_bounds("zenith-test-control").unwrap();
        let reset = cx.debug_bounds("zenith-settings-reset").unwrap();
        assert!(
            reset.left() >= control.right(),
            "reset {reset:?} must come after the control {control:?}"
        );
    }

    #[gpui::test]
    fn test_unmodified_row_has_no_badge(cx: &mut TestAppContext) {
        let (cx, _view) = draw_row(cx, "{}", None, false);
        for badge in [
            "zenith-settings-badge-Modified",
            "zenith-settings-badge-Project",
            "zenith-settings-badge-Using user value",
        ] {
            assert!(!has(cx, badge), "unexpected {badge}");
        }
    }

    /// A value set in the project file: "Modified" and "Project".
    #[gpui::test]
    fn test_project_row_shows_project_badge(cx: &mut TestAppContext) {
        let (cx, _view) = draw_row(cx, "{}", Some(r#"{"hard_tabs": true}"#), true);
        assert!(has(cx, "zenith-settings-badge-Modified"));
        assert!(has(cx, "zenith-settings-badge-Project"));
    }

    /// A project row whose value comes from the user file says so, with no "Modified".
    #[gpui::test]
    fn test_project_row_using_user_value(cx: &mut TestAppContext) {
        let (cx, _view) = draw_row(cx, r#"{"hard_tabs": true}"#, Some("{}"), true);
        assert!(has(cx, "zenith-settings-badge-Using user value"));
        assert!(!has(cx, "zenith-settings-badge-Modified"));
        assert!(!has(cx, "zenith-settings-badge-Project"));
    }

    /// Putting the value back to the default (what the reset arrow does) removes the badge.
    #[gpui::test]
    fn test_reset_clears_the_badge(cx: &mut TestAppContext) {
        let (cx, view) = draw_row(cx, r#"{"hard_tabs": true}"#, None, false);
        assert!(has(cx, "zenith-settings-badge-Modified"));
        cx.update(|_, cx| {
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings("{}", cx);
            });
        });
        draw(cx, &view);
        assert!(!has(cx, "zenith-settings-badge-Modified"));
    }

    /// The accent border marks modified rows only (board: 2 px, accent; else transparent).
    #[gpui::test]
    fn test_accent_left_border_only_when_modified(cx: &mut TestAppContext) {
        let (cx, view) = draw_row(cx, r#"{"hard_tabs": true}"#, None, false);
        let accent = cx.update(|_, cx| cx.theme().colors().text_accent);
        let settings_window = view.read_with(cx, |view, _| view.0.clone());
        for (modified, expect) in [(true, accent), (false, transparent_black())] {
            let mut row = settings_window.update(cx, |settings_window, cx| {
                let reset: Option<Box<dyn Fn(&mut Window, &mut App)>> =
                    modified.then(|| Box::new(|_: &mut Window, _: &mut App| {}) as _);
                item_layout(
                    settings_window,
                    "Hard Tabs",
                    "Use tabs.",
                    div().into_any_element(),
                    reset,
                    None,
                    Some("hard_tabs"),
                    false,
                    cx,
                )
            });
            let style = row.style();
            assert_eq!(style.border_color, Some(expect), "modified = {modified}");
            assert_eq!(
                style.border_widths.left,
                Some(px(2.).into()),
                "modified = {modified}"
            );
        }
    }

    struct TabView {
        window: Entity<SettingsWindow>,
        control: FocusHandle,
        reset_clicks: Rc<Cell<usize>>,
    }

    impl Render for TabView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.reset_clicks.clone();
            let control = div()
                .id("probe-control")
                .track_focus(&self.control)
                .w(px(60.))
                .h(px(20.))
                .into_any_element();
            self.window.update(cx, |settings_window, cx| {
                item_layout(
                    settings_window,
                    "Hard Tabs",
                    "Use tabs.",
                    control,
                    Some(Box::new(move |_, _| clicks.set(clicks.get() + 1))),
                    None,
                    Some("hard_tabs"),
                    false,
                    cx,
                )
            })
        }
    }

    /// Tab from the control lands on the reset arrow, and Enter there resets.
    #[gpui::test]
    fn test_reset_arrow_is_a_tab_stop(cx: &mut TestAppContext) {
        cx.update(init);
        let clicks = Rc::new(Cell::new(0));
        let (view, cx) = cx.add_window_view(|window, cx| TabView {
            window: cx.new(|cx| SettingsWindow::test(window, cx)),
            control: cx.focus_handle().tab_index(0).tab_stop(true),
            reset_clicks: clicks.clone(),
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let control = view.read_with(cx, |view, _| view.control.clone());
        cx.update(|window, cx| {
            control.focus(window, cx);
            window.focus_next(cx);
        });
        cx.run_until_parked();
        let focused = cx.update(|window, cx| window.focused(cx));
        assert!(
            focused.is_some_and(|focused| focused != control),
            "Tab must move focus from the control to the reset arrow"
        );
        // A click needs the key-up of the same key (see gpui `div.rs` keyboard activation).
        let enter = gpui::Keystroke::parse("enter").unwrap();
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: enter.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui::KeyUpEvent { keystroke: enter });
        assert_eq!(clicks.get(), 1);
    }

    /// The app, its CLI and its palette commands are all called "Zenith" on screen.
    #[test]
    fn test_settings_text_never_says_zed() {
        let source = include_str!("page_data.rs");
        let bad: Vec<&str> = source
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("title: \"") || line.starts_with("description: \""))
            .filter(|line| {
                line.replace("Zed Agent", "")
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word == "zed")
            })
            .collect();
        assert!(bad.is_empty(), "settings text names zed: {bad:#?}");
    }
}
