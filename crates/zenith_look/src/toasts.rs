// SPDX-License-Identifier: GPL-3.0-or-later
//! Zenith's toast chrome (UI-55 55.4): the card frame and the primary button style of
//! `workspace`'s notifications. The hooks in `workspace::notifications` read the global set here;
//! without it upstream's look stays.

use gpui::{App, Div, Hsla, Stateful, div, prelude::*, px};
use theme::{ActiveTheme as _, Theme};
use ui::{ButtonStyle, Color};
use workspace::notifications::ZenithToastChrome;
use zenith_ui::{Tone, tokens};

pub(crate) fn init(cx: &mut App) {
    cx.set_global(ZenithToastChrome {
        frame,
        primary_button: ButtonStyle::Outlined,
    });
}

/// The tone a toast's icon colour stands for; anything else is plain information.
pub(crate) fn tone_of(color: Option<Color>) -> Tone {
    match color {
        Some(Color::Error) => Tone::Error,
        Some(Color::Warning) => Tone::Warn,
        Some(Color::Success) => Tone::Ok,
        _ => Tone::Info,
    }
}

/// `(background, border, strip)` of a toast whose icon has `color`.
pub(crate) fn toast_colors(color: Option<Color>, theme: &Theme) -> (Hsla, Hsla, Hsla) {
    let colors = theme.colors();
    (
        colors.background,
        colors.border_variant,
        tone_of(color).mark(theme),
    )
}

fn frame(el: Stateful<Div>, color: Option<Color>, cx: &App) -> Stateful<Div> {
    let (bg, border, strip) = toast_colors(color, cx.theme());
    el.relative()
        .bg(bg)
        .rounded(tokens::R_CARD)
        .border_1()
        .border_color(border)
        .shadow(tokens::shadow_popup())
        .pt(px(10.))
        .pr(px(10.))
        .pb(px(10.))
        .pl(px(12.))
        .debug_selector(|| "zenith-toast".into())
        .child(
            div()
                .debug_selector(|| "zenith-toast-strip".into())
                .absolute()
                .left_0()
                // Offsets start inside the 1 px border: the strip sits 9 px from the card's edge.
                .top(px(8.))
                .bottom(px(8.))
                .w(px(3.))
                .rounded(tokens::R_HAIR)
                .bg(strip),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext, VisualTestContext, size};
    use project::{LanguageServerPromptRequest, Project};
    use settings::SettingsStore;
    use theme::Appearance;
    use ui::StyledExt as _;
    use workspace::{
        Workspace,
        notifications::{
            LanguageServerPrompt, NotificationId, simple_message_notification::MessageNotification,
        },
    };

    const LIGHT: &str = "One Light";
    const DARK: &str = "Zenith Dark";
    const REAL_SIZES: [(f32, f32); 3] = [(1000., 700.), (1400., 900.), (1000., 420.)];

    struct Probe;

    async fn open(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            // The column is `w_112` = 28 rem: 448 px at the app's UI font size of 16, not the test's 14.
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |s| s.theme.ui_font_size = Some(16.0.into()))
            });
            cx.set_global(db::AppDatabase::test_new());
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            zenith_ui::init(cx);
            init(cx);
        });
        let project = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
        cx.run_until_parked();
        (workspace, cx)
    }

    fn set_theme(cx: &mut VisualTestContext, name: &'static str, appearance: Appearance) {
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |s| {
                    theme_settings::set_theme(s, name, appearance, appearance)
                })
            })
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| cx.theme().name.to_string()), name);
    }

    fn show_message(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        workspace.update(cx, |workspace, cx| {
            workspace.show_notification(NotificationId::unique::<Probe>(), cx, |cx| {
                cx.new(|cx| {
                    MessageNotification::zenith(
                        "Set up WordPress tools?",
                        Some("Install the language servers.".into()),
                        ui::IconName::Download,
                        Color::Accent,
                        cx,
                    )
                })
            })
        });
        cx.run_until_parked();
        draw(cx);
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[test]
    fn test_tone_of() {
        assert_eq!(tone_of(Some(Color::Error)), Tone::Error);
        assert_eq!(tone_of(Some(Color::Warning)), Tone::Warn);
        assert_eq!(tone_of(Some(Color::Success)), Tone::Ok);
        assert_eq!(tone_of(Some(Color::Muted)), Tone::Info);
        assert_eq!(tone_of(None), Tone::Info);
    }

    #[gpui::test]
    async fn test_toast_has_strip(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx).await;
        show_message(&workspace, cx);
        let card = cx.debug_bounds("zenith-toast").expect("toast card");
        let strip = cx.debug_bounds("zenith-toast-strip").expect("strip");
        assert_eq!(strip.size.width, px(3.));
        // Flush left inside the 1 px border; 8 px from its inner edge at top and bottom.
        assert_eq!(strip.origin.x, card.origin.x + px(1.));
        assert_eq!(strip.origin.y, card.origin.y + px(9.));
        assert_eq!(strip.bottom(), card.bottom() - px(9.));
    }

    fn show_lsp_prompt(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        workspace.update(cx, |workspace, cx| {
            let request = LanguageServerPromptRequest::test(
                gpui::PromptLevel::Warning,
                "Server is out of date".to_string(),
                vec![lsp::MessageActionItem {
                    title: "Update".to_string(),
                    properties: Default::default(),
                }],
                "php".to_string(),
            );
            let id = NotificationId::composite::<LanguageServerPrompt>(request.id);
            workspace.show_notification(id, cx, |cx| {
                cx.new(|cx| LanguageServerPrompt::new(request, cx))
            });
        });
        cx.run_until_parked();
        draw(cx);
    }

    #[gpui::test]
    async fn test_lsp_prompt_has_strip(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx).await;
        show_lsp_prompt(&workspace, cx);
        assert!(cx.debug_bounds("zenith-toast-strip").is_some());
    }

    /// The prompt's inner column has its own `p_3`: the chrome must add no padding on top, so
    /// the card is as tall as with upstream's bare frame (a doubled padding adds 20 px).
    #[gpui::test]
    async fn test_lsp_prompt_keeps_upstream_padding(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx).await;
        cx.update(|_, cx| {
            cx.set_global(ZenithToastChrome {
                frame: |el, _, cx| el.elevation_3(cx).debug_selector(|| "zenith-toast".into()),
                primary_button: ButtonStyle::Outlined,
            })
        });
        show_lsp_prompt(&workspace, cx);
        let upstream = cx.debug_bounds("zenith-toast").expect("bare card");
        cx.update(|_, cx| {
            init(cx);
            cx.refresh_windows();
        });
        draw(cx);
        let chrome = cx.debug_bounds("zenith-toast").expect("chrome card");
        assert_eq!(chrome.size.height, upstream.size.height);
        assert_eq!(chrome.size.width, upstream.size.width);
    }

    #[gpui::test]
    async fn test_toast_size_at_real_windows(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx).await;
        show_message(&workspace, cx);
        for (theme, appearance) in [(LIGHT, Appearance::Light), (DARK, Appearance::Dark)] {
            set_theme(cx, theme, appearance);
            for (w, h) in REAL_SIZES {
                cx.simulate_resize(size(px(w), px(h)));
                draw(cx);
                let card = cx.debug_bounds("zenith-toast").expect("toast card");
                let label = format!("{theme} {w}x{h}");
                assert_eq!(card.size.width, px(448.), "{label}");
                assert_eq!(card.right(), px(w - 12.), "{label}");
                assert!(card.bottom() <= px(h - 12.), "{label}");
                assert!(card.top() >= px(0.), "{label}");
            }
        }
    }

    #[gpui::test]
    async fn test_toast_colors_follow_theme(cx: &mut TestAppContext) {
        let (_, cx) = open(cx).await;
        let mut backgrounds = Vec::new();
        for (name, appearance) in [(LIGHT, Appearance::Light), (DARK, Appearance::Dark)] {
            set_theme(cx, name, appearance);
            let (colors, theme) = cx.update(|_, cx| {
                (
                    toast_colors(Some(Color::Warning), cx.theme()),
                    cx.theme().clone(),
                )
            });
            assert_eq!(colors.0, theme.colors().background, "{name}");
            assert_eq!(colors.1, theme.colors().border_variant, "{name}");
            assert_eq!(colors.2, theme.status().warning, "{name}");
            backgrounds.push(colors.0);
        }
        assert_ne!(backgrounds[0], backgrounds[1]);
    }
}
