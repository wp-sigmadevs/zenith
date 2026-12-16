//! Toasts for the sync states that stop sync (plan UI-56 56.5e-2, decision O3).
//!
//! One toast at a time, shown once per distinct status: `Failed(*)` and every `NeedsYou` except
//! the ones the status icon already explains to a user who never signed in (`SignIn`,
//! `FinishSetup`, `Passphrase`). The same status again does not show it again, even after the user
//! closed it; a different status replaces it, and any status outside that set (`Synced`, `Ready`,
//! `RateLimited`, `Off`, a quiet `NeedsYou`) takes it away. `Syncing` changes nothing, so a failed
//! run that starts again keeps its toast. The title is the status text, a fixed string: nothing a
//! server said reaches it. Only `Failed` gets a "Try again" button; per-file toasts wait for 56.6.
use gpui::{Action as _, App, AppContext as _, DismissEvent};
use ui::{Color, IconName};
use workspace::notifications::{
    NotificationId, dismiss_app_notification, show_app_notification,
    simple_message_notification::MessageNotification,
};

use crate::{GlobalSettingsSync, NeedsYou, Status, StatusChanged, SyncNow};

#[cfg(test)]
mod tests;

/// The id of the one sync toast.
pub(crate) struct SyncToast;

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
            };
            toast.show_suppress_button(false)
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
    cx.subscribe(&sync, move |_, event: &StatusChanged, cx| {
        let status = event.0;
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
