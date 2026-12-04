//! The About window. Board: `61-about-and-updates`. The update card draws what the `Updater`
//! says: idle, development build, checking, up to date, available and failed. Installing and
//! Ready arrive with 13.5.

use std::{sync::Arc, time::Duration};

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight,
    Image, ImageFormat, Role, SharedString, Size, Subscription, Task, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, img, point, px,
};
use release_channel::{AppCommitSha, AppVersion, ReleaseChannel};
use ui::{Color, prelude::*};
use util::ResultExt as _;
use zenith_ui::{
    Badge, DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, Spinner, Tone, ZButton,
    ZButtonVariant, move_focus, tokens as T,
};

use crate::{
    check::{UpdateState, Updater},
    feed, release_tag_label, version_info,
};

const NO_CHECKS: &str = "Update checks need a release build.";
const CREDIT: &str = "Built on Zed by Zed Industries. Not affiliated with Zed Industries.";
const TAGLINE: &str = "A fast native editor for PHP, JavaScript, WordPress and Laravel work.";
/// How long Copy Version Info reads "Copied".
const COPIED_FOR: Duration = Duration::from_secs(2);

pub struct AboutWindow {
    focus: FocusHandle,
    version: &'static str,
    updater: Entity<Updater>,
    _updater: Subscription,
    app_icon: Arc<Image>,
    /// First 10 characters of the commit, when the build has one.
    sha: Option<SharedString>,
    zed_version: String,
    copied: bool,
    /// Held so closing the window cancels the reset.
    reset_copied: Option<Task<()>>,
    sha_copied: bool,
    reset_sha_copied: Option<Task<()>>,
    /// Tracks the card's button row, so a change that removes the focused button is noticed.
    card_focus: FocusHandle,
    /// The kind of state the card last drew.
    last_kind: std::mem::Discriminant<UpdateState>,
    /// Tab stops between the root and Check, taken once after the first frame.
    focus_steps: Option<usize>,
}

impl AboutWindow {
    fn new(updater: Entity<Updater>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let version = updater.read(cx).version;
        let dev = updater.read(cx).state == UpdateState::DevBuild;
        let sha = AppCommitSha::try_global(cx)
            .map(|sha| sha.full())
            .filter(|sha| !sha.is_empty())
            .map(|sha| SharedString::from(sha.chars().take(10).collect::<String>()));
        let zed = AppVersion::global(cx);
        // Steps to the card's button: Close, the build-hash copy button when there is one, then the
        // button. A disabled one is no tab stop, so a dev build stops on Close.
        let focus_steps = Self::steps_to_card(dev, sha.is_some());
        let last_kind = std::mem::discriminant(&updater.read(cx).state);
        Self {
            focus: cx.focus_handle(),
            version,
            _updater: cx.observe_in(&updater, window, |this, _, window, cx| {
                // A change of state may remove the focused button (Later, Release notes, Open
                // release page). Walk focus back to the card's main button, or Esc, Tab and Enter
                // die. A notify that leaves the state alone (a silent background check) keeps the
                // user's place.
                let kind = std::mem::discriminant(this.state(cx));
                let changed = std::mem::replace(&mut this.last_kind, kind) != kind;
                if changed && this.card_focus.contains_focused(window, cx) {
                    let dev = *this.state(cx) == UpdateState::DevBuild;
                    this.focus_steps = Some(Self::steps_to_card(dev, this.sha.is_some()));
                }
                cx.notify();
            }),
            updater,
            app_icon: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../zed/resources/app-icon@2x.png").to_vec(),
            )),
            sha,
            zed_version: format!("{}.{}.{}", zed.major, zed.minor, zed.patch),
            copied: false,
            reset_copied: None,
            sha_copied: false,
            reset_sha_copied: None,
            card_focus: cx.focus_handle(),
            last_kind,
            focus_steps: Some(focus_steps),
        }
    }

    fn state<'a>(&self, cx: &'a App) -> &'a UpdateState {
        &self.updater.read(cx).state
    }

    fn last_checked(&self, last: Option<u64>, cx: &App) -> SharedString {
        match last {
            Some(at) => format!(
                "Last checked {}",
                when(at, self.updater.read(cx).now(), local_offset())
            )
            .into(),
            None => "Not checked yet".into(),
        }
    }

    /// Tab stops from the root to the card's main button: Close, the build-hash copy button when
    /// there is one, then the button. A disabled one is no tab stop, so a dev build stops on Close.
    fn steps_to_card(dev: bool, has_sha: bool) -> usize {
        if dev { 1 } else { 2 + usize::from(has_sha) }
    }

    /// The card's first line.
    pub(crate) fn card_text(&self, cx: &App) -> SharedString {
        match self.state(cx) {
            UpdateState::Idle { last } => self.last_checked(*last, cx),
            UpdateState::DevBuild => NO_CHECKS.into(),
            UpdateState::Checking => "Checking for updates".into(),
            UpdateState::UpToDate { .. } => "Zenith is up to date".into(),
            UpdateState::Available(release) => {
                format!("Zenith {} is available", release.version).into()
            }
            UpdateState::Failed(_) => "Could not check for updates".into(),
        }
    }

    /// The card's second line, when there is one.
    pub(crate) fn card_detail(&self, cx: &App) -> Option<SharedString> {
        match self.state(cx) {
            UpdateState::Checking => Some("Asking GitHub Releases".into()),
            UpdateState::UpToDate { at } => Some(self.last_checked(Some(*at), cx)),
            UpdateState::Available(release) => Some(
                format!(
                    "{} download, you are on {}",
                    feed::size_label(release.dmg_size),
                    self.version
                )
                .into(),
            ),
            UpdateState::Failed(failed) => Some(failed.message().into()),
            UpdateState::Idle { .. } | UpdateState::DevBuild => None,
        }
    }

    fn primary_label(state: &UpdateState) -> &'static str {
        match state {
            UpdateState::Checking => "Cancel",
            // 13.5 replaces this with Install and Restart.
            UpdateState::Available(_) => "Open release page",
            UpdateState::Failed(_) => "Try Again",
            UpdateState::Idle { .. } | UpdateState::UpToDate { .. } | UpdateState::DevBuild => {
                "Check for Updates"
            }
        }
    }

    fn copy_aria_label(&self) -> &'static str {
        if self.copied {
            "Version info copied"
        } else {
            "Copy Version Info"
        }
    }

    fn hash_aria_label(&self) -> &'static str {
        if self.sha_copied {
            "Build hash copied"
        } else {
            "Copy build hash"
        }
    }

    pub(crate) fn check_enabled(&self, cx: &App) -> bool {
        *self.state(cx) != UpdateState::DevBuild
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

    fn copy_build(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sha) = self.sha.clone() else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(sha.to_string()));
        self.sha_copied = true;
        self.reset_sha_copied = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |this, cx| {
                this.sha_copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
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

        let state = self.state(cx).clone();
        let version_line = match (&state, release_tag_label(self.version)) {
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
                                        if self.sha_copied {
                                            IconName::Check
                                        } else {
                                            IconName::Copy
                                        },
                                        self.hash_aria_label(),
                                        ZButtonVariant::Ghost,
                                    )
                                    .tab_index(1)
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.copy_build(window, cx),
                                    )),
                                ),
                        )
                    }),
            );

        let s = cx.theme().status();
        let failed = matches!(state, UpdateState::Failed(_));
        // Status is an icon and a sentence, never colour alone.
        let status_icon = match &state {
            UpdateState::Checking => Spinner::new("Checking for updates")
                .size(px(16.))
                .into_any_element(),
            UpdateState::UpToDate { .. } => Icon::new(IconName::Check)
                .color(Color::Success)
                .into_any_element(),
            UpdateState::Available(_) => Icon::new(IconName::BoltFilled)
                .color(Color::Accent)
                .into_any_element(),
            UpdateState::Failed(_) => Icon::new(IconName::XCircle)
                .color(Color::Error)
                .into_any_element(),
            UpdateState::Idle { .. } | UpdateState::DevBuild => Icon::new(IconName::Info)
                .color(Color::Muted)
                .into_any_element(),
        };

        // One id for the card's main button in every state, so keyboard focus stays on it when
        // Check turns into Cancel and back. The buttons ask the updater directly: dispatching an
        // action from here finds the window leased and logs "window not found".
        let label = Self::primary_label(&state);
        let check =
            cx.listener(|this, _, _, cx| this.updater.update(cx, |u, cx| u.check_manual(cx)));
        let primary = match &state {
            UpdateState::Checking => ZButton::secondary("zenith-about-primary", label).on_click(
                cx.listener(|this, _, _, cx| this.updater.update(cx, |u, cx| u.cancel(cx))),
            ),
            UpdateState::Available(release) => {
                // 13.5 replaces this with Install and Restart.
                let notes = release.notes_url();
                ZButton::primary("zenith-about-primary", label)
                    .on_click(move |_, _, cx| cx.open_url(&notes))
            }
            UpdateState::Failed(_) => ZButton::secondary("zenith-about-primary", label)
                .icon(IconName::RotateCw)
                .on_click(check),
            UpdateState::Idle { .. } | UpdateState::UpToDate { .. } | UpdateState::DevBuild => {
                ZButton::secondary("zenith-about-primary", label)
                    .icon(IconName::RotateCw)
                    .disabled(!self.check_enabled(cx))
                    .on_click(check)
            }
        }
        .tab_index(1);

        let extras = match &state {
            UpdateState::Available(release) => {
                let notes = release.notes_url();
                vec![
                    ZButton::ghost("zenith-about-later", "Later")
                        .tab_index(2)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.updater.update(cx, |u, cx| u.dismiss(cx))
                        })),
                    ZButton::ghost("zenith-about-notes", "Release notes")
                        .icon(IconName::ArrowUpRight)
                        .tab_index(2)
                        .on_click(move |_, _, cx| cx.open_url(&notes)),
                ]
            }
            UpdateState::Failed(_) => vec![
                ZButton::ghost("zenith-about-release-page", "Open release page")
                    .tab_index(2)
                    .on_click(|_, _, cx| cx.open_url(feed::RELEASES_PAGE)),
            ],
            _ => vec![],
        };

        let announcement = match self.card_detail(cx) {
            Some(detail) => format!("{}. {detail}", self.card_text(cx)),
            None => self.card_text(cx).to_string(),
        };
        let card = h_flex()
            .id("zenith-about-update")
            .role(Role::Status)
            .aria_label(announcement)
            .gap(px(10.))
            .py(px(12.))
            .px(px(14.))
            .rounded(T::R_CARD)
            .bg(if failed {
                s.error_background
            } else {
                c.element_background
            })
            .when(failed, |card| {
                card.border_l_2().border_color(s.error_border)
            })
            .child(status_icon)
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(2.))
                    .child(Label::new(self.card_text(cx)).weight(FontWeight::MEDIUM))
                    .when_some(self.card_detail(cx), |col, detail| {
                        col.child(Label::new(detail).size(LabelSize::Small))
                    }),
            )
            .child(
                h_flex()
                    .track_focus(&self.card_focus)
                    .gap(px(6.))
                    .flex_none()
                    .child(primary)
                    .children(extras),
            );

        let licences = ZButton::ghost("zenith-about-licences", "Open source licences")
            .tab_index(3)
            .on_click(|_, window, cx| {
                window.dispatch_action(Box::new(zed_actions::OpenLicenses), cx)
            });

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
                .aria_label(self.copy_aria_label())
                .tab_index(4)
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

fn local_offset() -> time::UtcOffset {
    time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC)
}

/// What a time looks like in "Last checked ...": "today at 2:08 PM".
fn when(at: u64, now: u64, offset: time::UtcOffset) -> String {
    let stamp = |secs: u64| {
        i64::try_from(secs)
            .ok()
            .and_then(|secs| time::OffsetDateTime::from_unix_timestamp(secs).ok())
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
    };
    let text = time_format::format_localized_timestamp(
        stamp(at),
        stamp(now),
        offset,
        time_format::TimestampFormat::EnhancedAbsolute,
    );
    // "Today at 2:08 PM" reads better inside a sentence in lower case.
    for word in ["Today", "Yesterday"] {
        if let Some(rest) = text.strip_prefix(word) {
            return format!("{}{rest}", word.to_lowercase());
        }
    }
    text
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
            let updater = Updater::global_or_init(version, cx);
            cx.new(|cx| AboutWindow::new(updater, window, cx))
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
    use crate::{
        CheckForUpdates,
        check::tests::{Net, Reply, feed_of, ok, start},
    };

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
        // The Check button asks the updater itself; a request names it.
        let (_, net) = start(cx, version, |_| Reply::Pending);
        cx.update(|cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
            let l = licences.clone();
            cx.on_action(move |_: &zed_actions::OpenLicenses, _| l.set(l.get() + 1));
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
        if net.requests() == 1 {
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
            .read_with(&cx, |about, cx| {
                assert_eq!(about.card_text(cx), "Update checks need a release build.");
                assert!(!about.check_enabled(cx));
            })
            .unwrap();
        // A disabled Check is no tab stop, so focus starts on Close.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(app.windows().len(), 0);
    }

    /// An About window over an `Updater` that talks to a fake GitHub. Background checks are off.
    fn open_with_fake_github(
        version: &'static str,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
        cx: &mut TestAppContext,
    ) -> (
        VisualTestContext,
        WindowHandle<AboutWindow>,
        Net,
        Entity<Updater>,
    ) {
        open_with_fake_github_auto(version, replies, false, cx)
    }

    fn open_with_fake_github_auto(
        version: &'static str,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
        auto: bool,
        cx: &mut TestAppContext,
    ) -> (
        VisualTestContext,
        WindowHandle<AboutWindow>,
        Net,
        Entity<Updater>,
    ) {
        setup(cx);
        cx.update(|cx| {
            cx.set_global(db::AppDatabase::test_new());
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.zenith = Some(settings::ZenithSettingsContent {
                        updates: Some(settings::ZenithUpdatesSettingsContent {
                            check_automatically: Some(auto),
                            beta: Some(false),
                        }),
                        ..Default::default()
                    });
                });
            });
        });
        let (updater, net) = start(cx, version, replies);
        cx.update(crate::init);
        let window = cx.update(|cx| open_with(version, cx)).expect("About opens");
        let vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        (vcx, window, net, updater)
    }

    fn card(
        window: WindowHandle<AboutWindow>,
        cx: &VisualTestContext,
    ) -> (SharedString, Option<SharedString>) {
        window
            .read_with(cx, |about, cx| (about.card_text(cx), about.card_detail(cx)))
            .unwrap()
    }

    #[gpui::test]
    fn test_the_update_card_walks_through_its_states_by_keyboard(cx: &mut TestAppContext) {
        let (mut vcx, window, net, _) = open_with_fake_github(
            "0.1.0",
            |n| match n {
                0 => Reply::Pending,
                1 => Reply::Error("connection refused"),
                2 => ok(feed_of(&["0.1.1"])),
                _ => ok(feed_of(&["0.1.0"])),
            },
            cx,
        );
        assert_eq!(card(window, &vcx), ("Not checked yet".into(), None));

        // Enter on the focused Check button: Checking, with Cancel under the same focus.
        vcx.simulate_keystrokes("enter");
        assert_eq!(
            card(window, &vcx),
            (
                "Checking for updates".into(),
                Some("Asking GitHub Releases".into())
            )
        );
        vcx.simulate_keystrokes("enter");
        assert_eq!(card(window, &vcx).0, "Not checked yet");
        assert_eq!(net.requests(), 1);

        // Offline: the Failed card, and Try Again by keyboard.
        vcx.simulate_keystrokes("enter");
        assert_eq!(
            card(window, &vcx),
            (
                "Could not check for updates".into(),
                Some("You appear to be offline. Nothing was changed.".into())
            )
        );
        vcx.simulate_keystrokes("enter");
        assert_eq!(net.requests(), 3);
        assert_eq!(
            card(window, &vcx),
            (
                "Zenith 0.1.1 is available".into(),
                Some("48 MB download, you are on 0.1.0".into())
            )
        );

        // Later is the next Tab stop and dismisses.
        vcx.simulate_keystrokes("tab enter");
        assert!(card(window, &vcx).0.starts_with("Last checked today at"));

        // Focus is back on the card's main button, now Check for Updates.
        vcx.simulate_keystrokes("enter");
        assert_eq!(net.requests(), 4);
        let (text, detail) = card(window, &vcx);
        assert_eq!(text, "Zenith is up to date");
        assert!(detail.unwrap().starts_with("Last checked today at"));
    }

    /// After one Enter on the card's button (so it is Available or Failed), whether `tabs` Tab
    /// presses and an Enter open the licences.
    fn licences_after_tabs(
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
        tabs: usize,
        cx: &mut TestAppContext,
    ) -> (SharedString, bool) {
        let (mut vcx, window, _, _) = open_with_fake_github("0.1.0", replies, cx);
        let licences = Rc::new(Cell::new(0));
        let counter = licences.clone();
        vcx.update(|_, cx| {
            cx.on_action(move |_: &zed_actions::OpenLicenses, _| counter.set(counter.get() + 1));
        });
        vcx.simulate_keystrokes("enter");
        let text = card(window, &vcx).0;
        vcx.simulate_keystrokes(&("tab ".repeat(tabs) + "enter"));
        (text, licences.get() == 1)
    }

    #[gpui::test]
    fn test_available_card_buttons_come_before_the_licences_link(cx: &mut TestAppContext) {
        // Open release page (focused), Later, Release notes, then licences.
        let (text, opens) = licences_after_tabs(|_| ok(feed_of(&["0.1.1"])), 3, cx);
        assert_eq!(text, "Zenith 0.1.1 is available");
        assert!(opens);
    }

    #[gpui::test]
    fn test_failed_card_buttons_come_before_the_licences_link(cx: &mut TestAppContext) {
        // Try Again (focused), Open release page, then licences.
        let (text, opens) = licences_after_tabs(|_| Reply::Error("connection refused"), 2, cx);
        assert_eq!(text, "Could not check for updates");
        assert!(opens);
    }

    #[gpui::test]
    fn test_a_dev_build_never_asks(cx: &mut TestAppContext) {
        let (vcx, window, net, _) =
            open_with_fake_github("0.0.0-dev.7f63d1b", |_| panic!("no request"), cx);
        assert_eq!(card(window, &vcx).0, "Update checks need a release build.");
        // The palette and menu action reaches the updater too; there is nothing to compare with.
        cx.update(|cx| cx.dispatch_action(&CheckForUpdates));
        cx.run_until_parked();
        assert_eq!(net.requests(), 0);
        assert_eq!(card(window, &vcx).0, "Update checks need a release build.");
    }

    #[test]
    fn test_last_checked_day_follows_the_given_zone_not_the_machines() {
        use time::UtcOffset;
        // 1_800_000_000 is 08:00 UTC. Nine hours earlier is 23:00 UTC the day before.
        let (now, at) = (1_800_000_000, 1_800_000_000 - 9 * 3600);
        let utc = when(at, now, UtcOffset::UTC);
        assert!(utc.starts_with("yesterday at "), "{utc}");
        // In UTC+2 the same two instants are 10:00 and 01:00 of one day.
        let plus_two = when(at, now, UtcOffset::from_hms(2, 0, 0).unwrap());
        assert!(plus_two.starts_with("today at "), "{plus_two}");
        assert!(
            when(now - 60, now, UtcOffset::UTC).starts_with("today at "),
            "a minute ago"
        );
        assert!(!when(now - 3 * 86_400, now, UtcOffset::UTC).starts_with("today"));
        // Junk never panics.
        let _ = when(u64::MAX, 0, UtcOffset::UTC);
    }

    #[test]
    fn test_available_card_opens_the_release_page_until_13_5() {
        let release = crate::feed::Release {
            version: semver::Version::new(0, 1, 1),
            dmg_size: 5,
        };
        // 13.5 replaces this with Install and Restart.
        assert_eq!(
            AboutWindow::primary_label(&UpdateState::Available(release)),
            "Open release page"
        );
    }

    #[gpui::test]
    fn test_a_background_check_does_not_steal_focus_from_a_card_button(cx: &mut TestAppContext) {
        let (mut vcx, window, net, _) =
            open_with_fake_github_auto("0.1.0", |_| Reply::Error("connection refused"), true, cx);
        // Failed by a manual check, then Tab to Open release page.
        vcx.simulate_keystrokes("enter");
        assert_eq!(card(window, &vcx).0, "Could not check for updates");
        vcx.simulate_keystrokes("tab");
        assert_eq!(net.requests(), 1);
        // The background check, 4 h after the manual one, fails silently: the card stays Failed
        // and the updater only notifies.
        vcx.executor()
            .advance_clock(Duration::from_secs(4 * 3600 + 60));
        vcx.run_until_parked();
        assert_eq!(net.requests(), 2);
        assert_eq!(card(window, &vcx).0, "Could not check for updates");
        // Focus is still on Open release page, not pulled back to Try Again.
        vcx.simulate_keystrokes("enter");
        assert_eq!(net.requests(), 2, "Enter must not have pressed Try Again");
        assert_eq!(cx.windows().len(), 1, "nor Close");
    }

    #[gpui::test]
    fn test_a_state_change_under_the_focused_card_button_keeps_escape_working(
        cx: &mut TestAppContext,
    ) {
        let (mut vcx, window, _, updater) = open_with_fake_github(
            "0.1.0",
            |n| match n {
                0 => Reply::Error("connection refused"),
                _ => Reply::Pending,
            },
            cx,
        );
        // Failed: Try Again, then Open release page, which has focus after one Tab.
        vcx.simulate_keystrokes("enter");
        assert_eq!(card(window, &vcx).0, "Could not check for updates");
        vcx.simulate_keystrokes("tab");
        // A check started elsewhere (the palette, the menu) removes that button.
        updater.update(&mut vcx, |u, cx| u.check_manual(cx));
        vcx.run_until_parked();
        assert_eq!(card(window, &vcx).0, "Checking for updates");
        vcx.simulate_keystrokes("escape");
        assert_eq!(cx.windows().len(), 0, "Esc must still close About");
    }

    #[gpui::test]
    fn test_copied_label_lasts_two_seconds(cx: &mut TestAppContext) {
        setup(cx);
        let window = cx.update(|cx| open_with(RELEASE, cx)).unwrap();
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        let copied = |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.copied).unwrap();
        let label =
            |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.copy_aria_label()).unwrap();
        assert_eq!(label(&vcx), "Copy Version Info");
        // Copy Version Info is two Tab stops after Check (licences, then Copy).
        vcx.simulate_keystrokes("tab tab enter");
        assert!(copied(&vcx));
        assert_eq!(label(&vcx), "Version info copied");
        vcx.executor().advance_clock(Duration::from_millis(1900));
        assert!(copied(&vcx));
        vcx.executor().advance_clock(Duration::from_millis(200));
        vcx.run_until_parked();
        assert!(!copied(&vcx));
        assert_eq!(label(&vcx), "Copy Version Info");
    }

    #[gpui::test]
    fn test_build_hash_copy_says_copied_for_two_seconds(cx: &mut TestAppContext) {
        setup(cx);
        set_build_hash(cx);
        let window = cx.update(|cx| open_with(RELEASE, cx)).unwrap();
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        let copied = |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.sha_copied).unwrap();
        let label =
            |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.hash_aria_label()).unwrap();
        assert_eq!(label(&vcx), "Copy build hash");
        // The hash button comes last: Check, licences, Copy, Close, then it.
        vcx.simulate_keystrokes("tab tab tab tab enter");
        assert_eq!(
            vcx.read_from_clipboard().and_then(|item| item.text()),
            Some(SHA_SHORT.to_string())
        );
        assert!(copied(&vcx));
        assert_eq!(label(&vcx), "Build hash copied");
        vcx.executor().advance_clock(Duration::from_millis(1900));
        assert!(copied(&vcx));
        vcx.executor().advance_clock(Duration::from_millis(200));
        vcx.run_until_parked();
        assert!(!copied(&vcx));
        assert_eq!(label(&vcx), "Copy build hash");
    }
}
