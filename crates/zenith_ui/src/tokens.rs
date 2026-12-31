//! Tokens from project-docs/mockups/claude-design-v3/tokens.css that have no theme key.
//! A token with a theme key is read from `cx.theme()` (UI-00 §4.1), never from here.

use gpui::{App, BoxShadow, Hsla, Pixels, Rems, px, rems};
use std::time::Duration;
use theme::{ActiveTheme as _, Theme};

/// `0xRRGGBB` → colour.
pub fn rgb(hex: u32) -> Hsla {
    gpui::rgb(hex).into()
}

/// `0xRRGGBBAA` → colour.
pub fn rgba(hex: u32) -> Hsla {
    gpui::rgba(hex).into()
}

const fn r(px_val: f32) -> Rems {
    rems(px_val / 16.)
}

// ---- Colours without a theme key ----

pub const BG_FIELD: u32 = 0x31343a;
pub const PRIMARY: u32 = 0x2f6be0;
pub const PRIMARY_HOVER: u32 = 0x2a62d4;
pub const PRIMARY_ACTIVE: u32 = 0x285bbe;
pub const ON_PRIMARY: u32 = 0xffffff;
pub const AGENT: u32 = 0xff8b55;
pub const AGENT_BG: u32 = 0xff7a3d24;
pub const TRACK_OFF: u32 = 0x4a4d54;
pub const BADGE_BG: u32 = 0x4a5b8c;
pub const ICON_DIM: u32 = 0x7d8bb0;
pub const LINE_ON_PRIMARY: u32 = 0xffffff66;
pub const LINE_ON_PRIMARY_DIM: u32 = 0xffffff4d;
pub const KBD_ON_PRIMARY_BG: u32 = 0x00000038;
pub const KBD_ON_PRIMARY_LINE: u32 = 0xffffff40;
pub const ROW_TINT: u32 = 0xffffff0a;
pub const FOCUS_HALO: u32 = 0x538af959;
pub const ACTIVE_GHOST: u32 = 0xffffff24;
pub const ACTIVE_DANGER: u32 = 0xf4474742;

pub const ERR_SOFT: u32 = 0xff8a8a;
pub const ERR_SOFT_2: u32 = 0xff8f8f;
pub const OK_SOFT: u32 = 0x8fd0a4;
pub const WARN_SOFT: u32 = 0xffb25e;
pub const WARN_SOFT_2: u32 = 0xffb866;

pub const OK_BG_2: u32 = 0x6db08329;
pub const ERR_BG_2: u32 = 0xf4474729;
pub const ERR_BG_3: u32 = 0xf447471f;

pub const DIFF_MOD_BG: u32 = 0x538af92b;
pub const DIFF_MOD_WORD: u32 = 0x538af961;
pub const CONFLICT_BG: u32 = 0xff8c002b;
pub const CONFLICT_WORD: u32 = 0xff8c0057;
pub const STOP_BG: u32 = 0x538af94d;
pub const STOP_LINE: u32 = 0x538af9bf;
pub const CLIENT_BG: u32 = 0x538af92e;

pub const SYN_KW_2: u32 = 0xc678dd;
pub const ALT_KW: u32 = 0xcf8e6d;
pub const ALT_STR: u32 = 0x6aab73;
pub const ALT_FN: u32 = 0x56a8f5;
pub const ALT_VAR: u32 = 0xc77dbb;
pub const ALT_COM: u32 = 0x7a7e85;

pub const AVATAR: [u32; 3] = [0x8a4a7c, 0x4a7c6a, 0x7c6a4a];
pub const BRAND_A: u32 = 0xe8326a;
pub const BRAND_B: u32 = 0x2a7de1;
pub const LOGO_DEEP: u32 = 0x1b1446;
pub const LOGO_MID: u32 = 0x2a1d6b;
pub const LOGO_SPARK: u32 = 0xfff4d6;

pub const LANG_PHP: u32 = 0x7e57c2;
pub const LANG_JS: u32 = 0xd8b860;
pub const LANG_SH: u32 = 0x7cbf92;
pub const LANG_HTTP: u32 = 0x4fb3be;
pub const LANG_TS: u32 = 0x50a8ff;

pub const FLAME_CORE: u32 = 0x2e4f94;
pub const FLAME_PLUGIN: u32 = 0x8a4a22;
pub const FLAME_VENDOR: u32 = 0x4a4d55;
pub const FLAME_INTERNAL: u32 = 0x2f6a46;

pub const SCRIM: u32 = 0x1314169e;

// ---- Tokens that differ between a dark and a light theme ----
//
// The dark values above are the mockup's (UI-00 §4.1). Each pair below keeps the dark value
// byte for byte and gives a light theme a colour from its own palette, so a light theme never
// shows a dark field or a pale-on-white label.

/// Warning text on a light theme's background (the soft amber is only readable on dark).
pub const WARN_ON_LIGHT: u32 = 0x6b4500;

/// Input and checkbox background: the mockup's field grey, or the editor background in a light
/// theme.
pub fn bg_field_for(theme: &Theme) -> Hsla {
    if theme.appearance().is_light() {
        theme.colors().editor_background
    } else {
        rgb(BG_FIELD)
    }
}

pub fn bg_field(cx: &App) -> Hsla {
    bg_field_for(cx.theme())
}

/// The deepest chrome (`bg-ring` on the boards): the border colour, where a dark theme has one
/// darker than its background, else the panel background.
pub fn bg_ring_for(theme: &Theme) -> Hsla {
    let colors = theme.colors();
    let ring = colors.border;
    if theme.appearance().is_light()
        || ring.a < 1.
        || luminance(ring) >= luminance(colors.background)
    {
        colors.panel_background
    } else {
        ring
    }
}

/// Toolbar lines: the ring colour, or `border_variant` where the ring is the panel background and
/// would not show.
pub fn separator_for(theme: &Theme) -> Hsla {
    let ring = bg_ring_for(theme);
    if ring == theme.colors().panel_background {
        theme.colors().border_variant
    } else {
        ring
    }
}

/// Warning text drawn on a panel or modal background.
pub fn warn_soft(cx: &App) -> Hsla {
    if cx.theme().appearance().is_light() {
        rgb(WARN_ON_LIGHT)
    } else {
        rgb(WARN_SOFT_2)
    }
}

/// WCAG relative luminance.
fn luminance(color: Hsla) -> f32 {
    let rgb = gpui::Rgba::from(color);
    let linear = |c: f32| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

/// WCAG contrast ratio of two opaque colours, 1.0..=21.0.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `over` drawn on `under`, alpha composited.
pub fn composite(over: Hsla, under: Hsla) -> Hsla {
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

/// WCAG AA for text (1.4.3).
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// WCAG minimum for icons and other graphics (1.4.11).
pub const MIN_ICON_CONTRAST: f32 = 3.0;

/// `fg` as is when it reads on `wash` at 4.5:1, else the same hue darkened (on a light wash)
/// or lightened (on a dark one) until it does.
pub fn readable_on(fg: Hsla, wash: Hsla) -> Hsla {
    readable_on_min(fg, wash, MIN_TEXT_CONTRAST)
}

/// [`readable_on`] for any minimum ratio (icons need only [`MIN_ICON_CONTRAST`]).
pub fn readable_on_min(fg: Hsla, wash: Hsla, min: f32) -> Hsla {
    let toward = if luminance(wash) > 0.18 { -0.01 } else { 0.01 };
    let mut out = fg;
    while contrast(out, wash) < min && (0.0..1.0).contains(&(out.l + toward)) {
        out.l += toward;
    }
    out
}

/// Muted text on a grey `fill` over the panel: the theme's muted text where it reads at 4.5:1,
/// else the same hue darkened (on a light fill) or lightened (on a dark one, as on One Dark's
/// selection) until it does.
pub fn muted_on(theme: &Theme, fill: Hsla) -> Hsla {
    let under = composite(fill, theme.colors().panel_background);
    readable_on(theme.colors().text_muted, under)
}

/// Text `fg` of a badge washed `wash` on a tool-window row: it reads on the row's own fill as
/// drawn under the wash, when selected, or when plain and hovered. A colour that already does is
/// kept.
pub fn readable_on_row(theme: &Theme, fg: Hsla, wash: Hsla, selected: bool) -> Hsla {
    let colors = theme.colors();
    let fills = if selected {
        [colors.ghost_element_selected; 2]
    } else {
        [gpui::transparent_black(), colors.ghost_element_hover]
    };
    fills.into_iter().fold(fg, |fg, fill| {
        let row = composite(fill, colors.panel_background);
        readable_on(fg, composite(wash, row))
    })
}

/// Tone text `fg` drawn on `wash` (a translucent tint) over the theme's page background.
pub fn readable_on_wash(theme: &Theme, fg: Hsla, wash: Hsla) -> Hsla {
    readable_on(fg, composite(wash, theme.colors().background))
}

/// Agent tone wash.
pub fn agent_bg_for(_theme: &Theme) -> Hsla {
    rgba(AGENT_BG)
}

/// Agent tone text, icon and border colour: the mockup orange where it reads, a darker one
/// of the same hue on a light theme.
pub fn agent_for(theme: &Theme) -> Hsla {
    readable_on_wash(theme, rgb(AGENT), agent_bg_for(theme))
}

/// Pressed ghost button: a white wash on dark, a black wash on light.
pub fn active_ghost_for(theme: &Theme) -> Hsla {
    if theme.appearance().is_light() {
        rgba(0x00000024)
    } else {
        rgba(ACTIVE_GHOST)
    }
}

// ---- Radii (Pixels) ----

pub const R_WINDOW: Pixels = px(12.);
pub const R_MODAL: Pixels = px(12.);
pub const R_ISLAND: Pixels = px(10.);
pub const R_POPOVER: Pixels = px(10.);
pub const R_CARD: Pixels = px(8.);
pub const R_RAIL: Pixels = px(7.);
pub const R_SEARCH: Pixels = px(7.);
pub const R_CTL: Pixels = px(6.);
pub const R_BADGE: Pixels = px(5.);
pub const R_KEY: Pixels = px(4.);
pub const R_PILL: Pixels = px(999.);
pub const R_HAIR: Pixels = px(2.);

// ---- Sizes (Rems, 16 px base) ----

pub const H_TITLEBAR: Rems = r(42.);
pub const W_RAIL: Rems = r(40.);
pub const RAIL_BTN: Rems = r(30.);
pub const GAP_ISLAND: Rems = r(5.);
pub const H_TAB: Rems = r(36.);
pub const H_CRUMB: Rems = r(28.);
pub const H_STATUS: Rems = r(26.);
pub const H_ROW: Rems = r(24.);
pub const H_PANEL_HEAD: Rems = r(36.);
pub const W_PANEL: Rems = r(300.);
pub const H_BTN: Rems = r(24.);
pub const H_BTN_MD: Rems = r(28.);
pub const H_BTN_LG: Rems = r(32.);
pub const H_PILL: Rems = r(20.);
pub const H_INPUT: Rems = r(26.);
pub const W_MODAL: Rems = r(640.);
pub const W_DIALOG: Rems = r(560.);
/// The narrow dialog (UI-56 option C: the Settings Sync dialog, mockup C).
pub const W_DIALOG_SM: Rems = r(420.);
/// The widest dialog (the PHP settings' include paths); it was 48 rem before the kit re-host.
pub const W_DIALOG_XL: Rems = r(768.);
/// Board 53 confirm dialog (`.modal` 440 px); owner feedback 2026-12-05.
pub const W_ALERT: Rems = r(440.);

// ---- Typography (Rems, 16 px base) ----

pub const FS_CAPS: Rems = r(11.);
pub const FS_PILL: Rems = r(11.);

/// Colour of the JSON key under a settings row (UI-11 11.3). `Color::Placeholder` is about
/// 2.9:1 on One Light's page, under the 4.5:1 WCAG AA text minimum, so the key uses muted text.
pub const SETTINGS_KEY_COLOR: ui::Color = ui::Color::Muted;
pub const FS_SMALL: Rems = r(12.);
pub const FS_BASE: Rems = r(13.);
pub const FS_HEAD: Rems = r(14.);
pub const FS_TITLE: Rems = r(16.);
pub const FS_DISPLAY: Rems = r(20.);
pub const FS_CODE: Rems = r(13.5);
pub const LH_CODE: Rems = r(24.);
pub const TRACK_CAPS_EM: f32 = 0.06;

// ---- Motion ----

pub const DUR_SPIN: Duration = Duration::from_millis(750);
pub const DUR_POP: Duration = Duration::from_millis(120);
pub const DUR_DIALOG_IN: Duration = Duration::from_millis(150);
pub const DUR_DIALOG_OUT: Duration = Duration::from_millis(100);
pub const DUR_TOAST: Duration = Duration::from_millis(200);
pub const DELAY_TOOLTIP: Duration = Duration::from_millis(500);
pub const DUR_PULSE: Duration = Duration::from_millis(1600);

/// `--ease-out` cubic-bezier(.23,1,.32,1): an ease-out-quint curve.
pub fn ease_out() -> impl Fn(f32) -> f32 {
    gpui::ease_out_quint()
}

// ---- Shadows ----

fn shadow(y: f32, blur: f32, alpha: u32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(y), rgba(alpha)).blur_radius(px(blur))]
}

/// `--shadow-popup`: THE shadow of every popup, dialog, popover and menu (owner, 2026-12-05,
/// reference: the trust prompt). Tight and non-spreading, so no big blur edge shows over the
/// dimmed backdrop and the 1px border stays the main edge:
/// 0 1px 2px rgba(0,0,0,.3), 0 4px 12px rgba(0,0,0,.25).
pub fn shadow_popup() -> Vec<BoxShadow> {
    let mut layers = shadow(1., 2., 0x0000004d);
    layers.extend(shadow(4., 12., 0x00000040));
    layers
}

// ---- High contrast ----

/// "Zenith Dark High Contrast" stands in for macOS Increase Contrast (UI-00 D6).
// shortcut: matches the theme name, as GPUI exposes no contrast flag; upgrade when it does.
pub fn is_high_contrast(cx: &App) -> bool {
    cx.theme().name.ends_with("High Contrast")
}

/// 2 px, or 3 px under high contrast (tokens.css `prefers-contrast:more`).
pub fn focus_ring_width(cx: &App) -> Pixels {
    if is_high_contrast(cx) { px(3.) } else { px(2.) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_alpha_tokens_match_css() {
        // tokens.css: --agent-bg rgba(255,122,61,.14); --scrim rgba(19,20,22,.62)
        assert_eq!(rgba(AGENT_BG), rgba(0xff7a3d24));
        assert!((rgba(AGENT_BG).a - 0.14).abs() < 0.005);
        assert!((rgba(SCRIM).a - 0.62).abs() < 0.005);
    }

    #[test]
    fn test_sizes_are_16px_rems() {
        assert_eq!(H_ROW, rems(1.5));
        assert_eq!(H_TITLEBAR, rems(2.625));
        assert_eq!(FS_BASE, rems(0.8125));
    }

    /// The popup shadow is tight: two small layers, none reaching more than 40 px past the
    /// surface (offset + 3 x blur).
    #[test]
    fn test_shadow_popup_is_tight() {
        let popup = shadow_popup();
        assert_eq!(popup.len(), 2);
        assert_eq!(popup[0].offset.y, px(1.));
        assert_eq!(popup[0].blur_radius, px(2.));
        assert_eq!(popup[1].offset.y, px(4.));
        assert_eq!(popup[1].blur_radius, px(12.));
        for layer in &popup {
            assert!(layer.color.a <= 0.3 + 0.005);
            assert_eq!(layer.spread_radius, px(0.));
            assert!(layer.offset.y + layer.blur_radius * 3. <= px(40.));
        }
    }
}
