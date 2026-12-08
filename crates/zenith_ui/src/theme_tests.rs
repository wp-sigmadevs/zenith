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
        // Board: menus and popovers share the panel colour and stand apart by border + shadow.
        assert_color_eq(k.elevated_surface_background, c(0x2b2d30));
        let syntax = t.syntax();
        let colour = |name: &str| syntax.style_for_name(name).and_then(|h| h.color);
        assert_color_eq(colour("function").expect("function color"), c(0x61afef));
        assert_color_eq(
            colour("function.method").expect("method color"),
            c(0x4fb3be),
        );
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
            assert_eq!(crate::tokens::warn_soft(cx), c(crate::tokens::WARN_SOFT_2));
            assert_eq!(
                crate::tokens::active_ghost_for(cx.theme()),
                ca(crate::tokens::ACTIVE_GHOST)
            );
        });
    }
}

/// `over` drawn on `under`, alpha composited (hover washes are translucent).
fn composite(over: Hsla, under: Hsla) -> Hsla {
    let (o, u): (gpui::Rgba, gpui::Rgba) = (over.into(), under.into());
    let mix = |a: f32, b: f32| a * o.a + b * (1. - o.a);
    gpui::Rgba {
        r: mix(o.r, u.r),
        g: mix(o.g, u.g),
        b: mix(o.b, u.b),
        a: 1.,
    }
    .into()
}

/// With the dark-bar override gone the title bar follows the theme, so the text and the search
/// box on it must stay readable in a light and a dark theme (the project name, resting and hovered).
#[gpui::test]
fn test_title_bar_controls_are_readable_in_light_and_dark_themes(cx: &mut TestAppContext) {
    init(cx);
    for name in ["One Light", "Zenith Dark"] {
        cx.update(|cx| {
            activate(cx, name);
            let colors = cx.theme().colors();
            let bar = colors.title_bar_background;
            let hover = composite(colors.ghost_element_hover, bar);
            for (what, text, background) in [
                ("project name", colors.text_muted, bar),
                ("project name hovered", colors.text_muted, hover),
                ("project name selected", colors.text, bar),
                ("project name selected, hovered", colors.text, hover),
                (
                    "search placeholder",
                    colors.text_muted,
                    crate::tokens::bg_field(cx),
                ),
            ] {
                let ratio = contrast(text, background);
                assert!(ratio >= 4.5, "{name}: {what} is {ratio:.2}:1");
            }
        });
    }
}

/// Surfaces a badge, banner or inline message can sit on.
fn surfaces(cx: &gpui::App) -> [(&'static str, Hsla); 4] {
    let colors = cx.theme().colors();
    [
        ("background", colors.background),
        ("surface", colors.surface_background),
        ("elevated surface", colors.elevated_surface_background),
        ("editor", colors.editor_background),
    ]
}

/// Every tone's badge text, banner icon and inline-message text must read on the washed
/// surface they are drawn on, in a light and a dark theme (B4).
#[gpui::test]
fn test_tone_text_is_readable_in_light_and_dark_themes(cx: &mut TestAppContext) {
    init(cx);
    let tones = [
        crate::Tone::Neutral,
        crate::Tone::Info,
        crate::Tone::Ok,
        crate::Tone::Warn,
        crate::Tone::Error,
        crate::Tone::Agent,
    ];
    let mut failures = Vec::new();
    for name in ["One Light", "Zenith Dark"] {
        cx.update(|cx| {
            activate(cx, name);
            for tone in tones {
                for (surface_name, surface) in surfaces(cx) {
                    let (bg, fg) = tone.colors(cx.theme());
                    let (banner_bg, _, _, icon) = crate::surface::banner_colors(tone, cx.theme());
                    let (_, inline) = crate::field::inline_colors(tone, cx.theme());
                    for (what, text, wash, min) in [
                        ("badge", fg, composite(bg, surface), 4.5),
                        // An icon needs 3:1 (WCAG 1.4.11), text 4.5:1.
                        ("banner icon", icon, composite(banner_bg, surface), 3.),
                        ("inline message", inline, surface, 4.5),
                    ] {
                        let ratio = contrast(text, wash);
                        if ratio < min {
                            failures.push(format!(
                                "{name}: {tone:?} {what} on {surface_name} is {ratio:.2}:1"
                            ));
                        }
                    }
                }
            }
        });
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[gpui::test]
fn test_dark_agent_tone_keeps_its_mockup_colours(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        activate(cx, "Zenith Dark");
        assert_eq!(
            crate::tokens::agent_for(cx.theme()),
            c(crate::tokens::AGENT)
        );
        assert_eq!(
            crate::tokens::agent_bg_for(cx.theme()),
            ca(crate::tokens::AGENT_BG)
        );
    });
}

/// Zenith Dark's banner icons are the theme's own colours, byte for byte.
#[gpui::test]
fn test_dark_banner_icons_keep_the_theme_colours(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        activate(cx, "Zenith Dark");
        let (colors, status) = (cx.theme().colors(), cx.theme().status());
        for (tone, icon) in [
            (crate::Tone::Info, colors.icon_accent),
            (crate::Tone::Ok, status.success),
            (crate::Tone::Warn, status.warning),
            (crate::Tone::Error, status.error),
            (crate::Tone::Neutral, colors.text_muted),
            (crate::Tone::Agent, c(crate::tokens::AGENT)),
        ] {
            let (_, _, _, got) = crate::surface::banner_colors(tone, cx.theme());
            assert_eq!(got, icon, "{tone:?}");
        }
    });
}

/// The settings row's JSON key colour reads at WCAG AA on the page and editor surfaces
/// (UI-11 11.3); fails with `Color::Placeholder` on One Light.
#[gpui::test]
fn test_settings_key_colour_reads_in_light_and_dark(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        for name in ["One Light", "One Dark", "Zenith Dark"] {
            activate(cx, name);
            let key = crate::tokens::SETTINGS_KEY_COLOR.color(cx);
            let colors = cx.theme().colors();
            for (surface, bg) in [
                ("background", colors.background),
                ("editor_background", colors.editor_background),
            ] {
                let ratio = contrast(key, bg);
                assert!(ratio >= 4.5, "{name}: key on {surface} is {ratio:.2}:1");
            }
        }
    });
}
