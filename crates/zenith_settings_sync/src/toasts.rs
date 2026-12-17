//! Toasts for the sync states that stop sync (plan UI-56 56.5e-2, decision O3).
//!
//! One toast at a time, shown once per distinct status: `Failed(*)` and every `NeedsYou` except
//! the ones the status icon already explains to a user who never signed in (`SignIn`,
//! `FinishSetup`, `Passphrase`). The same status again does not show it again, even after the user
//! closed it; a different status replaces it, and any status outside that set (`Synced`, `Ready`,
//! `RateLimited`, `Off`, a quiet `NeedsYou`) takes it away. `Syncing` changes nothing, so a failed
//! run that starts again keeps its toast. The title is the status text, a fixed string: nothing a
//! server said reaches it. `Failed` gets a "Try again" button, a `NeedsYou` toast gets
//! "Open Settings Sync" (56.6d).
//!
//! The file toast (56.6d) is a second toast with its own id: when a run ends, the files it left
//! alone or deleted are listed, and the toast shows only when that list has a line the one last
//! shown did not. A shorter or empty list resets the memory and takes nothing away (the rerun after a pull has no
//! deletes to report, and must not remove the toast that told of them). Texts name the file, a key
//! path or a backup folder, never a value, a passphrase, a token or file contents.
use gpui::{Action as _, App, AppContext as _, DismissEvent};
use ui::{Color, IconName, SharedString};
use workspace::notifications::{
    NotificationId, dismiss_app_notification, show_app_notification,
    simple_message_notification::MessageNotification,
};

use crate::{
    FileAction, GlobalSettingsSync, NeedsYou, Open, RunReport, Skip, Status, StatusChanged, SyncNow,
};

#[cfg(test)]
mod tests;

/// The id of the one sync toast.
pub(crate) struct SyncToast;

/// The id of the one file toast.
pub(crate) struct SyncFileToast;

/// Lines past this many are folded into "and N more".
const MAX_FILE_LINES: usize = 5;

/// What a status change does to the toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Show,
    Dismiss,
    Nothing,
}

/// A status that gets a toast.
fn toasts(status: &Status) -> bool {
    match status {
        Status::Failed(_) => true,
        Status::NeedsYou(need) => !matches!(
            need,
            NeedsYou::SignIn | NeedsYou::FinishSetup | NeedsYou::Passphrase
        ),
        _ => false,
    }
}

/// `last` is the status the toast was last shown for (`None`: no toast). Returns the new `last`
/// and what to do.
pub(crate) fn toast_step(last: Option<Status>, next: Status) -> (Option<Status>, Step) {
    if next == Status::Syncing {
        return (last, Step::Nothing);
    }
    if toasts(&next) {
        return if last == Some(next) {
            (last, Step::Nothing)
        } else {
            (Some(next), Step::Show)
        };
    }
    let step = if last.is_some() {
        Step::Dismiss
    } else {
        Step::Nothing
    };
    (None, step)
}

fn show(status: Status, cx: &mut App) {
    let Some(title) = status.tooltip() else {
        return;
    };
    let failed = matches!(status, Status::Failed(_));
    show_app_notification(NotificationId::unique::<SyncToast>(), cx, move |cx| {
        let title = title.clone();
        cx.new(|cx| {
            let (icon, color) = if failed {
                (IconName::XCircle, Color::Error)
            } else {
                (IconName::Warning, Color::Warning)
            };
            let toast = MessageNotification::zenith(title, None, icon, color, cx);
            let toast = if failed {
                toast
                    .primary_message("Try again")
                    .primary_on_click(|window, cx| {
                        window.dispatch_action(SyncNow.boxed_clone(), cx);
                        cx.emit(DismissEvent);
                    })
            } else {
                toast
                    .primary_message("Open Settings Sync")
                    .primary_on_click(|window, cx| {
                        window.dispatch_action(Open.boxed_clone(), cx);
                        cx.emit(DismissEvent);
                    })
            };
            toast.show_suppress_button(false)
        })
    });
}

/// What a finished run tells the user about single files: the ones left alone because of this
/// machine's copy, and the ones deleted because another machine removed them (with the backup
/// folder). Remote-side skips are not listed; the status already says sync needs attention.
pub(crate) fn file_toasts(report: &RunReport) -> Vec<String> {
    let mut lines = Vec::new();
    for plan in &report.plans {
        let path = &plan.path;
        match &plan.action {
            FileAction::Skipped(Skip::Local(error)) => {
                lines.push(format!("{path} was not synced: {error}"));
            }
            FileAction::Skipped(Skip::LocalHidden(key)) => lines.push(format!(
                "{path} was not synced: it holds a secret or machine-local value at {key}"
            )),
            FileAction::Skipped(Skip::LocalMigration) => lines.push(format!(
                "{path} was not synced: it cannot be read after the settings migration"
            )),
            FileAction::DeleteLocal if report.applied.done.contains(path) => {
                if let Some(dir) = &report.applied.backup_dir {
                    lines.push(format!(
                        "Deleted {path} (removed on another machine). Backup: {}",
                        dir.display()
                    ));
                }
            }
            _ => {}
        }
    }
    lines
}

/// The first line is the title; the message holds the next lines. At most `MAX_FILE_LINES` lines
/// show, then "and N more" for the N left out.
fn split_file_lines(lines: &[String]) -> Option<(String, Option<String>)> {
    let (title, rest) = lines.split_first()?;
    let mut shown: Vec<String> = rest
        .iter()
        .take(MAX_FILE_LINES.saturating_sub(1))
        .cloned()
        .collect();
    let hidden = lines.len().saturating_sub(MAX_FILE_LINES);
    if hidden > 0 {
        shown.push(format!("and {hidden} more"));
    }
    let message = (!shown.is_empty()).then(|| shown.join("\n"));
    Some((title.clone(), message))
}

/// The toast is replaced only for a line the last list did not have. A list that only lost lines
/// (the rerun after a pull has no deletes to report) or came out empty keeps what is on screen.
fn has_new_line(last: &[String], next: &[String]) -> bool {
    next.iter().any(|line| !last.contains(line))
}

fn show_files(lines: &[String], cx: &mut App) {
    let Some((title, message)) = split_file_lines(lines) else {
        return;
    };
    let title = SharedString::from(title);
    let message = message.map(SharedString::from);
    show_app_notification(NotificationId::unique::<SyncFileToast>(), cx, move |cx| {
        let (title, message) = (title.clone(), message.clone());
        cx.new(|cx| {
            MessageNotification::zenith(title, message, IconName::Warning, Color::Warning, cx)
                .show_suppress_button(false)
        })
    });
}

/// Watches the session and shows or removes the toast. Needs `GlobalSettingsSync`. It listens to
/// `StatusChanged`, not to `notify`: a status that is replaced in the same update (a pull ends
/// `Synced` and its rerun starts `Syncing`) must still reach `toast_step`.
pub(crate) fn init(cx: &mut App) {
    let Some(sync) = cx
        .try_global::<GlobalSettingsSync>()
        .map(|global| global.0.clone())
    else {
        return;
    };
    let mut last = None;
    let mut last_files: Vec<String> = Vec::new();
    cx.subscribe(&sync, move |sync, event: &StatusChanged, cx| {
        let status = event.0;
        if status != Status::Syncing {
            let lines = sync
                .read(cx)
                .last_run()
                .map(file_toasts)
                .unwrap_or_default();
            if has_new_line(&last_files, &lines) {
                show_files(&lines, cx);
            }
            last_files = lines;
        }
        let (next, step) = toast_step(last, status);
        last = next;
        match step {
            Step::Show => show(status, cx),
            Step::Dismiss => dismiss_app_notification(&NotificationId::unique::<SyncToast>(), cx),
            Step::Nothing => {}
        }
    })
    .detach();
}
