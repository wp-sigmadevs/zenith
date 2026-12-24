//! The terminal prompt's Nerd Font glyphs rely on a bundled font working as a
//! font fallback. gpui's Apple text system does that; these guard it across
//! upstream syncs. Run after any prompt or terminal glyph change.

use gpui::{FontFallbacks, FontRun, FontWeight, PlatformTextSystem, font, px};
use std::sync::Arc;
use ttf_parser::{Face, name_id};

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

/// PostScript names of the fonts `ch` is shaped with when the primary `Lilex`
/// (at `weight`) has `fallback` as its only configured fallback. A symbols font
/// has no `m`, so it cannot be loaded by family name: it is read back by name.
fn shaped_with(owned: bool, weight: FontWeight, fallback: &str, ch: char) -> Vec<String> {
    let fonts = text_system(owned);
    let mut primary = font("Lilex");
    primary.weight = weight;
    primary.fallbacks = Some(FontFallbacks(Arc::new(vec![fallback.to_string()])));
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
    layout
        .runs
        .iter()
        .map(|run| {
            let data = fonts.font_data(run.font_id).unwrap();
            let face = Face::parse((*data.data).as_ref(), data.index).unwrap();
            face.names()
                .into_iter()
                .filter(|name| name.name_id == name_id::POST_SCRIPT_NAME)
                .find_map(|name| name.to_string())
                .unwrap()
        })
        .collect()
}

#[test]
fn bundled_fallback_resolves_private_use_glyphs() {
    // Bundled fonts live only in memory, so a cascade entry naming one by family
    // must still reach it (Nerd Font icons). Debug builds load fonts as
    // `Cow::Owned`, release builds as `Cow::Borrowed`.
    for owned in [false, true] {
        for ch in ['\u{f015}', '\u{f07b}', '\u{e73d}'] {
            let names = shaped_with(owned, FontWeight::NORMAL, "Symbols Nerd Font Mono", ch);
            assert_eq!(names, ["SymbolsNFM"], "owned={owned} U+{:04X}", ch as u32);
        }
    }
}

#[test]
fn bundled_nerd_font_has_the_prompt_glyphs() {
    // The built-in terminal prompt: arrows, branch, apple, folder, clock. Lilex has its own
    // powerline glyphs, so the bundled pair must cover all of them with no system fallback.
    for ch in [
        '\u{e0b0}', '\u{e0b2}', '\u{e0a0}', '\u{f179}', '\u{f07c}', '\u{f017}',
    ] {
        let names = shaped_with(false, FontWeight::NORMAL, "Symbols Nerd Font Mono", ch);
        assert!(
            names == ["SymbolsNFM"] || names == ["Lilex-Regular"],
            "U+{:04X} {names:?}",
            ch as u32
        );
    }
}

#[test]
fn bundled_fallback_face_follows_primary_weight() {
    // U+0232 is in JetBrains Mono but not in Lilex.
    for owned in [false, true] {
        let regular = shaped_with(owned, FontWeight::NORMAL, "JetBrains Mono", '\u{232}');
        assert_eq!(regular, ["JetBrainsMono-Regular"], "owned={owned}");
        let bold = shaped_with(owned, FontWeight::BOLD, "JetBrains Mono", '\u{232}');
        assert_eq!(bold, ["JetBrainsMono-Bold"], "owned={owned}");
    }
}
