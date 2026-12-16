//! The sign-in code step, the failed sign-in and the gist choice of the Settings Sync dialog
//! (plan UI-56 56.6b). Each draws what `SettingsSync::setup()` says and calls one session method;
//! the Create and Join steps come with 56.6c. The user code is shown here and copied on request;
//! it is never logged and the modal has no `Debug`.
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use gpui::{AnyElement, ClipboardItem, Context, DismissEvent, FocusHandle, Role};
use ui::prelude::*;
use zenith_ui::{AlertDialog, Tone, ZButton, ZRadio, tokens};

use super::{SettingsSyncModal, wrap};
use crate::{Setup, SignInFailure, device_flow::VERIFICATION_URI, gist::GistSummary};

/// Which step the dialog draws; a change moves focus onto the new step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    /// The status dialog (no step, or a passphrase step that comes with 56.6c).
    Plain,
    Code,
    Denied,
    Expired,
    Choose,
}

pub(super) fn step_kind(setup: &Setup) -> StepKind {
    match setup {
        Setup::None | Setup::Create { .. } | Setup::Join { .. } => StepKind::Plain,
        Setup::Code { .. } => StepKind::Code,
        Setup::SignInFailed(SignInFailure::Denied) => StepKind::Denied,
        Setup::SignInFailed(SignInFailure::Expired) => StepKind::Expired,
        Setup::Choose { .. } => StepKind::Choose,
    }
}

/// What the code step says about the code, fixed when the code first showed: the minutes do not
/// tick, so there is no timer to run or to announce.
#[derive(Clone, Copy)]
pub(super) struct CodeShown {
    expires_at: Instant,
    pub(super) minutes: u64,
    copied: bool,
}

/// Whole minutes left, rounded up, never below one.
pub(super) fn minutes_left(remaining: Duration) -> u64 {
    remaining.as_secs().div_ceil(60).max(1)
}

fn code_message(minutes: u64) -> String {
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    format!("Enter this code at github.com/login/device within {minutes} {unit}.")
}

/// The code as a screen reader should say it: "WDJB-MJHT" is "W D J B dash M J H T".
pub(super) fn spoken_code(code: &str) -> String {
    code.chars()
        .map(|c| {
            if c == '-' {
                "dash".to_owned()
            } else {
                c.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a screen reader says after `Open github.com`: the code, the time, what the button does.
pub(super) fn open_hint(code: &str, minutes: u64) -> String {
    format!(
        "Your code is {}. {} Opens github.com and copies the code.",
        spoken_code(code),
        code_message(minutes)
    )
}

/// What a failed sign-in says; the first sentence is also the focused button's description.
pub(super) fn failed_message(failure: SignInFailure) -> &'static str {
    match failure {
        SignInFailure::Denied => {
            "Sign-in was cancelled on GitHub. Close this, then choose Sign in with GitHub to start again."
        }
        SignInFailure::Expired => {
            "The code expired before sign-in finished. Choose Try again for a new code."
        }
    }
}

const DENIED_HINT: &str = "Sign-in was cancelled on GitHub.";
const EXPIRED_HINT: &str = "The code expired. Asks GitHub for a new code.";

/// "Gist cafe0001, updated 15 December 2026, 10:00 UTC". GitHub's date is shown as it came when it
/// does not parse, and left out when empty.
pub(super) fn gist_label(gist: &GistSummary) -> String {
    let short: String = gist.id.chars().take(8).collect();
    if gist.updated_at.is_empty() {
        return format!("Gist {short}");
    }
    let when = DateTime::parse_from_rfc3339(&gist.updated_at).map_or_else(
        |_| gist.updated_at.clone(),
        |at| {
            at.with_timezone(&Utc)
                .format("%-d %B %Y, %H:%M UTC")
                .to_string()
        },
    );
    format!("Gist {short}, updated {when}")
}

impl SettingsSyncModal {
    /// Where focus lands when a step opens: the button that answers it, or the selected radio.
    pub(super) fn step_landing(&self, step: StepKind) -> Option<&FocusHandle> {
        match step {
            StepKind::Plain => None,
            StepKind::Code => Some(&self.open_github_focus),
            StepKind::Denied => Some(&self.close_focus),
            StepKind::Expired => Some(&self.try_again_focus),
            StepKind::Choose => Some(
                self.radio_focus
                    .get(self.choice)
                    .unwrap_or(&self.continue_focus),
            ),
        }
    }

    /// One focus handle per radio of the gist choice.
    pub(super) fn ensure_radios(&mut self, count: usize, cx: &mut Context<Self>) {
        while self.radio_focus.len() < count {
            self.radio_focus.push(cx.focus_handle());
        }
    }

    fn copy_code(&mut self, code: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(code.to_owned()));
        self.copied_code = Some(code.to_owned());
        if let Some(shown) = &mut self.code {
            shown.copied = true;
        }
        cx.notify();
    }

    /// The code step ended: a code still on the clipboard goes; anything else copied since stays.
    pub(super) fn clear_copied_code(&mut self, cx: &mut Context<Self>) {
        let Some(code) = self.copied_code.take() else {
            return;
        };
        let on_clipboard = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text == code);
        if on_clipboard {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    }

    /// The code step: the user code, `Copy`, `Open github.com` (opens the page and copies the
    /// code) and `Cancel`.
    pub(super) fn code_step(
        &mut self,
        user_code: String,
        expires_at: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = match self.code {
            Some(shown) if shown.expires_at == expires_at => shown,
            _ => {
                let remaining =
                    expires_at.saturating_duration_since(cx.background_executor().now());
                let shown = CodeShown {
                    expires_at,
                    minutes: minutes_left(remaining),
                    copied: false,
                };
                self.code = Some(shown);
                shown
            }
        };
        let colors = cx.theme().colors();
        let code = div()
            .debug_selector(|| "zenith-settings-sync-code".into())
            .child(
                h_flex()
                    .justify_center()
                    .py(px(12.))
                    .rounded(tokens::R_CARD)
                    .bg(colors.element_background)
                    .child(
                        div()
                            .id("zenith-settings-sync-code")
                            .role(Role::Label)
                            .aria_label(format!("Your code is {}", spoken_code(&user_code)))
                            .font_buffer(cx)
                            .text_size(tokens::FS_DISPLAY)
                            .text_color(colors.text)
                            .child(user_code.clone()),
                    ),
            );
        let open_hint = open_hint(&user_code, shown.minutes);
        let (copy_code, open_code) = (user_code.clone(), user_code);
        let dialog = AlertDialog::new(
            "zenith-settings-sync-code-step",
            Tone::Info,
            "Sign in to GitHub",
            &self.focus_handle,
        )
        .icon(IconName::Github)
        .message(code_message(shown.minutes))
        .child(v_flex().pt(px(8.)).child(code))
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-cancel".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-cancel", "Cancel")
                        .medium()
                        .tab_index(1)
                        .track_focus(&self.cancel_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-copy".into())
                .child(
                    ZButton::secondary(
                        "zenith-settings-sync-copy",
                        if shown.copied { "Copied" } else { "Copy" },
                    )
                    .medium()
                    .aria_description(if shown.copied {
                        "Code copied to the clipboard"
                    } else {
                        "Copies the code"
                    })
                    .tab_index(2)
                    .track_focus(&self.copy_focus)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_code(&copy_code, cx))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-open-github".into())
                .child(
                    ZButton::primary("zenith-settings-sync-open-github", "Open github.com")
                        .medium()
                        .aria_description(open_hint)
                        .tab_index(3)
                        .track_focus(&self.open_github_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.open_url(VERIFICATION_URI);
                            this.copy_code(&open_code, cx);
                        })),
                ),
        );
        wrap(dialog, cx)
    }

    /// A sign-in that ended without a token: a denied code can only be closed, an expired one
    /// can be asked for again.
    pub(super) fn failed_step(&self, failure: SignInFailure, cx: &mut Context<Self>) -> AnyElement {
        let mut dialog = AlertDialog::new(
            "zenith-settings-sync-failed-step",
            Tone::Warn,
            "Sign in to GitHub",
            &self.focus_handle,
        )
        .message(failed_message(failure))
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-close".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-close", "Close")
                        .medium()
                        .aria_description(if failure == SignInFailure::Denied {
                            DENIED_HINT
                        } else {
                            "Closes this dialog"
                        })
                        .tab_index(1)
                        .track_focus(&self.close_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        );
        if failure == SignInFailure::Expired {
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-try-again".into())
                    .child(
                        ZButton::primary("zenith-settings-sync-try-again", "Try again")
                            .medium()
                            .aria_description(EXPIRED_HINT)
                            .tab_index(2)
                            .track_focus(&self.try_again_focus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync.update(cx, |sync, cx| sync.sign_in(cx))
                            })),
                    ),
            );
        }
        wrap(dialog, cx)
    }

    /// Several sync gists on the account: one radio each, the first selected, `Continue` joins
    /// the picked one.
    pub(super) fn choose_step(
        &self,
        login: &str,
        gists: &[GistSummary],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = gists.len();
        let selected = self.choice.min(count.saturating_sub(1));
        let picked = gists.get(selected).map(|gist| gist.id.clone());
        let uses = gists
            .get(selected)
            .map(|gist| format!("Uses {}", gist_label(gist)));
        let this = cx.entity().downgrade();
        let handles: Vec<FocusHandle> = self.radio_focus.iter().take(count).cloned().collect();
        let radios = gists.iter().enumerate().map(|(index, gist)| {
            let this = this.clone();
            let radio = ZRadio::new(
                ("zenith-settings-sync-gist", index),
                gist_label(gist),
                index == selected,
            )
            // The group is one Tab stop, the selected radio; arrows move inside it.
            .tab_index(1)
            .tab_stop(index == selected)
            .on_select(move |_, cx| {
                this.update(cx, |this, cx| {
                    this.choice = index;
                    cx.notify();
                })
                .ok();
            });
            let radio = match handles.get(index) {
                Some(handle) => radio.track_focus(handle),
                None => radio,
            };
            div()
                .debug_selector(move || format!("zenith-settings-sync-gist-{index}"))
                .child(radio)
        });
        let arrow_handles = handles.clone();
        let arrows = cx.entity().downgrade();
        let dialog = AlertDialog::new(
            "zenith-settings-sync-choose-step",
            Tone::Info,
            "Choose a sync gist",
            &self.focus_handle,
        )
        .icon(IconName::Github)
        .message(format!(
            "@{login} has more than one Zenith sync gist. Pick the one this Mac should use."
        ))
        .child(
            v_flex()
                .id("zenith-settings-sync-gists")
                .role(Role::RadioGroup)
                .aria_label("Sync gists")
                .pt(px(8.))
                .gap(px(8.))
                .on_key_down(move |event, window, cx| {
                    let next = match event.keystroke.key.as_str() {
                        _ if count == 0 => return,
                        "down" | "right" => (selected + 1) % count,
                        "up" | "left" => (selected + count - 1) % count,
                        _ => return,
                    };
                    if let Some(handle) = arrow_handles.get(next) {
                        handle.focus(window, cx);
                    }
                    arrows
                        .update(cx, |this, cx| {
                            this.choice = next;
                            cx.notify();
                        })
                        .ok();
                    cx.stop_propagation();
                })
                .children(radios),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-cancel".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-cancel", "Cancel")
                        .medium()
                        .tab_index(2)
                        .track_focus(&self.cancel_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-continue".into())
                .child(
                    ZButton::primary("zenith-settings-sync-continue", "Continue")
                        .medium()
                        .disabled(picked.is_none())
                        .aria_description(uses.unwrap_or_default())
                        .tab_index(3)
                        .track_focus(&self.continue_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(id) = &picked {
                                this.sync.update(cx, |sync, cx| sync.choose(id, cx));
                            }
                        })),
                ),
        );
        wrap(dialog, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_round_up_and_never_reach_zero() {
        for (secs, minutes) in [(900, 15), (899, 15), (841, 15), (840, 14), (61, 2), (60, 1)] {
            assert_eq!(minutes_left(Duration::from_secs(secs)), minutes, "{secs}");
        }
        assert_eq!(minutes_left(Duration::from_secs(1)), 1);
        assert_eq!(minutes_left(Duration::ZERO), 1);
        assert_eq!(
            code_message(15),
            "Enter this code at github.com/login/device within 15 minutes."
        );
        assert!(code_message(1).ends_with("within 1 minute."));
    }

    #[test]
    fn gist_label_names_the_gist_by_eight_characters() {
        let gist = |id: &str, updated_at: &str| GistSummary {
            id: id.to_owned(),
            updated_at: updated_at.to_owned(),
        };
        assert_eq!(
            gist_label(&gist("aa5a315d61ae9438b18d", "2026-12-15T10:00:00Z")),
            "Gist aa5a315d, updated 15 December 2026, 10:00 UTC"
        );
        // An offset is converted to UTC; a date that does not parse is shown as it came.
        assert_eq!(
            gist_label(&gist("cafe0001", "2026-12-05T10:00:00+02:00")),
            "Gist cafe0001, updated 5 December 2026, 08:00 UTC"
        );
        assert_eq!(
            gist_label(&gist("cafe0001", "last Tuesday")),
            "Gist cafe0001, updated last Tuesday"
        );
        assert_eq!(gist_label(&gist("cafe", "")), "Gist cafe");
    }

    #[test]
    fn the_code_is_spoken_letter_by_letter() {
        assert_eq!(spoken_code("WDJB-MJHT"), "W D J B dash M J H T");
        assert_eq!(spoken_code(""), "");
    }

    #[test]
    fn the_focused_buttons_carry_their_step_text() {
        assert_eq!(
            open_hint("WDJB-MJHT", 15),
            "Your code is W D J B dash M J H T. Enter this code at github.com/login/device \
             within 15 minutes. Opens github.com and copies the code."
        );
        assert_eq!(DENIED_HINT, "Sign-in was cancelled on GitHub.");
        assert_eq!(
            EXPIRED_HINT,
            "The code expired. Asks GitHub for a new code."
        );
    }

    #[test]
    fn a_failed_sign_in_says_what_to_do_next() {
        assert_eq!(
            failed_message(SignInFailure::Denied),
            "Sign-in was cancelled on GitHub. Close this, then choose Sign in with GitHub to start again."
        );
        assert_eq!(
            failed_message(SignInFailure::Expired),
            "The code expired before sign-in finished. Choose Try again for a new code."
        );
    }
}
