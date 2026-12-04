//! The About window. Board: `61-about-and-updates`. 13.1 draws the Idle and DevBuild cards only.

use std::{sync::Arc, time::Duration};

use gpui::{
    App, AppContext as _, ClipboardItem, Context, FocusHandle, Focusable, FontWeight, Image,
    ImageFormat, Role, SharedString, Size, Task, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, img, point, px,
};
use release_channel::{AppCommitSha, AppVersion, ReleaseChannel};
use ui::{Button, ButtonCommon as _, ButtonStyle, Clickable as _, Color, prelude::*};
use util::ResultExt as _;
use zenith_ui::{
    Badge, DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, Tone, ZButton, ZButtonVariant,
    move_focus, tokens as T,
};

use crate::{CheckForUpdates, release_tag_label, version_info};

const NO_CHECKS: &str = "Update checks need a release build.";
const CREDIT: &str = "Built on Zed by Zed Industries. Not affiliated with Zed Industries.";
const TAGLINE: &str = "A fast native editor for PHP, JavaScript, WordPress and Laravel work.";
/// How long Copy Version Info reads "Copied".
const COPIED_FOR: Duration = Duration::from_secs(2);

/// 13.3 adds Checking, UpToDate, Available, Installing, Ready and Failed.
enum UpdateState {
    Idle,
    /// No release version is stamped in: nothing to compare against.
    DevBuild,
}

pub struct AboutWindow {
    focus: FocusHandle,
    licences_focus: FocusHandle,
    version: &'static str,
    state: UpdateState,
    app_icon: Arc<Image>,
    /// First 10 characters of the commit, when the build has one.
    sha: Option<SharedString>,
    zed_version: String,
    copied: bool,
    /// Held so closing the window cancels the reset.
    reset_copied: Option<Task<()>>,
    /// Tab stops between the root and Check, taken once after the first frame.
    focus_steps: Option<usize>,
}

impl AboutWindow {
    fn new(version: &'static str, cx: &mut Context<Self>) -> Self {
        let state = match semver::Version::parse(version) {
            Ok(_) => UpdateState::Idle,
            Err(_) => UpdateState::DevBuild,
        };
        let sha = AppCommitSha::try_global(cx)
            .map(|sha| sha.full())
            .filter(|sha| !sha.is_empty())
            .map(|sha| SharedString::from(sha.chars().take(10).collect::<String>()));
        let zed = AppVersion::global(cx);
        // Steps to Check: Close, the build-hash copy button when there is one, then Check. A disabled
        // Check is no tab stop, so a dev build stops on Close.
        let focus_steps = if matches!(state, UpdateState::Idle) {
            2 + usize::from(sha.is_some())
        } else {
            1
        };
        Self {
            focus: cx.focus_handle(),
            // Between Check (1) and Copy (3); a tracked handle keeps its own index.
            licences_focus: cx.focus_handle().tab_index(2).tab_stop(true),
            version,
            state,
            app_icon: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../zed/resources/app-icon@2x.png").to_vec(),
            )),
            sha,
            zed_version: format!("{}.{}.{}", zed.major, zed.minor, zed.patch),
            copied: false,
            reset_copied: None,
            focus_steps: Some(focus_steps),
        }
    }

    pub(crate) fn card_text(&self) -> SharedString {
        match self.state {
            UpdateState::Idle => "Not checked yet".into(),
            UpdateState::DevBuild => NO_CHECKS.into(),
        }
    }

    pub(crate) fn check_enabled(&self) -> bool {
        matches!(self.state, UpdateState::Idle)
    }

    fn copy_version_info(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Not on the render path: `os_version` asks the OS.
        let text = version_info(
            self.version,
            self.sha.as_deref(),
            &self.zed_version,
            &client::telemetry::os_version(),
        );
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        self.reset_copied = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn copy_build(&mut self, cx: &mut Context<Self>) {
        if let Some(sha) = self.sha.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(sha.to_string()));
        }
    }

    /// Focus starts on Check. The kit's buttons have no focus handles to target, so walk the
    /// tab stops from the root once the first frame has registered them.
    fn focus_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(steps) = self.focus_steps.take() else {
            return;
        };
        let root = self.focus.clone();
        window.defer(cx, move |window, cx| {
            root.focus(window, cx);
            for _ in 0..steps {
                window.focus_next(cx);
            }
        });
    }
}

impl Focusable for AboutWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.focus_check(window, cx);
        let c = cx.theme().colors();
        let (next, prev) = (self.focus.clone(), self.focus.clone());

        let version_line = match (&self.state, release_tag_label(self.version)) {
            (UpdateState::DevBuild, _) => Label::new("Development build").into_any_element(),
            (_, label) => h_flex()
                .gap(px(8.))
                .child(Label::new(format!("Version {}", self.version)))
                .when_some(label, |row, label| row.child(Badge::new(label, Tone::Warn)))
                .into_any_element(),
        };

        let header = h_flex()
            .gap(px(16.))
            .child(
                img(self.app_icon.clone())
                    .size(px(72.))
                    .flex_none()
                    .rounded(T::R_MODAL),
            )
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(
                        Label::new("Zenith")
                            .size(LabelSize::Custom(T::FS_DISPLAY))
                            .weight(FontWeight::SEMIBOLD),
                    )
                    .child(version_line)
                    .when_some(self.sha.clone(), |col, sha| {
                        col.child(
                            h_flex()
                                .gap(px(4.))
                                .child(
                                    Label::new(format!("Build {sha}"))
                                        .size(LabelSize::Custom(T::FS_SMALL))
                                        .color(Color::Muted)
                                        .buffer_font(cx),
                                )
                                .child(
                                    ZButton::icon_only(
                                        "zenith-about-copy-sha",
                                        IconName::Copy,
                                        "Copy build hash",
                                        ZButtonVariant::Ghost,
                                    )
                                    .tab_index(1)
                                    .on_click(cx.listener(|this, _, _, cx| this.copy_build(cx))),
                                ),
                        )
                    }),
            );

        let card = h_flex()
            .id("zenith-about-update")
            .gap(px(10.))
            .py(px(12.))
            .px(px(14.))
            .rounded(T::R_CARD)
            .bg(c.element_background)
            .child(Icon::new(IconName::Info).color(Color::Muted))
            .child(div().flex_1().child(Label::new(self.card_text())))
            .child(
                ZButton::secondary("zenith-about-check", "Check for Updates")
                    .icon(IconName::RotateCw)
                    .tab_index(1)
                    .disabled(!self.check_enabled())
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(CheckForUpdates), cx)
                    }),
            );

        let licences = div()
            .on_action(|_: &menu::Confirm, window, cx| {
                window.dispatch_action(Box::new(zed_actions::OpenLicenses), cx)
            })
            .child(
                Button::new("zenith-about-licences", "Open source licences")
                    .style(ButtonStyle::Transparent)
                    .color(Color::Accent)
                    .track_focus(&self.licences_focus)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(zed_actions::OpenLicenses), cx)
                    }),
            );

        let footer = h_flex()
            .gap(px(12.))
            .child(licences)
            .child(Label::new("GPL-3.0-or-later").color(Color::Muted))
            .child(div().flex_1())
            .child(
                ZButton::secondary(
                    "zenith-about-copy",
                    if self.copied {
                        "Copied"
                    } else {
                        "Copy Version Info"
                    },
                )
                .icon(if self.copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .aria_label("Copy Version Info")
                .tab_index(3)
                .on_click(cx.listener(|this, _, window, cx| this.copy_version_info(window, cx))),
            );

        v_flex()
            .id("zenith-about")
            .key_context(DIALOG_CONTEXT)
            .tab_group()
            .track_focus(&self.focus)
            .role(Role::Dialog)
            .aria_label("About Zenith")
            .size_full()
            .p(px(28.))
            .gap(px(16.))
            .bg(c.background)
            .text_color(c.text)
            .on_action(|_: &menu::Cancel, window, _| window.remove_window())
            .on_action(move |_: &FocusNextControl, window, cx| move_focus(&next, true, window, cx))
            .on_action(move |_: &FocusPreviousControl, window, cx| {
                move_focus(&prev, false, window, cx)
            })
            .child(
                h_flex().justify_end().child(
                    ZButton::icon_only(
                        "zenith-about-close",
                        IconName::Close,
                        "Close",
                        ZButtonVariant::Ghost,
                    )
                    .tab_index(0)
                    .on_click(|_, window, _| window.remove_window()),
                ),
            )
            .child(header)
            .child(card)
            .child(Label::new(TAGLINE).color(Color::Muted))
            .child(
                Label::new(CREDIT)
                    .size(LabelSize::Small)
                    .color(Color::Muted),
            )
            .child(div().flex_1())
            .child(footer)
    }
}

/// Opens About, or brings the open one to the front.
pub fn open(cx: &mut App) {
    open_with(crate::ZENITH_VERSION, cx);
}

pub(crate) fn open_with(version: &'static str, cx: &mut App) -> Option<WindowHandle<AboutWindow>> {
    // Don't open About twice.
    if let Some(existing) = cx
        .windows()
        .into_iter()
        .find_map(|w| w.downcast::<AboutWindow>())
    {
        existing
            .update(cx, |_, window, _| window.activate_window())
            .log_err();
        return Some(existing);
    }

    let size = Size {
        width: px(480.),
        height: px(440.),
    };
    let display_id = cx.active_display().map(|display| display.id());
    cx.open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("About Zenith".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(12.))),
            }),
            window_bounds: Some(WindowBounds::centered(display_id, size, cx)),
            display_id,
            is_resizable: false,
            is_minimizable: false,
            kind: WindowKind::Floating,
            app_id: ReleaseChannel::try_global(cx).map(|c| c.app_id().to_owned()),
            ..Default::default()
        },
        |window, cx| {
            window.activate_window();
            cx.new(|cx| AboutWindow::new(version, cx))
        },
    )
    .log_err()
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{KeyBinding, TestAppContext, VisualTestContext};
    use release_channel::AppCommitSha;
    use settings::SettingsStore;

    use super::*;
    use crate::CheckForUpdates;

    const RELEASE: &str = "0.1.0-alpha.1";
    const SHA_FULL: &str = "7f63d1bae6aabbccddeeff00112233445566778899";
    const SHA_SHORT: &str = "7f63d1bae6";

    fn setup(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            cx.bind_keys([
                KeyBinding::new("escape", menu::Cancel, None),
                KeyBinding::new("enter", menu::Confirm, None),
                KeyBinding::new("tab", zenith_ui::FocusNextControl, Some("ZenithDialog")),
                KeyBinding::new(
                    "shift-tab",
                    zenith_ui::FocusPreviousControl,
                    Some("ZenithDialog"),
                ),
            ]);
        });
    }

    fn open_about(version: &'static str, cx: &TestAppContext) -> VisualTestContext {
        let window = cx
            .update(|cx| open_with(version, cx))
            .expect("About window opens");
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        cx
    }

    #[gpui::test]
    fn test_about_action_opens_zenith_window(cx: &mut TestAppContext) {
        setup(cx);
        cx.update(|cx| {
            // What upstream registers; Zenith's listener is added after and must win.
            cx.on_action(|_: &zed_actions::About, _| panic!("upstream"));
            crate::init(cx);
        });
        cx.update(|cx| cx.dispatch_action(&zed_actions::About));
        cx.run_until_parked();
        let windows = cx.update(|cx| cx.windows());
        assert_eq!(windows.len(), 1);
        assert!(windows[0].downcast::<AboutWindow>().is_some());
        // A second About does not open a second window.
        cx.update(|cx| cx.dispatch_action(&zed_actions::About));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows()).len(), 1);
    }

    #[gpui::test]
    fn test_escape_closes(cx: &mut TestAppContext) {
        setup(cx);
        let app = cx.clone();
        let mut cx = open_about(RELEASE, cx);
        assert_eq!(app.windows().len(), 1);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(app.windows().len(), 0);
    }

    /// What Enter does after `tabs` Tab presses from the initial focus: the controls have no
    /// focus handles to compare, so the effect names the control.
    fn control_after_tabs(
        version: &'static str,
        tabs: usize,
        cx: &mut TestAppContext,
    ) -> &'static str {
        let licences = Rc::new(Cell::new(0));
        let checks = Rc::new(Cell::new(0));
        cx.update(|cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
            let (l, c) = (licences.clone(), checks.clone());
            cx.on_action(move |_: &zed_actions::OpenLicenses, _| l.set(l.get() + 1));
            cx.on_action(move |_: &CheckForUpdates, _| c.set(c.get() + 1));
        });
        let app = cx.clone();
        let mut cx = open_about(version, cx);
        let keys = "tab ".repeat(tabs) + "enter";
        cx.simulate_keystrokes(&keys);
        cx.run_until_parked();
        if app.windows().is_empty() {
            return "close";
        }
        if licences.get() == 1 {
            return "licences";
        }
        if checks.get() == 1 {
            return "check";
        }
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        if copied.starts_with("Zenith 0.1.0-alpha.1\n") {
            return "copy";
        }
        if copied == SHA_SHORT {
            return "hash";
        }
        "nothing"
    }

    fn controls_by_tab_count(
        version: &'static str,
        count: usize,
        cx: &mut TestAppContext,
    ) -> Vec<&'static str> {
        (0..count)
            .map(|tabs| {
                let control = control_after_tabs(version, tabs, cx);
                cx.update(|cx| {
                    for window in cx.windows() {
                        window
                            .update(cx, |_, window, _| window.remove_window())
                            .ok();
                    }
                });
                cx.run_until_parked();
                control
            })
            .collect()
    }

    fn set_build_hash(cx: &mut TestAppContext) {
        cx.update(|cx| {
            AppCommitSha::set_global(AppCommitSha::new(SHA_FULL.into()), cx);
        });
    }

    #[gpui::test]
    fn test_tab_order(cx: &mut TestAppContext) {
        setup(cx);
        // Focus starts on Check; Tab walks licences, Copy, then wraps to Close.
        assert_eq!(
            controls_by_tab_count(RELEASE, 4, cx),
            ["check", "licences", "copy", "close"]
        );
    }

    #[gpui::test]
    fn test_tab_order_with_build_hash(cx: &mut TestAppContext) {
        setup(cx);
        set_build_hash(cx);
        // The hash button (tab index 1) sits between Close and Check, so it comes last here.
        assert_eq!(
            controls_by_tab_count(RELEASE, 5, cx),
            ["check", "licences", "copy", "close", "hash"]
        );
    }

    #[gpui::test]
    fn test_dev_build_with_build_hash_starts_on_close(cx: &mut TestAppContext) {
        setup(cx);
        set_build_hash(cx);
        assert_eq!(controls_by_tab_count("dev", 1, cx), ["close"]);
    }

    #[gpui::test]
    fn test_dev_build_card(cx: &mut TestAppContext) {
        setup(cx);
        let app = cx.clone();
        let window = cx.update(|cx| open_with("dev", cx)).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        window
            .read_with(&cx, |about, _| {
                assert_eq!(about.card_text(), "Update checks need a release build.");
                assert!(!about.check_enabled());
            })
            .unwrap();
        // A disabled Check is no tab stop, so focus starts on Close.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(app.windows().len(), 0);
    }

    #[gpui::test]
    fn test_copied_label_lasts_two_seconds(cx: &mut TestAppContext) {
        setup(cx);
        let window = cx.update(|cx| open_with(RELEASE, cx)).unwrap();
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        let copied = |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.copied).unwrap();
        // Copy Version Info is two Tab stops after Check (licences, then Copy).
        vcx.simulate_keystrokes("tab tab enter");
        assert!(copied(&vcx));
        vcx.executor().advance_clock(Duration::from_millis(1900));
        assert!(copied(&vcx));
        vcx.executor().advance_clock(Duration::from_millis(200));
        vcx.run_until_parked();
        assert!(!copied(&vcx));
    }
}
