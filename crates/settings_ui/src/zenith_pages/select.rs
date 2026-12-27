//! The dropdowns of the settings window, as on the design boards (81 to 96).

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, accesskit::Action};
use heck::ToTitleCase as _;
use ui::{ContextMenu, IconPosition, PopoverMenu, PopoverMenuHandle, prelude::*};
use zenith_ui::Select;

const MIN_WIDTH: Pixels = px(170.);

/// The trigger of the font, theme, icon theme and model pickers.
pub(crate) fn picker_trigger(id: SharedString, value: SharedString) -> Select {
    Select::new(id, value.clone(), value).min_width(MIN_WIDTH)
}

/// Takes the place of upstream's type of the same name in `components/dropdown.rs`, with the
/// same methods and menu; only the trigger differs.
#[derive(IntoElement)]
pub struct EnumVariantDropdown {
    id: ElementId,
    selected_index: usize,
    labels: &'static [&'static str],
    should_do_title_case: bool,
    tab_index: Option<isize>,
    disabled: bool,
    aria_label: Option<SharedString>,
    aria_description: Option<SharedString>,
    on_change: Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>,
}

impl EnumVariantDropdown {
    pub fn new<T>(
        id: impl Into<ElementId>,
        current_value: T,
        variants: &'static [T],
        labels: &'static [&'static str],
        on_change: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self
    where
        T: strum::VariantArray + strum::VariantNames + Copy + PartialEq + Send + Sync + 'static,
    {
        let selected_index = variants
            .iter()
            .position(|v| *v == current_value)
            .unwrap_or(0);
        Self::new_indexed(id, selected_index, labels, move |index, window, cx| {
            on_change(variants[index], window, cx)
        })
    }

    pub fn new_indexed(
        id: impl Into<ElementId>,
        selected_index: usize,
        labels: &'static [&'static str],
        on_change: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            selected_index,
            labels,
            should_do_title_case: true,
            tab_index: None,
            disabled: false,
            aria_label: None,
            aria_description: None,
            on_change: Rc::new(on_change),
        }
    }

    pub fn title_case(mut self, title_case: bool) -> Self {
        self.should_do_title_case = title_case;
        self
    }

    pub fn tab_index(mut self, tab_index: isize) -> Self {
        self.tab_index = Some(tab_index);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sets the label announced by assistive technology.
    /// Defaults to the currently selected value's label.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Sets the supplementary description announced by assistive technology
    /// after the combobox's name, role, and value (e.g. a setting subtitle).
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.aria_description = Some(description.into());
        self
    }
}

impl RenderOnce for EnumVariantDropdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let current_value_label = self.labels[self.selected_index];

        let context_menu = window.use_keyed_state(current_value_label, cx, |window, cx| {
            ContextMenu::new(window, cx, move |mut menu, _, _| {
                for (index, &label) in self.labels.iter().enumerate() {
                    let on_change = self.on_change.clone();
                    menu = menu.toggleable_entry(
                        if self.should_do_title_case {
                            label.to_title_case()
                        } else {
                            label.to_string()
                        },
                        index == self.selected_index,
                        IconPosition::End,
                        None,
                        move |window, cx| {
                            on_change(index, window, cx);
                        },
                    );
                }
                menu
            })
        });

        let value: SharedString = if self.should_do_title_case {
            current_value_label.to_title_case().into()
        } else {
            current_value_label.into()
        };
        let handle = PopoverMenuHandle::default();
        let trigger = Select::new(
            self.id.clone(),
            self.aria_label.unwrap_or_else(|| value.clone()),
            value,
        )
        .min_width(MIN_WIDTH)
        .disabled(self.disabled)
        .when_some(self.aria_description, |this, description| {
            this.aria_description(description)
        })
        .when_some(self.tab_index, |this, tab_index| this.tab_index(tab_index))
        .on_a11y_action(Action::Expand, {
            let handle = handle.clone();
            move |_, window, cx| handle.show(window, cx)
        })
        .on_a11y_action(Action::Collapse, {
            let handle = handle.clone();
            move |_, _, cx| handle.hide(cx)
        });

        let menu = context_menu.clone();
        PopoverMenu::new((self.id, "popover"))
            .with_handle(handle)
            // A screen reader hears the current value first, not just "menu".
            .on_open(Rc::new(move |window, cx| {
                menu.update(cx, |menu, cx| menu.select_toggled_or_first(window, cx));
            }))
            .menu(move |_, _| Some(context_menu.clone()))
            .trigger(trigger)
            .anchor(gpui::Anchor::TopRight)
            .attach(gpui::Anchor::BottomRight)
            .offset(gpui::Point {
                x: px(0.),
                y: px(2.),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SettingField, SettingsUiFile, SettingsWindow};
    use gpui::{
        AnyElement, Context, Entity, Modifiers, ScrollHandle, TestAppContext, VisualTestContext,
    };
    use settings::{SettingsStore, ToolPermissionMode};
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LABELS: &[&str] = &["last_session", "None"];
    const LONG: &str = "A very long font family name that no control in this window can hold";

    struct Probe {
        disabled: bool,
        chosen: Rc<RefCell<Vec<usize>>>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let chosen = self.chosen.clone();
            let item = |name: &'static str| div().debug_selector(move || name.into()).flex_none();
            v_flex()
                .items_start()
                .pl(px(200.))
                .gap(px(20.))
                .child(
                    item("dropdown").child(
                        EnumVariantDropdown::new_indexed("dropdown", 0, LABELS, move |ix, _, _| {
                            chosen.borrow_mut().push(ix)
                        })
                        .aria_label("Restore On Startup")
                        .aria_description("What to restore")
                        .tab_index(0)
                        .disabled(self.disabled),
                    ),
                )
                .child(item("picker").child(picker_trigger("picker".into(), "Inter".into())))
                .child(item("long").child(picker_trigger("long".into(), LONG.into())))
        }
    }

    fn probe(
        cx: &mut TestAppContext,
        disabled: bool,
    ) -> (Rc<RefCell<Vec<usize>>>, &mut VisualTestContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"ui_font_size": 16}"#, cx);
            });
        });
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let log = chosen.clone();
        let (_, cx) = cx.add_window_view(|_, _| Probe { disabled, chosen });
        cx.run_until_parked();
        (log, cx)
    }

    fn combo(cx: &mut VisualTestContext) -> serde_json::Value {
        fn find(node: &serde_json::Value) -> Option<serde_json::Value> {
            match node {
                serde_json::Value::Object(map) => {
                    if map.get("label").and_then(|l| l.as_str()) == Some("Restore On Startup") {
                        return Some(node.clone());
                    }
                    map.values().find_map(find)
                }
                serde_json::Value::Array(values) => values.iter().find_map(find),
                _ => None,
            }
        }
        cx.simulate_accessibility_activation();
        let json = cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree: serde_json::Value = serde_json::from_str(&json.unwrap()).unwrap();
        find(&tree).unwrap_or_else(|| panic!("no dropdown: {tree:#}"))
    }

    #[gpui::test]
    fn test_triggers_have_the_boards_size(cx: &mut TestAppContext) {
        let (_, cx) = probe(cx, false);
        for name in ["dropdown", "picker"] {
            let size = cx.debug_bounds(name).unwrap().size;
            assert_eq!(size, gpui::size(px(170.), px(26.)), "{name}");
        }
        let long = cx.debug_bounds("long").unwrap().size;
        assert_eq!(long, gpui::size(px(320.), px(26.)), "cut, on one line");
    }

    #[gpui::test]
    fn test_a_choice_is_reported_once(cx: &mut TestAppContext) {
        let (chosen, cx) = probe(cx, false);
        let trigger = cx.debug_bounds("dropdown").unwrap().center();
        cx.simulate_click(trigger, Modifiers::none());
        cx.run_until_parked();
        let entry = cx.debug_bounds("MENU_ITEM-None").expect("an open menu");
        cx.simulate_click(entry.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(*chosen.borrow(), [1]);
    }

    fn key_down(cx: &mut VisualTestContext, key: &'static str, is_held: bool) {
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
            is_held,
            prefer_character_input: false,
        });
        cx.run_until_parked();
    }

    fn key_up(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    fn menu_is_open(cx: &mut VisualTestContext) -> bool {
        shows(cx, "MENU_ITEM-None")
    }

    fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds(selector).is_some()
    }

    /// A menu takes the focus two frames after it opens.
    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..2 {
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
    }

    /// Enter carries the base keymap's `menu::Confirm`, Space no action.
    fn focus_dropdown(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            cx.bind_keys([gpui::KeyBinding::new("enter", menu::Confirm, None)]);
            window.activate_window();
            window.focus_next(cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn test_enter_opens_the_menu(cx: &mut TestAppContext) {
        opens_on_release(cx, "enter");
    }

    #[gpui::test]
    fn test_space_opens_the_menu(cx: &mut TestAppContext) {
        opens_on_release(cx, "space");
    }

    fn opens_on_release(cx: &mut TestAppContext, key: &'static str) {
        let (chosen, cx) = probe(cx, false);
        focus_dropdown(cx);
        key_down(cx, key, false);
        key_down(cx, key, true);
        assert!(!menu_is_open(cx), "a held key would go on into the menu");
        key_up(cx, key);
        assert!(menu_is_open(cx));
        assert!(chosen.borrow().is_empty());
    }

    /// The key that chooses an entry is still down when the focus is back on the dropdown.
    #[gpui::test]
    fn test_a_held_enter_chooses_once(cx: &mut TestAppContext) {
        let (chosen, cx) = probe(cx, false);
        focus_dropdown(cx);
        key_down(cx, "enter", false);
        key_up(cx, "enter");
        assert!(menu_is_open(cx));
        settle(cx);
        key_down(cx, "enter", false);
        assert_eq!(*chosen.borrow(), [0]);
        for _ in 0..3 {
            key_down(cx, "enter", true);
        }
        key_up(cx, "enter");
        assert!(!menu_is_open(cx));
        assert_eq!(*chosen.borrow(), [0]);
    }

    #[gpui::test]
    fn test_disabled_does_not_open(cx: &mut TestAppContext) {
        let (chosen, cx) = probe(cx, true);
        let trigger = cx.debug_bounds("dropdown").unwrap().center();
        cx.simulate_click(trigger, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("MENU_ITEM-None").is_none(), "no menu");
        assert!(chosen.borrow().is_empty());
        let node = combo(cx).to_string();
        assert!(!node.contains("Expand"), "{node}");
    }

    #[gpui::test]
    fn test_what_a_screen_reader_gets(cx: &mut TestAppContext) {
        let (_, cx) = probe(cx, false);
        let node = combo(cx).to_string();
        for text in [
            "ComboBox",
            "What to restore",
            "Last Session",
            "Expand",
            "Collapse",
        ] {
            assert!(node.contains(text), "{text}: {node}");
        }
    }

    /// Confirms the current entry of a picker: how often it reported a value and closed.
    fn confirm_once<D: picker::PickerDelegate>(
        cx: &mut TestAppContext,
        build: impl FnOnce(
            Rc<RefCell<Vec<SharedString>>>,
            &mut Window,
            &mut Context<picker::Picker<D>>,
        ) -> picker::Picker<D>,
    ) -> (usize, usize) {
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let log = chosen.clone();
        let (view, cx) = cx.add_window_view(|window, cx| build(log, window, cx));
        let closed = Rc::new(RefCell::new(0));
        let count = closed.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, _: &gpui::DismissEvent, _| {
                *count.borrow_mut() += 1
            })
        });
        view.update_in(cx, |picker, window, cx| {
            picker.delegate.confirm(false, window, cx)
        });
        cx.run_until_parked();
        (chosen.borrow().len(), *closed.borrow())
    }

    /// An open picker would take every repeat of a held Enter and write the setting again.
    #[gpui::test]
    fn test_pickers_close_after_a_choice(cx: &mut TestAppContext) {
        use crate::components::{font_picker, icon_theme_picker, theme_picker};
        probe(cx, false);
        cx.update(editor::init);
        let font = confirm_once(cx, |log, window, cx| {
            let pick = move |value, _: &mut Window, _: &mut App| log.borrow_mut().push(value);
            font_picker("Inter".into(), pick, window, cx)
        });
        let theme = confirm_once(cx, |log, window, cx| {
            let pick = move |value, _: &mut Window, _: &mut App| log.borrow_mut().push(value);
            theme_picker("One Dark".into(), pick, window, cx)
        });
        let icons = confirm_once(cx, |log, window, cx| {
            let pick = move |value, _: &mut Window, _: &mut App| log.borrow_mut().push(value);
            icon_theme_picker("Zed (Default)".into(), pick, window, cx)
        });
        assert_eq!([font, theme, icons], [(1, 1); 3], "font, theme, icon theme");
    }

    fn set_fake_fs(cx: &mut TestAppContext) {
        cx.update(|cx| {
            editor::init(cx);
            let fs = fs::FakeFs::new(cx.background_executor().clone());
            <dyn fs::Fs>::set_global(fs, cx);
        });
    }

    type Page =
        fn(&SettingsWindow, &ScrollHandle, &mut Window, &mut Context<SettingsWindow>) -> AnyElement;

    struct PermissionPage {
        window: Entity<SettingsWindow>,
        scroll: ScrollHandle,
        page: Page,
    }

    impl Render for PermissionPage {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.window.update(cx, |settings_window, cx| {
                (self.page)(settings_window, &self.scroll, window, cx)
            })
        }
    }

    /// Chooses "Deny" from the dropdown at tab stop `stops` and goes on holding Enter.
    /// Returns whether the menu came back, and the mode after one more press of Enter.
    fn hold_enter_on_deny(
        cx: &mut TestAppContext,
        page: Page,
        stops: usize,
        mode: fn(&settings::SettingsContent) -> Option<ToolPermissionMode>,
    ) -> (bool, Option<ToolPermissionMode>) {
        probe(cx, false);
        set_fake_fs(cx);
        let (_, cx) = cx.add_window_view(|window, cx| PermissionPage {
            window: cx.new(|cx| SettingsWindow::test(window, cx)),
            scroll: ScrollHandle::new(),
            page,
        });
        cx.run_until_parked();
        let chosen = move |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let user = cx.global::<SettingsStore>().raw_user_settings();
                user.and_then(|user| mode(&user.content))
            })
        };

        focus_dropdown(cx);
        for _ in 1..stops {
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
        }
        key_down(cx, "enter", false);
        key_up(cx, "enter");
        assert!(
            shows(cx, "MENU_ITEM-Confirm"),
            "tab stop {stops} opens the menu"
        );
        settle(cx);
        cx.dispatch_action(menu::SelectLast);
        key_down(cx, "enter", false);
        assert_eq!(chosen(cx), Some(ToolPermissionMode::Deny));
        for _ in 0..3 {
            key_down(cx, "enter", true);
        }
        key_up(cx, "enter");
        let reopened = shows(cx, "MENU_ITEM-Confirm");
        settle(cx);
        key_down(cx, "enter", false);
        (reopened, chosen(cx))
    }

    #[gpui::test]
    fn test_a_held_enter_sets_the_default_permission_once(cx: &mut TestAppContext) {
        let after = hold_enter_on_deny(
            cx,
            crate::pages::render_tool_permissions_setup_page,
            1,
            |settings| settings.agent.as_ref()?.tool_permissions.as_ref()?.default,
        );
        assert_eq!(after, (false, Some(ToolPermissionMode::Deny)));
    }

    #[gpui::test]
    fn test_a_held_enter_sets_a_tools_default_once(cx: &mut TestAppContext) {
        let after = hold_enter_on_deny(
            cx,
            crate::pages::render_terminal_tool_config,
            2,
            |settings| {
                let permissions = settings.agent.as_ref()?.tool_permissions.as_ref()?;
                permissions.tools.get("terminal")?.default
            },
        );
        assert_eq!(after, (false, Some(ToolPermissionMode::Deny)));
    }

    static FONT_WRITES: AtomicUsize = AtomicUsize::new(0);

    struct FontRow;

    impl Render for FontRow {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let field: SettingField<settings::FontFamilyName> = SettingField {
                organization_override: None,
                json_path: Some("ui_font_family"),
                pick: |settings| settings.theme.ui_font_family.as_ref(),
                write: |_, _, _| {
                    FONT_WRITES.fetch_add(1, Ordering::SeqCst);
                },
            };
            let file = SettingsUiFile::User;
            crate::render_font_picker(field, file, None, "UI Font", "", window, cx)
        }
    }

    /// The picker of the real row has to close, or every repeat of the key picks again.
    #[gpui::test]
    fn test_a_held_enter_picks_a_font_once(cx: &mut TestAppContext) {
        probe(cx, false);
        set_fake_fs(cx);
        FONT_WRITES.store(0, Ordering::SeqCst);
        let (_, cx) = cx.add_window_view(|_, _| FontRow);
        cx.run_until_parked();

        focus_dropdown(cx);
        let trigger = cx.update(|window, cx| window.focused(cx));
        assert!(trigger.is_some(), "the trigger is a tab stop");
        key_down(cx, "enter", false);
        key_up(cx, "enter");
        settle(cx);
        assert!(cx.update(|window, cx| window.focused(cx)) != trigger);

        key_down(cx, "enter", false);
        assert_eq!(FONT_WRITES.load(Ordering::SeqCst), 1);
        for _ in 0..3 {
            key_down(cx, "enter", true);
        }
        key_up(cx, "enter");
        settle(cx);
        assert_eq!(FONT_WRITES.load(Ordering::SeqCst), 1);
        assert!(cx.update(|window, cx| window.focused(cx)) == trigger);
    }
}
