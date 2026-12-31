//! The tooltip chip of Zenith controls. Upstream's `ui::Tooltip` rounds with `rounded_lg()`
//! (a size that follows the UI font), which sat next to a 6 px button as a different corner.
//! This one takes the corner from the tokens: the same `R_CTL` as the control that raised it.

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Styled, Window};
use theme::ActiveTheme as _;
use ui::prelude::*;

use crate::tokens;

/// A project's text as the screen says it: control, invisible and bidirectional characters are
/// escaped, so that it cannot hide or reorder the text around it. The joiners between non-ASCII
/// letters (Bangla, Persian) stay.
// ponytail: the set of `zenith_trust`, `zenith_welcome` and `zenith_problems`, which have their
// own copies; move those here when next touched. `zenith_settings_sync` is stricter on purpose.
pub fn visible_text(text: &str) -> String {
    let mut shown = String::new();
    let mut characters = text.chars().peekable();
    let mut previous = '"';
    while let Some(character) = characters.next() {
        // Next to ASCII a joiner only hides.
        let hidden_joiner = matches!(character, '\u{200c}' | '\u{200d}')
            && (previous.is_ascii() || characters.peek().is_none_or(char::is_ascii));
        previous = character;
        match character {
            _ if hidden_joiner => shown.extend(character.escape_unicode()),
            '\u{ad}'
            | '\u{34f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e0fff}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}' => shown.extend(character.escape_unicode()),
            _ if character.is_control() => shown.extend(character.escape_unicode()),
            _ => shown.push(character),
        }
    }
    shown
}

pub struct ZTooltip {
    title: SharedString,
}

impl ZTooltip {
    /// `.tooltip(ZTooltip::text("Close"))`, a drop-in for `ui::Tooltip::text`.
    pub fn text(title: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let title = title.into();
        move |_, cx| {
            cx.new(|_| Self {
                title: title.clone(),
            })
            .into()
        }
    }
}

/// The chip's frame: surface, border, shadow and the `R_CTL` corner.
fn chip<E: Styled>(chip: E, cx: &App) -> E {
    let colors = cx.theme().colors();
    chip.bg(colors.elevated_surface_background)
        .rounded(tokens::R_CTL)
        .border_1()
        .border_color(colors.border_variant)
        .shadow(tokens::shadow_popup())
}

impl Render for ZTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui_font = theme::theme_settings(cx).ui_font(cx).clone();
        // The outer padding keeps the chip off the pointer, as upstream's does.
        let title = self.title.clone();
        div().pl_2().pt_2p5().child(
            chip(v_flex(), cx)
                // Lets a test see which tooltip is up.
                .debug_selector(move || format!("zenith-tooltip-{title}"))
                .font(ui_font)
                .text_size(tokens::FS_BASE)
                .text_color(cx.theme().colors().text)
                .py_1()
                .px_2()
                .child(div().max_w_72().child(self.title.clone())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AbsoluteLength;

    #[test]
    fn test_hidden_characters_are_shown_and_joined_letters_are_not_touched() {
        for hidden in [
            '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{200b}', '\u{2028}', '\u{2029}',
            '\n',
        ] {
            let shown = visible_text(&format!("a{hidden}b"));
            assert!(!shown.contains(hidden), "{shown:?}");
            assert_eq!(shown, format!("a{}b", hidden.escape_unicode()));
        }
        // Bangla (ra, joiner, virama, ya) and Persian (a non-joiner inside a word).
        for text in [
            "\u{9b0}\u{200d}\u{9cd}\u{9af}",
            "\u{645}\u{6cc}\u{200c}\u{62e}",
        ] {
            assert_eq!(visible_text(text), text);
        }
        assert_eq!(visible_text("ad\u{200d}min"), "ad\\u{200d}min");
    }

    #[gpui::test]
    fn test_chip_corner_is_the_button_corner(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let mut frame = chip(div(), cx);
            let radii = &frame.style().corner_radii;
            let want = Some(AbsoluteLength::Pixels(tokens::R_CTL));
            assert_eq!(radii.top_left, want);
            assert_eq!(radii.top_right, want);
            assert_eq!(radii.bottom_left, want);
            assert_eq!(radii.bottom_right, want);
        });
    }
}
