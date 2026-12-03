use gpui::{Action, FocusHandle, FontWeight, KeybindingKeystroke, SharedString, Window};
use ui::prelude::*;

use crate::tokens;

/// macOS glyphs in Apple order ⌃ ⌥ ⇧ ⌘, then the key (board 54 legend).
pub fn keystroke_glyphs(k: &KeybindingKeystroke) -> Vec<SharedString> {
    let m = k.modifiers();
    let mut out: Vec<SharedString> = Vec::new();
    if m.function {
        out.push("fn".into());
    }
    if m.control {
        out.push("⌃".into());
    }
    if m.alt {
        out.push("⌥".into());
    }
    if m.shift {
        out.push("⇧".into());
    }
    if m.platform {
        out.push("⌘".into());
    }
    out.push(key_glyph(k.key()));
    out
}

pub fn key_glyph(key: &str) -> SharedString {
    match key {
        "enter" => "↩".into(),
        "escape" => "esc".into(),
        "tab" => "⇥".into(),
        "backspace" => "⌫".into(),
        "delete" => "⌦".into(),
        "space" => "Space".into(),
        "shift" => "⇧".into(),
        "ctrl" | "control" => "⌃".into(),
        "alt" | "option" => "⌥".into(),
        "cmd" | "super" | "platform" => "⌘".into(),
        "up" => "↑".into(),
        "down" => "↓".into(),
        "left" => "←".into(),
        "right" => "→".into(),
        "pageup" => "⇞".into(),
        "pagedown" => "⇟".into(),
        "home" => "↖".into(),
        "end" => "↘".into(),
        k if k.chars().count() == 1 => k.to_uppercase().into(),
        k if k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_uppercase().into(),
        k => k.to_string().into(),
    }
}

#[derive(IntoElement)]
pub struct KeyCap {
    key: SharedString,
    large: bool,
}

impl KeyCap {
    pub fn new(key: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            large: false,
        }
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }
}

impl RenderOnce for KeyCap {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        h_flex()
            .justify_center()
            .h(if self.large {
                rems(22. / 16.)
            } else {
                rems(18. / 16.)
            })
            .min_w(rems(18. / 16.))
            .px(px(6.))
            .rounded(tokens::R_KEY)
            .border_1()
            .border_color(c.border_variant)
            .when(self.large, |d| d.border_b_2())
            .bg(c.background)
            .child(
                Label::new(self.key)
                    .size(LabelSize::Custom(tokens::FS_CAPS))
                    .weight(FontWeight::MEDIUM)
                    .color(Color::Muted),
            )
    }
}

/// One keycap per glyph of a binding.
#[derive(IntoElement)]
pub struct KeyCaps {
    keys: Vec<SharedString>,
    large: bool,
}

impl KeyCaps {
    pub fn new(keys: Vec<SharedString>) -> Self {
        Self { keys, large: false }
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// The action's highest-precedence binding in the focused context (first chord only).
    ///
    /// Only sees bindings with no context: while a view renders, the window's context stack
    /// is empty. For an action bound under a context (`ZenithWelcome`), use `for_action_in`.
    pub fn for_action(action: &dyn Action, window: &Window) -> Option<Self> {
        let binding = window.highest_precedence_binding_for_action(action)?;
        let first = binding.keystrokes().first()?;
        Some(Self::new(keystroke_glyphs(first)))
    }

    /// Like `for_action`, but in the context stack of `focus` (the handle of an element
    /// under the context the binding lives in), as `KeyBinding::for_action_in` does.
    pub fn for_action_in(
        action: &dyn Action,
        focus: &FocusHandle,
        window: &Window,
    ) -> Option<Self> {
        let binding = window.highest_precedence_binding_for_action_in(action, focus)?;
        let first = binding.keystrokes().first()?;
        Some(Self::new(keystroke_glyphs(first)))
    }
}

impl RenderOnce for KeyCaps {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        h_flex()
            .gap(px(2.))
            .children(self.keys.into_iter().map(|k| {
                let cap = KeyCap::new(k);
                if self.large { cap.large() } else { cap }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glyphs_follow_apple_order() {
        let k = KeybindingKeystroke::from_keystroke(gpui::Keystroke::parse("cmd-shift-f").unwrap());
        assert_eq!(
            keystroke_glyphs(&k),
            vec![SharedString::from("⇧"), "⌘".into(), "F".into()]
        );
        let k =
            KeybindingKeystroke::from_keystroke(gpui::Keystroke::parse("ctrl-alt-enter").unwrap());
        assert_eq!(
            keystroke_glyphs(&k),
            vec![SharedString::from("⌃"), "⌥".into(), "↩".into()]
        );
    }

    #[test]
    fn test_key_glyph_names() {
        assert_eq!(key_glyph("escape"), SharedString::from("esc"));
        assert_eq!(key_glyph("f12"), SharedString::from("F12"));
        assert_eq!(key_glyph("pagedown"), SharedString::from("⇟"));
        assert_eq!(key_glyph("k"), SharedString::from("K"));
    }
}
