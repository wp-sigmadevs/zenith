//! The dropdowns of the settings window, as on the design boards (81 to 96).

use std::rc::Rc;

use gpui::{
    Anchor, AnyView, App, Axis, ElementId, Entity, Point, SharedString, Window, accesskit::Action,
};
use heck::ToTitleCase as _;
use ui::{ContextMenu, DropdownStyle, IconPosition, PopoverMenu, PopoverMenuHandle, prelude::*};
use zenith_ui::Select;

use super::header::MenuSegment;

const MIN_WIDTH: Pixels = px(170.);

/// The trigger of the font, theme, icon theme and model pickers.
pub(crate) fn picker_trigger(id: SharedString, value: SharedString) -> Select {
    Select::new(id, value.clone(), value).min_width(MIN_WIDTH)
}

/// Takes the place of `ui::DropdownMenu` in the settings window, with the methods used there.
/// [`DropdownStyle::Subtle`] draws a segment of the file switch, every other style the boards'
/// select. The trigger icon and tooltip are the segment's only.
#[derive(IntoElement)]
pub(crate) struct DropdownMenu {
    id: ElementId,
    value: SharedString,
    menu: Entity<ContextMenu>,
    style: DropdownStyle,
    trigger_icon: IconName,
    trigger_tooltip: Option<Rc<dyn Fn(&mut Window, &mut App) -> AnyView>>,
    attach: Anchor,
    offset: Point<Pixels>,
    tab_index: isize,
    disabled: bool,
    aria_label: Option<SharedString>,
    aria_description: Option<SharedString>,
}

impl DropdownMenu {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        menu: Entity<ContextMenu>,
    ) -> Self {
        Self {
            id: id.into(),
            value: label.into(),
            menu,
            style: DropdownStyle::Outlined,
            trigger_icon: IconName::ChevronDown,
            trigger_tooltip: None,
            attach: Anchor::BottomLeft,
            offset: Point {
                x: px(0.),
                y: px(2.),
            },
            tab_index: 0,
            disabled: false,
            aria_label: None,
            aria_description: None,
        }
    }

    pub fn style(mut self, style: DropdownStyle) -> Self {
        self.style = style;
        self
    }

    pub fn trigger_icon(mut self, icon: IconName) -> Self {
        self.trigger_icon = icon;
        self
    }

    pub fn trigger_tooltip(
        mut self,
        tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        self.trigger_tooltip = Some(Rc::new(tooltip));
        self
    }

    /// The corner of the trigger that the menu lines up with.
    pub fn attach(mut self, attach: Anchor) -> Self {
        self.attach = attach;
        self
    }

    pub fn offset(mut self, offset: Point<Pixels>) -> Self {
        self.offset = offset;
        self
    }

    pub fn tab_index(mut self, tab_index: isize) -> Self {
        self.tab_index = tab_index;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The name a screen reader speaks; the current value when unset.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Spoken after the name and the value.
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.aria_description = Some(description.into());
        self
    }
}

impl RenderOnce for DropdownMenu {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let subtle = self.style == DropdownStyle::Subtle;
        let handle = PopoverMenuHandle::default();
        let label = self.aria_label.unwrap_or_else(|| self.value.clone());
        let on_open = self.menu.clone();
        let menu = self.menu;
        let popover = PopoverMenu::new((self.id.clone(), "popover"))
            .with_handle(handle.clone())
            // A screen reader hears the current value first, not just "menu".
            .on_open(Rc::new(move |window, cx| {
                on_open.update(cx, |menu, cx| menu.select_toggled_or_first(window, cx));
            }))
            .menu(move |_, _| Some(menu.clone()))
            .attach(self.attach)
            .anchor(self.attach.other_side_along(Axis::Vertical))
            .offset(self.offset);
        let popover = if subtle {
            popover.trigger(MenuSegment {
                id: self.id,
                value: self.value,
                label,
                description: self.aria_description,
                icon: self.trigger_icon,
                tab_index: self.tab_index,
                disabled: self.disabled,
                tooltip: self.trigger_tooltip,
                handle,
                open: false,
                on_click: None,
            })
        } else {
            let select = Select::new(self.id, label, self.value)
                .min_width(MIN_WIDTH)
                .tab_index(self.tab_index)
                .disabled(self.disabled)
                .when_some(self.aria_description, |this, description| {
                    this.aria_description(description)
                })
                .on_a11y_action(Action::Expand, {
                    let handle = handle.clone();
                    move |_, window, cx| handle.show(window, cx)
                })
                .on_a11y_action(Action::Collapse, move |_, _, cx| handle.hide(cx));
            popover.trigger(select)
        };
        // In a column the trigger, and with it the focus ring, would take the whole width.
        h_flex()
            .map(|this| {
                if subtle {
                    this.flex_none()
                } else {
                    this.min_w_0()
                }
            })
            .child(popover)
    }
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

        // The menu outlives this render. Its entries take the latest handler, which knows the
        // settings file shown now.
        let on_change = window.use_keyed_state((self.id.clone(), "on-change"), cx, |_, _| {
            self.on_change.clone()
        });
        on_change.update(cx, |latest, _| *latest = self.on_change.clone());

        let context_menu = window.use_keyed_state(current_value_label, cx, |window, cx| {
            ContextMenu::new(window, cx, move |mut menu, _, _| {
                for (index, &label) in self.labels.iter().enumerate() {
                    let on_change = on_change.clone();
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
                            let on_change = on_change.read(cx).clone();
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
        DropdownMenu::new(self.id, value, context_menu)
            .attach(Anchor::BottomRight)
            .disabled(self.disabled)
            .when_some(self.aria_label, |this, label| this.aria_label(label))
            .when_some(self.aria_description, |this, description| {
                this.aria_description(description)
            })
            .when_some(self.tab_index, |this, tab_index| this.tab_index(tab_index))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{SettingField, SettingsUiFile, SettingsWindow};
    use gpui::{
        AnyElement, Context, Entity, Modifiers, ScrollHandle, TestAppContext, VisualTestContext,
    };
    use settings::{SettingsStore, ToolPermissionMode};
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LABELS: &[&str] = &["last_session", "None"];
    pub(super) const LONG: &str =
        "A very long font family name that no control in this window can hold";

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

    pub(super) fn probe(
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

    pub(super) fn key_down(cx: &mut VisualTestContext, key: &'static str, is_held: bool) {
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
            is_held,
            prefer_character_input: false,
        });
        cx.run_until_parked();
    }

    pub(super) fn key_up(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    fn menu_is_open(cx: &mut VisualTestContext) -> bool {
        shows(cx, "MENU_ITEM-None")
    }

    pub(super) fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds(selector).is_some()
    }

    /// A menu takes the focus two frames after it opens.
    pub(super) fn settle(cx: &mut VisualTestContext) {
        for _ in 0..2 {
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
    }

    /// Enter carries the base keymap's `menu::Confirm`, Space no action.
    pub(super) fn focus_dropdown(cx: &mut VisualTestContext) {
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

    pub(super) fn set_fake_fs(cx: &mut TestAppContext) {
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

#[cfg(test)]
mod dropdown_tests {
    use super::tests::*;
    use super::*;
    use crate::{SettingField, SettingsUiFile, SettingsWindow};
    use gpui::{Context, Entity, TestAppContext, VisualTestContext};
    use settings::SettingsStore;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static DEVICE_WRITES: AtomicUsize = AtomicUsize::new(0);

    /// The input device row as the settings window draws it, with no hardware read.
    struct AudioRow {
        settings_window: Entity<SettingsWindow>,
        /// Only the control, to measure it.
        bare: bool,
    }

    fn device_field() -> SettingField<settings::AudioInputDeviceName> {
        SettingField {
            organization_override: None,
            json_path: Some("audio.experimental.input_audio_device"),
            pick: |settings| settings.audio.as_ref()?.input_audio_device.as_ref(),
            write: |_, _, _| {
                DEVICE_WRITES.fetch_add(1, Ordering::SeqCst);
            },
        }
    }

    impl Render for AudioRow {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let bare = self.bare;
            self.settings_window.update(cx, |settings_window, cx| {
                let control = crate::pages::render_input_audio_device_dropdown(
                    device_field(),
                    SettingsUiFile::User,
                    None,
                    "Input Audio Device",
                    "",
                    window,
                    cx,
                );
                if bare {
                    let control = div().flex_none().child(control);
                    return v_flex()
                        .items_start()
                        .child(control.debug_selector(|| "audio".into()))
                        .into_any_element();
                }
                let item = crate::SettingItem {
                    title: "Input Audio Device",
                    description: "Select input audio device",
                    field: Box::new(device_field()),
                    metadata: None,
                    files: crate::USER,
                };
                let row = crate::render_settings_item(
                    settings_window,
                    &item,
                    SettingsUiFile::User,
                    control,
                    false,
                    cx,
                );
                let page = v_flex().size_full().child(div().px_8().child(row));
                crate::zenith_pages::page_frame(page, cx).into_any_element()
            })
        }
    }

    /// Opens the row with one input device, chosen when `chosen` is set.
    fn audio_row<'a>(
        cx: &'a mut TestAppContext,
        device: &str,
        chosen: bool,
        bare: bool,
    ) -> &'a mut VisualTestContext {
        probe(cx, false);
        set_fake_fs(cx);
        cx.update(|cx| {
            workspace::AppState::set_global(workspace::AppState::test(cx), cx);
            let id = cpal::DeviceId::new(cpal::default_host().id(), "test-device");
            let desc = cpal::DeviceDescriptionBuilder::new(device)
                .direction(cpal::DeviceDirection::Input)
                .build();
            if chosen {
                let json = serde_json::json!({
                    "ui_font_size": 16,
                    "audio": { "experimental.input_audio_device": id.to_string() },
                });
                cx.update_global(|store: &mut SettingsStore, cx| {
                    let _ = store.set_user_settings(&json.to_string(), cx);
                });
            }
            let devices = vec![audio::AudioDeviceInfo { id, desc }];
            cx.set_global(audio::AvailableAudioDevices(devices));
        });
        let (_, cx) = cx.add_window_view(|window, cx| AudioRow {
            settings_window: cx.new(|cx| SettingsWindow::test(window, cx)),
            bare,
        });
        cx.run_until_parked();
        cx
    }

    #[gpui::test]
    fn test_the_audio_dropdown_has_the_boards_size(cx: &mut TestAppContext) {
        let cx = audio_row(cx, "Desk Mic", false, true);
        let size = cx.debug_bounds("audio").unwrap().size;
        assert_eq!(size, gpui::size(px(170.), px(26.)));
    }

    #[gpui::test]
    fn test_a_long_device_name_stays_inside_the_page(cx: &mut TestAppContext) {
        let cx = audio_row(cx, LONG, true, false);
        cx.simulate_resize(gpui::size(crate::CONTENT_MIN_WIDTH, px(400.)));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let value = cx.debug_bounds("zenith-select-value").expect("the value");
        let chevron = cx
            .debug_bounds("zenith-select-chevron")
            .expect("the chevron");
        // The trigger ends 9 px after the chevron; the page's content ends 40 px from the edge.
        assert!(chevron.right() + px(9.) <= px(360.), "{chevron:?}");
        assert!(value.left() >= px(49.), "{value:?}");
    }

    /// With the trigger focused: nothing opens before Enter is released, and the Enter that
    /// chooses an entry, held on, neither opens the menu again nor chooses again.
    fn open_and_choose_holding_enter(
        cx: &mut VisualTestContext,
        entry: &'static str,
        chosen: impl Fn() -> usize,
    ) {
        key_down(cx, "enter", false);
        key_down(cx, "enter", true);
        assert!(!shows(cx, entry), "not before the release");
        key_up(cx, "enter");
        assert!(shows(cx, entry), "the menu");
        settle(cx);
        key_down(cx, "enter", false);
        assert_eq!(chosen(), 1);
        for _ in 0..3 {
            key_down(cx, "enter", true);
        }
        key_up(cx, "enter");
        assert!(!shows(cx, entry), "still closed");
        assert_eq!(chosen(), 1);
    }

    #[gpui::test]
    fn test_the_audio_dropdown_takes_a_held_enter_once(cx: &mut TestAppContext) {
        let cx = audio_row(cx, "Desk Mic", false, true);
        DEVICE_WRITES.store(0, Ordering::SeqCst);
        // What Tab does.
        focus_dropdown(cx);
        open_and_choose_holding_enter(cx, "MENU_ITEM-System Default", || {
            DEVICE_WRITES.load(Ordering::SeqCst)
        });
    }

    // new type: begin
    struct SubtleProbe(Rc<RefCell<usize>>);

    impl Render for SubtleProbe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let chosen = self.0.clone();
            let menu = ContextMenu::build(window, cx, move |menu, _, _| {
                menu.entry("Only", None, move |_, _| *chosen.borrow_mut() += 1)
            });
            let trigger = DropdownMenu::new("subtle", "+1", menu)
                .style(DropdownStyle::Subtle)
                .trigger_tooltip(ui::Tooltip::text("More"));
            v_flex().child(trigger)
        }
    }

    #[gpui::test]
    fn test_the_segment_takes_a_held_enter_once(cx: &mut TestAppContext) {
        probe(cx, false);
        let chosen = Rc::new(RefCell::new(0));
        let count = chosen.clone();
        let (_, cx) = cx.add_window_view(|_, _| SubtleProbe(count));
        cx.run_until_parked();
        focus_dropdown(cx);
        open_and_choose_holding_enter(cx, "MENU_ITEM-Only", || *chosen.borrow());
    }
    // new type: end

    #[test]
    fn test_the_pages_use_the_forks_dropdown() {
        let sources = [
            include_str!("../settings_ui.rs"),
            include_str!("../pages/audio_input_output_setup.rs"),
            include_str!("../pages/edit_prediction_provider_setup.rs"),
            include_str!("../pages/llm_providers_page.rs"),
        ];
        for (ix, source) in sources.iter().enumerate() {
            let imports_it = source.split("use ui::").skip(1).any(|import| {
                let names = import.split(';').next().unwrap_or_default();
                names
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|name| name == "DropdownMenu")
            });
            assert!(!imports_it, "file {ix} imports ui::DropdownMenu");
        }
    }
}

#[cfg(test)]
mod file_tests {
    use super::tests::{settle, shows};
    use crate::{
        SettingField, SettingItem, SettingsPageItem, SettingsWindow, SubPage, SubPageLink,
    };
    use fs::Fs as _;
    use gpui::{
        AppContext as _, BorrowAppContext as _, Entity, Modifiers, TestAppContext,
        VisualContext as _, VisualTestContext,
    };
    use settings::SettingsStore;
    use std::{path::PathBuf, sync::Arc};

    const USER_SEGMENT: &str = "zenith-settings-file-User";
    const PROJECT_SEGMENT: &str = "zenith-settings-file-project";

    fn soft_wrap_link() -> SubPageLink {
        SubPageLink {
            title: "PHP".into(),
            r#type: Default::default(),
            description: None,
            search_aliases: &[],
            json_path: Some("test.php"),
            in_json: false,
            files: crate::USER | crate::PROJECT,
            render: |this, scroll_handle, window, cx| {
                let items = [SettingsPageItem::SettingItem(SettingItem {
                    title: "Soft Wrap",
                    description: "How to soft-wrap long lines of text.",
                    field: Box::new(SettingField {
                        organization_override: None,
                        json_path: Some("soft_wrap"),
                        pick: |settings| settings.project.all_languages.defaults.soft_wrap.as_ref(),
                        write: |settings, value, _| {
                            settings.project.all_languages.defaults.soft_wrap = value;
                        },
                    }),
                    metadata: None,
                    files: crate::USER | crate::PROJECT,
                })];
                gpui::IntoElement::into_any_element(this.render_sub_page_items(
                    items.iter().enumerate(),
                    scroll_handle,
                    window,
                    cx,
                ))
            },
        }
    }

    fn project_file() -> PathBuf {
        PathBuf::from("/project/.zenith/settings.json")
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        assert!(shows(cx, selector), "{selector}");
        let center = cx.debug_bounds(selector).unwrap().center();
        cx.simulate_click(center, Modifiers::none());
        cx.run_until_parked();
    }

    fn open_dropdown(cx: &mut VisualTestContext) {
        click(cx, "zenith-select-value");
        assert!(shows(cx, "MENU_ITEM-Editor Width"), "the menu");
        settle(cx);
    }

    /// The settings window over a project, on a sub-page with one enum dropdown, with the file
    /// at `first` chosen before the dropdown is drawn for the first time.
    async fn sub_page<'a>(
        cx: &'a mut TestAppContext,
        first: usize,
        project_settings: &str,
    ) -> (
        Arc<fs::FakeFs>,
        Entity<SettingsWindow>,
        &'a mut VisualTestContext,
    ) {
        let app_state = cx.update(|cx| {
            crate::test::register_settings(cx);
            crate::init_renderers(cx);
            let queue = crate::ProjectSettingsUpdateQueue::new(cx);
            cx.set_global(queue);
            let app_state = workspace::AppState::test(cx);
            workspace::AppState::set_global(app_state.clone(), cx);
            <dyn fs::Fs>::set_global(app_state.fs.clone(), cx);
            cx.update_global(|store: &mut SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{"ui_font_size": 16}"#, cx);
            });
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree(
            paths::config_dir(),
            serde_json::json!({"settings.json": "{}"}),
        )
        .await;
        fs.insert_tree(
            "/project",
            serde_json::json!({".zenith": {"settings.json": project_settings}}),
        )
        .await;
        let project = cx.update(|cx| {
            project::Project::local(
                app_state.client.clone(),
                app_state.managed_resources.clone(),
                app_state.user_store.clone(),
                app_state.languages.clone(),
                app_state.fs.clone(),
                None,
                project::LocalProjectFlags::default(),
                cx,
            )
        });
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree("/project", true, cx)
            })
            .await
            .expect("a worktree");
        let (_, vcx) = cx.add_window_view(|window, cx| {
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
        let workspace = vcx
            .window_handle()
            .downcast::<workspace::MultiWorkspace>()
            .unwrap();
        vcx.run_until_parked();
        let (settings_window, cx) =
            cx.add_window_view(|window, cx| SettingsWindow::new(Some(workspace), window, cx));
        cx.run_until_parked();
        settings_window.update_in(cx, |view, window, cx| {
            let entry = view
                .navbar_entries
                .iter()
                .position(|entry| entry.is_root && entry.title == "Languages & Tools")
                .expect("the page");
            view.open_navbar_entry_page(entry);
            view.change_file(first, window, cx);
            view.open_navbar_entry_page(entry);
            view.sub_page_stack
                .push(SubPage::new(soft_wrap_link(), "Languages".into()));
            cx.notify();
        });
        cx.run_until_parked();
        (fs, settings_window, cx)
    }

    /// Whether the user file and the project file hold the chosen value.
    async fn written(fs: &fs::FakeFs) -> (bool, bool) {
        let holds = |text: String| text.contains("editor_width");
        (
            holds(fs.load(paths::settings_file()).await.unwrap()),
            holds(fs.load(&project_file()).await.unwrap()),
        )
    }

    #[gpui::test]
    async fn test_a_choice_goes_to_the_project_after_a_switch(cx: &mut TestAppContext) {
        let (fs, _, cx) = sub_page(cx, 0, "{}").await;
        click(cx, PROJECT_SEGMENT);
        open_dropdown(cx);
        click(cx, "MENU_ITEM-Editor Width");
        assert_eq!(written(&fs).await, (false, true), "(user, project)");
    }

    #[gpui::test]
    async fn test_a_choice_goes_to_the_user_file_after_a_switch(cx: &mut TestAppContext) {
        let (fs, _, cx) = sub_page(cx, 1, "{}").await;
        click(cx, USER_SEGMENT);
        open_dropdown(cx);
        click(cx, "MENU_ITEM-Editor Width");
        assert_eq!(written(&fs).await, (true, false), "(user, project)");
    }

    /// Each file has its own rows, so the menu of the file shown before closes and writes nothing.
    #[gpui::test]
    async fn test_an_open_menu_closes_when_the_file_changes(cx: &mut TestAppContext) {
        let (fs, settings_window, cx) = sub_page(cx, 0, r#"{"soft_wrap": "bounded"}"#).await;
        open_dropdown(cx);
        settings_window.update_in(cx, |view, window, cx| {
            view.change_file_in_sub_page(1, window, cx)
        });
        cx.run_until_parked();
        assert!(!shows(cx, "MENU_ITEM-Editor Width"), "the menu closed");
        assert_eq!(written(&fs).await, (false, false), "(user, project)");
    }
}
