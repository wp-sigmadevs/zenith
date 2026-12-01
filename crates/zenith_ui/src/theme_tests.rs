use gpui::{Hsla, TestAppContext, rgb, rgba};
use settings::SettingsStore;
use theme::ThemeRegistry;

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
    });
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn ca(hex: u32) -> Hsla {
    rgba(hex).into()
}

#[track_caller]
fn assert_color_eq(actual: Hsla, expected: Hsla) {
    // Theme JSON hex parsing and `gpui::rgb(u32)` can differ by 1 ULP in f32 hue.
    let close = (actual.h - expected.h).abs() < 1e-5
        && (actual.s - expected.s).abs() < 1e-5
        && (actual.l - expected.l).abs() < 1e-5
        && (actual.a - expected.a).abs() < 1e-5;
    if !close {
        assert_eq!(actual, expected);
    }
}

#[gpui::test]
fn test_zenith_dark_matches_tokens(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        let t = ThemeRegistry::global(cx)
            .get("Zenith Dark")
            .expect("Zenith Dark bundled");
        assert_eq!(t.appearance, theme::Appearance::Dark);
        let (k, s) = (t.colors(), t.status());
        assert_color_eq(k.background, c(0x2b2d30));
        assert_color_eq(k.border, c(0x1e1f22));
        assert_color_eq(k.border_variant, c(0x393b40));
        assert_color_eq(k.border_focused, c(0x538af9));
        assert_color_eq(k.text_placeholder, c(0x9a9da4));
        assert_color_eq(k.text_disabled, c(0x6b6e75));
        assert_color_eq(k.editor_background, c(0x282c34));
        assert_color_eq(k.search_match_background, ca(0x538af94d));
        assert_color_eq(s.error, c(0xff7b72));
        assert_color_eq(s.error_border, c(0xf44747));
        assert_color_eq(s.warning, c(0xe2b13c));
        assert_color_eq(s.info, c(0x8fb6ff));
        assert_color_eq(k.text_accent, c(0x8fb6ff));
        assert_color_eq(s.success, c(0x7cbf92));
        let comment = t.syntax().style_for_name("comment").and_then(|h| h.color);
        assert_color_eq(comment.expect("comment syntax color"), c(0x939aa6));
    });
}

#[gpui::test]
fn test_high_contrast_raises_text_and_borders(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        let t = ThemeRegistry::global(cx)
            .get("Zenith Dark High Contrast")
            .expect("bundled");
        assert_color_eq(t.colors().border_variant, c(0x5a5d63));
        assert_color_eq(t.colors().text_muted, c(0xd2d5db));
        assert_color_eq(t.colors().text_placeholder, c(0xc4c7cd));
        assert_color_eq(t.colors().editor_line_number, c(0x9aa2b2));
        assert_color_eq(t.colors().background, c(0x2b2d30));
        assert_color_eq(t.colors().text_accent, c(0x8fb6ff));
        assert_color_eq(t.status().success, c(0x7cbf92));
    });
}
