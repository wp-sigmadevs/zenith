//! The terminal prompt's Nerd Font glyphs rely on a bundled font working as a
//! font fallback. gpui's Apple text system does that; these guard it across
//! upstream syncs. Run after any prompt or terminal glyph change.

use gpui::{Font, FontFallbacks, FontId, FontRun, FontWeight, PlatformTextSystem, font, px};
use std::sync::Arc;

fn bundled() -> Vec<&'static [u8]> {
    vec![
        include_bytes!("../../../assets/fonts/lilex/Lilex-Regular.ttf"),
        include_bytes!("../../../assets/fonts/lilex/Lilex-Bold.ttf"),
        // Bold first: insertion order must not decide which face a fallback gets.
        include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Bold.ttf"),
        include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf"),
        include_bytes!("../../../assets/fonts/symbols-nerd-font/SymbolsNerdFontMono-Regular.ttf"),
    ]
}

fn text_system(owned: bool) -> Arc<dyn PlatformTextSystem> {
    let fonts = gpui_platform::current_text_system();
    fonts
        .add_fonts(
            bundled()
                .into_iter()
                .map(|b| if owned { b.to_vec().into() } else { b.into() })
                .collect(),
        )
        .unwrap();
    fonts
}

fn face(family: &'static str, weight: FontWeight) -> Font {
    let mut face = font(family);
    face.weight = weight;
    face
}

/// Fonts `ch` is shaped with when the primary `Lilex` (at `weight`) has
/// `fallback` as its only configured fallback.
fn shaped_with(
    fonts: &dyn PlatformTextSystem,
    weight: FontWeight,
    fallback: &'static str,
    ch: char,
) -> Vec<FontId> {
    let mut primary = face("Lilex", weight);
    primary.fallbacks = Some(FontFallbacks(Arc::new(vec![fallback.into()])));
    let font_id = fonts.font_id(&primary).unwrap();
    let text = ch.to_string();
    let layout = fonts.layout_line(
        &text,
        px(16.),
        &[FontRun {
            font_id,
            len: text.len(),
        }],
    );
    layout.runs.iter().map(|run| run.font_id).collect()
}

#[test]
fn bundled_fallback_resolves_private_use_glyphs() {
    // Bundled fonts live only in memory, so a cascade entry naming one by family
    // must still reach it (Nerd Font icons). Debug builds load fonts as
    // `Cow::Owned`, release builds as `Cow::Borrowed`.
    for owned in [false, true] {
        let fonts = text_system(owned);
        let nerd = fonts
            .font_id(&face("Symbols Nerd Font Mono", FontWeight::NORMAL))
            .unwrap();
        for ch in ['\u{f015}', '\u{f07b}', '\u{e73d}'] {
            let ids = shaped_with(
                fonts.as_ref(),
                FontWeight::NORMAL,
                "Symbols Nerd Font Mono",
                ch,
            );
            assert_eq!(ids, [nerd], "owned={owned} U+{:04X}", ch as u32);
        }
    }
}

#[test]
fn bundled_nerd_font_has_the_prompt_glyphs() {
    // The built-in terminal prompt: arrows, branch, apple, folder, clock. Lilex has its own
    // powerline glyphs, so the bundled pair must cover all of them with no system fallback.
    let fonts = text_system(false);
    let nerd = fonts
        .font_id(&face("Symbols Nerd Font Mono", FontWeight::NORMAL))
        .unwrap();
    let lilex = fonts.font_id(&face("Lilex", FontWeight::NORMAL)).unwrap();
    assert_ne!(nerd, lilex);
    for ch in [
        '\u{e0b0}', '\u{e0b2}', '\u{e0a0}', '\u{f179}', '\u{f07c}', '\u{f017}',
    ] {
        let ids = shaped_with(
            fonts.as_ref(),
            FontWeight::NORMAL,
            "Symbols Nerd Font Mono",
            ch,
        );
        assert!(
            ids == [nerd] || ids == [lilex],
            "U+{:04X} {ids:?} (nerd {nerd:?}, lilex {lilex:?})",
            ch as u32
        );
    }
}

#[test]
fn bundled_fallback_face_follows_primary_weight() {
    // U+0232 is in JetBrains Mono but not in Lilex.
    for owned in [false, true] {
        let fonts = text_system(owned);
        let regular = fonts
            .font_id(&face("JetBrains Mono", FontWeight::NORMAL))
            .unwrap();
        let bold = fonts
            .font_id(&face("JetBrains Mono", FontWeight::BOLD))
            .unwrap();
        assert_ne!(regular, bold);
        for (weight, expected) in [(FontWeight::NORMAL, regular), (FontWeight::BOLD, bold)] {
            let ids = shaped_with(fonts.as_ref(), weight, "JetBrains Mono", '\u{232}');
            assert_eq!(ids, [expected], "owned={owned} {weight:?}");
        }
    }
}
