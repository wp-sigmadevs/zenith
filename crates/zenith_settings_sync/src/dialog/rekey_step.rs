//! Changing the sync passphrase from the dialog (plan UI-56, rekey, 56.6e-6b): the `Change
//! passphrase...` button of the signed-in view, the texts of the form (the Create step's fields
//! and rules, see `steps`), the `Rekeyed` step and the notices that say how a rekey ended when its
//! step was closed. The session does the work (`open_rekey`, `change_passphrase`); nothing here
//! decides what the change does, and no text claims more than the session knows.
use gpui::{AnyElement, App, Context, DismissEvent};
use ui::prelude::*;
use workspace::notifications::{
    NotificationId, dismiss_app_notification, show_app_notification,
    simple_message_notification::MessageNotification,
};
use zenith_ui::{AlertDialog, Tone, ZButton};

use super::{SettingsSyncModal, wrap};
use crate::Status;

pub(super) const REKEY_TITLE: &str = "Change your sync passphrase";
pub(super) const REKEY_BODY: &str = "Your synced settings are encrypted again with the new \
    passphrase. Each of your other Macs asks for it at its next sync. It needs at least 12 \
    characters.";
pub(super) const REKEY_PRIMARY: &str = "Change passphrase";
pub(super) const REKEY_OK_HINT: &str = "Encrypts your synced settings with this passphrase";
pub(super) const REKEY_WORKING: &str = "Changing the passphrase...";
pub(super) const REKEY_WAIT_HINT: &str = "Changing the passphrase; available when it ends";
pub(super) const REKEY_CANCEL_HINT: &str = "Closes this dialog without changing the passphrase";
pub(super) const REKEY_CANCEL_WAITING_HINT: &str = "Closes this dialog; if the new copy is already being saved, the change finishes in the background; otherwise nothing changes";
/// The primary of the form while the session cannot change the passphrase (a sync runs, or the
/// status needs the user); the sync-running case uses `CHANGE_SYNCING_HINT`.
pub(super) const REKEY_NOT_READY_HINT: &str = "Available when sync is ready";

/// Said on the form and on the done step, in the dialog's message. Sign-in is GitHub's OAuth device
/// flow, so access is revoked by removing the app at `github::REVOKE_URL`; the passphrase change
/// itself signs no Mac out.
pub(super) const CAVEAT: &str = "Older copies stay in the gist's history on GitHub and still open \
    with the old passphrase. To remove them, delete the gist on github.com, then choose Set up \
    again. Changing the passphrase signs no Mac out. If a Mac, or the GitHub sign-in Zenith saved \
    on it, may be in the wrong hands, revoke Zenith's access by removing Zenith at \
    github.com/settings/applications. Each Mac then asks you to sign in again.";

pub(super) const REKEYED_TITLE: &str = "Sync passphrase changed";
pub(super) const REKEYED_BODY: &str =
    "Enter the new passphrase on each of your other Macs when they ask for it.";
pub(super) const REKEYED_DONE: &str = "zenith-settings-sync-rekeyed-done";

pub(super) const CHANGE_ID: &str = "zenith-settings-sync-change-passphrase";
pub(super) const CHANGE_LABEL: &str = "Change passphrase...";
pub(super) const CHANGE_HINT: &str = "Opens a form to choose a new sync passphrase";
pub(super) const CHANGE_SYNCING_HINT: &str = "Available when the sync ends";
pub(super) const CHANGE_RUNNING_HINT: &str = "Available when the passphrase change ends";

pub(super) const REKEY_CONTINUES: &str = "Changing the sync passphrase continues in the background";
pub(super) const REKEY_FINISHING_HINT: &str = "The passphrase change is finishing";
/// What a dialog shows under the status after a change that may or may not be in effect.
pub(super) const UNCLEAR: &str =
    "Passphrase change unclear: if asked for a passphrase, try the new one first.";
pub(super) const CHANGED_NOTE: &str =
    "Sync passphrase changed. Enter it on your other Macs when they ask.";
pub(super) const REFUSED_NOTE: &str =
    "Passphrase not changed. The synced copy changed. Choose Sync now, then try again.";
pub(super) const NOT_CHANGED_NOTE: &str = "Passphrase not changed.";
/// A later sync found the copy an unclear change wrote, which this Mac's old key cannot open.
pub(super) const CHANGED_HERE_NOTE: &str =
    "Sync passphrase changed. Enter the new passphrase on this Mac and your other Macs.";
/// A later sync showed that an unclear change never reached GitHub.
pub(super) const NOT_LANDED_NOTE: &str =
    "Passphrase not changed. Choose Change passphrase in Settings Sync to try again.";

/// What Cancel says on the rekey form.
pub(super) fn rekey_cancel_hint(waiting: bool) -> &'static str {
    if waiting {
        REKEY_CANCEL_WAITING_HINT
    } else {
        REKEY_CANCEL_HINT
    }
}

/// `Change passphrase...` shows while this Mac is linked and the status is Ready, Synced or
/// Syncing (the session itself allows a change only from the first two).
pub(super) fn can_change_passphrase(status: &Status, linked: bool) -> bool {
    linked && matches!(status, Status::Ready | Status::Synced(_) | Status::Syncing)
}

/// How a rekey whose step was closed ended; each has its own notice id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RekeyNote {
    Changed,
    Refused,
    Unclear,
    /// The change stopped before it was saved (GitHub refused or answered badly).
    NotChanged,
    /// A later sync opened the gist with the old key and found the copy the unclear change would
    /// have written is not there.
    NotLanded,
    /// The change landed and this Mac still holds the old key.
    ChangedHere,
}

pub(crate) struct RekeyChangedNote;
pub(crate) struct RekeyRefusedNote;
pub(crate) struct RekeyUnclearNote;
pub(crate) struct RekeyNotChangedNote;

/// Says how a rekey ended once its step is closed (the dialog is not there to say it).
pub(crate) fn rekey_note(note: RekeyNote, cx: &mut App) {
    match note {
        RekeyNote::Changed => {
            notice::<RekeyChangedNote>(CHANGED_NOTE, IconName::Info, Color::Muted, cx)
        }
        RekeyNote::Refused => {
            notice::<RekeyRefusedNote>(REFUSED_NOTE, IconName::Info, Color::Muted, cx)
        }
        RekeyNote::Unclear => {
            notice::<RekeyUnclearNote>(UNCLEAR, IconName::Warning, Color::Warning, cx)
        }
        RekeyNote::ChangedHere => {
            notice::<RekeyChangedNote>(CHANGED_HERE_NOTE, IconName::Info, Color::Muted, cx)
        }
        RekeyNote::NotLanded => {
            notice::<RekeyNotChangedNote>(NOT_LANDED_NOTE, IconName::Info, Color::Muted, cx)
        }
        RekeyNote::NotChanged => {
            notice::<RekeyNotChangedNote>(NOT_CHANGED_NOTE, IconName::Info, Color::Muted, cx)
        }
    }
}

/// Takes the notices of an older change away: a new change, a sign-out or a set up again makes
/// them stale. (Tests that share a process also use it: the list is process-wide.)
pub(crate) fn dismiss_rekey_notes(cx: &mut App) {
    dismiss_unclear_note(cx);
    dismiss_app_notification(&NotificationId::unique::<RekeyChangedNote>(), cx);
    dismiss_app_notification(&NotificationId::unique::<RekeyRefusedNote>(), cx);
    dismiss_app_notification(&NotificationId::unique::<RekeyNotChangedNote>(), cx);
}

/// The unclear notice goes with the flag it tells about (`rekey_unclear`).
pub(crate) fn dismiss_unclear_note(cx: &mut App) {
    dismiss_app_notification(&NotificationId::unique::<RekeyUnclearNote>(), cx);
}

fn notice<Id: 'static>(text: &'static str, icon: IconName, color: Color, cx: &mut App) {
    show_app_notification(NotificationId::unique::<Id>(), cx, move |cx| {
        cx.new(|cx| {
            MessageNotification::zenith(text, None, icon, color, cx).show_suppress_button(false)
        })
    });
}

impl SettingsSyncModal {
    /// Whether the button can be pressed: no sync and no passphrase change runs.
    pub(super) fn change_passphrase_enabled(&self, status: &Status, cx: &App) -> bool {
        *status != Status::Syncing && !self.sync.read(cx).rekey_running()
    }

    /// Why the rekey form cannot send a passphrase now: the session changes it only from Ready or
    /// Synced. `None` when it can.
    pub(super) fn rekey_blocked(&self, cx: &App) -> Option<&'static str> {
        match self.sync.read(cx).status() {
            Status::Ready | Status::Synced(_) => None,
            Status::Syncing => Some(CHANGE_SYNCING_HINT),
            _ => Some(REKEY_NOT_READY_HINT),
        }
    }

    /// The `Change passphrase...` button, or nothing when the view has no place for it.
    pub(super) fn change_passphrase_button(
        &self,
        status: &Status,
        tab_index: isize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !can_change_passphrase(status, self.sync.read(cx).linked()) {
            return None;
        }
        let hint = if *status == Status::Syncing {
            CHANGE_SYNCING_HINT
        } else if self.sync.read(cx).rekey_running() {
            CHANGE_RUNNING_HINT
        } else {
            CHANGE_HINT
        };
        let enabled = self.change_passphrase_enabled(status, cx);
        Some(
            div()
                .debug_selector(|| CHANGE_ID.into())
                .child(
                    ZButton::secondary(CHANGE_ID, CHANGE_LABEL)
                        .medium()
                        .disabled(!enabled)
                        .aria_description(hint)
                        .tab_index(tab_index)
                        .track_focus(&self.change_passphrase_focus)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sync.update(cx, |sync, cx| sync.open_rekey(cx))
                        })),
                )
                .into_any_element(),
        )
    }

    /// The passphrase was changed: what to do next, the caveat, and `Done`.
    pub(super) fn rekeyed_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let dialog = AlertDialog::new(
            "zenith-settings-sync-rekeyed",
            Tone::Info,
            REKEYED_TITLE,
            &self.focus_handle,
        )
        .icon(IconName::Lock)
        .message(format!("{REKEYED_BODY}\n\n{CAVEAT}"))
        .footer(
            div().debug_selector(|| REKEYED_DONE.into()).child(
                ZButton::primary(REKEYED_DONE, "Done")
                    .medium()
                    .aria_description("Closes this dialog")
                    .tab_index(1)
                    .track_focus(&self.close_focus)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
            ),
        );
        wrap(dialog, cx)
    }
}
