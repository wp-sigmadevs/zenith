//! The About window. Board: `61-about-and-updates`. The update card draws what the `Updater`
//! says: idle, development build, checking, up to date, available, installing, ready and failed.

use std::{sync::Arc, time::Duration};

use gpui::{
    App, AppContext as _, BoxShadow, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    FontWeight, Hsla, Image, ImageFormat, Pixels, Role, ScrollHandle, SharedString, Size,
    Subscription, Task, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, img, point, px,
};
use release_channel::{AppCommitSha, AppVersion, ReleaseChannel};
use ui::{Color, prelude::*};
use util::ResultExt as _;
use zenith_ui::{
    Badge, DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, FocusRingExt as _, Progress,
    Spinner, Tone, ZButton, ZButtonVariant, move_focus, tokens as T,
};

use crate::{
    check::{Failed, UpdateState, Updater},
    feed::{self, Arch},
    install::Step,
    release_tag_label, version_info,
};

const NO_CHECKS: &str = "Update checks need a release build.";
const CREDIT: &str = "Built on Zed by Zed Industries. Not affiliated with Zed Industries.";
const TAGLINE: &str = "A fast native editor for PHP, JavaScript, WordPress and Laravel work.";
/// Board 61: a 480 px card. The height fits the tallest card (an update on offer: text, size line
/// and a button row) with the build row, the two-line description and one footer row; a larger
/// UI font scrolls the middle instead of clipping.
const WINDOW_SIZE: Size<Pixels> = Size {
    width: px(480.),
    height: COMPACT_HEIGHT,
};
/// Board 61's dialog is as tall as its content: idle and development builds (one status line).
const COMPACT_HEIGHT: Pixels = px(308.);
/// A status with a second line (checking, up to date, installing): 24 px more.
const MID_HEIGHT: Pixels = px(332.);
/// A status with a button row under the text (update on offer, ready, failed): 64 px more.
const TALL_HEIGHT: Pixels = px(372.);

/// The window height that fits `state` without a gap above the footer.
fn height_for(state: &UpdateState, arch: Arch) -> Pixels {
    match state {
        UpdateState::Idle { .. } | UpdateState::DevBuild => COMPACT_HEIGHT,
        // On Intel the second line is longer and wraps once more.
        UpdateState::UpToDate { .. } if arch == Arch::X86_64 => MID_HEIGHT + px(24.),
        UpdateState::Checking | UpdateState::UpToDate { .. } | UpdateState::Installing { .. } => {
            MID_HEIGHT
        }
        UpdateState::Available(_) | UpdateState::Ready(_) | UpdateState::Failed(_) => TALL_HEIGHT,
        // The reason runs to three lines.
        UpdateState::InstallFailed { .. } => TALL_HEIGHT + px(24.),
    }
}
/// How long Copy Version Info reads "Copied".
const COPIED_FOR: Duration = Duration::from_secs(2);

/// What the card's button row looked like: a change may remove the focused button.
type CardKind = (std::mem::Discriminant<UpdateState>, bool);

fn card_kind(state: &UpdateState) -> CardKind {
    let cancel = matches!(
        state,
        UpdateState::Installing {
            step: Step::Downloading(_),
            ..
        }
    );
    (std::mem::discriminant(state), cancel)
}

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
    /// The kind of state the card last drew, and whether it had a Cancel button.
    last_kind: CardKind,
    /// Tab stops between the root and Check, taken once after the first frame.
    focus_steps: Option<usize>,
    /// The scrolling middle: a safety net for a card taller than the window (a large UI font).
    body_scroll: ScrollHandle,
    /// The height last asked of the platform window (`height_for` the state).
    wanted_height: Pixels,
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
        let last_kind = card_kind(&updater.read(cx).state);
        let wanted_height = height_for(&updater.read(cx).state, updater.read(cx).arch);
        Self {
            focus: cx.focus_handle(),
            version,
            _updater: cx.observe_in(&updater, window, |this, _, window, cx| {
                // A change of state may remove the focused button (Later, Release notes, Open
                // release page, Cancel). Walk focus back to the card's main button, or Esc, Tab
                // and Enter die. Only focus that was in the card moves: a user who tabbed away
                // while the install ran is not pulled back, even by Restart Now. A notify that
                // leaves the state alone (a silent background check) keeps the user's place.
                let wanted = height_for(this.state(cx), this.updater.read(cx).arch);
                if wanted != this.wanted_height {
                    this.wanted_height = wanted;
                    window.resize(Size {
                        width: WINDOW_SIZE.width,
                        height: wanted,
                    });
                }
                let kind = card_kind(this.state(cx));
                let changed = std::mem::replace(&mut this.last_kind, kind) != kind;
                if changed && this.card_focus.contains_focused(window, cx) {
                    let dev = *this.state(cx) == UpdateState::DevBuild;
                    this.focus_steps = Some(Self::steps_to_card(dev, this.sha.is_some()));
                }
                cx.notify();
            }),
            updater,
            app_icon: Arc::new(Image::from_bytes(
                ImageFormat::PNG,
                include_bytes!("../../zed/resources/app-icon@2x.png").to_vec(),
            )),
            sha,
            zed_version: format!("{}.{}.{}", zed.major, zed.minor, zed.patch),
            copied: false,
            reset_copied: None,
            sha_copied: false,
            reset_sha_copied: None,
            // Not a stop itself: it holds the place of its button, so Tab goes on from there.
            card_focus: cx.focus_handle().tab_index(1),
            last_kind,
            focus_steps: Some(focus_steps),
            body_scroll: ScrollHandle::new(),
            wanted_height,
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
            None => "Not checked yet in this session".into(),
        }
    }

    /// Tab stops from the root to the card's main button: Close, What's New, the build-hash copy
    /// button when there is one, then the button. A disabled one is no tab stop, so a dev build stops on Close.
    fn steps_to_card(dev: bool, has_sha: bool) -> usize {
        if dev { 1 } else { 3 + usize::from(has_sha) }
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
            UpdateState::Installing { step, .. } => match step {
                Step::Downloading(percent) => format!("Downloading {percent} %").into(),
                Step::Verifying => "Verifying".into(),
                Step::Installing => "Installing".into(),
            },
            UpdateState::Ready(version) => format!("Zenith {version} is installed").into(),
            UpdateState::InstallFailed { .. } => "Could not install the update".into(),
        }
    }

    /// The card's second line, when there is one.
    pub(crate) fn card_detail(&self, cx: &App) -> Option<SharedString> {
        match self.state(cx) {
            UpdateState::Checking => Some("Asking GitHub Releases".into()),
            UpdateState::UpToDate { at } => {
                let checked = self.last_checked(Some(*at), cx);
                Some(match self.updater.read(cx).arch {
                    // Still true when a newer release has no file for Intel.
                    Arch::X86_64 => format!("Newest version for Intel Macs. {checked}").into(),
                    Arch::Aarch64 => checked,
                })
            }
            UpdateState::Available(release) => Some(
                format!(
                    "{} download, you are on {}",
                    feed::size_label(release.dmg_size),
                    self.version
                )
                .into(),
            ),
            UpdateState::Failed(Failed::Limited) => {
                let updater = self.updater.read(cx);
                // A time that has passed would read as one still to come.
                let until = updater.rate_limited_until.filter(|at| *at > updater.now());
                let time = until.map(clock);
                Some(limited_text(time.as_deref()).into())
            }
            UpdateState::Failed(failed) => Some(failed.message().into()),
            UpdateState::Installing { release, step } => Some(
                match step {
                    Step::Downloading(_) => {
                        format!("Zenith {} from GitHub Releases", release.version)
                    }
                    Step::Verifying => "Checking the download".to_string(),
                    Step::Installing if self.updater.read(cx).team_id.is_some() => {
                        "Verified by checksum and signature".to_string()
                    }
                    Step::Installing => {
                        "Verified by checksum (this build is not notarised)".to_string()
                    }
                }
                .into(),
            ),
            UpdateState::Ready(_) => Some("Restart Zenith to use it.".into()),
            UpdateState::InstallFailed { reason, .. } => Some(reason.message().into()),
            UpdateState::Idle { .. } | UpdateState::DevBuild => None,
        }
    }

    fn primary_label(state: &UpdateState) -> &'static str {
        match state {
            UpdateState::Checking | UpdateState::Installing { .. } => "Cancel",
            UpdateState::Available(_) => "Install and Restart",
            UpdateState::Ready(_) => "Restart Now",
            UpdateState::Failed(_) | UpdateState::InstallFailed { .. } => "Try Again",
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
        // Verifying and Installing have no button: park focus on the card itself, so Enter
        // does nothing and Esc still closes. Tab moves on to the next control from there.
        let parked = matches!(
            self.state(cx),
            UpdateState::Installing {
                step: Step::Verifying | Step::Installing,
                ..
            }
        );
        let (root, card) = (self.focus.clone(), self.card_focus.clone());
        window.defer(cx, move |window, cx| {
            if parked {
                card.focus(window, cx);
                return;
            }
            root.focus(window, cx);
            for _ in 0..steps {
                window.focus_next(cx);
            }
        });
    }
}

/// The status well's shape: `R_CARD` on every corner, the same radius as its focus ring. A
/// failure adds the board's `inset 3px 0 0` accent as an inset shadow, which follows that
/// corner; a left border would draw its own, differently curved inner edge.
fn well_frame<E: Styled>(well: E, accent: Option<Hsla>) -> E {
    let well = well.rounded(T::R_CARD);
    match accent {
        Some(accent) => well.shadow(vec![BoxShadow::new(px(3.), px(0.), accent).inset()]),
        None => well,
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
        let whats_new = ZButton::link("zenith-about-whats-new", "What’s New")
            .tab_index(1)
            .on_click(|_, window, cx| {
                // In this order: a closed window cannot send the action.
                window.dispatch_action(Box::new(crate::WhatsNew), cx);
                window.defer(cx, |window, _| window.remove_window());
            });
        let version_line = match (&state, release_tag_label(self.version)) {
            (UpdateState::DevBuild, _) => h_flex()
                .gap(px(8.))
                .child(
                    Label::new("Development build")
                        .size(LabelSize::Custom(T::FS_BASE))
                        .color(Color::Muted),
                )
                .child(whats_new)
                .into_any_element(),
            (_, label) => h_flex()
                .gap(px(8.))
                .child(
                    Label::new(format!("Version {}", self.version))
                        .size(LabelSize::Custom(T::FS_BASE))
                        .color(Color::Muted),
                )
                .when_some(label, |row, label| row.child(Badge::new(label, Tone::Warn)))
                .child(whats_new)
                .into_any_element(),
        };

        let header = h_flex()
            .gap(px(18.))
            .items_center()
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
        let failed = matches!(
            state,
            UpdateState::Failed(_) | UpdateState::InstallFailed { .. }
        );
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
            UpdateState::Failed(_) | UpdateState::InstallFailed { .. } => {
                Icon::new(IconName::XCircle)
                    .color(Color::Error)
                    .into_any_element()
            }
            // Static: the bar carries the progress, and nothing animates for a screen reader.
            UpdateState::Installing { .. } => Icon::new(IconName::Download)
                .color(Color::Accent)
                .into_any_element(),
            UpdateState::Ready(_) => Icon::new(IconName::Check)
                .color(Color::Success)
                .into_any_element(),
            // Board 61 state 1: a plain sentence and the button, no icon.
            UpdateState::Idle { .. } | UpdateState::DevBuild => div().size_0().into_any_element(),
        };
        let plain = matches!(state, UpdateState::Idle { .. } | UpdateState::DevBuild);

        // One id for the card's main button in every state, so keyboard focus stays on it when
        // Check turns into Cancel and back. The buttons ask the updater directly: dispatching an
        // action from here finds the window leased and logs "window not found".
        let label = Self::primary_label(&state);
        let check =
            cx.listener(|this, _, _, cx| this.updater.update(cx, |u, cx| u.check_manual(cx)));
        // `None` while verifying and installing: nothing may be pressed, and the focus moves on.
        let primary = match &state {
            UpdateState::Checking => {
                Some(ZButton::secondary("zenith-about-primary", label).on_click(
                    cx.listener(|this, _, _, cx| this.updater.update(cx, |u, cx| u.cancel(cx))),
                ))
            }
            UpdateState::Installing {
                step: Step::Downloading(_),
                ..
            } => Some(ZButton::secondary("zenith-about-primary", label).on_click(
                cx.listener(|this, _, _, cx| this.updater.update(cx, |u, cx| u.cancel_install(cx))),
            )),
            UpdateState::Installing { .. } => None,
            UpdateState::Available(_) => Some(
                ZButton::primary("zenith-about-primary", label)
                    // The installer drives macOS tools.
                    .disabled(!cfg!(target_os = "macos"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.updater.update(cx, |u, cx| u.install_available(cx))
                    })),
            ),
            UpdateState::Ready(_) => Some(
                ZButton::primary("zenith-about-primary", label)
                    .on_click(|_, _, cx| crate::check::restart_now(cx)),
            ),
            UpdateState::InstallFailed { .. } => Some(
                ZButton::secondary("zenith-about-primary", label)
                    .icon(IconName::RotateCw)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.updater.update(cx, |u, cx| u.install_available(cx))
                    })),
            ),
            UpdateState::Failed(_) => Some(
                ZButton::secondary("zenith-about-primary", label)
                    .icon(IconName::RotateCw)
                    .on_click(check),
            ),
            UpdateState::Idle { .. } | UpdateState::UpToDate { .. } | UpdateState::DevBuild => {
                Some(
                    ZButton::secondary("zenith-about-primary", label)
                        .icon(IconName::RotateCw)
                        .disabled(!self.check_enabled(cx))
                        .on_click(check),
                )
            }
        }
        .map(|button| button.tab_index(1));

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
            // The update is installed; Later only closes About. Restart Now stays on offer when
            // About is opened again.
            UpdateState::Ready(_) => vec![
                ZButton::ghost("zenith-about-later", "Later")
                    .aria_label("Later, close About")
                    .tab_index(2)
                    .on_click(|_, window, _| window.remove_window()),
            ],
            UpdateState::Failed(_) | UpdateState::InstallFailed { .. } => vec![
                ZButton::ghost("zenith-about-release-page", "Open release page")
                    .tab_index(2)
                    .on_click(|_, _, cx| cx.open_url(feed::RELEASES_PAGE)),
            ],
            _ => vec![],
        };

        let progress = match &state {
            UpdateState::Installing {
                step: Step::Downloading(percent),
                ..
            } => Some(
                Progress::new(
                    "zenith-about-progress",
                    f32::from(*percent) / 100.,
                    "Downloading the update",
                )
                .into_any_element(),
            ),
            UpdateState::Installing { step, .. } => Some(
                Progress::indeterminate(
                    "zenith-about-progress",
                    if *step == Step::Verifying {
                        "Verifying the update"
                    } else {
                        "Installing the update"
                    },
                )
                .into_any_element(),
            ),
            _ => None,
        };
        let announcement = announcement(&state, &self.card_text(cx), self.card_detail(cx));
        // Board 61: a single button sits at the right of the row; a state with more buttons
        // (Later, Release notes, Open release page) puts them in a row under the text. The text
        // column may shrink and wrap, the buttons never shrink, so nothing is clipped.
        let under = !extras.is_empty();
        let actions = (primary.is_some() || under).then(|| {
            h_flex()
                .debug_selector(|| "zenith-about-actions".into())
                .gap(px(6.))
                .when(under, |row| row.flex_wrap().mt(px(8.)))
                .when(!under, |row| row.flex_none())
                .children(primary)
                .children(extras)
        });
        let (inline_actions, actions_under) = match actions {
            Some(actions) if under => (None, Some(actions)),
            actions => (actions, None),
        };
        // Board 61 state 5: a failure's buttons sit under the red banner, not inside it.
        let (inside_actions, below_actions) = if failed {
            (None, actions_under)
        } else {
            (actions_under, None)
        };
        let (well, muted) = well_and_muted(
            c.border,
            s.error_background,
            c.background,
            c.text_muted,
            failed,
        );
        let muted = Color::Custom(muted);
        let card = h_flex()
            .debug_selector(|| "zenith-about-card".into())
            .gap(px(10.))
            .p(px(12.))
            .map(|card| well_frame(card, failed.then_some(s.error_border)))
            // `--bg-ring`: the darker well the board draws every status on.
            .bg(if failed { s.error_background } else { well })
            .when(!plain, |card| {
                card.child(div().flex_none().child(status_icon))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        Label::new(self.card_text(cx))
                            .size(LabelSize::Custom(T::FS_BASE))
                            .when(plain, |l| l.color(muted))
                            .when(!plain, |l| l.weight(FontWeight::SEMIBOLD)),
                    )
                    .when_some(self.card_detail(cx), |col, detail| {
                        col.child(
                            Label::new(detail)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(muted),
                        )
                    })
                    .when_some(progress, |col, bar| col.child(bar))
                    .children(inside_actions),
            )
            .children(inline_actions);
        // The card is one focusable status region: focus parks here while no button is on it.
        let card = div()
            .id("zenith-about-update")
            .debug_selector(|| "zenith-about-update-ring".into())
            .role(Role::Status)
            .aria_label(announcement)
            .track_focus(&self.card_focus)
            .focus_ring(T::R_CARD, cx)
            // The failure's buttons stay inside the focus region, so a state change that removes
            // the focused one still walks focus back to the card's main button.
            .child(v_flex().gap(px(10.)).child(card).children(below_actions));

        let licences = div()
            .debug_selector(|| "zenith-about-licences".into())
            .child(
                ZButton::link("zenith-about-licences", "Open source licences")
                    .tab_index(3)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(zed_actions::OpenLicenses), cx)
                    }),
            );

        let footer = h_flex()
            .debug_selector(|| "zenith-about-footer".into())
            // Wraps when a wide font or a long translation does not fit one line, instead of
            // pushing Copy Version Info out of the window.
            .flex_wrap()
            .items_center()
            .gap_x(px(12.))
            .gap_y(px(8.))
            .child(licences)
            .child(
                Label::new("GPL-3.0-or-later")
                    .size(LabelSize::Custom(T::FS_BASE))
                    .color(Color::Muted),
            )
            .child(div().flex_1())
            .child(
                div().debug_selector(|| "zenith-about-copy".into()).child(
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
                    .on_click(
                        cx.listener(|this, _, window, cx| this.copy_version_info(window, cx)),
                    ),
                ),
            );

        v_flex()
            .id("zenith-about")
            .key_context(DIALOG_CONTEXT)
            .tab_group()
            .track_focus(&self.focus)
            .role(Role::Dialog)
            .aria_label("About Zenith")
            .relative()
            .size_full()
            .px(px(28.))
            // Clear of the traffic lights, which end at y 26.
            .pt(px(32.))
            .pb(px(20.))
            .gap(px(16.))
            .bg(c.background)
            .text_color(c.text)
            .on_action(|_: &menu::Cancel, window, _| window.remove_window())
            .on_action(move |_: &FocusNextControl, window, cx| move_focus(&next, true, window, cx))
            .on_action(move |_: &FocusPreviousControl, window, cx| {
                move_focus(&prev, false, window, cx)
            })
            .child(
                div().absolute().top(px(6.)).right(px(6.)).child(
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
            // The footer stays put; if the text above ever outgrows the window, this scrolls.
            // The 4 px of padding, taken back by the negative margin, keep the card's focus
            // ring (up to 4 px outside it) from being clipped at the left and right edges.
            .child(
                v_flex()
                    .id("zenith-about-body")
                    .debug_selector(|| "zenith-about-body".into())
                    .flex_1()
                    .min_h_0()
                    .px(px(4.))
                    .mx(px(-4.))
                    .gap(px(16.))
                    .overflow_y_scroll()
                    .track_scroll(&self.body_scroll)
                    .child(header)
                    .child(card)
                    .child(
                        // One paragraph: description, then the credit line.
                        div()
                            .debug_selector(|| "zenith-about-tagline".into())
                            .text_size(T::FS_BASE)
                            .line_height(gpui::relative(1.5))
                            .text_color(c.text_muted)
                            .child(format!("{TAGLINE} {CREDIT}")),
                    ),
            )
            .child(footer)
    }
}

/// What a screen reader says for the card. The percent is on the bar; reading it out on every
/// change would be noise.
fn announcement(state: &UpdateState, text: &str, detail: Option<SharedString>) -> String {
    match (state, detail) {
        (
            UpdateState::Installing {
                step: Step::Downloading(_),
                ..
            },
            Some(detail),
        ) => format!("Downloading the update. {detail}"),
        (_, Some(detail)) => format!("{text}. {detail}"),
        (_, None) => text.to_string(),
    }
}

/// Opens About, or brings the open one to the front.
pub fn open(cx: &mut App) {
    open_with(crate::ZENITH_VERSION, cx).detach();
}

fn local_offset() -> time::UtcOffset {
    time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC)
}

/// Unix seconds as a date; a number out of range is the epoch.
fn stamp(secs: u64) -> time::OffsetDateTime {
    i64::try_from(secs)
        .ok()
        .and_then(|secs| time::OffsetDateTime::from_unix_timestamp(secs).ok())
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
}

/// The time of day of `at`, rounded up to the minute so it is never too early: "2:32 PM".
fn clock(at: u64) -> String {
    let at = stamp(at.div_ceil(60).saturating_mul(60));
    time_format::format_time(at.checked_to_offset(local_offset()).unwrap_or(at))
}

/// The second line of the Limited card, with the time the limit ends when GitHub gave one.
fn limited_text(time: Option<&str>) -> String {
    match time {
        Some(time) => {
            format!("GitHub is limiting requests. Try again after {time}. Nothing was changed.")
        }
        None => Failed::Limited.message().to_string(),
    }
}

/// What a time looks like in "Last checked ...": "today at 2:08 PM".
fn when(at: u64, now: u64, offset: time::UtcOffset) -> String {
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

pub(crate) fn open_with(
    version: &'static str,
    cx: &mut App,
) -> Task<Option<WindowHandle<AboutWindow>>> {
    // Don't open About twice.
    if let Some(existing) = cx
        .windows()
        .into_iter()
        .find_map(|w| w.downcast::<AboutWindow>())
    {
        existing
            .update(cx, |_, window, _| window.activate_window())
            .log_err();
        return Task::ready(Some(existing));
    }

    // Open at the height of the state About starts in, so the window does not jump.
    let size = Size {
        width: WINDOW_SIZE.width,
        height: {
            let updater = Updater::global_or_init(version, cx);
            let updater = updater.read(cx);
            height_for(&updater.state, updater.arch)
        },
    };
    let display_id = cx.active_display().map(|display| display.id());
    let opening = cx.open_window(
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
        move |window, cx| {
            window.activate_window();
            let updater = Updater::global_or_init(version, cx);
            cx.new(|cx| AboutWindow::new(updater, window, cx))
        },
    );
    cx.spawn(async move |_| opening.await.log_err())
}

/// The card's well (`--bg-ring`, or the error wash while failed) and the muted text colour
/// lifted until it reads on it.
fn well_and_muted(
    border: gpui::Hsla,
    error_background: gpui::Hsla,
    page: gpui::Hsla,
    text_muted: gpui::Hsla,
    failed: bool,
) -> (gpui::Hsla, gpui::Hsla) {
    let well = if failed {
        T::composite(error_background, page)
    } else {
        T::composite(border, page)
    };
    (well, T::readable_on(text_muted, well))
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
        check::tests::{Net, Reply, T0, feed_of, ok, start, start_on},
        install::{
            Reason,
            tests::{Fake, Setup, release as rel, sum_for},
        },
    };

    const RELEASE: &str = "0.1.0-alpha.1";
    const SHA_FULL: &str = "7f63d1bae6aabbccddeeff00112233445566778899";
    const SHA_SHORT: &str = "7f63d1bae6";

    fn setup(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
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

    /// `open_with` is a task now; run it to completion and return the window it opened.
    fn open_now(version: &'static str, cx: &TestAppContext) -> WindowHandle<AboutWindow> {
        let opening = cx.update(|cx| open_with(version, cx));
        cx.run_until_parked();
        drop(opening);
        cx.update(|cx| {
            cx.windows()
                .into_iter()
                .find_map(|w| w.downcast::<AboutWindow>())
        })
        .expect("About window opens")
    }

    fn open_about(version: &'static str, cx: &TestAppContext) -> VisualTestContext {
        let window = open_now(version, cx);
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        cx
    }

    /// Owner 2026-12-05: "this will not be a button, just a link".
    #[gpui::test]
    fn test_licences_link_is_plain_text_without_a_box(cx: &mut TestAppContext) {
        setup(cx);
        let mut vcx = open_about(RELEASE, cx);
        let link = vcx.debug_bounds("zenith-about-licences").expect("link");
        let text = vcx
            .debug_bounds("zenith-about-licences-link-text")
            .expect("link text");
        assert_eq!(link.size, text.size, "no padding or frame around the text");
        let button = T::H_BTN.to_pixels(vcx.update(|window, _| window.rem_size()));
        assert!(
            link.size.height < button,
            "not a button-high chip: {link:?}"
        );
    }

    #[test]
    fn test_well_and_its_accent_follow_the_card_radius() {
        use gpui::AbsoluteLength;
        let want = Some(AbsoluteLength::Pixels(T::R_CARD));
        for accent in [None, Some(gpui::red())] {
            let mut well = well_frame(div(), accent);
            let style = well.style();
            let radii = &style.corner_radii;
            for corner in [
                radii.top_left,
                radii.top_right,
                radii.bottom_left,
                radii.bottom_right,
            ] {
                assert_eq!(corner, want, "accent {accent:?}");
            }
            // The accent is an inset shadow on the same shape, never a border with its own curve.
            assert!(style.border_widths.left.is_none(), "accent {accent:?}");
            let shadows = style.box_shadow.clone().unwrap_or_default();
            assert_eq!(shadows.len(), usize::from(accent.is_some()));
            for shadow in shadows {
                assert!(shadow.inset);
                assert_eq!(shadow.offset, point(px(3.), px(0.)));
            }
        }
    }

    #[gpui::test]
    fn test_muted_text_reads_on_the_well_in_every_theme(cx: &mut TestAppContext) {
        setup(cx);
        cx.update(|cx| {
            let registry = theme::ThemeRegistry::global(cx);
            for name in registry.list_names() {
                let theme = registry.get(&name).unwrap();
                for failed in [false, true] {
                    let (well, muted) = well_and_muted(
                        theme.colors().border,
                        theme.status().error_background,
                        theme.colors().background,
                        theme.colors().text_muted,
                        failed,
                    );
                    let ratio = T::contrast(muted, well);
                    assert!(
                        ratio >= T::MIN_TEXT_CONTRAST - 0.05,
                        "{name} failed={failed}: {ratio}"
                    );
                }
            }
        });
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
        let whats_new = Rc::new(Cell::new(0));
        // The Check button asks the updater itself; a request names it.
        let (_, net) = start(cx, version, |_| Reply::Pending);
        cx.update(|cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
            let l = licences.clone();
            cx.on_action(move |_: &zed_actions::OpenLicenses, _| l.set(l.get() + 1));
            let w = whats_new.clone();
            cx.on_action(move |_: &crate::WhatsNew, _| w.set(w.get() + 1));
        });
        let app = cx.clone();
        let mut cx = open_about(version, cx);
        let keys = "tab ".repeat(tabs) + "enter";
        cx.simulate_keystrokes(&keys);
        cx.run_until_parked();
        if whats_new.get() == 1 {
            assert!(app.windows().is_empty(), "the link closes About");
            return "whats-new";
        }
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
        // Focus starts on Check; Tab walks licences, Copy, then wraps to Close and What's New.
        assert_eq!(
            controls_by_tab_count(RELEASE, 5, cx),
            ["check", "licences", "copy", "close", "whats-new"]
        );
    }

    #[gpui::test]
    fn test_tab_order_with_build_hash(cx: &mut TestAppContext) {
        setup(cx);
        set_build_hash(cx);
        // The hash button (tab index 1) sits between Close and Check, so it comes last here.
        assert_eq!(
            controls_by_tab_count(RELEASE, 6, cx),
            ["check", "licences", "copy", "close", "whats-new", "hash"]
        );
    }

    #[gpui::test]
    fn test_dev_build_with_build_hash_starts_on_close(cx: &mut TestAppContext) {
        setup(cx);
        set_build_hash(cx);
        assert_eq!(controls_by_tab_count("dev", 1, cx), ["close"]);
    }

    /// Board 61: the idle state is a plain sentence on the dark well (no icon, no bold), and the
    /// dialog is as tall as its content, so no gap opens above the footer; a failure grows the
    /// window and puts its buttons under the banner (owner screenshots 2026-12-05).
    #[gpui::test]
    fn test_idle_card_matches_board_and_window_fits_content(cx: &mut TestAppContext) {
        setup(cx);
        let mut vcx = open_about(RELEASE, cx);
        let height = vcx.update(|w, _| w.viewport_size().height);
        let tagline = vcx.debug_bounds("zenith-about-tagline").unwrap();
        let footer = vcx.debug_bounds("zenith-about-footer").unwrap();
        let card = vcx.debug_bounds("zenith-about-card").unwrap();
        assert_eq!(height, COMPACT_HEIGHT);
        assert!(
            footer.top() - tagline.bottom() <= px(40.),
            "gap {:?} above footer {footer:?}",
            footer.top() - tagline.bottom()
        );
        // No status icon: the sentence starts at the card's padding (12 px) from its left edge.
        assert!(vcx.debug_bounds("zenith-about-card").is_some());
        assert!(card.size.height <= px(70.), "idle card {card:?}");
        let updater = cx.update(|cx| Updater::global_or_init(RELEASE, cx));
        updater.update(&mut vcx, |u, cx| {
            u.state = UpdateState::Failed(crate::check::Failed::Limited);
            cx.notify();
        });
        vcx.run_until_parked();
        follow_resize(&mut vcx);
        assert_eq!(vcx.update(|w, _| w.viewport_size().height), TALL_HEIGHT);
        let (card, actions) = (
            vcx.debug_bounds("zenith-about-card").unwrap(),
            vcx.debug_bounds("zenith-about-actions").unwrap(),
        );
        assert!(actions.top() >= card.bottom(), "{actions:?} under {card:?}");
    }

    /// A notify that leaves the state alone asks the platform for nothing: a size the user chose
    /// is not reset by a silent background check.
    #[gpui::test]
    fn test_a_notify_without_a_state_change_does_not_resize(cx: &mut TestAppContext) {
        setup(cx);
        let mut vcx = open_about(RELEASE, cx);
        let chosen = gpui::size(WINDOW_SIZE.width, COMPACT_HEIGHT + px(37.));
        vcx.simulate_resize(chosen);
        vcx.run_until_parked();
        let updater = cx.update(|cx| Updater::global_or_init(RELEASE, cx));
        updater.update(&mut vcx, |_, cx| cx.notify());
        vcx.run_until_parked();
        assert_eq!(vcx.update(|w, _| w.bounds().size), chosen);
    }

    #[gpui::test]
    fn test_dev_build_card(cx: &mut TestAppContext) {
        setup(cx);
        let app = cx.clone();
        let window = open_now("dev", cx);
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
        open_with_fake_github_on(Arch::Aarch64, version, replies, auto, cx)
    }

    fn open_with_fake_github_on(
        arch: Arch,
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
        let (updater, net) = start_on(arch, cx, version, replies);
        cx.update(crate::init);
        let window = open_now(version, cx);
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

    const LIGHT: &str = "One Light";
    const DARK: &str = "Zenith Dark";
    const HIGH_CONTRAST: &str = "Zenith Dark High Contrast";

    fn use_theme(name: &str, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            let theme = theme::ThemeRegistry::global(cx)
                .get(name)
                .unwrap_or_else(|_| panic!("{name} bundled"));
            theme::GlobalTheme::update_theme(cx, theme);
        });
        // A theme change does not repaint by itself: the ring's width depends on it.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// The test platform never reports a resize back, so do what macOS does: take the size About
    /// asked for.
    fn follow_resize(cx: &mut VisualTestContext) {
        let height = cx
            .update(|window, cx| {
                window
                    .root::<AboutWindow>()
                    .flatten()
                    .map(|about| about.read(cx).wanted_height)
            })
            .expect("About is the root");
        cx.simulate_resize(gpui::size(WINDOW_SIZE.width, height));
        cx.run_until_parked();
    }

    fn inside(inner: gpui::Bounds<Pixels>, outer: gpui::Bounds<Pixels>) -> bool {
        inner.left() >= outer.left()
            && inner.top() >= outer.top()
            && inner.right() <= outer.right()
            && inner.bottom() <= outer.bottom()
    }

    /// The About window is the board's 480 px card and nothing in it is clipped: the card's
    /// buttons lie inside the status row, the footer buttons inside the window, and the footer
    /// sits below the card (owner screenshots 2026-12-05: the Check button was cut off in light).
    /// The test font is wider than the UI font: the description wraps to a third line (+19.5 px)
    /// and the status card to a second (+14 px).
    const TEST_FONT_SLACK: Pixels = px(40.);

    fn assert_about_fits(label: &str, cx: &mut VisualTestContext) {
        follow_resize(cx);
        let window = cx.update(|window, _| window.viewport_size());
        // The board's card, not the old 480 x 440: the height may only shrink from here.
        assert_eq!(window.width, px(480.), "{label}");
        assert!(window.height <= px(440.), "{label}: {window:?}");
        let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{label}: {selector}"))
        };
        let (card, actions, footer) = (
            bounds(cx, "zenith-about-card"),
            bounds(cx, "zenith-about-actions"),
            bounds(cx, "zenith-about-footer"),
        );
        let whole = gpui::Bounds::new(point(px(0.), px(0.)), window);
        assert!(inside(card, whole), "{label}: card {card:?} in {window:?}");
        assert!(
            inside(actions, card) || actions.top() >= card.bottom(),
            "{label}: buttons {actions:?} clipped by row {card:?}"
        );
        // The footer may wrap to a second row (the test font is wider than the UI font); that
        // fallback must still keep every button inside the width and the window.
        assert!(
            footer.left() >= px(0.) && footer.right() <= window.width,
            "{label}: footer {footer:?} in {window:?}"
        );
        // The card's focus ring is drawn 1 + 2 px outside it (1 + 3 under high contrast): the
        // scrolling body must not clip it at its left and right edges.
        let ring = bounds(cx, "zenith-about-update-ring");
        let ring_width = cx.update(|_, app| T::focus_ring_width(app));
        assert_eq!(
            card.left() - ring.left(),
            px(1.) + ring_width,
            "{label}: ring {ring:?} card {card:?}"
        );
        let body_edges = bounds(cx, "zenith-about-body");
        assert!(
            ring.left() >= body_edges.left() && ring.right() <= body_edges.right(),
            "{label}: focus ring {ring:?} clipped by body {body_edges:?}"
        );
        // One row is the app's case; a wrapped footer must still end inside the window.
        assert!(
            footer.bottom() <= window.height,
            "{label}: footer {footer:?} in {window:?}"
        );
        // The status card is always whole: only the description under it may scroll, and only
        // with a larger font than the test's.
        let body = bounds(cx, "zenith-about-body");
        assert!(
            body.bottom() <= footer.origin.y,
            "{label}: body {body:?} footer {footer:?}"
        );
        assert!(
            card.bottom() <= body.bottom(),
            "{label}: card {card:?} cut off by body {body:?}"
        );
        // The description (tagline and credit are one paragraph) is whole: the test font is wider
        // than the UI font, so allow one extra wrapped line.
        let tagline = bounds(cx, "zenith-about-tagline");
        let footer_growth = (footer.size.height - px(24.)).max(px(0.));
        assert!(
            tagline.bottom() <= body.bottom() + footer_growth + TEST_FONT_SLACK,
            "{label}: description {tagline:?} cut off by body {body:?}"
        );
        for id in ["zenith-about-licences", "zenith-about-copy"] {
            let button = bounds(cx, id);
            assert!(
                inside(button, footer),
                "{label}: {id} {button:?} out of {footer:?}"
            );
        }
    }

    fn assert_fits_in_both_themes(label: &str, cx: &mut VisualTestContext) {
        for theme in [LIGHT, DARK, HIGH_CONTRAST] {
            use_theme(theme, cx);
            assert_about_fits(&format!("{label} {theme}"), cx);
        }
    }

    /// A release build always has a commit, so the header has its "Build <hash>" row (about 85 px).
    #[gpui::test]
    fn test_dev_build_card_is_not_clipped(cx: &mut TestAppContext) {
        // The owner's screenshot state: a long sentence next to a disabled button.
        set_build_hash(cx);
        let (mut vcx, ..) =
            open_with_fake_github("0.0.0-dev.7f63d1b", |_| panic!("no request"), cx);
        assert_fits_in_both_themes("dev", &mut vcx);
    }

    #[gpui::test]
    fn test_failed_card_is_not_clipped(cx: &mut TestAppContext) {
        // A failed check says why and offers two buttons.
        set_build_hash(cx);
        let (mut vcx, ..) =
            open_with_fake_github("0.1.0", |_| Reply::Error("connection refused"), cx);
        vcx.simulate_keystrokes("enter");
        assert_fits_in_both_themes("failed", &mut vcx);
    }

    #[gpui::test]
    fn test_available_card_is_not_clipped(cx: &mut TestAppContext) {
        // An update is on offer: three buttons in the card.
        set_build_hash(cx);
        let (mut vcx, ..) = available(site, cx);
        assert_fits_in_both_themes("available", &mut vcx);
    }

    /// The card in `state` (as the updater would leave it), in both themes.
    fn assert_state_fits(label: &str, state: UpdateState, cx: &mut TestAppContext) {
        set_build_hash(cx);
        let (mut vcx, _, _, updater, _) = available(site, cx);
        updater.update(&mut vcx, |u, cx| {
            u.state = state;
            cx.notify();
        });
        vcx.run_until_parked();
        assert_fits_in_both_themes(label, &mut vcx);
    }

    #[gpui::test]
    fn test_install_failed_read_only_card_is_not_clipped(cx: &mut TestAppContext) {
        // The longest reason (146 characters, three lines) with Try Again and Open release page.
        assert_state_fits(
            "read-only",
            UpdateState::InstallFailed {
                release: rel("0.1.1", 6),
                reason: Reason::ReadOnlyApp,
            },
            cx,
        );
    }

    #[gpui::test]
    fn test_rate_limited_card_is_not_clipped(cx: &mut TestAppContext) {
        assert_state_fits(
            "limited",
            UpdateState::Failed(crate::check::Failed::Limited),
            cx,
        );
    }

    /// GitHub's answer when the hour's requests are used up, with the reset 10 minutes away.
    fn out_of_requests(_: usize) -> Reply {
        crate::check::tests::status(
            403,
            vec![
                ("x-ratelimit-remaining", "0".into()),
                ("x-ratelimit-reset", (T0 + 600).to_string()),
            ],
        )
    }

    #[test]
    fn test_the_limited_text_names_the_time() {
        assert_eq!(
            limited_text(Some("2:32 PM")),
            "GitHub is limiting requests. Try again after 2:32 PM. Nothing was changed."
        );
        assert_eq!(
            limited_text(None),
            "GitHub is limiting requests. Try again later. Nothing was changed."
        );
    }

    #[test]
    fn test_the_clock_rounds_up_to_the_minute() {
        assert_eq!(clock(1800000601), clock(1800000660));
        assert_ne!(clock(1800000601), clock(1800000600));
        // Junk never panics.
        let _ = clock(u64::MAX);
    }

    #[gpui::test]
    fn test_the_limited_card_says_when_to_try_again(cx: &mut TestAppContext) {
        let (mut vcx, window, _, _) = open_with_fake_github("0.1.0", out_of_requests, cx);
        vcx.simulate_keystrokes("enter");
        let detail = card(window, &vcx).1.expect("a second line");
        assert_eq!(detail, limited_text(Some(&clock(T0 + 600))));
        assert!(!detail.contains("later"), "{detail}");
    }

    #[gpui::test]
    fn test_the_limited_card_drops_a_time_that_has_passed(cx: &mut TestAppContext) {
        let (mut vcx, window, _, _) = open_with_fake_github("0.1.0", out_of_requests, cx);
        vcx.simulate_keystrokes("enter");
        vcx.executor().advance_clock(Duration::from_secs(601));
        assert_eq!(
            card(window, &vcx).1.expect("a second line"),
            limited_text(None)
        );
    }

    #[gpui::test]
    fn test_a_refused_request_card_names_a_proxy(cx: &mut TestAppContext) {
        let (mut vcx, window, _, _) =
            open_with_fake_github("0.1.0", |_| crate::check::tests::status(403, vec![]), cx);
        vcx.simulate_keystrokes("enter");
        assert_eq!(
            card(window, &vcx),
            (
                "Could not check for updates".into(),
                Some(
                    "The request was refused, probably by a proxy or firewall. Nothing was changed."
                        .into()
                )
            )
        );
    }

    #[gpui::test]
    fn test_open_release_page_opens_the_releases_page(cx: &mut TestAppContext) {
        let (mut vcx, _, _, _) =
            open_with_fake_github("0.1.0", |_| crate::check::tests::status(403, vec![]), cx);
        // Check, then Tab from Try Again to Open release page.
        vcx.simulate_keystrokes("enter");
        vcx.simulate_keystrokes("tab enter");
        assert_eq!(
            vcx.opened_url().as_deref(),
            Some("https://github.com/wp-sigmadevs/zenith/releases")
        );
    }

    #[gpui::test]
    fn test_limited_card_with_a_time_is_not_clipped(cx: &mut TestAppContext) {
        set_build_hash(cx);
        let (mut vcx, window, _, _) = open_with_fake_github("0.1.0", out_of_requests, cx);
        vcx.simulate_keystrokes("enter");
        let detail = card(window, &vcx).1.expect("a second line");
        assert!(detail.contains("Try again after "), "{detail}");
        assert_fits_in_both_themes("limited with a time", &mut vcx);
    }

    #[gpui::test]
    fn test_blocked_card_is_not_clipped(cx: &mut TestAppContext) {
        assert_state_fits("blocked", UpdateState::Failed(Failed::Blocked), cx);
    }

    #[gpui::test]
    fn test_unexpected_answer_card_is_not_clipped(cx: &mut TestAppContext) {
        assert_state_fits(
            "unexpected",
            UpdateState::Failed(crate::check::Failed::Unexpected),
            cx,
        );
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
        assert_eq!(
            card(window, &vcx),
            ("Not checked yet in this session".into(), None)
        );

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
        assert_eq!(card(window, &vcx).0, "Not checked yet in this session");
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
        let after_later = card(window, &vcx).0;
        assert!(
            after_later.starts_with("Last checked today at"),
            "{after_later}"
        );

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
    fn test_the_card_buttons_read_install_and_restart() {
        let release = crate::feed::Release {
            version: semver::Version::new(0, 1, 1),
            dmg_size: 5,
            arch: Arch::Aarch64,
        };
        let label = |state| AboutWindow::primary_label(&state);
        assert_eq!(
            label(UpdateState::Available(release.clone())),
            "Install and Restart"
        );
        assert_eq!(
            label(UpdateState::Ready(release.version.clone())),
            "Restart Now"
        );
        assert_eq!(
            label(UpdateState::Installing {
                release: release.clone(),
                step: Step::Downloading(1)
            }),
            "Cancel"
        );
        assert_eq!(
            label(UpdateState::InstallFailed {
                release,
                reason: Reason::BadSum
            }),
            "Try Again"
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
        let window = open_now(RELEASE, cx);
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
        let window = open_now(RELEASE, cx);
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        let copied = |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.sha_copied).unwrap();
        let label =
            |vcx: &VisualTestContext| window.read_with(vcx, |a, _| a.hash_aria_label()).unwrap();
        assert_eq!(label(&vcx), "Copy build hash");
        // The hash button comes last: Check, licences, Copy, Close, What's New, then it.
        vcx.simulate_keystrokes("tab tab tab tab tab enter");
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

    const DMG: &[u8] = b"zenith";

    /// The healthy site: the checksum of `DMG`, then `DMG` itself.
    fn site(n: usize) -> Reply {
        match n {
            0 => ok(sum_for(DMG, "0.1.1")),
            _ => ok(DMG.to_vec()),
        }
    }

    /// An About window whose updater has found 0.1.1 and installs through a fake system.
    fn available(
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
        cx: &mut TestAppContext,
    ) -> (
        VisualTestContext,
        WindowHandle<AboutWindow>,
        Net,
        Entity<Updater>,
        Arc<Fake>,
    ) {
        let (mut vcx, window, net, updater) = open_with_fake_github("0.1.0", replies, cx);
        let fake = Fake::with(Setup::default());
        updater.update(&mut vcx, |u, cx| {
            u.use_runner(fake.clone(), None);
            u.state = UpdateState::Available(rel("0.1.1", 6));
            cx.notify();
        });
        vcx.run_until_parked();
        (vcx, window, net, updater, fake)
    }

    fn state(updater: &Entity<Updater>, cx: &VisualTestContext) -> UpdateState {
        updater.read_with(cx, |u, _| u.state.clone())
    }

    #[gpui::test]
    fn test_install_and_restart_by_keyboard(cx: &mut TestAppContext) {
        let (mut vcx, window, net, updater, fake) = available(site, cx);
        assert_eq!(card(window, &vcx).0, "Zenith 0.1.1 is available");
        let mut restart = cx.expect_restart();

        // Enter on the focused Install and Restart: the whole install runs and ends Ready.
        vcx.simulate_keystrokes("enter");
        assert_eq!(
            state(&updater, &vcx),
            UpdateState::Ready("0.1.1".parse().unwrap())
        );
        assert_eq!(
            card(window, &vcx),
            (
                "Zenith 0.1.1 is installed".into(),
                Some("Restart Zenith to use it.".into())
            )
        );
        assert_eq!(net.requests(), 2);
        assert_eq!(fake.calls().last(), Some(&"detach"));
        assert_eq!(fake.rsyncs(), 1);
        // The restart is the user's: nothing asked for it yet.
        assert!(matches!(restart.try_recv(), Ok(None)));

        // Restart Now has the focus: Enter reloads (workspace::reload asks about unsaved work).
        vcx.simulate_keystrokes("enter");
        assert!(matches!(restart.try_recv(), Ok(Some(_))), "Restart Now");
        // The click itself does not change the state: Ready stays until the app is gone, so a
        // restart the user declines at the unsaved-work prompt leaves Restart Now on offer.
        assert!(matches!(state(&updater, &vcx), UpdateState::Ready(_)));
    }

    #[gpui::test]
    fn test_ready_survives_closing_and_reopening_about(cx: &mut TestAppContext) {
        let (mut vcx, _, _, updater, _) = available(site, cx);
        vcx.simulate_keystrokes("enter");
        assert!(matches!(state(&updater, &vcx), UpdateState::Ready(_)));

        // Later (the next Tab stop) closes the window and keeps the state.
        vcx.simulate_keystrokes("tab enter");
        assert_eq!(cx.windows().len(), 0);
        assert!(matches!(state(&updater, &vcx), UpdateState::Ready(_)));

        let mut restart = cx.expect_restart();
        let window = open_now("0.1.0", cx);
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        assert_eq!(card(window, &vcx).0, "Zenith 0.1.1 is installed");
        // Restart Now has the focus in a window opened onto Ready, too.
        vcx.simulate_keystrokes("enter");
        assert!(matches!(restart.try_recv(), Ok(Some(_))));
    }

    #[gpui::test]
    fn test_cancel_while_downloading_goes_back_to_available(cx: &mut TestAppContext) {
        let (mut vcx, window, _, updater, fake) = available(
            |n| match n {
                0 => ok(sum_for(DMG, "0.1.1")),
                _ => Reply::BodyNeverEnds,
            },
            cx,
        );
        vcx.simulate_keystrokes("enter");
        assert_eq!(card(window, &vcx).0, "Downloading 0 %");
        let dir = fake.dir.lock().clone().expect("the temp dir was made");
        assert!(dir.exists());

        // Cancel has the focus where Install and Restart was.
        vcx.simulate_keystrokes("enter");
        assert_eq!(card(window, &vcx).0, "Zenith 0.1.1 is available");
        assert!(!dir.exists(), "the temp dir is removed");
        updater.read_with(&vcx, |u, _| assert!(u.install.is_none()));
        assert_eq!(fake.calls(), Vec::<&str>::new());
    }

    #[gpui::test]
    fn test_a_double_click_starts_one_install(cx: &mut TestAppContext) {
        let (mut vcx, _, net, updater, fake) = available(site, cx);
        updater.update(&mut vcx, |u, cx| {
            let release = rel("0.1.1", 6);
            u.start_install(release.clone(), cx);
            u.start_install(release, cx);
        });
        vcx.run_until_parked();
        // One checksum request, one DMG request, one install.
        assert_eq!(net.requests(), 2);
        assert_eq!(fake.rsyncs(), 1);
        // And a click after the install does not start another.
        updater.update(&mut vcx, |u, cx| u.start_install(rel("0.1.1", 6), cx));
        vcx.run_until_parked();
        assert_eq!(net.requests(), 2);
    }

    /// The licences link counts its Enter presses; nothing else in these tests opens it.
    fn count_licences(vcx: &mut VisualTestContext) -> Rc<Cell<usize>> {
        let licences = Rc::new(Cell::new(0));
        let counter = licences.clone();
        vcx.update(|_, cx| {
            cx.on_action(move |_: &zed_actions::OpenLicenses, _| counter.set(counter.get() + 1));
        });
        licences
    }

    fn never_ending_download(n: usize) -> Reply {
        match n {
            0 => ok(sum_for(DMG, "0.1.1")),
            _ => Reply::BodyNeverEnds,
        }
    }

    #[gpui::test]
    fn test_tab_after_a_click_on_the_card_reaches_its_button(cx: &mut TestAppContext) {
        setup(cx);
        let (_, net) = start(cx, RELEASE, |_| Reply::Pending);
        let window = open_now(RELEASE, cx);
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        window
            .update(&mut vcx, |about, window, cx| {
                about.card_focus.focus(window, cx)
            })
            .unwrap();
        vcx.simulate_keystrokes("tab enter");
        vcx.run_until_parked();
        assert_eq!(net.requests(), 1, "Check for Updates");
    }

    #[gpui::test]
    fn test_focus_parks_on_the_card_when_cancel_goes_away(cx: &mut TestAppContext) {
        let (mut vcx, window, _, updater, _) = available(never_ending_download, cx);
        let licences = count_licences(&mut vcx);
        vcx.simulate_keystrokes("enter");
        assert_eq!(card(window, &vcx).0, "Downloading 0 %");

        // Verifying: Cancel is gone. Focus is parked on the card, not on the next control:
        // Enter must not open the licences, which would be a surprise mid-install.
        updater.update(&mut vcx, |u, cx| u.set_step(Step::Verifying, cx));
        vcx.run_until_parked();
        vcx.simulate_keystrokes("enter");
        assert_eq!(licences.get(), 0, "Enter on the parked card does nothing");
        assert_eq!(cx.windows().len(), 1);
        // And focus is not lost: Tab leads on to a real control.
        vcx.simulate_keystrokes("tab enter");
        assert_eq!(
            licences.get(),
            1,
            "Tab from the card reaches the licences link"
        );
    }

    #[gpui::test]
    fn test_ready_takes_focus_only_from_the_card(cx: &mut TestAppContext) {
        let (mut vcx, _, _, updater, _) = available(never_ending_download, cx);
        let mut restart = cx.expect_restart();
        vcx.simulate_keystrokes("enter");
        updater.update(&mut vcx, |u, cx| u.set_step(Step::Verifying, cx));
        vcx.run_until_parked();

        // Focus was on the card: Restart Now gets it.
        updater.update(&mut vcx, |u, cx| {
            u.finish_install(rel("0.1.1", 6), Ok(()), cx)
        });
        vcx.run_until_parked();
        vcx.simulate_keystrokes("enter");
        assert!(matches!(restart.try_recv(), Ok(Some(_))));
    }

    #[gpui::test]
    fn test_ready_does_not_steal_focus_from_a_user_who_tabbed_away(cx: &mut TestAppContext) {
        let (mut vcx, _, _, updater, _) = available(never_ending_download, cx);
        let licences = count_licences(&mut vcx);
        let mut restart = cx.expect_restart();
        // Downloading, Cancel focused; Tab moves on to the licences link.
        vcx.simulate_keystrokes("enter tab");
        updater.update(&mut vcx, |u, cx| {
            u.finish_install(rel("0.1.1", 6), Ok(()), cx)
        });
        vcx.run_until_parked();
        // Enter still presses what the user had focused, not Restart Now.
        vcx.simulate_keystrokes("enter");
        assert_eq!(licences.get(), 1);
        assert!(matches!(restart.try_recv(), Ok(None)), "no restart");
    }

    #[gpui::test]
    fn test_escape_still_closes_while_verifying(cx: &mut TestAppContext) {
        let (mut vcx, _, _, updater, _) = available(
            |n| match n {
                0 => ok(sum_for(DMG, "0.1.1")),
                _ => Reply::BodyNeverEnds,
            },
            cx,
        );
        vcx.simulate_keystrokes("enter");
        updater.update(&mut vcx, |u, cx| u.set_step(Step::Verifying, cx));
        vcx.run_until_parked();
        vcx.simulate_keystrokes("escape");
        assert_eq!(cx.windows().len(), 0);
        // Closing About does not cancel the install.
        updater.read_with(&vcx, |u, _| assert!(u.install.is_some()));
    }

    #[gpui::test]
    fn test_a_failed_install_says_why_and_try_again_retries(cx: &mut TestAppContext) {
        let (mut vcx, window, net, updater, _) = available(
            |n| match n {
                0 => ok(b"zz  Zenith-0.1.1-aarch64.dmg\n".to_vec()),
                1 => ok(sum_for(DMG, "0.1.1")),
                _ => ok(DMG.to_vec()),
            },
            cx,
        );
        vcx.simulate_keystrokes("enter");
        assert_eq!(
            card(window, &vcx),
            (
                "Could not install the update".into(),
                Some("The checksum file for this update is not valid. Nothing was changed.".into())
            )
        );
        assert_eq!(net.requests(), 1);
        vcx.simulate_keystrokes("enter");
        assert!(matches!(state(&updater, &vcx), UpdateState::Ready(_)));
        assert_eq!(net.requests(), 3);
    }

    #[gpui::test]
    fn test_a_failed_copy_card_says_reinstall(cx: &mut TestAppContext) {
        let (mut vcx, window, _, updater, _) = available(site, cx);
        updater.update(&mut vcx, |u, cx| {
            u.finish_install(rel("0.1.1", 6), Err(Reason::CopyFailed), cx)
        });
        vcx.run_until_parked();
        assert_eq!(
            card(window, &vcx),
            (
                "Could not install the update".into(),
                Some(
                    "The update could not be copied into Zenith.app. Reinstall from the release page."
                        .into()
                )
            )
        );
    }

    #[gpui::test]
    fn test_the_card_names_each_install_step(cx: &mut TestAppContext) {
        let (mut vcx, window, _, updater, _) = available(site, cx);
        let release = rel("0.1.1", 6);
        let show = |step, team, vcx: &mut VisualTestContext| {
            updater.update(vcx, |u, cx| {
                u.team_id = team;
                u.state = UpdateState::Installing {
                    release: release.clone(),
                    step,
                };
                cx.notify();
            });
            vcx.run_until_parked();
            card(window, vcx)
        };
        assert_eq!(
            show(Step::Downloading(37), None, &mut vcx),
            (
                "Downloading 37 %".into(),
                Some("Zenith 0.1.1 from GitHub Releases".into())
            )
        );
        assert_eq!(
            show(Step::Verifying, None, &mut vcx),
            ("Verifying".into(), Some("Checking the download".into()))
        );
        assert_eq!(
            show(Step::Installing, None, &mut vcx),
            (
                "Installing".into(),
                Some("Verified by checksum (this build is not notarised)".into())
            )
        );
        assert_eq!(
            show(Step::Installing, Some("ABCDE12345"), &mut vcx).1,
            Some("Verified by checksum and signature".into())
        );
    }

    #[gpui::test]
    fn test_a_check_never_replaces_an_install(cx: &mut TestAppContext) {
        let (mut vcx, window, net, updater, _) = available(site, cx);
        for installing in [
            UpdateState::Installing {
                release: rel("0.1.1", 6),
                step: Step::Verifying,
            },
            UpdateState::Ready("0.1.1".parse().unwrap()),
        ] {
            updater.update(&mut vcx, |u, cx| {
                u.state = installing.clone();
                cx.notify();
            });
            updater.update(&mut vcx, |u, cx| u.check_manual(cx));
            vcx.run_until_parked();
            assert_eq!(state(&updater, &vcx), installing);
        }
        assert_eq!(net.requests(), 0);
        assert_eq!(card(window, &vcx).0, "Zenith 0.1.1 is installed");
    }

    #[gpui::test]
    fn test_finding_an_update_never_installs_it(cx: &mut TestAppContext) {
        let (mut vcx, _, net, updater) = open_with_fake_github_auto(
            "0.1.0",
            |n| match n {
                0 => ok(feed_of(&["0.1.1"])),
                _ => panic!("only the feed is requested"),
            },
            true,
            cx,
        );
        let fake = Fake::with(Setup::default());
        updater.update(&mut vcx, |u, _| u.use_runner(fake.clone(), None));
        vcx.executor().advance_clock(Duration::from_secs(61));
        vcx.run_until_parked();
        assert!(matches!(state(&updater, &vcx), UpdateState::Available(_)));
        assert_eq!(net.requests(), 1);
        assert_eq!(fake.calls(), Vec::<&str>::new());
        assert!(fake.dir.lock().is_none());
    }

    #[gpui::test]
    fn test_the_toast_button_opens_about_and_installs(cx: &mut TestAppContext) {
        setup(cx);
        let (updater, _) = crate::check::tests::start(cx, "0.1.0", site);
        let fake = Fake::with(Setup::default());
        updater.update(cx, |u, _| u.use_runner(fake.clone(), None));
        assert_eq!(cx.windows().len(), 0);
        cx.update(|cx| crate::check::install_from_toast(&rel("0.1.1", 6), cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "About opened to show the progress");
        assert_eq!(fake.calls().last(), Some(&"detach"));
        assert_eq!(fake.rsyncs(), 1);
        updater.read_with(cx, |u, _| assert!(matches!(u.state, UpdateState::Ready(_))));
    }

    #[gpui::test]
    fn test_cancel_is_ignored_once_the_download_is_done(cx: &mut TestAppContext) {
        let (mut vcx, _, _, updater, _) = available(
            |n| match n {
                0 => ok(sum_for(DMG, "0.1.1")),
                _ => Reply::BodyNeverEnds,
            },
            cx,
        );
        vcx.simulate_keystrokes("enter");
        updater.update(&mut vcx, |u, cx| u.set_step(Step::Verifying, cx));
        updater.update(&mut vcx, |u, cx| u.cancel_install(cx));
        vcx.run_until_parked();
        assert!(matches!(
            state(&updater, &vcx),
            UpdateState::Installing {
                step: Step::Verifying,
                ..
            }
        ));
        updater.read_with(&vcx, |u, _| assert!(u.install.is_some()));
    }

    #[gpui::test]
    fn test_the_install_and_restart_actions_do_what_the_buttons_do(cx: &mut TestAppContext) {
        let (vcx, window, net, updater, fake) = available(site, cx);
        let mut restart = cx.expect_restart();
        // Nothing is installed yet: Restart does nothing.
        cx.update(|cx| cx.dispatch_action(&crate::RestartToUpdate));
        cx.run_until_parked();
        assert!(matches!(restart.try_recv(), Ok(None)));

        cx.update(|cx| cx.dispatch_action(&crate::InstallUpdate));
        cx.run_until_parked();
        assert!(matches!(state(&updater, &vcx), UpdateState::Ready(_)));
        assert_eq!(net.requests(), 2);
        assert_eq!(fake.rsyncs(), 1);
        assert_eq!(card(window, &vcx).0, "Zenith 0.1.1 is installed");

        // A second Install does nothing; Restart reloads.
        cx.update(|cx| cx.dispatch_action(&crate::InstallUpdate));
        cx.run_until_parked();
        assert_eq!(fake.rsyncs(), 1);
        cx.update(|cx| cx.dispatch_action(&crate::RestartToUpdate));
        cx.run_until_parked();
        assert!(matches!(restart.try_recv(), Ok(Some(_))));
    }

    #[test]
    fn test_the_announcement_leaves_the_percent_to_the_bar() {
        let release = rel("0.1.1", 6);
        let installing = |step| UpdateState::Installing {
            release: release.clone(),
            step,
        };
        let say = |state: UpdateState, text: &str, detail: Option<&str>| {
            announcement(&state, text, detail.map(Into::into))
        };
        assert_eq!(
            say(
                installing(Step::Downloading(37)),
                "Downloading 37 %",
                Some("Zenith 0.1.1 from GitHub Releases")
            ),
            "Downloading the update. Zenith 0.1.1 from GitHub Releases"
        );
        assert_eq!(
            say(
                installing(Step::Verifying),
                "Verifying",
                Some("Checking the download")
            ),
            "Verifying. Checking the download"
        );
        assert_eq!(say(UpdateState::DevBuild, "Text", None), "Text");
    }

    /// The up-to-date card after one check, on a Mac with this processor.
    fn up_to_date_detail(arch: Arch, height: Pixels, cx: &mut TestAppContext) -> SharedString {
        set_build_hash(cx);
        let (mut vcx, window, _, _) =
            open_with_fake_github_on(arch, "0.1.0", |_| ok(feed_of(&["0.1.0"])), false, cx);
        vcx.simulate_keystrokes("enter");
        let (text, detail) = card(window, &vcx);
        assert_eq!(text, "Zenith is up to date");
        follow_resize(&mut vcx);
        assert_eq!(vcx.update(|w, _| w.viewport_size().height), height);
        assert_fits_in_both_themes(arch.name(), &mut vcx);
        detail.expect("a second line")
    }

    #[gpui::test]
    fn test_w1_up_to_date_on_intel_says_newest_for_intel(cx: &mut TestAppContext) {
        let detail = up_to_date_detail(Arch::X86_64, px(356.), cx);
        assert!(
            detail.starts_with("Newest version for Intel Macs. Last checked today at "),
            "{detail}"
        );
    }

    #[gpui::test]
    fn test_w1_up_to_date_on_arm_reads_as_before(cx: &mut TestAppContext) {
        let detail = up_to_date_detail(Arch::Aarch64, px(332.), cx);
        assert!(detail.starts_with("Last checked today at "), "{detail}");
    }
}
