//! A dark title bar (and rails, which share its colour) in light themes: `zenith.title_bar.dark`.
//!
//! gpui has one global theme, so the bar cannot use another theme. Instead the active theme's two
//! title-bar background keys are replaced. The patch is made when the settings change, never from
//! an observer of `GlobalTheme`: that would fire again for its own update. `patched` returns
//! `None` once the keys already hold the value, so a repeat run changes nothing.
//!
//! Known gap: a theme reloaded without a settings change (an extension's theme finishing loading,
//! "Reload Theme") is unpatched until the next settings change.

use std::sync::Arc;

use gpui::App;
use settings::{RegisterSetting, Settings, SettingsContent, SettingsStore};
use theme::{Appearance, GlobalTheme, Theme};
use zenith_ui::tokens::{TITLE_BAR_DARK, TITLE_BAR_DARK_INACTIVE, rgb};

/// `zenith.title_bar.dark`, read live.
#[derive(Clone, Copy, RegisterSetting)]
pub struct DarkBarSettings {
    pub dark: bool,
}

impl Settings for DarkBarSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let title_bar = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.title_bar.as_ref());
        Self {
            dark: title_bar
                .and_then(|title_bar| title_bar.dark)
                .unwrap_or(true),
        }
    }
}

/// `theme` with the dark bar, or `None` when it needs no change: a dark theme keeps its own bar,
/// and a theme that already has the dark bar has nothing to patch.
pub(crate) fn patched(theme: &Theme) -> Option<Theme> {
    let colors = &theme.styles.colors;
    let (active, inactive) = (rgb(TITLE_BAR_DARK), rgb(TITLE_BAR_DARK_INACTIVE));
    if theme.appearance != Appearance::Light
        || (colors.title_bar_background == active
            && colors.title_bar_inactive_background == inactive)
    {
        return None;
    }
    let mut theme = theme.clone();
    theme.styles.colors.title_bar_background = active;
    theme.styles.colors.title_bar_inactive_background = inactive;
    Some(theme)
}

/// Brings the active theme in line with the setting. Turning the setting off reloads the theme
/// from the settings, which drops the patch.
pub(crate) fn apply(cx: &mut App) {
    let theme = GlobalTheme::theme(cx).clone();
    if DarkBarSettings::get_global(cx).dark {
        if let Some(theme) = patched(&theme) {
            GlobalTheme::update_theme(cx, Arc::new(theme));
            cx.refresh_windows();
        }
    } else if theme.styles.colors.title_bar_background == rgb(TITLE_BAR_DARK)
        && theme.appearance == Appearance::Light
    {
        theme_settings::reload_theme(cx);
    }
}

pub(crate) fn init(cx: &mut App) {
    apply(cx);
    // After theme_settings' own observer (registered first), so a theme switch is patched after
    // it has replaced the theme.
    cx.observe_global::<SettingsStore>(apply).detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{BorrowAppContext as _, Rgba, TestAppContext};
    use settings::{ThemeName, ThemeSelection};
    use theme::{LoadThemes, ThemeRegistry};
    use zenith_ui::tokens::{ON_DARK_MUTED, ON_DARK_TEXT, on_dark_bar};

    const LIGHT: &str = "Test Light";

    fn set(cx: &mut App, change: impl FnOnce(&mut settings::SettingsContent)) {
        cx.update_global::<SettingsStore, _>(|store, cx| store.update_user_settings(cx, change));
    }

    fn select_light(cx: &mut App) {
        set(cx, |content| {
            content.theme.theme = Some(ThemeSelection::Static(ThemeName(LIGHT.into())));
        });
    }

    fn set_dark_bar(cx: &mut App, dark: bool) {
        set(cx, |content| {
            content
                .zenith
                .get_or_insert_default()
                .title_bar
                .get_or_insert_default()
                .dark = Some(dark);
        });
    }

    /// One Dark plus a light theme made from it, the theme settings and the dark bar observer.
    fn init_test(cx: &mut App) {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(LoadThemes::JustBase, cx);
        let mut light = (*ThemeRegistry::global(cx).get("One Dark").unwrap()).clone();
        light.name = LIGHT.into();
        light.id = LIGHT.into();
        light.appearance = Appearance::Light;
        ThemeRegistry::global(cx).insert_themes([light]);
        init(cx);
    }

    fn bar(cx: &App) -> gpui::Hsla {
        GlobalTheme::theme(cx).styles.colors.title_bar_background
    }

    // Observers run when the outermost `cx.update` ends, so each settings change is its own call.
    fn theme_of(cx: &mut TestAppContext) -> Arc<Theme> {
        cx.update(|cx| GlobalTheme::theme(cx).clone())
    }

    #[gpui::test]
    fn test_dark_title_bar_in_light_theme(cx: &mut TestAppContext) {
        cx.update(init_test);
        cx.update(|cx| {
            assert_ne!(bar(cx), rgb(TITLE_BAR_DARK), "One Dark keeps its own bar");
            assert!(on_dark_bar(cx).is_none());
        });
        cx.update(select_light);
        cx.update(|cx| {
            assert_eq!(GlobalTheme::theme(cx).name.as_ref(), LIGHT);
            assert_eq!(bar(cx), rgb(TITLE_BAR_DARK));
            assert_eq!(
                GlobalTheme::theme(cx)
                    .styles
                    .colors
                    .title_bar_inactive_background,
                rgb(TITLE_BAR_DARK_INACTIVE)
            );
            assert_eq!(on_dark_bar(cx), Some(rgb(ON_DARK_TEXT)));
        });
    }

    #[gpui::test]
    fn test_dark_theme_is_left_alone(cx: &mut TestAppContext) {
        cx.update(init_test);
        let before = theme_of(cx);
        cx.update(|cx| set_dark_bar(cx, true));
        assert!(Arc::ptr_eq(&before, &theme_of(cx)));
    }

    #[gpui::test]
    fn test_patch_runs_once_and_never_loops(cx: &mut TestAppContext) {
        cx.update(init_test);
        cx.update(select_light);
        let patched_once = theme_of(cx);
        assert_eq!(
            patched_once.styles.colors.title_bar_background,
            rgb(TITLE_BAR_DARK)
        );
        // The same value again: no new theme, so nothing for a second round to react to.
        cx.update(apply);
        cx.update(|cx| set(cx, |_| {}));
        assert!(Arc::ptr_eq(&patched_once, &theme_of(cx)));
        assert!(patched(&patched_once).is_none());
    }

    #[gpui::test]
    fn test_turning_the_setting_off_restores_the_themes_bar(cx: &mut TestAppContext) {
        cx.update(init_test);
        cx.update(select_light);
        cx.update(|cx| assert_eq!(bar(cx), rgb(TITLE_BAR_DARK)));
        cx.update(|cx| set_dark_bar(cx, false));
        cx.update(|cx| {
            assert_ne!(bar(cx), rgb(TITLE_BAR_DARK));
            assert!(on_dark_bar(cx).is_none());
        });
        cx.update(|cx| set_dark_bar(cx, true));
        cx.update(|cx| assert_eq!(bar(cx), rgb(TITLE_BAR_DARK)));
    }

    fn luminance(color: gpui::Hsla) -> f32 {
        let rgba = Rgba::from(color);
        let channel = |c: f32| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(rgba.r) + 0.7152 * channel(rgba.g) + 0.0722 * channel(rgba.b)
    }

    fn contrast(a: u32, b: u32) -> f32 {
        let (a, b) = (luminance(rgb(a)), luminance(rgb(b)));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn test_text_on_the_dark_bar_has_aa_contrast() {
        for bar in [TITLE_BAR_DARK, TITLE_BAR_DARK_INACTIVE] {
            for text in [ON_DARK_TEXT, ON_DARK_MUTED] {
                let ratio = contrast(text, bar);
                assert!(ratio >= 4.5, "{text:06x} on {bar:06x} is {ratio:.2}:1");
            }
        }
    }
}
