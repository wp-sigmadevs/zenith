use gpui::{Hsla, TestAppContext, rgb, rgba};
use settings::SettingsStore;
use theme::{ActiveTheme as _, ThemeRegistry};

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

// ---- Light themes (UI-00: tokens resolve from the active theme) ----

fn luminance(color: Hsla) -> f32 {
    let rgba: gpui::Rgba = color.into();
    let lin = |c: f32| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgba.r) + 0.7152 * lin(rgba.g) + 0.0722 * lin(rgba.b)
}

fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn activate(cx: &mut gpui::App, name: &str) {
    let theme = ThemeRegistry::global(cx).get(name).expect("theme bundled");
    theme::GlobalTheme::update_theme(cx, theme);
}

#[gpui::test]
fn test_light_theme_fields_are_light_and_readable(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        activate(cx, "One Light");
        let colors = cx.theme().colors();
        let field = crate::tokens::bg_field(cx);
        assert!(luminance(field) > 0.5, "field is light in a light theme");
        assert!(
            contrast(colors.text, field) >= 4.5,
            "input text on the field"
        );
        assert!(contrast(colors.text, colors.background) >= 4.5);
        assert!(luminance(colors.editor_background) > 0.5);
        assert!(
            contrast(crate::tokens::warn_soft(cx), colors.background) >= 4.5,
            "warning text on a light panel"
        );
        let wash = crate::tokens::active_ghost_for(cx.theme());
        assert_eq!(wash.l, 0., "pressed ghost button darkens a light theme");
    });
}

#[gpui::test]
fn test_dark_theme_tokens_keep_their_mockup_colours(cx: &mut TestAppContext) {
    init(cx);
    for name in ["Zenith Dark", "One Dark"] {
        cx.update(|cx| {
            activate(cx, name);
            assert_eq!(crate::tokens::bg_field(cx), c(crate::tokens::BG_FIELD));
            assert_eq!(crate::tokens::bar_field(cx), c(crate::tokens::BG_FIELD));
            assert_eq!(crate::tokens::warn_soft(cx), c(crate::tokens::WARN_SOFT_2));
            assert_eq!(
                crate::tokens::active_ghost_for(cx.theme()),
                ca(crate::tokens::ACTIVE_GHOST)
            );
            assert_eq!(
                crate::tokens::empty_island_bg(cx),
                None,
                "{name}: island untouched"
            );
        });
    }
}

#[gpui::test]
fn test_empty_island_is_light_under_the_forced_dark_bar(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        activate(cx, "One Light");
        assert_eq!(
            crate::tokens::empty_island_bg(cx),
            None,
            "the theme's own bar needs no help"
        );
        let mut dark_bar = (*cx.theme().clone()).clone();
        dark_bar.styles.colors.title_bar_background = c(crate::tokens::TITLE_BAR_DARK);
        theme::GlobalTheme::update_theme(cx, std::sync::Arc::new(dark_bar));
        let bg = crate::tokens::empty_island_bg(cx).expect("island gets its own background");
        assert!(luminance(bg) > 0.5);
        assert!(
            contrast(cx.theme().colors().text, bg) >= 4.5,
            "No file is open title"
        );
        assert_eq!(
            crate::tokens::bar_field(cx),
            c(crate::tokens::BG_FIELD),
            "a search box on the dark bar stays dark"
        );
    });
}
