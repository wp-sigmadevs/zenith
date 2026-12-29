//! Zenith's own rows in the settings window. Each section is one function that `page_data.rs`
//! lists in a single line, so upstream's file stays untouched apart from that line.

mod header;
mod nav;
mod row;
pub(crate) mod select;

pub(crate) use header::{Segment, file_trough, page_frame, sub_page_switch, sub_page_title};
pub(crate) use nav::{NavRow, nav_footer, nav_frame, search_box};
pub(crate) use row::{page_title, section_label};
pub(crate) use select::{DropdownMenu, picker_trigger};

use crate::{
    ActionLink, SettingField, SettingItem, SettingsFieldMetadata, SettingsPageItem, SettingsUiFile,
    SettingsWindow, USER, render_settings_item_link,
};
use gpui::{AnyElement, App, Context, Div, KeyDownEvent, Stateful, transparent_black};
use std::sync::Arc;
use ui::{Tooltip, prelude::*};
use zenith_ui::Tone;

use row::SettingRow;

/// For `capture_key_down`. An Enter or Space still held after it chose a menu entry must not
/// press the control that gets the focus back. Remove once gpui has zed-industries/gpui#759.
pub(crate) fn ignore_held_key(event: &KeyDownEvent, window: &mut Window, _: &mut App) {
    if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
        window.prevent_default();
    }
}

/// The id of a row on the page. It names the settings file, so that no field keeps state, or a
/// callback that writes, from the file shown before.
pub(crate) fn row_id(settings_window: &SettingsWindow, index: usize) -> gpui::ElementId {
    let file = &settings_window.current_file;
    SharedString::from(format!("settings-page-item-{index}-{file:?}")).into()
}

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

/// The boards' setting row (81 to 96): [`SettingRow`] with a 2 px accent bar on the left when
/// modified and the copy-link button.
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
    let show_key = json_path.filter(|_| !sub_field).map(shown_key);

    // Note: the row itself is intentionally not exposed as a labeled group.
    // Each control names and describes itself (via the setting title and
    // description), so adding a group with the same label here would make
    // screen readers announce the setting name twice.
    // The 24 px slot stays when there is no reset, so controls line up. A sub row has 16 px
    // more padding on the right (`p_4` in settings_ui.rs), so its slot reaches into that.
    let reset_slot = h_flex()
        .debug_selector(|| "zenith-settings-reset".into())
        .w(px(24.))
        .when(sub_field, |this| this.mr_neg_4())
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
        })
        .into_any_element();
    h_flex()
        .id(title)
        .when(!sub_field, |this| {
            this.debug_selector(|| "zenith-settings-row".into())
        })
        .min_w_0()
        .when(!sub_field, |this| {
            // The bar stands in the gutter, so titles line up with the section headers.
            this.ml(px(-14.))
                .pl(px(12.))
                .border_l_2()
                .border_color(if modified {
                    accent
                } else {
                    transparent_black()
                })
        })
        .child(SettingRow {
            title,
            description,
            badges,
            modified_in,
            key: show_key,
            control,
            reset_slot,
        })
        .when(settings_window.sub_page_stack.is_empty(), |this| {
            let link =
                render_settings_item_link(description, json_path, sub_field, settings_window, cx);
            if sub_field {
                this.child(link)
            } else {
                // Level with the title, left of the accent bar.
                this.child(div().absolute().top(px(-9.)).left(px(2.)).child(link))
            }
        })
}

/// The key as it stands in settings.json: upstream ends the path of a row with sub rows in `$`.
fn shown_key(json_path: &'static str) -> &'static str {
    json_path.trim_end_matches('$')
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

const CLEAR_SAVED_TEXT: &str = "Clear saved terminal text";

/// Terminal: the old text of each tab after a restart (mockup 36b, card 4).
pub(crate) fn terminal_section() -> [SettingsPageItem; 3] {
    [
        SettingsPageItem::SectionHeader("Restore"),
        SettingsPageItem::SettingItem(SettingItem {
            title: "Restore terminal text",
            description: "Shows the last 1,000 lines of each terminal tab after a restart. The text is saved on this computer, in a file that only your account can read. It can contain passwords or keys that were shown in the terminal.",
            field: Box::new(SettingField {
                organization_override: None,
                json_path: Some("zenith.terminal.restore_text"),
                pick: |settings_content| {
                    settings_content
                        .zenith
                        .as_ref()?
                        .terminal
                        .as_ref()?
                        .restore_text
                        .as_ref()
                },
                write: |settings_content, value, _| {
                    settings_content
                        .zenith
                        .get_or_insert_default()
                        .terminal
                        .get_or_insert_default()
                        .restore_text = value;
                },
            }),
            metadata: Some(Box::new(SettingsFieldMetadata {
                unset_shows: Some(true),
                ..Default::default()
            })),
            files: USER,
        }),
        SettingsPageItem::ActionLink(ActionLink {
            title: CLEAR_SAVED_TEXT.into(),
            description: Some("Deletes the saved text of all projects.".into()),
            button_text: "Clear".into(),
            on_click: Arc::new(|_, _, cx| {
                cx.dispatch_action(&zed_actions::zenith_terminal::ClearSavedText)
            }),
            files: USER,
        }),
    ]
}

/// The arrow on an action row's button says that it opens another place; "Clear" acts here.
pub(crate) fn opens_elsewhere(action: &ActionLink) -> bool {
    action.title != CLEAR_SAVED_TEXT
}

/// General: Zenith's own updater (`zenith.updates`), in place of upstream's `auto_update` row.
pub(crate) fn updates_section() -> [SettingsPageItem; 3] {
    updates_section_for(zenith_about::ZENITH_VERSION)
}

/// `beta` has no default: unset means "betas while running a pre-release", so the switch takes
/// that answer for the running `version`. A click writes an explicit value; reset unsets it.
fn updates_section_for(version: &str) -> [SettingsPageItem; 3] {
    [
        SettingsPageItem::SectionHeader("Software Update"),
        SettingsPageItem::SettingItem(SettingItem {
            title: "Automatic Updates",
            description: "Check for new versions in the background. Nothing installs until you click.",
            field: Box::new(SettingField {
                organization_override: None,
                json_path: Some("zenith.updates.check_automatically"),
                pick: |settings_content| {
                    settings_content
                        .zenith
                        .as_ref()?
                        .updates
                        .as_ref()?
                        .check_automatically
                        .as_ref()
                },
                write: |settings_content, value, _| {
                    settings_content
                        .zenith
                        .get_or_insert_default()
                        .updates
                        .get_or_insert_default()
                        .check_automatically = value;
                },
            }),
            metadata: None,
            files: USER,
        }),
        SettingsPageItem::SettingItem(SettingItem {
            title: "Beta Updates",
            description: "Offer beta versions as well as stable ones. When you have not chosen, betas are offered only if this build is a pre-release.",
            field: Box::new(SettingField {
                organization_override: None,
                json_path: Some("zenith.updates.beta"),
                pick: |settings_content| {
                    settings_content
                        .zenith
                        .as_ref()?
                        .updates
                        .as_ref()?
                        .beta
                        .as_ref()
                },
                write: |settings_content, value, _| {
                    settings_content
                        .zenith
                        .get_or_insert_default()
                        .updates
                        .get_or_insert_default()
                        .beta = value;
                },
            }),
            metadata: Some(Box::new(SettingsFieldMetadata {
                unset_shows: Some(zenith_about::offers_betas_by_default(version)),
                ..Default::default()
            })),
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
    use std::{cell::Cell, rc::Rc, sync::Arc};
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

    /// One entry of a settings page, with a line under it to measure the space below.
    struct MeasuredItemView {
        window: Entity<SettingsWindow>,
        item: SettingsPageItem,
        last_in_section: bool,
    }

    impl Render for MeasuredItemView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (item, last) = (&self.item, self.last_in_section);
            let row = self.window.update(cx, |settings_window, cx| {
                item.render(settings_window, 0, false, last, window, cx)
            });
            v_flex()
                .size_full()
                .child(div().flex_none().child(row))
                .child(div().debug_selector(|| "probe-end".into()).h(px(1.)))
        }
    }

    /// The accent bar is the row's left border. The larger space under a section's last row
    /// stands outside the row, and a row with fields under it has none.
    #[gpui::test]
    fn test_accent_bar_ends_with_the_row(cx: &mut TestAppContext) {
        cx.update(|cx| {
            init(cx);
            crate::init_renderers(cx);
            <dyn fs::Fs>::set_global(fs::FakeFs::new(cx.background_executor().clone()), cx);
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"hard_tabs": true}"#, cx);
            });
        });
        let (view, cx) = cx.add_window_view(|window, cx| MeasuredItemView {
            window: cx.new(|cx| SettingsWindow::test(window, cx)),
            item: SettingsPageItem::SettingItem(hard_tabs_item()),
            last_in_section: false,
        });
        cx.simulate_resize(size(px(900.), px(600.)));
        let mut measure = |last: bool, item: Option<SettingsPageItem>| {
            view.update(cx, |view, cx| {
                view.last_in_section = last;
                view.item = item.unwrap_or(SettingsPageItem::SettingItem(hard_tabs_item()));
                cx.notify();
            });
            cx.run_until_parked();
            let row = cx.debug_bounds("zenith-settings-row").unwrap();
            let end = cx.debug_bounds("probe-end").unwrap();
            (row.size.height, end.top() - row.bottom())
        };
        let (height, below) = measure(false, None);
        assert_eq!(below, px(0.));
        assert_eq!(measure(true, None), (height, px(29.)));

        let with_fields = || {
            Some(SettingsPageItem::DynamicItem(crate::DynamicItem {
                discriminant: hard_tabs_item(),
                pick_discriminant: |c| {
                    let on = c.project.all_languages.defaults.hard_tabs?;
                    Some(usize::from(on))
                },
                fields: vec![vec![], vec![hard_tabs_item()]],
            }))
        };
        let (height, below) = measure(false, with_fields());
        // Only the 32 px under the last field are added.
        assert_eq!(measure(true, with_fields()), (height, below + px(32.)));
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

    /// A page title, a section header and one row in the page's 32 px gutters.
    struct ProbeView {
        title: &'static str,
        modified: bool,
        /// A tab stop before the row, where focus lands if the row does not pass it on.
        decoy: FocusHandle,
        window: Entity<SettingsWindow>,
        control: FocusHandle,
    }

    impl Render for ProbeView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let control = div()
                .id("probe-control")
                .debug_selector(|| "probe-control".into())
                .track_focus(&self.control)
                .w(px(60.))
                .h(px(20.))
                .into_any_element();
            let reset: Option<Box<dyn Fn(&mut Window, &mut App)>> = self
                .modified
                .then(|| Box::new(|_: &mut Window, _: &mut App| {}) as _);
            let (title, modified) = (self.title, self.modified);
            let row = self.window.update(cx, |settings_window, cx| {
                item_layout(
                    settings_window,
                    title,
                    "Use tabs.",
                    control,
                    reset,
                    modified.then(|| "apps/storefront/packages/checkout/settings".into()),
                    Some("hard_tabs"),
                    false,
                    cx,
                )
            });
            v_flex()
                .size_full()
                .px_8()
                .child(div().id("probe-decoy").track_focus(&self.decoy))
                .child(page_title("Editor"))
                .child(
                    crate::components::SettingsSectionHeader::new("Indentation").no_padding(true),
                )
                .child(row)
        }
    }

    fn probe(cx: &mut TestAppContext) -> (FocusHandle, &mut VisualTestContext) {
        probe_row(cx, "Hard Tabs", false)
    }

    fn probe_row<'a>(
        cx: &'a mut TestAppContext,
        title: &'static str,
        modified: bool,
    ) -> (FocusHandle, &'a mut VisualTestContext) {
        cx.update(init);
        let (view, cx) = cx.add_window_view(|window, cx| ProbeView {
            title,
            modified,
            decoy: cx.focus_handle().tab_index(0).tab_stop(true),
            window: cx.new(|cx| SettingsWindow::test(window, cx)),
            control: cx.focus_handle().tab_index(0).tab_stop(true),
        });
        cx.update(|window, _| window.activate_window());
        cx.simulate_resize(size(px(900.), px(400.)));
        cx.run_until_parked();
        let control = view.read_with(cx, |view, _| view.control.clone());
        (control, cx)
    }

    #[test]
    fn test_shown_key_has_no_path_marker() {
        assert_eq!(shown_key("theme$"), "theme");
        assert_eq!(shown_key("terminal.shell$"), "terminal.shell");
        assert_eq!(shown_key("hard_tabs"), "hard_tabs");
    }

    #[test]
    fn test_key_visible() {
        for (inside, keyboard, accessible, expect) in [
            (false, false, false, false),
            (true, false, false, false),
            (false, true, false, false),
            (true, true, false, true),
            (false, false, true, true),
        ] {
            assert_eq!(row::key_visible(inside, keyboard, accessible), expect);
        }
    }

    /// A screen reader gets the key although it is not drawn yet.
    #[gpui::test]
    fn test_key_is_named_while_hidden(cx: &mut TestAppContext) {
        let (_, cx) = probe(cx);
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        assert!(has_label(&a11y_tree(cx), "Setting key: hard_tabs"));
        assert!(!has(cx, "zenith-settings-key-shown"));
    }

    #[gpui::test]
    fn test_key_shows_for_the_keyboard_not_for_a_click(cx: &mut TestAppContext) {
        let (control, cx) = probe(cx);
        click(cx, "probe-control");
        assert!(cx.update(|window, _| control.is_focused(window)));
        assert!(!has(cx, "zenith-settings-key-shown"));
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert!(has(cx, "zenith-settings-key-shown"));
    }

    /// The row's own focus handle is no place to stop: a click on the text goes to the control.
    #[gpui::test]
    fn test_click_on_the_text_focuses_the_control(cx: &mut TestAppContext) {
        let (control, cx) = probe(cx);
        click(cx, "zenith-settings-text");
        assert!(cx.update(|window, _| control.is_focused(window)));
    }

    #[gpui::test]
    fn test_control_moves_below_in_a_narrow_window(cx: &mut TestAppContext) {
        let (_, cx) = probe(cx);
        for (width, beside) in [(900., true), (340., false)] {
            cx.simulate_resize(size(px(width), px(400.)));
            cx.run_until_parked();
            let text = cx.debug_bounds("zenith-settings-text").unwrap();
            let control = cx.debug_bounds("probe-control").unwrap();
            assert_eq!(
                control.left() >= text.right(),
                beside,
                "{width}: {text:?} {control:?}"
            );
            assert_eq!(control.top() >= text.bottom(), !beside, "{width}");
            assert!(control.right() <= px(width), "{width}: {control:?}");
        }
    }

    /// The longest title of the settings, modified, in the narrowest window: nothing leaves the
    /// text column, and the key keeps a readable width.
    #[gpui::test]
    fn test_long_title_stays_clear_of_the_control(cx: &mut TestAppContext) {
        let title = "Enable Preview Multibuffer From Code Navigation";
        let (_, cx) = probe_row(cx, title, true);
        cx.simulate_resize(size(px(400.), px(400.)));
        cx.run_until_parked();
        let text = cx.debug_bounds("zenith-settings-text").unwrap();
        let control = cx.debug_bounds("probe-control").unwrap();
        assert!(control.left() >= text.right(), "{text:?} {control:?}");
        for selector in [
            "zenith-settings-title",
            "zenith-settings-badge-Modified",
            "zenith-settings-modified-in",
            "zenith-settings-key",
        ] {
            let bounds = cx.debug_bounds(selector).unwrap();
            assert!(
                bounds.right() <= text.right() && bounds.bottom() <= text.bottom(),
                "{selector}: {bounds:?} in {text:?}"
            );
        }
        let title = cx.debug_bounds("zenith-settings-title").unwrap();
        let badge = cx.debug_bounds("zenith-settings-badge-Modified").unwrap();
        assert!(badge.top() >= title.bottom(), "{title:?} {badge:?}");
    }

    /// A title that leaves the key too little room sends it to its own line.
    #[gpui::test]
    fn test_key_keeps_a_readable_width(cx: &mut TestAppContext) {
        let (_, cx) = probe_row(cx, "Remove Trailing Whitespace", false);
        cx.simulate_resize(size(px(400.), px(400.)));
        cx.run_until_parked();
        let key = cx.debug_bounds("zenith-settings-key").unwrap();
        assert!(key.size.width >= px(120.), "{key:?}");
    }

    /// The title stands on the page's 32 px line, like the page title.
    #[gpui::test]
    fn test_titles_line_up(cx: &mut TestAppContext) {
        let (_, cx) = probe(cx);
        for selector in ["zenith-settings-page-title", "zenith-settings-text"] {
            assert_eq!(
                cx.debug_bounds(selector).unwrap().left(),
                px(32.),
                "{selector}"
            );
        }
    }

    #[gpui::test]
    fn test_heading_levels(cx: &mut TestAppContext) {
        let (_, cx) = probe(cx);
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        fn level(node: &serde_json::Value, label: &str) -> Option<u64> {
            match node {
                serde_json::Value::Object(map) => {
                    if map.get("label").and_then(|value| value.as_str()) == Some(label) {
                        return map.get("level").and_then(|level| level.as_u64());
                    }
                    map.values().find_map(|value| level(value, label))
                }
                serde_json::Value::Array(values) => {
                    values.iter().find_map(|value| level(value, label))
                }
                _ => None,
            }
        }
        assert_eq!(level(&tree, "Editor"), Some(1), "{tree:#}");
        assert_eq!(level(&tree, "Indentation"), Some(2), "{tree:#}");
    }

    /// One row of the "Software Update" section, drawn with the real switch and row chrome.
    struct UpdateRowView {
        window: Entity<SettingsWindow>,
        item: SettingItem,
    }

    impl Render for UpdateRowView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let item = &self.item;
            self.window.update(cx, |settings_window, cx| {
                let field = item.field.as_any().downcast_ref::<SettingField<bool>>();
                let control = crate::render_toggle_button(
                    *field.expect("a bool field"),
                    SettingsUiFile::User,
                    item.metadata.as_deref(),
                    item.title,
                    item.description,
                    window,
                    cx,
                );
                let control = div()
                    .debug_selector(|| "zenith-test-control".into())
                    .child(control)
                    .into_any_element();
                render_settings_item(
                    settings_window,
                    item,
                    SettingsUiFile::User,
                    control,
                    false,
                    cx,
                )
            })
        }
    }

    const AUTOMATIC: usize = 1;
    const BETA: usize = 2;

    fn update_item(version: &str, row: usize) -> SettingItem {
        match updates_section_for(version).into_iter().nth(row) {
            Some(SettingsPageItem::SettingItem(item)) => item,
            _ => panic!("row {row} is a setting"),
        }
    }

    fn update_row<'a>(
        cx: &'a mut TestAppContext,
        version: &str,
        row: usize,
    ) -> &'a mut VisualTestContext {
        cx.update(|cx| {
            init(cx);
            <dyn fs::Fs>::set_global(fs::FakeFs::new(cx.background_executor().clone()), cx);
        });
        let item = update_item(version, row);
        let (_, cx) = cx.add_window_view(|window, cx| UpdateRowView {
            window: cx.new(|cx| SettingsWindow::test(window, cx)),
            item,
        });
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        cx
    }

    fn a11y_tree(cx: &mut VisualTestContext) -> serde_json::Value {
        let json = cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        serde_json::from_str(&json.expect("an accessibility tree")).expect("valid JSON")
    }

    fn has_label(node: &serde_json::Value, label: &str) -> bool {
        match node {
            serde_json::Value::Object(map) => {
                map.get("label").and_then(|value| value.as_str()) == Some(label)
                    || map.values().any(|value| has_label(value, label))
            }
            serde_json::Value::Array(values) => values.iter().any(|value| has_label(value, label)),
            _ => false,
        }
    }

    /// What the switch named `title` shows, read from the accessibility tree.
    fn switch_is_on(cx: &mut VisualTestContext, title: &str) -> bool {
        let tree = a11y_tree(cx);
        fn find<'a>(node: &'a serde_json::Value, title: &str) -> Option<&'a str> {
            match node {
                serde_json::Value::Object(map) => {
                    if map.get("label").and_then(|label| label.as_str()) == Some(title)
                        && let Some(toggled) = map.get("toggled").and_then(|t| t.as_str())
                    {
                        return Some(toggled);
                    }
                    map.values().find_map(|value| find(value, title))
                }
                serde_json::Value::Array(values) => {
                    values.iter().find_map(|value| find(value, title))
                }
                _ => None,
            }
        }
        match find(&tree, title) {
            Some("True") => true,
            Some("False") => false,
            other => panic!("no switch state for {title:?}: {other:?} in {tree:#}"),
        }
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    }

    /// The real settings window over a user file and the settings file of the project "project".
    async fn real_window<'a>(
        cx: &'a mut TestAppContext,
        user: &str,
        project: &str,
    ) -> (
        Entity<SettingsWindow>,
        Arc<fs::FakeFs>,
        &'a mut VisualTestContext,
    ) {
        let app_state = cx.update(|cx| {
            register_settings(cx);
            crate::init_renderers(cx);
            let app_state = AppState::test(cx);
            AppState::set_global(app_state.clone(), cx);
            <dyn fs::Fs>::set_global(app_state.fs.clone(), cx);
            let queue = crate::ProjectSettingsUpdateQueue::new(cx);
            cx.set_global(queue);
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(user, cx);
            });
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree(
            paths::config_dir(),
            serde_json::json!({ "settings.json": user }),
        )
        .await;
        fs.insert_tree(
            "/project",
            serde_json::json!({ ".zenith": { "settings.json": project } }),
        )
        .await;
        let project = project::Project::test(app_state.fs.clone(), ["/project".as_ref()], cx).await;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let workspace = cx.new(|cx| {
                workspace::Workspace::new(
                    Default::default(),
                    project.clone(),
                    app_state.clone(),
                    window,
                    cx,
                )
            });
            workspace::MultiWorkspace::new(workspace, window, cx)
        });
        let workspace_handle = cx
            .window_handle()
            .downcast::<workspace::MultiWorkspace>()
            .unwrap();
        cx.run_until_parked();
        let (window, cx) = cx
            .add_window_view(|window, cx| SettingsWindow::new(Some(workspace_handle), window, cx));
        window.update_in(cx, |_, window, _| window.activate_window());
        cx.run_until_parked();
        (window, fs, cx)
    }

    fn search(window: &Entity<SettingsWindow>, query: &str, cx: &mut VisualTestContext) {
        window.update_in(cx, |this, window, cx| {
            this.search_bar
                .update(cx, |editor, cx| editor.set_text(query, window, cx));
        });
        cx.run_until_parked();
    }

    /// The user file and the project file, as they are on disk.
    async fn saved(fs: &fs::FakeFs) -> (String, String) {
        use fs::Fs as _;
        (
            fs.load(paths::settings_file()).await.unwrap(),
            fs.load("/project/.zenith/settings.json".as_ref())
                .await
                .unwrap(),
        )
    }

    /// Clicks into the field, selects its text and types over it.
    fn type_over(cx: &mut VisualTestContext, field: &'static str, text: &str) {
        click(cx, field);
        cx.dispatch_action(editor::actions::SelectAll);
        cx.simulate_input(text);
        cx.run_until_parked();
    }

    /// Switches file the way no field can see coming: focus is still in it.
    fn switch_with_focus_in_the_field(
        window: &Entity<SettingsWindow>,
        ix: usize,
        cx: &mut VisualTestContext,
    ) {
        window.update_in(cx, |this, window, cx| this.change_file(ix, window, cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn test_number_field_writes_to_the_file_on_screen(cx: &mut TestAppContext) {
        let (window, fs, cx) = real_window(
            cx,
            r#"{ "file_scan_depth": 5 }"#,
            r#"{ "file_scan_depth": 10 }"#,
        )
        .await;
        search(&window, "#file_scan_depth", cx);
        const FIELD: &str = "zenith-settings-control-File Scan Depth";
        let files = |user: u32, project: u32| {
            (
                format!(r#"{{ "file_scan_depth": {user} }}"#),
                format!(r#"{{ "file_scan_depth": {project} }}"#),
            )
        };

        click(cx, FIELD);
        cx.dispatch_action(zed_actions::editor::MoveUp);
        cx.run_until_parked();
        assert_eq!(saved(&fs).await, files(6, 10));

        click(cx, "zenith-settings-file-project");
        click(cx, FIELD);
        cx.dispatch_action(zed_actions::editor::MoveUp);
        cx.run_until_parked();
        assert_eq!(saved(&fs).await, files(6, 11));

        // Typed, not yet saved: it goes to the file it was typed for.
        type_over(cx, FIELD, "42");
        click(cx, "zenith-settings-file-User");
        assert_eq!(saved(&fs).await, files(6, 42));

        // With no focus lost first it is dropped, and never goes to the new file.
        type_over(cx, FIELD, "77");
        switch_with_focus_in_the_field(&window, 1, cx);
        assert_eq!(saved(&fs).await, files(6, 42));
    }

    #[gpui::test]
    async fn test_text_field_writes_to_the_file_on_screen(cx: &mut TestAppContext) {
        let files = |user: &str, project: &str| {
            (
                format!(r#"{{ "terminal": {{ "shell": {{ "program": "{user}" }} }} }}"#),
                format!(r#"{{ "terminal": {{ "shell": {{ "program": "{project}" }} }} }}"#),
            )
        };
        let (user, project) = files("user-sh", "project-sh");
        let (window, fs, cx) = real_window(cx, &user, &project).await;
        search(&window, "#terminal.shell", cx);
        const FIELD: &str = "zenith-settings-control-Program";

        // Typed, not yet saved: it goes to the file it was typed for.
        type_over(cx, FIELD, "user-typed");
        click(cx, "zenith-settings-file-project");
        assert_eq!(saved(&fs).await, files("user-typed", "project-sh"));

        type_over(cx, FIELD, "project-typed");
        click(cx, "zenith-settings-file-User");
        assert_eq!(saved(&fs).await, files("user-typed", "project-typed"));

        // With no focus lost first it is dropped, and never goes to the new file.
        type_over(cx, FIELD, "lost");
        switch_with_focus_in_the_field(&window, 1, cx);
        assert_eq!(saved(&fs).await, files("user-typed", "project-typed"));
    }

    /// Indented rows end their controls where the other rows do, with or without a reset.
    #[gpui::test]
    async fn test_sub_row_controls_share_the_right_edge(cx: &mut TestAppContext) {
        let theme =
            r#"{ "theme": { "mode": "system", "light": "One Light", "dark": "One Dark" } }"#;
        let (window, _, cx) = real_window(cx, theme, "{}").await;
        window.update_in(cx, |this, window, cx| {
            let ix = this
                .navbar_entries
                .iter()
                .position(|entry| entry.is_root && entry.title == "Appearance")
                .expect("the Appearance page");
            this.open_and_scroll_to_navbar_entry(ix, None, false, window, cx);
        });
        cx.run_until_parked();
        let right = |cx: &mut VisualTestContext, title: &'static str| {
            cx.debug_bounds(title).expect(title).right()
        };
        let with_reset = right(cx, "zenith-settings-control-Theme Mode");
        assert!(has(cx, "zenith-settings-reset"));
        for title in [
            "zenith-settings-control-Icon Theme",
            "zenith-settings-control-Mode",
            "zenith-settings-control-Light Theme",
            "zenith-settings-control-Icon Theme Name",
        ] {
            assert_eq!(right(cx, title), with_reset, "{title}");
        }
    }

    /// `zenith.updates.{check_automatically, beta}` as the user's own file has them.
    fn user_updates(cx: &mut VisualTestContext) -> (Option<bool>, Option<bool>) {
        cx.update(|_, cx| {
            let updates = cx
                .global::<SettingsStore>()
                .get_content_for_file(settings::SettingsFile::User)
                .and_then(|content| content.zenith.as_ref()?.updates.clone())
                .unwrap_or_default();
            (updates.check_automatically, updates.beta)
        })
    }

    /// Section, titles, descriptions and keys; the shipped defaults; what each row writes.
    #[gpui::test]
    fn test_update_rows_defaults_and_keys(cx: &mut TestAppContext) {
        let [header, automatic, beta] = updates_section();
        assert!(matches!(
            header,
            SettingsPageItem::SectionHeader("Software Update")
        ));
        let rows = [
            (
                automatic,
                "Automatic Updates",
                "Check for new versions in the background. Nothing installs until you click.",
                "zenith.updates.check_automatically",
                Some(true),
            ),
            (
                beta,
                "Beta Updates",
                "Offer beta versions as well as stable ones. When you have not chosen, betas are offered only if this build is a pre-release.",
                "zenith.updates.beta",
                None,
            ),
        ];
        for (row, title, description, key, default) in rows {
            let SettingsPageItem::SettingItem(item) = row else {
                panic!("{title} is a setting");
            };
            assert_eq!((item.title, item.description), (title, description));
            assert_eq!(item.files, USER, "a user-file-only row");
            let field = item.field.as_any().downcast_ref::<SettingField<bool>>();
            let field = field.expect("a bool field");
            assert_eq!(field.json_path, Some(key));
            cx.update(|cx| {
                let store = SettingsStore::new(cx, &settings::default_settings());
                assert_eq!(
                    (field.pick)(store.raw_default_settings()).copied(),
                    default,
                    "{title}"
                );
                for value in [true, false] {
                    let mut content = settings::SettingsContent::default();
                    (field.write)(&mut content, Some(value), cx);
                    let written = serde_json::to_value(&content).expect("serializes");
                    let pointer = format!("/{}", key.replace('.', "/"));
                    assert_eq!(
                        written.pointer(&pointer),
                        Some(&serde_json::Value::from(value)),
                        "{title}"
                    );
                }
            });
        }
    }

    /// The General page lists these rows and no longer offers upstream's dead `auto_update`.
    #[gpui::test]
    fn test_general_page_has_software_update_not_auto_update(cx: &mut TestAppContext) {
        cx.update(|cx| {
            init(cx);
            let keys: Vec<&str> = crate::page_data::settings_data(cx)
                .iter()
                .filter(|page| page.title == "General")
                .flat_map(|page| page.items.iter())
                .filter_map(|item| match item {
                    SettingsPageItem::SettingItem(item) => item.field.json_path(),
                    _ => None,
                })
                .collect();
            assert!(
                keys.contains(&"zenith.updates.check_automatically"),
                "{keys:?}"
            );
            assert!(keys.contains(&"zenith.updates.beta"), "{keys:?}");
            assert!(!keys.contains(&"auto_update"), "{keys:?}");
        });
    }

    /// Unset `beta` shows what the updater does for this build and is not "Modified"; a click
    /// writes the opposite explicitly; reset goes back to unset.
    fn check_beta_row(cx: &mut TestAppContext, version: &str, unset_shows: bool) {
        let cx = update_row(cx, version, BETA);
        assert_eq!(switch_is_on(cx, "Beta Updates"), unset_shows, "{version}");
        assert!(!has(cx, "zenith-settings-badge-Modified"), "{version}");

        click(cx, "zenith-test-control");
        assert_eq!(user_updates(cx), (None, Some(!unset_shows)), "{version}");
        assert_eq!(switch_is_on(cx, "Beta Updates"), !unset_shows, "{version}");
        assert!(has(cx, "zenith-settings-badge-Modified"), "{version}");

        click(cx, "zenith-settings-reset");
        assert_eq!(user_updates(cx), (None, None), "{version}");
        assert_eq!(switch_is_on(cx, "Beta Updates"), unset_shows, "{version}");
        assert!(!has(cx, "zenith-settings-badge-Modified"), "{version}");
    }

    #[gpui::test]
    fn test_beta_unset_on_a_pre_release_shows_on(cx: &mut TestAppContext) {
        check_beta_row(cx, "0.1.0-beta.3", true);
    }

    #[gpui::test]
    fn test_beta_unset_on_a_stable_release_shows_off(cx: &mut TestAppContext) {
        check_beta_row(cx, "0.1.0", false);
    }

    /// The updater treats a development build as no release, so no betas by default.
    #[gpui::test]
    fn test_beta_unset_on_a_dev_build_shows_off(cx: &mut TestAppContext) {
        check_beta_row(cx, "0.0.0-dev.g7f63d1b", false);
    }

    #[gpui::test]
    fn test_automatic_updates_row_toggles_and_resets(cx: &mut TestAppContext) {
        let cx = update_row(cx, "0.1.0", AUTOMATIC);
        assert!(switch_is_on(cx, "Automatic Updates"));
        assert!(!has(cx, "zenith-settings-badge-Modified"));

        click(cx, "zenith-test-control");
        assert_eq!(user_updates(cx), (Some(false), None));
        assert!(!switch_is_on(cx, "Automatic Updates"));
        assert!(has(cx, "zenith-settings-badge-Modified"));

        click(cx, "zenith-settings-reset");
        assert_eq!(user_updates(cx), (None, None));
        assert!(switch_is_on(cx, "Automatic Updates"));
        assert!(!has(cx, "zenith-settings-badge-Modified"));
    }

    /// A row drawn the way the page draws it, through the debug "NO DEFAULT" gate.
    struct PageItemView {
        window: Entity<SettingsWindow>,
        item: SettingsPageItem,
    }

    impl Render for PageItemView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let item = &self.item;
            self.window.update(cx, |settings_window, cx| {
                item.render(settings_window, 0, false, false, window, cx)
            })
        }
    }

    fn page_row(cx: &mut TestAppContext, item: SettingsPageItem) -> &mut VisualTestContext {
        cx.update(|cx| {
            init(cx);
            crate::init_renderers(cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| PageItemView {
            window: cx.new(|cx| SettingsWindow::test(window, cx)),
            item,
        });
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        cx
    }

    fn section_row(version: &str, row: usize) -> SettingsPageItem {
        SettingsPageItem::SettingItem(update_item(version, row))
    }

    /// A bool row with no default in any settings file.
    fn no_default_row(metadata: Option<Box<SettingsFieldMetadata>>) -> SettingsPageItem {
        SettingsPageItem::SettingItem(SettingItem {
            title: "No Default",
            description: "A switch without a default.",
            field: Box::new(SettingField::<bool> {
                organization_override: None,
                json_path: None,
                pick: |_| None,
                write: |_, _, _| {},
            }),
            metadata,
            files: USER,
        })
    }

    /// The debug gate lets a row that declares its unset state draw its switch.
    #[gpui::test]
    fn test_page_draws_a_switch_for_declared_unset_rows(cx: &mut TestAppContext) {
        for (version, row, title, on) in [
            ("0.1.0-beta.3", BETA, "Beta Updates", true),
            ("0.1.0", BETA, "Beta Updates", false),
            ("0.1.0", AUTOMATIC, "Automatic Updates", true),
        ] {
            let cx = page_row(cx, section_row(version, row));
            assert!(
                !has_label(&a11y_tree(cx), "NO DEFAULT"),
                "{version} {title}"
            );
            assert_eq!(switch_is_on(cx, title), on, "{version} {title}");
        }
    }

    #[gpui::test]
    fn test_page_keeps_no_default_warning_for_undeclared_rows(cx: &mut TestAppContext) {
        for metadata in [None, Some(Box::new(SettingsFieldMetadata::default()))] {
            let cx = page_row(cx, no_default_row(metadata));
            assert_eq!(
                has_label(&a11y_tree(cx), "NO DEFAULT"),
                cfg!(debug_assertions)
            );
        }
    }

    /// The shipped section asks about the running build, not about a fixed version.
    #[test]
    fn test_updates_section_uses_the_running_version() {
        let [_, _, SettingsPageItem::SettingItem(beta)] = updates_section() else {
            panic!("the third row is a setting");
        };
        assert_eq!(
            beta.metadata.and_then(|data| data.unset_shows),
            Some(zenith_about::offers_betas_by_default(
                zenith_about::ZENITH_VERSION
            ))
        );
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

    /// Mockup 36b, card 4: on when unset, saved for the user only, and "Clear" without an arrow.
    #[gpui::test]
    fn test_terminal_text_rows(cx: &mut gpui::TestAppContext) {
        let [_, setting, clear] = terminal_section();
        let SettingsPageItem::SettingItem(item) = setting else {
            panic!("the second row is the setting")
        };
        assert_eq!(item.title, "Restore terminal text");
        assert_eq!(item.files, USER);
        assert_eq!(item.metadata.as_ref().unwrap().unset_shows, Some(true));
        let field = item.field.as_any().downcast_ref::<SettingField<bool>>();
        let field = field.expect("a bool field");
        cx.update(|cx| {
            let mut content = settings::SettingsContent::default();
            (field.write)(&mut content, Some(false), cx);
            assert_eq!((field.pick)(&content), Some(&false));
            let terminal = content.zenith.unwrap().terminal.unwrap();
            assert_eq!(terminal.restore_text, Some(false));
        });
        let SettingsPageItem::ActionLink(clear) = clear else {
            panic!("the third row is the button")
        };
        assert_eq!(clear.button_text, "Clear");
        assert!(!opens_elsewhere(&clear));
    }
}
