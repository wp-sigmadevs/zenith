// SPDX-License-Identifier: GPL-3.0-or-later
//! The PHP tools install toasts, in board 53's structure: tone icon, bold title, muted message,
//! action buttons, a progress bar while it runs, and a plain close X. The log path is not part
//! of the text: "Open log" opens it.

use std::path::PathBuf;

use gpui::{AnyElement, App, Context, FontWeight, Role, SharedString, Window, div, prelude::*};
use ui::{Color, IconName, Label, LabelCommon as _, LabelSize, v_flex};
use workspace::{
    OpenOptions, Workspace, notifications::simple_message_notification::MessageNotification,
};
use zenith_ui::Progress;

pub(crate) const INSTALLING_TITLE: &str = "Installing PHP tools";
pub(crate) const INSTALLED_TITLE: &str = "PHP tools installed";
pub(crate) const FAILED_TITLE: &str = "Installing PHP tools failed";
pub(crate) const INSTALLING_MESSAGE: &str = "This can take a minute.";
pub(crate) const INSTALLED_MESSAGE: &str = "Run \"zenith php tools: status\" to see them.";

/// Role and name a screen reader reads when it reaches a Zenith toast (Alert for errors, Status
/// otherwise). Not spoken on arrival: gpui has no live-region support yet.
fn announcement(title: &str, message: &str) -> (Role, SharedString) {
    let role = if title == FAILED_TITLE {
        Role::Alert
    } else {
        Role::Status
    };
    (role, format!("{title}. {message}").into())
}

fn body(
    title: &'static str,
    message: SharedString,
    progress: bool,
) -> impl Fn(&mut Window, &mut Context<MessageNotification>) -> AnyElement + 'static {
    move |_, _| {
        let (role, label) = announcement(title, &message);
        v_flex()
            .id("php-toast")
            .role(role)
            .aria_label(label)
            .gap_1()
            .child(
                div()
                    .debug_selector(|| "php-toast-title".into())
                    .child(Label::new(title).weight(FontWeight::SEMIBOLD)),
            )
            .child(
                div().debug_selector(|| "php-toast-message".into()).child(
                    Label::new(message.clone())
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                ),
            )
            .when(progress, |col| {
                col.child(
                    div()
                        .debug_selector(|| "php-toast-progress".into())
                        .pt_1()
                        .child(Progress::indeterminate(
                            "php-toast-progress",
                            INSTALLING_TITLE,
                        )),
                )
            })
            .into_any_element()
    }
}

fn toast(
    title: &'static str,
    message: SharedString,
    progress: bool,
    icon: IconName,
    color: Color,
    cx: &mut App,
) -> MessageNotification {
    MessageNotification::new_from_builder(cx, body(title, message, progress))
        .content_icon(icon, color)
        // Board 53: a plain close X; no shift-suppress variant of it.
        .show_suppress_button(false)
}

/// Info: the install is running.
pub(crate) fn installing(cx: &mut App) -> MessageNotification {
    toast(
        INSTALLING_TITLE,
        INSTALLING_MESSAGE.into(),
        true,
        IconName::Info,
        Color::Accent,
        cx,
    )
}

fn open_log(
    workspace: gpui::WeakEntity<Workspace>,
    log: PathBuf,
) -> impl Fn(&mut Window, &mut Context<MessageNotification>) + 'static {
    move |window, cx| {
        let log = log.clone();
        workspace
            .update(cx, |workspace, cx| {
                workspace
                    .open_abs_path(log, OpenOptions::default(), window, cx)
                    .detach_and_log_err(cx)
            })
            .ok();
    }
}

/// Success: done, with an "Open log" action.
pub(crate) fn installed(
    workspace: gpui::WeakEntity<Workspace>,
    log: PathBuf,
    cx: &mut App,
) -> MessageNotification {
    toast(
        INSTALLED_TITLE,
        INSTALLED_MESSAGE.into(),
        false,
        IconName::Check,
        Color::Success,
        cx,
    )
    .primary_message("Open log")
    .primary_on_click(open_log(workspace, log))
}

/// Error: the reason as the muted message, with Retry and "Open log".
pub(crate) fn failed(
    workspace: gpui::WeakEntity<Workspace>,
    log: PathBuf,
    error: String,
    retry: impl Fn(&mut Window, &mut Context<MessageNotification>) + 'static,
    cx: &mut App,
) -> MessageNotification {
    toast(
        FAILED_TITLE,
        error.clone().into(),
        false,
        IconName::XCircle,
        Color::Error,
        cx,
    )
    .copy_text(error)
    .primary_message("Retry")
    .primary_on_click(retry)
    .secondary_message("Open log")
    .secondary_on_click(open_log(workspace, log))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    #[test]
    fn test_titles_are_short_and_carry_no_path() {
        for title in [INSTALLING_TITLE, INSTALLED_TITLE, FAILED_TITLE] {
            assert!(title.len() <= 30, "{title}");
            assert!(!title.contains('/'), "{title}");
        }
        for message in [INSTALLING_MESSAGE, INSTALLED_MESSAGE] {
            assert!(!message.contains(".log") && !message.contains("/Users"));
        }
    }

    #[test]
    fn test_failed_toast_is_an_alert_with_title_and_message() {
        let (role, label) = announcement(FAILED_TITLE, "php not found");
        assert_eq!(role, Role::Alert);
        assert_eq!(label, "Installing PHP tools failed. php not found");
        let (role, label) = announcement(INSTALLED_TITLE, INSTALLED_MESSAGE);
        assert_eq!(role, Role::Status);
        assert!(label.starts_with("PHP tools installed. "));
    }

    fn show(
        cx: &mut gpui::TestAppContext,
        build: impl FnOnce(&mut App) -> MessageNotification + 'static,
    ) -> &mut gpui::VisualTestContext {
        cx.update(|cx| {
            let state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(state, cx);
        });
        let (_, cx) = cx.add_window_view(|_, cx| build(cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx
    }

    /// Board 53: a bold title line over a muted message; only the running toast has a bar.
    #[gpui::test]
    async fn test_toasts_have_title_over_message(cx: &mut gpui::TestAppContext) {
        let cx = show(cx, installing);
        let title = cx.debug_bounds("php-toast-title").expect("title");
        let message = cx.debug_bounds("php-toast-message").expect("message");
        let progress = cx.debug_bounds("php-toast-progress").expect("progress bar");
        assert!(title.bottom() <= message.top());
        assert!(message.bottom() <= progress.top());
    }

    /// The install bar's thumb runs right, then back left (owner 2026-12-05); reduced motion
    /// leaves it at the left end.
    #[gpui::test]
    async fn test_the_install_bar_thumb_travels_right_then_left(cx: &mut gpui::TestAppContext) {
        let cx = show(cx, installing);
        let at = |cx: &mut gpui::VisualTestContext, ms: u64| {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(ms));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let bar = cx.debug_bounds("php-toast-progress").expect("bar");
            let thumb = cx.debug_bounds("zenith-progress-thumb").expect("thumb");
            (thumb.left() - bar.left()) / (bar.size.width - thumb.size.width)
        };
        let half = zenith_ui::progress::SWEEP_PERIOD.as_millis() as u64 / 2;
        assert!(at(cx, 0) < 0.01, "starts at the left end");
        assert!(at(cx, half / 2) > 0.3, "moving right");
        assert!(
            at(cx, half / 2) > 0.95,
            "at the right end after half a cycle"
        );
        let back = at(cx, half / 2);
        assert!((0.3..0.7).contains(&back), "heading back left: {back}");
        assert!(
            at(cx, half / 2) < 0.05,
            "back at the left end after a full cycle"
        );
        cx.update(|_, cx| cx.set_reduce_motion(true));
        assert!(
            at(cx, half) < 0.01,
            "reduced motion: a static thumb at the left"
        );
    }

    #[gpui::test]
    async fn test_installed_toast_has_no_bar_and_no_log_in_the_text(cx: &mut gpui::TestAppContext) {
        let cx = show(cx, |cx| {
            installed(
                gpui::WeakEntity::new_invalid(),
                PathBuf::from("/Users/someone/.local/share/zenith/tools/php/wordpress/install.log"),
                cx,
            )
        });
        let title = cx.debug_bounds("php-toast-title").expect("title");
        let message = cx.debug_bounds("php-toast-message").expect("message");
        assert!(cx.debug_bounds("php-toast-progress").is_none());
        // The message is one short line: the log path is behind "Open log", not in the text.
        assert!(title.bottom() <= message.top());
        assert!(message.size.height < px(24.), "{message:?}");
    }
}
