use gpui::{Hsla, TestAppContext, UpdateGlobal as _, rgb, rgba};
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
fn test_muted_text_reads_on_greys_in_light_and_dark_themes(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        for name in ["One Light", "Zenith Dark", "Zenith Dark High Contrast"] {
            activate(cx, name);
            let colors = cx.theme().colors();
            for fill in [
                colors.element_selected,
                colors.ghost_element_selected,
                colors.border,
            ] {
                let under = crate::tokens::composite(fill, colors.panel_background);
                let text = crate::tokens::muted_on(cx.theme(), fill);
                assert!(contrast(text, under) >= 4.5, "{name}: {fill:?}");
            }
        }
        activate(cx, "One Light");
        let colors = cx.theme().colors();
        assert!(contrast(colors.text_muted, colors.element_selected) < 4.5);
        let ui::Color::Custom(selected) = crate::tool_row_muted(true, cx) else {
            panic!("a selected row has its own muted colour");
        };
        assert!(contrast(selected, colors.ghost_element_selected) >= 4.5);
        assert_eq!(crate::tool_row_muted(false, cx), ui::Color::Muted);
        activate(cx, "Zenith Dark");
        let dark = ui::Color::Custom(cx.theme().colors().text_muted);
        assert_eq!(crate::tool_row_muted(true, cx), dark);
    });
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

// ---- Driftwood as shipped: the stock theme plus the overrides in `default.json` ----

fn shipped_driftwood(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store
                .set_user_settings(r#"{"theme": "Driftwood"}"#, cx)
                .result()
                .expect("valid settings");
        });
    });
    // The theme reloads in the settings observer, after the update above.
    cx.update(|cx| assert_eq!(cx.theme().name, "Driftwood"));
}

#[gpui::test]
fn test_driftwood_shipped_overrides(cx: &mut TestAppContext) {
    shipped_driftwood(cx);
    cx.update(|cx| {
        let (k, s) = (cx.theme().colors(), cx.theme().status());
        for (name, actual, expected) in [
            ("warning", s.warning, 0xe2b13cff),
            ("warning.background", s.warning_background, 0x3d3420ff),
            ("warning.border", s.warning_border, 0x6b5a28ff),
            ("indent_guide", k.editor_indent_guide, 0x373b43ff),
            (
                "indent_guide_active",
                k.editor_indent_guide_active,
                0x4b505aff,
            ),
            ("border.focused", k.border_focused, 0x538af9ff),
            (
                "elevated_surface",
                k.elevated_surface_background,
                0x2b2d30ff,
            ),
            ("element.hover", k.element_hover, 0xffffff14),
            ("ghost_element.hover", k.ghost_element_hover, 0xffffff14),
            ("panel.overlay_hover", k.panel_overlay_hover, 0x3c3d40ff),
            ("text.placeholder", k.text_placeholder, 0x9a9da4ff),
            ("text.disabled", k.text_disabled, 0x6b6e75ff),
            ("icon.disabled", k.icon_disabled, 0x6b6e75ff),
            ("text.accent", k.text_accent, 0x8fb6ffff),
            ("link_text.hover", k.link_text_hover, 0xa9c4ffff),
            ("active_line", k.editor_active_line_background, 0xffffff0f),
            (
                "highlighted_line",
                k.editor_highlighted_line_background,
                0xffffff0f,
            ),
            ("search.match", k.search_match_background, 0x538af942),
            (
                "search.active_match",
                k.search_active_match_background,
                0x457dff66,
            ),
            ("terminal.background", k.terminal_background, 0x1e1f22ff),
            ("error", s.error, 0xff7b72ff),
            ("error.background", s.error_background, 0xf4474724),
            ("error.border", s.error_border, 0xf44747ff),
            ("info", s.info, 0x8fb6ffff),
            ("info.background", s.info_background, 0x538af924),
            ("info.border", s.info_border, 0x538af9ff),
            ("success", s.success, 0x7cbf92ff),
            ("success.background", s.success_background, 0x6db08324),
            (
                "diff added",
                k.editor_diff_hunk_added_background,
                0x6db0832b,
            ),
            (
                "diff deleted",
                k.editor_diff_hunk_deleted_background,
                0xf4474726,
            ),
        ] {
            let expected = ca(expected);
            let close = (actual.h - expected.h).abs() < 1e-5
                && (actual.s - expected.s).abs() < 1e-5
                && (actual.l - expected.l).abs() < 1e-5
                && (actual.a - expected.a).abs() < 1e-5;
            assert!(close, "{name}: {actual:?} is not {expected:?}");
        }
        // Syntax colours stay Driftwood's own.
        let syntax = cx.theme().syntax();
        let colour = |name: &str| syntax.style_for_name(name).and_then(|h| h.color).unwrap();
        assert_color_eq(colour("function"), c(0x4fb3be));
        assert_color_eq(colour("comment"), c(0x6b7280));
    });
}

#[gpui::test]
fn test_driftwood_shipped_text_is_readable(cx: &mut TestAppContext) {
    shipped_driftwood(cx);
    cx.update(|cx| {
        let (k, s) = (cx.theme().colors(), cx.theme().status());
        let (window, popup, editor) = (
            k.background,
            k.elevated_surface_background,
            k.editor_background,
        );
        let code = k.editor_foreground;
        for (name, text, surface, least) in [
            ("text on popup", k.text, popup, 4.5),
            ("text on window", k.text, window, 4.5),
            ("muted text on popup", k.text_muted, popup, 4.5),
            ("placeholder on popup", k.text_placeholder, popup, 4.5),
            ("placeholder on window", k.text_placeholder, window, 4.5),
            ("accent on window", k.text_accent, window, 4.5),
            ("error on window", s.error, window, 4.5),
            (
                "error badge",
                s.error,
                window.blend(s.error_background),
                4.5,
            ),
            ("info on window", s.info, window, 4.5),
            ("info badge", s.info, window.blend(s.info_background), 4.5),
            ("success on window", s.success, window, 4.5),
            (
                "success badge",
                s.success,
                window.blend(s.success_background),
                4.5,
            ),
            ("warning on popup", s.warning, popup, 4.5),
            ("warning badge", s.warning, s.warning_background, 4.5),
            (
                "terminal text",
                k.terminal_foreground,
                k.terminal_background,
                4.5,
            ),
            (
                "caret line",
                code,
                editor.blend(k.editor_active_line_background),
                4.5,
            ),
            (
                "search match",
                code,
                editor.blend(k.search_match_background),
                4.5,
            ),
            (
                "added line",
                code,
                editor.blend(k.editor_diff_hunk_added_background),
                4.5,
            ),
            (
                "deleted line",
                code,
                editor.blend(k.editor_diff_hunk_deleted_background),
                4.5,
            ),
            ("focus ring on window", k.border_focused, window, 3.0),
            ("focus ring on editor", k.border_focused, editor, 3.0),
            ("focus ring on popup", k.border_focused, popup, 3.0),
            ("error border", s.error_border, window, 3.0),
        ] {
            let ratio = contrast(text, surface);
            assert!(ratio >= least, "{name}: {ratio:.2}:1, needs {least}:1");
        }
    });
}

// ---- Switch colours (ST2a) ----

/// What is under 3:1 on the active theme, or looks alike when "on" and "off".
fn switch_failures(cx: &gpui::App) -> Vec<String> {
    use ui::{SwitchColor, zenith_thumb, zenith_track};
    let (colors, name) = (cx.theme().colors(), cx.theme().name.clone());
    let accent = SwitchColor::Accent;
    let (on, on_border) = zenith_track(&accent, true, false, cx);
    let (off, off_border) = zenith_track(&accent, false, false, cx);
    let painted = |colour, surface| contrast(composite(colour, surface), surface);
    let mut failures = Vec::new();
    for (page_name, page) in [
        ("page", colors.background),
        ("editor page", colors.editor_background),
    ] {
        let off = composite(off, page);
        let on_page = painted(on, page).max(painted(on_border, page));
        for (what, ratio) in [
            ("on knob", painted(zenith_thumb(&accent, true, cx), on)),
            ("off knob", painted(zenith_thumb(&accent, false, cx), off)),
            ("on track", on_page),
            ("off border", painted(off_border, page)),
            ("off border on its track", painted(off_border, off)),
        ] {
            if ratio < 3. {
                failures.push(format!("{name}: {what} on the {page_name} is {ratio:.2}:1"));
            }
        }
    }
    if on == off || on_border == off_border {
        failures.push(format!("{name}: on and off look alike"));
    }
    failures
}

#[gpui::test]
fn test_switch_stands_out_in_every_bundled_theme(cx: &mut TestAppContext) {
    init(cx);
    let names = cx.update(|cx| ThemeRegistry::global(cx).list_names());
    assert!(names.len() > 10, "{names:?}");
    let mut failures = Vec::new();
    for name in &names {
        cx.update(|cx| {
            activate(cx, name);
            failures.extend(switch_failures(cx));
        });
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[gpui::test]
fn test_switch_colours_in_shipped_driftwood(cx: &mut TestAppContext) {
    shipped_driftwood(cx);
    cx.update(|cx| {
        assert_eq!(switch_failures(cx), Vec::<String>::new());
        let accent = ui::SwitchColor::Accent;
        let (on, border) = ui::zenith_track(&accent, true, false, cx);
        assert_eq!(on, c(crate::tokens::PRIMARY));
        assert_eq!(border, c(0x538af9));
        let (off, off_border) = ui::zenith_track(&accent, false, false, cx);
        assert_color_eq(off, c(0x363c44));
        assert_color_eq(off_border, c(0x9a9da4));
        let dimmed = ui::zenith_track(&accent, true, true, cx);
        assert_eq!(dimmed, (on.opacity(0.5), border.opacity(0.5)));
    });
}

/// The settings sidebar: the boards' ring colour in Driftwood, the panel's in a theme whose
/// border is lighter than its page, and in a light one.
#[gpui::test]
fn test_ring_background(cx: &mut TestAppContext) {
    shipped_driftwood(cx);
    cx.update(|cx| {
        assert_color_eq(crate::tokens::bg_ring_for(cx.theme()), c(0x1e1f22));
        for name in ["One Dark", "One Light"] {
            activate(cx, name);
            let panel = cx.theme().colors().panel_background;
            assert_eq!(crate::tokens::bg_ring_for(cx.theme()), panel, "{name}");
        }
    });
}

/// Toolbar lines: the boards' ring colour where it shows on the panel, else `border_variant`.
#[gpui::test]
fn test_separator(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        activate(cx, "Zenith Dark");
        assert_color_eq(crate::tokens::separator_for(cx.theme()), c(0x1e1f22));
        activate(cx, "One Light");
        let line = crate::tokens::separator_for(cx.theme());
        assert_eq!(line, cx.theme().colors().border_variant);
        assert_ne!(line, cx.theme().colors().panel_background);
    });
}

/// A theme file with little in it, as an importer writes it: "off" is not the default blue, and
/// a translucent colour counts as it is painted.
#[gpui::test]
fn test_switch_in_a_sparse_theme(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        let registry = ThemeRegistry::global(cx);
        theme_settings::load_user_theme(
            &registry,
            br##"{"name": "Sparse", "author": "test", "themes": [{
                "name": "Sparse", "appearance": "dark", "style": {
                    "background": "#1e1e1e", "editor.background": "#1e1e1e",
                    "text": "#dfe1e5", "text.muted": "#b4b7be",
                    "text.placeholder": "#ffffff40"
                }}]}"##,
        )
        .expect("a valid theme");
        activate(cx, "Sparse");
        assert_eq!(switch_failures(cx), Vec::<String>::new());
        let (off, _) = ui::zenith_track(&ui::SwitchColor::Accent, false, false, cx);
        assert!(off.s < 0.2, "off is no bright colour: {off:?}");
    });
}

/// The disabled knob still shows which side it is on.
#[gpui::test]
fn test_disabled_switch_shows_its_knob(cx: &mut TestAppContext) {
    init(cx);
    for name in ["One Light", "Zenith Dark"] {
        cx.update(|cx| {
            activate(cx, name);
            let page = cx.theme().colors().background;
            for on in [true, false] {
                let accent = ui::SwitchColor::Accent;
                let track = composite(ui::zenith_track(&accent, on, true, cx).0, page);
                let knob = ui::zenith_thumb(&accent, on, cx).opacity(ui::ZENITH_KNOB_DISABLED);
                let ratio = contrast(composite(knob, track), track);
                assert!(ratio >= 1.5, "{name}, on = {on}: {ratio:.2}:1");
            }
        });
    }
}

/// Tests cannot read painted colours, so this pins that the switch uses the two functions.
#[test]
fn test_the_switch_draws_with_these_colours() {
    let source = include_str!("../../ui/src/components/toggle.rs");
    for call in [
        "let thumb_color = zenith_thumb(&self.color, is_on, cx);",
        "= zenith_track(&self.color, is_on, self.disabled, cx);",
        "(_, true) => ZENITH_KNOB_DISABLED,",
        "(false, false) => 1.0,",
    ] {
        assert!(source.contains(call), "{call}");
    }
}
