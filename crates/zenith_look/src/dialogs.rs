// SPDX-License-Identifier: GPL-3.0-or-later
//! Zenith's prompts (UI-55 55.2): every `window.prompt` (Save changes, delete, quit) is drawn
//! as a board 14 `AlertDialog` instead of a native alert or `ui_prompt`'s card. Callers are not
//! touched: only the prompt builder is replaced.
//!
//! Answer order: `answers[0]` is the default (as on `NSAlert`) and sits rightmost as the primary
//! button, so the footer is built in reverse. Every click answers the button's original index.
//! Esc and cmd-. answer the first Cancel and nothing else: never a destructive answer.

use std::collections::HashMap;

use gpui::{
    App, Decorations, EventEmitter, FocusHandle, Focusable, Global, PromptButton, PromptHandle,
    PromptLevel, PromptResponse, RenderablePromptHandle, ScrollHandle, SharedString, Window,
    WindowId, black, div, point, prelude::*, px,
};
use settings::{Settings, SettingsStore};
use theme::ClientDecorationsExt;
use theme_settings::ThemeSettings;
use ui::prelude::*;
use workspace::WorkspaceSettings;
use zenith_ui::{AlertDialog, Tone, ZButton};

/// Key context of the prompt; `assets/keymaps/zenith.json` binds cmd-. and the arrows in it.
const PROMPT_CONTEXT: &str = "Prompt";

pub(crate) fn init(cx: &mut App) {
    apply(cx);
    // Registered after `ui_prompt`'s own observer (`main.rs` calls it first), so this one wins.
    cx.observe_global::<SettingsStore>(apply).detach();
}

fn apply(cx: &mut App) {
    let native = WorkspaceSettings::get_global(cx).use_system_prompts
        && cfg!(not(any(target_os = "linux", target_os = "freebsd")));
    if native {
        cx.reset_prompt_builder();
    } else {
        cx.set_prompt_builder(zenith_prompt);
    }
}

/// The answer Esc and cmd-. give: the first `Cancel` button, else the first one labelled
/// "Cancel". `None` leaves the prompt open.
pub(crate) fn cancel_index(actions: &[PromptButton]) -> Option<usize> {
    actions
        .iter()
        .position(PromptButton::is_cancel)
        .or_else(|| actions.iter().position(|a| a.label() == "Cancel"))
}

fn tone_for(level: PromptLevel) -> Tone {
    match level {
        PromptLevel::Info => Tone::Info,
        PromptLevel::Warning => Tone::Warn,
        PromptLevel::Critical => Tone::Error,
    }
}

/// The element each window had focused before its first prompt. A prompt that replaces another
/// keeps the first one's entry, so focus returns there and not to the replaced prompt.
#[derive(Default)]
struct FocusToRestore(HashMap<WindowId, FocusHandle>);

impl Global for FocusToRestore {}

/// The dialog's title and message: the prompt's message and its non-empty detail.
fn alert_parts(message: &str, detail: Option<&str>) -> (SharedString, Option<SharedString>) {
    (
        SharedString::from(message.to_string()),
        detail
            .filter(|text| !text.is_empty())
            .map(|text| SharedString::from(text.to_string())),
    )
}

fn zenith_prompt(
    level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    actions: &[PromptButton],
    handle: PromptHandle,
    window: &mut Window,
    cx: &mut App,
) -> RenderablePromptHandle {
    let (title, detail) = alert_parts(message, detail);
    let focused = window.focused(cx);
    if !window.has_active_prompt() {
        let restore = &mut cx.default_global::<FocusToRestore>().0;
        match focused {
            Some(handle) => restore.insert(window.window_handle().window_id(), handle),
            None => restore.remove(&window.window_handle().window_id()),
        };
    }
    let view = cx.new(|cx| ZenithPrompt {
        level,
        title,
        detail,
        labels: actions.iter().map(|a| a.label().clone()).collect(),
        cancel: cancel_index(actions),
        focus: cx.focus_handle(),
        buttons: (0..actions.len()).map(|_| cx.focus_handle()).collect(),
        scroll: ScrollHandle::new(),
        #[cfg(test)]
        rendered_tone: Default::default(),
        #[cfg(test)]
        rendered_hint_hidden: Default::default(),
    });
    #[cfg(test)]
    cx.set_global(tests::LastPrompt(view.downgrade()));
    handle.with_view(view, window, cx)
}

struct ZenithPrompt {
    level: PromptLevel,
    title: SharedString,
    detail: Option<SharedString>,
    labels: Vec<SharedString>,
    cancel: Option<usize>,
    focus: FocusHandle,
    /// One focus handle per answer, in answer order: Enter answers the focused one.
    buttons: Vec<FocusHandle>,
    /// The scrolling detail text; Up, Down, Home and End move it.
    scroll: ScrollHandle,
    /// The tone the last render gave the dialog.
    #[cfg(test)]
    rendered_tone: std::cell::Cell<Option<Tone>>,
    /// Whether the last render hid the default button's "↵" hint.
    #[cfg(test)]
    rendered_hint_hidden: std::cell::Cell<Option<bool>>,
}

impl ZenithPrompt {
    fn answer(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PromptResponse(ix));
        // `with_view` gives focus back to what had it when this prompt was built, which for a
        // replacing prompt is the dead first one: put it where it was before the first prompt.
        let id = window.window_handle().window_id();
        if let Some(handle) = cx.default_global::<FocusToRestore>().0.remove(&id) {
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.answer(0, window, cx);
    }

    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.cancel {
            self.answer(ix, window, cx);
        }
    }

    /// Scrolls the detail text by `dy` (positive = down), within its limits.
    fn scroll_by(&mut self, dy: Pixels, cx: &mut Context<Self>) {
        let offset = self.scroll.offset();
        let max = self.scroll.max_offset().y;
        self.scroll
            .set_offset(point(offset.x, (offset.y - dy).clamp(-max, px(0.))));
        cx.notify();
    }

    fn select_next(&mut self, _: &menu::SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll_by(window.line_height(), cx);
    }

    fn select_previous(
        &mut self,
        _: &menu::SelectPrevious,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scroll_by(-window.line_height(), cx);
    }

    fn select_first(&mut self, _: &menu::SelectFirst, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_by(-px(f32::MAX), cx);
    }

    fn select_last(&mut self, _: &menu::SelectLast, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_by(px(f32::MAX), cx);
    }
}

impl Render for ZenithPrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.labels.len();
        let tone = tone_for(self.level);
        #[cfg(test)]
        self.rendered_tone.set(Some(tone));
        // Enter answers the focused button; the "↵" hint belongs to the default only while
        // none of the others has focus. Its space is always reserved (it is drawn transparent
        // otherwise), so the buttons never change width or move when focus does.
        let other_focused = self.buttons.iter().skip(1).any(|b| b.is_focused(window));
        #[cfg(test)]
        self.rendered_hint_hidden.set(Some(other_focused));
        let mut dialog = AlertDialog::new(
            "zenith-prompt-dialog",
            tone,
            self.title.clone(),
            &self.focus,
        )
        .scroll_handle(&self.scroll)
        .when_some(self.detail.clone(), |d, detail| d.message(detail));
        // Reversed: the default answer is rightmost. Tab runs left to right.
        for ix in (0..count).rev() {
            let id = ("zenith-prompt-button", ix);
            let label = self.labels[ix].clone();
            let button = if ix == 0 {
                ZButton::primary(id, label)
                    .key_hint("↵")
                    .key_hint_hidden(other_focused)
            } else {
                ZButton::secondary(id, label)
            };
            dialog = dialog.footer(
                div()
                    .debug_selector(move || format!("zenith-prompt-button-{ix}"))
                    .child(
                        button
                            .medium()
                            .track_focus(&self.buttons[ix])
                            .tab_index((count - 1 - ix) as isize)
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.answer(ix, window, cx)),
                            ),
                    ),
            );
        }

        let decorations = window.window_decorations();
        let inset = window.client_inset().unwrap_or(Pixels::ZERO);
        let ui_font = ThemeSettings::get_global(cx).ui_font.family.clone();

        // The scrim is `ui_prompt`'s: black 0.2, inset by the client decorations.
        div().size_full().child(
            v_flex()
                .occlude()
                .absolute()
                .inset_0()
                .bg(black().opacity(0.2))
                .map(|this| match decorations {
                    Decorations::Server => this,
                    Decorations::Client { tiling } => this
                        .when(!tiling.top, |this| this.top(inset))
                        .when(!tiling.bottom, |this| this.bottom(inset))
                        .when(!tiling.left, |this| this.left(inset))
                        .when(!tiling.right, |this| this.right(inset))
                        .rounded_client_corners(tiling),
                })
                .items_center()
                .justify_center()
                .child(
                    v_flex()
                        .key_context(PROMPT_CONTEXT)
                        .debug_selector(|| "zenith-prompt".into())
                        .cursor_default()
                        .font_family(ui_font)
                        .on_action(cx.listener(Self::confirm))
                        .on_action(cx.listener(Self::cancel))
                        .on_action(cx.listener(Self::select_next))
                        .on_action(cx.listener(Self::select_previous))
                        .on_action(cx.listener(Self::select_first))
                        .on_action(cx.listener(Self::select_last))
                        .child(dialog),
                ),
        )
    }
}

impl EventEmitter<PromptResponse> for ZenithPrompt {}

impl Focusable for ZenithPrompt {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Entity, Global, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, WeakEntity, size,
    };
    use settings::{KeymapFile, KeymapFileLoadResult};
    use theme::Appearance;

    pub(super) struct LastPrompt(pub WeakEntity<ZenithPrompt>);
    impl Global for LastPrompt {}

    const LIGHT: &str = "One Light";
    const DARK: &str = "Zenith Dark";
    const REAL_SIZES: [(f32, f32); 3] = [(1000., 700.), (1400., 900.), (1000., 420.)];

    /// A keymap file of this checkout. `load_asset` would read the assets of the checkout that
    /// holds the shared target dir, and would not see this branch's bindings.
    fn keymap(file: &str, cx: &App) -> Vec<gpui::KeyBinding> {
        let path = format!("{}/../../assets/keymaps/{file}", env!("CARGO_MANIFEST_DIR"));
        let content = std::fs::read_to_string(&path).expect(file);
        match KeymapFile::load(&content, cx) {
            KeymapFileLoadResult::Success { key_bindings }
            | KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => key_bindings,
            KeymapFileLoadResult::JsonParseFailure { error } => panic!("{file}: {error}"),
        }
    }

    struct Host {
        editor: FocusHandle,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(div().id("editor").track_focus(&self.editor).size_full())
        }
    }

    /// Settings, themes and the real base and Zenith keymaps; `use_system_prompts` is false.
    fn init_app(cx: &mut TestAppContext, with_ui_prompt: bool) {
        init_app_defaults(cx, with_ui_prompt);
        set_system_prompts(cx, false);
    }

    /// As `init_app`, but `use_system_prompts` is whatever `default.json` says.
    fn init_app_defaults(cx: &mut TestAppContext, with_ui_prompt: bool) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            zenith_ui::init(cx);
            menu::init();
            let mut bindings = keymap("default-macos.json", cx);
            bindings.extend(keymap("zenith.json", cx));
            cx.bind_keys(bindings);
            if with_ui_prompt {
                ui_prompt::init(cx);
            }
            init(cx);
        });
        cx.run_until_parked();
    }

    fn set_system_prompts(cx: &mut TestAppContext, on: bool) {
        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |s| s.workspace.use_system_prompts = Some(on))
            })
        });
        cx.run_until_parked();
    }

    fn set_theme(cx: &mut VisualTestContext, name: &'static str, appearance: Appearance) {
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |s| {
                    theme_settings::set_theme(s, name, appearance, appearance)
                })
            })
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| cx.theme().name.to_string()), name);
    }

    fn open(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
        open_with(cx, false)
    }

    fn open_with(
        cx: &mut TestAppContext,
        with_ui_prompt: bool,
    ) -> (Entity<Host>, &mut VisualTestContext) {
        init_app(cx, with_ui_prompt);
        let (host, cx) = cx.add_window_view(|_, cx| Host {
            editor: cx.focus_handle(),
        });
        cx.run_until_parked();
        (host, cx)
    }

    fn save_buttons() -> Vec<PromptButton> {
        vec![
            PromptButton::ok("Save"),
            PromptButton::new("Don't Save"),
            PromptButton::cancel("Cancel"),
        ]
    }

    fn prompt(
        cx: &mut VisualTestContext,
        detail: Option<&str>,
        buttons: &[PromptButton],
    ) -> futures::channel::oneshot::Receiver<usize> {
        let rx = cx.update(|window, cx| {
            window.prompt(PromptLevel::Warning, "Save changes?", detail, buttons, cx)
        });
        cx.run_until_parked();
        draw(cx);
        rx
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn key_up(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    /// `Ok(Some(ix))` answered, `Ok(None)` still open, `Err` the prompt was dropped.
    fn answer(
        rx: &mut futures::channel::oneshot::Receiver<usize>,
    ) -> Result<Option<usize>, futures::channel::oneshot::Canceled> {
        rx.try_recv()
    }

    fn shown(cx: &mut VisualTestContext) -> bool {
        draw(cx);
        cx.debug_bounds("zenith-prompt").is_some()
    }

    #[test]
    fn test_cancel_index() {
        let three = [
            PromptButton::ok("Save"),
            PromptButton::new("Don't Save"),
            PromptButton::cancel("Cancel"),
        ];
        assert_eq!(cancel_index(&three), Some(2));
        let none = [PromptButton::new("Overwrite"), PromptButton::new("Keep")];
        assert_eq!(cancel_index(&none), None);
        assert_eq!(cancel_index(&[PromptButton::new("Cancel")]), Some(0));
    }

    #[test]
    fn test_tone_for_level() {
        assert_eq!(tone_for(PromptLevel::Info), Tone::Info);
        assert_eq!(tone_for(PromptLevel::Warning), Tone::Warn);
        assert_eq!(tone_for(PromptLevel::Critical), Tone::Error);
    }

    #[gpui::test]
    async fn test_prompt_uses_zenith_renderer(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let _rx = prompt(cx, Some("x.php"), &save_buttons());
        assert!(shown(cx));
        assert!(cx.update(|window, _| window.has_active_prompt()));
        assert!(!cx.has_pending_prompt());
    }

    #[gpui::test]
    async fn test_enter_answers_default(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut rx = prompt(cx, Some("x.php"), &save_buttons());
        cx.simulate_keystrokes("enter");
        assert_eq!(answer(&mut rx), Ok(Some(0)));
        assert!(!cx.update(|window, _| window.has_active_prompt()));
    }

    #[gpui::test]
    async fn test_escape_answers_cancel(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut rx = prompt(cx, Some("x.php"), &save_buttons());
        cx.simulate_keystrokes("escape");
        assert_eq!(answer(&mut rx), Ok(Some(2)));
    }

    #[gpui::test]
    async fn test_cmd_period_answers_cancel(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut rx = prompt(cx, Some("x.php"), &save_buttons());
        cx.simulate_keystrokes("cmd-.");
        assert_eq!(answer(&mut rx), Ok(Some(2)));
    }

    #[gpui::test]
    async fn test_escape_without_cancel_does_nothing(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let buttons = [PromptButton::new("Overwrite"), PromptButton::new("Keep")];
        let mut rx = prompt(cx, None, &buttons);
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("cmd-.");
        assert_eq!(answer(&mut rx), Ok(None));
        assert!(shown(cx));
    }

    #[gpui::test]
    async fn test_escape_on_destructive_button_answers_cancel(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut rx = prompt(cx, Some("x.php"), &save_buttons());
        // Tab order is Cancel, Don't Save, Save: the second stop is the destructive one.
        cx.simulate_keystrokes("tab tab");
        cx.simulate_keystrokes("escape");
        assert_eq!(answer(&mut rx), Ok(Some(2)));
    }

    #[gpui::test]
    async fn test_tab_order_maps_original_index(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        for (keys, expected) in [
            ("tab", 2),
            ("tab tab", 1),
            ("tab tab tab", 0),
            // Past the last button Tab wraps to the first.
            ("tab tab tab tab", 2),
        ] {
            let mut rx = prompt(cx, Some("x.php"), &save_buttons());
            cx.simulate_keystrokes(keys);
            cx.simulate_keystrokes("space");
            key_up(cx, "space");
            assert_eq!(answer(&mut rx), Ok(Some(expected)), "{keys}");
        }
    }

    #[gpui::test]
    async fn test_enter_on_focused_button_answers_that_button(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut rx = prompt(cx, Some("x.php"), &save_buttons());
        cx.simulate_keystrokes("tab tab");
        cx.simulate_keystrokes("enter");
        key_up(cx, "enter");
        assert_eq!(answer(&mut rx), Ok(Some(1)));
    }

    #[gpui::test]
    async fn test_focus_returns_after_answer(cx: &mut TestAppContext) {
        let (host, cx) = open(cx);
        let editor = host.read_with(cx, |host, _| host.editor.clone());
        cx.update(|window, cx| editor.focus(window, cx));
        assert!(cx.update(|window, _| editor.is_focused(window)));
        let _rx = prompt(cx, Some("x.php"), &save_buttons());
        assert!(!cx.update(|window, _| editor.is_focused(window)));
        cx.simulate_keystrokes("escape");
        assert!(cx.update(|window, _| editor.is_focused(window)));
    }

    #[test]
    fn test_prompt_alert_parts() {
        // The title and the detail reach the AlertDialog, which gives them to the accessibility
        // tree as the dialog's label and description (role AlertDialog, `surface.rs`).
        let (title, detail) = alert_parts("Save changes?", Some("x.php"));
        assert_eq!(title, "Save changes?");
        assert_eq!(detail.as_deref(), Some("x.php"));
        assert_eq!(alert_parts("Quit?", Some("")).1, None);
    }

    #[gpui::test]
    async fn test_second_prompt_replaces_first_without_panic(cx: &mut TestAppContext) {
        let (host, cx) = open(cx);
        let editor = host.read_with(cx, |host, _| host.editor.clone());
        cx.update(|window, cx| editor.focus(window, cx));
        let mut first = prompt(cx, Some("a.php"), &save_buttons());
        let mut second = prompt(cx, Some("b.php"), &save_buttons());
        assert_eq!(answer(&mut first), Err(futures::channel::oneshot::Canceled));
        assert!(shown(cx));
        assert_eq!(answer(&mut second), Ok(None));
        cx.simulate_keystrokes("enter");
        assert_eq!(answer(&mut second), Ok(Some(0)));
        // Focus goes back to what had it before the first prompt, not to the dead first prompt.
        assert!(cx.update(|window, _| editor.is_focused(window)));
    }

    /// Every button's bounds, in answer order.
    fn button_bounds(cx: &mut VisualTestContext) -> Vec<gpui::Bounds<Pixels>> {
        draw(cx);
        [
            "zenith-prompt-button-0",
            "zenith-prompt-button-1",
            "zenith-prompt-button-2",
        ]
        .into_iter()
        .map(|selector| cx.debug_bounds(selector).expect(selector))
        .collect()
    }

    #[gpui::test]
    async fn test_buttons_do_not_move_when_focus_moves(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut rx = prompt(cx, Some("x.php"), &save_buttons());
        let at_open = button_bounds(cx);
        let hint_hidden = |cx: &mut VisualTestContext| {
            // The hint is laid out in every state; the prompt says whether it is drawn.
            assert!(cx.debug_bounds("zenith-prompt-button-0-hint").is_some());
            cx.update(|_, cx| {
                cx.global::<LastPrompt>()
                    .0
                    .upgrade()
                    .expect("prompt")
                    .read(cx)
                    .rendered_hint_hidden
                    .get()
            })
        };
        assert_eq!(hint_hidden(cx), Some(false));
        // Tab walks Cancel, Don't Save, Save, and wraps: the "↵" hint comes and goes on Save,
        // but no button may change width or position (owner feedback 2026-12-05).
        for (keys, hidden) in [
            ("tab", true),
            ("tab", true),
            ("tab", false),
            ("tab", true),
            ("shift-tab", false),
        ] {
            cx.simulate_keystrokes(keys);
            assert_eq!(button_bounds(cx), at_open, "after {keys}");
            assert_eq!(hint_hidden(cx), Some(hidden), "hint after {keys}");
        }
        // Enter on the focused button still answers that button.
        cx.simulate_keystrokes("enter");
        key_up(cx, "enter");
        assert_eq!(answer(&mut rx), Ok(Some(0)));
    }

    #[gpui::test]
    async fn test_arrows_move_focus_and_do_not_scroll(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        cx.simulate_resize(size(px(1000.), px(420.)));
        let mut rx = prompt(cx, Some(&lines(60)), &save_buttons());
        let scroll = cx.update(|_, cx| {
            cx.global::<LastPrompt>()
                .0
                .upgrade()
                .expect("prompt")
                .read(cx)
                .scroll
                .clone()
        });
        assert!(scroll.max_offset().y > px(100.));
        // Right steps to the next button, Left to the previous one; h and l do not scroll.
        cx.simulate_keystrokes("right right l left");
        assert_eq!(scroll.offset().y, px(0.));
        cx.simulate_keystrokes("end h");
        assert_eq!(scroll.offset().y, -scroll.max_offset().y);
        // Focus is on Cancel (right, right, left); one more right is "Don't Save".
        cx.simulate_keystrokes("home right");
        cx.simulate_keystrokes("space");
        key_up(cx, "space");
        assert_eq!(answer(&mut rx), Ok(Some(1)));
    }

    fn lines(n: usize) -> String {
        (1..=n)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[gpui::test]
    async fn test_prompt_size_at_real_windows(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        for theme in [(LIGHT, Appearance::Light), (DARK, Appearance::Dark)] {
            set_theme(cx, theme.0, theme.1);
            for (w, h) in REAL_SIZES {
                cx.simulate_resize(size(px(w), px(h)));
                let _rx = prompt(cx, Some(&lines(40)), &save_buttons());
                let window = gpui::Bounds::from_corners(point(px(0.), px(0.)), point(px(w), px(h)));
                let dialog = cx.debug_bounds("zenith-alert-dialog").expect("dialog");
                assert_eq!(dialog.size.width, px(440.), "{} {w}x{h}", theme.0);
                assert!(dialog.size.height <= px(h - 32.), "{} {w}x{h}", theme.0);
                assert!(window.contains(&dialog.origin), "{} {w}x{h}", theme.0);
                for ix in 0..3 {
                    let selector: &'static str = [
                        "zenith-prompt-button-0",
                        "zenith-prompt-button-1",
                        "zenith-prompt-button-2",
                    ][ix];
                    let button = cx.debug_bounds(selector).expect(selector);
                    assert_eq!(
                        button.size.height,
                        px(28.),
                        "{selector} {} {w}x{h}",
                        theme.0
                    );
                    assert!(
                        window.contains(&button.origin) && window.contains(&button.bottom_right()),
                        "{selector} {} {w}x{h}: {button:?}",
                        theme.0,
                    );
                }
                cx.simulate_keystrokes("escape");
            }
        }
    }

    #[gpui::test]
    async fn test_message_only_prompt_is_compact_and_wraps(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let ask = |cx: &mut VisualTestContext, message: &str| {
            let rx = cx.update(|window, cx| {
                window.prompt(PromptLevel::Warning, message, None, &save_buttons(), cx)
            });
            cx.run_until_parked();
            draw(cx);
            (rx, cx.debug_bounds("zenith-alert-dialog").expect("dialog"))
        };
        // Short title, no detail: board 53 proportions (14 px title, 28 px buttons).
        let (_rx, short) = ask(cx, "Unsaved changes");
        assert_eq!(short.size.width, px(440.));
        assert!(short.size.height <= px(120.), "{:?}", short.size);
        let title = cx.debug_bounds("zenith-alert-title").expect("title");
        // A 14 px title is 22.5 px tall; the old 16 px one was 26.
        assert!(title.size.height < px(24.), "{:?}", title.size);
        cx.simulate_keystrokes("escape");
        // Upstream's message-only prompt: the message is the title and wraps inside the width.
        let long =
            "This buffer contains unsaved edits. Do you want to save it before closing the tab?";
        let (_rx, wrapped) = ask(cx, long);
        assert_eq!(wrapped.size.width, px(440.));
        assert!(wrapped.size.height > short.size.height);
        assert!(wrapped.size.height <= px(180.), "{:?}", wrapped.size);
        for selector in ["zenith-prompt-button-0", "zenith-prompt-button-2"] {
            let b = cx.debug_bounds(selector).expect(selector);
            assert!(wrapped.contains(&b.origin) && wrapped.contains(&b.bottom_right()));
        }
    }

    #[gpui::test]
    async fn test_default_button_is_rightmost(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let _rx = prompt(cx, Some("x.php"), &save_buttons());
        let x = |cx: &mut VisualTestContext, ix: usize| {
            let selector: &'static str = [
                "zenith-prompt-button-0",
                "zenith-prompt-button-1",
                "zenith-prompt-button-2",
            ][ix];
            cx.debug_bounds(selector).expect(selector).origin.x
        };
        // Save (default) is rightmost, Cancel leftmost.
        assert!(x(cx, 2) < x(cx, 1));
        assert!(x(cx, 1) < x(cx, 0));
    }

    #[gpui::test]
    async fn test_prompt_colors_follow_theme(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        let mut backgrounds = Vec::new();
        for theme in [(LIGHT, Appearance::Light), (DARK, Appearance::Dark)] {
            set_theme(cx, theme.0, theme.1);
            let _rx = prompt(cx, Some("x.php"), &save_buttons());
            assert!(shown(cx), "{}", theme.0);
            // The tone the prompt gave the dialog when it rendered, not one the test picks.
            let tone = cx.update(|_, cx| {
                cx.global::<LastPrompt>()
                    .0
                    .upgrade()
                    .expect("prompt")
                    .read(cx)
                    .rendered_tone
                    .get()
            });
            assert_eq!(tone, Some(Tone::Warn), "{}", theme.0);
            let colors = cx.update(|_, cx| {
                zenith_ui::surface::alert_colors(tone.expect("rendered"), cx.theme())
            });
            let (background, warning) = cx.update(|_, cx| {
                (
                    cx.theme().colors().background,
                    cx.theme().status().warning_background,
                )
            });
            assert_eq!(colors.bg, background);
            assert_eq!(colors.tile_bg, warning);
            backgrounds.push(colors.bg);
            cx.simulate_keystrokes("escape");
        }
        assert_ne!(backgrounds[0], backgrounds[1]);
    }

    #[gpui::test]
    async fn test_default_settings_use_zenith_prompts(cx: &mut TestAppContext) {
        init_app_defaults(cx, true);
        assert!(!cx.update(|cx| WorkspaceSettings::get_global(cx).use_system_prompts));
        let mut hosts = Vec::new();
        for (theme, appearance) in [(LIGHT, Appearance::Light), (DARK, Appearance::Dark)] {
            let (host, cx) = cx.add_window_view(|_, cx| Host {
                editor: cx.focus_handle(),
            });
            hosts.push(host);
            cx.simulate_resize(size(px(1000.), px(700.)));
            set_theme(cx, theme, appearance);
            let _rx = prompt(cx, Some("x.php"), &save_buttons());
            assert!(shown(cx), "{theme}");
            assert!(cx.update(|window, _| window.has_active_prompt()), "{theme}");
            assert!(!cx.has_pending_prompt(), "{theme}");
            cx.simulate_keystrokes("escape");
        }
    }

    #[gpui::test]
    async fn test_renderer_survives_settings_change(cx: &mut TestAppContext) {
        // `ui_prompt` installs its own builder on every settings change; ours must still win.
        let (_, cx) = open_with(cx, true);
        set_theme(cx, DARK, Appearance::Dark);
        set_theme(cx, LIGHT, Appearance::Light);
        let _rx = prompt(cx, Some("x.php"), &save_buttons());
        assert!(shown(cx));
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    async fn test_system_prompts_true_keeps_default_builder(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |s| s.workspace.use_system_prompts = Some(true))
            })
        });
        cx.run_until_parked();
        let _rx = prompt(cx, Some("x.php"), &save_buttons());
        assert!(!shown(cx));
        assert!(!cx.update(|window, _| window.has_active_prompt()));
        assert!(cx.has_pending_prompt());
    }

    #[gpui::test]
    async fn test_long_detail_scrolls_from_the_keyboard(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        cx.simulate_resize(size(px(1000.), px(420.)));
        let _rx = prompt(cx, Some(&lines(60)), &save_buttons());
        let scroll = cx.update(|_, cx| {
            cx.global::<LastPrompt>()
                .0
                .upgrade()
                .expect("prompt")
                .read(cx)
                .scroll
                .clone()
        });
        let line = cx.update(|window, _| window.line_height());
        assert_eq!(scroll.offset().y, px(0.));
        assert!(scroll.max_offset().y > px(100.));

        cx.simulate_keystrokes("down");
        assert_eq!(scroll.offset().y, -line);
        cx.simulate_keystrokes("up");
        assert_eq!(scroll.offset().y, px(0.));
        cx.simulate_keystrokes("end");
        assert_eq!(scroll.offset().y, -scroll.max_offset().y);
        cx.simulate_keystrokes("home");
        assert_eq!(scroll.offset().y, px(0.));
        // The keys scroll only: the prompt is still open and Tab still reaches the buttons.
        assert!(shown(cx));
    }
}
