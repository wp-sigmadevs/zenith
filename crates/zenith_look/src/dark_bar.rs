//! A dark title bar (and rails, which share its colour) in light themes: `zenith.title_bar.dark`.
//!
//! gpui has one global theme, so the bar cannot use another theme. Instead the active theme's two
//! title-bar background keys are replaced. `apply` runs when the settings change and whenever the
//! active theme is replaced (a system appearance flip, startup and extension themes, "Reload
//! Theme"), so the patch never goes stale.
//!
//! Observing `GlobalTheme` does not loop, though `apply` itself replaces the theme: `patched`
//! returns `None` once the keys hold the dark values, so the second round changes nothing. Turning
//! the setting off reloads the theme only when the active one is the very `Arc` this module made,
//! so a light theme whose own bar happens to be dark cannot reload forever.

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
                .unwrap_or(false),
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
            let theme = Arc::new(theme);
            cx.set_global(OurPatch(theme.clone()));
            GlobalTheme::update_theme(cx, theme);
            cx.refresh_windows();
        }
    } else if cx
        .try_global::<OurPatch>()
        .is_some_and(|ours| Arc::ptr_eq(&ours.0, &theme))
    {
        theme_settings::reload_theme(cx);
    }
}

/// The theme `apply` last made, so turning the setting off knows the active theme is its own.
struct OurPatch(Arc<Theme>);

impl gpui::Global for OurPatch {}

pub(crate) fn init(cx: &mut App) {
    apply(cx);
    // After theme_settings' own observer (registered first), so a theme switch is patched after
    // it has replaced the theme.
    cx.observe_global::<SettingsStore>(apply).detach();
    // A reload that no settings change caused: system appearance, extension and startup themes,
    // "Reload Theme".
    cx.observe_global::<GlobalTheme>(apply).detach();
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
    /// The dark bar is off by default (owner, 2026-12-02), so the feature tests turn it on.
    fn init_test(cx: &mut App) {
        init_defaults(cx);
        set_dark_bar(cx, true);
    }

    fn init_defaults(cx: &mut App) {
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

    #[gpui::test]
    fn test_dark_bar_is_off_by_default(cx: &mut TestAppContext) {
        cx.update(init_defaults);
        cx.update(|cx| assert!(!DarkBarSettings::get_global(cx).dark));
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
    fn test_reload_without_a_settings_change_keeps_the_bar_dark(cx: &mut TestAppContext) {
        cx.update(init_test);
        cx.update(select_light);
        cx.update(|cx| assert_eq!(bar(cx), rgb(TITLE_BAR_DARK)));
        // "Reload Theme", a system appearance flip or an extension theme loading: the theme is
        // replaced and no setting moved.
        cx.update(theme_settings::reload_theme);
        cx.update(|cx| {
            assert_eq!(GlobalTheme::theme(cx).name.as_ref(), LIGHT);
            assert_eq!(bar(cx), rgb(TITLE_BAR_DARK));
        });
    }

    /// Counts the times the active theme is replaced.
    fn count_theme_updates(cx: &mut TestAppContext) -> std::rc::Rc<std::cell::Cell<usize>> {
        let count = std::rc::Rc::new(std::cell::Cell::new(0));
        cx.update(|cx| {
            let count = count.clone();
            cx.observe_global::<GlobalTheme>(move |_| count.set(count.get() + 1))
                .detach();
        });
        count
    }

    #[gpui::test]
    fn test_the_theme_observer_settles_after_one_patch(cx: &mut TestAppContext) {
        cx.update(init_test);
        let updates = count_theme_updates(cx);
        cx.update(select_light);
        // The reload for the new theme name and our patch of it reach observers as one change;
        // the observer's own second round finds the keys already dark and replaces nothing.
        assert_eq!(updates.get(), 1);
        cx.run_until_parked();
        cx.update(|cx| set(cx, |_| {}));
        assert_eq!(updates.get(), 1);
    }

    #[gpui::test]
    fn test_a_light_theme_with_its_own_dark_bar_does_not_reload_forever(cx: &mut TestAppContext) {
        cx.update(init_test);
        cx.update(|cx| {
            let mut own = (*ThemeRegistry::global(cx).get(LIGHT).unwrap()).clone();
            own.name = "Own Dark Bar".into();
            own.id = "Own Dark Bar".into();
            own.styles.colors.title_bar_background = rgb(TITLE_BAR_DARK);
            own.styles.colors.title_bar_inactive_background = rgb(TITLE_BAR_DARK_INACTIVE);
            ThemeRegistry::global(cx).insert_themes([own]);
            set(cx, |content| {
                content.theme.theme =
                    Some(ThemeSelection::Static(ThemeName("Own Dark Bar".into())));
            });
        });
        let updates = count_theme_updates(cx);
        cx.update(|cx| set_dark_bar(cx, false));
        cx.run_until_parked();
        // Not our patch, so switching the setting off leaves it alone.
        assert_eq!(updates.get(), 0);
        cx.update(|cx| assert_eq!(bar(cx), rgb(TITLE_BAR_DARK)));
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
