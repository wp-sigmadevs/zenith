//! Changing the passphrase from the session (plan UI-56 56.6e-6a): `open_rekey` shows the step,
//! `change_passphrase` runs `rekey_steps` in the one task slot and `rekey_finished` settles it.
//! The passphrase is only ever a `Zeroizing` moved into the task. A closed step never reopens.
use std::sync::{Arc, Mutex, atomic::AtomicBool};

use gpui::Context;
use zeroize::Zeroizing;

use crate::{
    SALT_LEN, check_new_passphrase,
    dialog::RekeyNote,
    github::{GithubClient, TokenFingerprint},
    rekey::{RekeyEnd, rekey_run},
    runtime::{Op, SettingsSync},
    setup::{Setup, SetupError, StepStop},
    status::Status,
};

#[cfg(test)]
mod tests;

impl SettingsSync {
    /// A rekey task is running (the dialog waits for it).
    pub(crate) fn rekey_running(&self) -> bool {
        self.busy == Some(Op::Rekey)
    }

    /// The last passphrase change may be in effect although the new key is not saved here: the
    /// dialog says to try the new passphrase first.
    pub(crate) fn rekey_unclear(&self) -> bool {
        self.rekey_unclear
    }

    /// The salt an unclear change is compared by (tests read it; nothing secret).
    #[cfg(test)]
    pub(crate) fn rekey_salt(&self) -> Option<[u8; SALT_LEN]> {
        self.rekey_salt
    }

    /// A rekey may start or its step may open: sync is on, nothing else runs, the session is ready
    /// and the status says nothing needs the user.
    fn rekey_allowed(&self) -> bool {
        self.setup_allowed()
            && self.is_ready()
            && matches!(self.status, Status::Ready | Status::Synced(_))
    }

    /// Opens the Change passphrase step. Only while `rekey_allowed` and no other step is open.
    /// No request.
    pub fn open_rekey(&mut self, cx: &mut Context<Self>) {
        if !self.rekey_allowed() || self.setup != Setup::None {
            return;
        }
        let Some(login) = self.login().map(str::to_owned) else {
            return;
        };
        self.show_setup(Setup::Rekey { login, error: None }, cx);
    }

    /// Re-seals the gist under a key from `passphrase` (see `rekey_steps`). Only from the `Rekey`
    /// step and under the `open_rekey` rules. A passphrase under 12 characters is refused at once
    /// (`Rekey { error: TooShort }`, no request). The state and the key are taken from the session
    /// now, not when the step opened: a run may have ended in between, and an older
    /// `generation_seen` would publish an older copy as the newest.
    pub fn change_passphrase(&mut self, passphrase: Zeroizing<String>, cx: &mut Context<Self>) {
        if !self.rekey_allowed() {
            return;
        }
        let Setup::Rekey { login, .. } = &self.setup else {
            return;
        };
        let login = login.clone();
        if check_new_passphrase(&passphrase).is_err() {
            let error = Some(SetupError::TooShort);
            self.show_setup(Setup::Rekey { login, error }, cx);
            return;
        }
        let (Some(client), Some(state), Some(key)) = (
            self.session.client.as_ref().map(GithubClient::duplicate),
            self.session.state.clone(),
            self.session.key.clone(),
        ) else {
            return;
        };
        self.show_setup(Setup::Rekey { login, error: None }, cx);
        // What an older change said is stale now.
        crate::dialog::dismiss_rekey_notes(cx);
        self.busy = Some(Op::Rekey);
        let writing = Arc::new(AtomicBool::new(false));
        self.setup_writing = Some(writing.clone());
        let deps = self.deps.clone();
        let fingerprint = client.token.fingerprint();
        let new_salt = Arc::<Mutex<Option<[u8; SALT_LEN]>>>::default();
        self.task = Some(cx.spawn(async move |this, cx| {
            let end = rekey_run(
                &deps, &client, &state, &key, passphrase, &writing, &new_salt, cx,
            )
            .await;
            let salt = new_salt.lock().ok().and_then(|slot| *slot);
            this.update(cx, |this, cx| {
                this.rekey_finished(end, fingerprint, salt, cx)
            })
            .ok();
        }));
    }

    /// Settles a rekey. The step is shown again only while it is still open (`Rekey`): a step the
    /// user closed meanwhile stays closed.
    ///
    /// - `Done`: the session takes the new state and key; `Rekeyed` shows if the step is open.
    /// - `KeyNotSaved`: the gist may already hold the new key's copy, so the in-memory key is
    ///   dropped (the next load reads whichever key the Keychain holds, or asks for the passphrase)
    ///   and the Keychain is left alone. The step is closed and the failure is the status: this
    ///   never shows `Rekeyed`, because the change may or may not be in effect.
    /// - `Refused`: nothing was written; `Changed` shows if the step is open.
    /// - `Stopped`: a rejected token goes to `token_rejected`, any other stop is the status.
    pub(super) fn rekey_finished(
        &mut self,
        end: RekeyEnd,
        fingerprint: TokenFingerprint,
        new_salt: Option<[u8; SALT_LEN]>,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        self.setup_writing = None;
        crate::dialog::dismiss_setup_continues(cx);
        // The session was reset while the task wrote (sync off, then on): there is no client for
        // `token_rejected` to match and nothing to swap into, so what the task saved is loaded.
        if self.session.client.is_none() {
            if matches!(end, RekeyEnd::KeyNotSaved(_)) {
                // The new passphrase may be in effect although this result is dropped.
                self.rekey_unclear = true;
                self.rekey_salt = new_salt;
                crate::dialog::rekey_note(RekeyNote::Unclear, cx);
            }
            self.clear_setup(cx);
            self.reload_after_reset(cx);
            return;
        }
        let open = matches!(self.setup, Setup::Rekey { .. });
        // A step the user closed meanwhile cannot say how it ended: a notice does.
        let closed_note = |note, cx: &mut Context<Self>| {
            if !open {
                crate::dialog::rekey_note(note, cx);
            }
        };
        match end {
            RekeyEnd::Done(state, key, warning) => {
                self.session.state = Some(state);
                self.session.key = Some(key);
                // This passphrase works: an older unclear change is settled.
                self.clear_rekey_unclear(cx);
                if open {
                    self.show_setup(Setup::Rekeyed, cx);
                }
                closed_note(RekeyNote::Changed, cx);
                if let Some(warning) = warning {
                    self.finish(warning, cx);
                }
            }
            RekeyEnd::KeyNotSaved(status) => {
                self.session.key = None;
                // Before the status: whoever hears the status change reads the flag.
                self.rekey_unclear = true;
                self.rekey_salt = new_salt;
                self.clear_setup(cx);
                self.finish(status, cx);
                closed_note(RekeyNote::Unclear, cx);
            }
            RekeyEnd::Refused => {
                closed_note(RekeyNote::Refused, cx);
                if let Setup::Rekey { login, .. } = &self.setup {
                    let login = login.clone();
                    let error = Some(SetupError::Changed);
                    self.show_setup(Setup::Rekey { login, error }, cx);
                }
            }
            RekeyEnd::Stopped(StepStop::Rejected) => {
                crate::dialog::rekey_note(RekeyNote::NotChanged, cx);
                self.clear_setup(cx);
                self.token_rejected(fingerprint, cx);
                return;
            }
            RekeyEnd::Stopped(StepStop::Status(status)) => {
                // Open or closed, the step ends with the status: say nothing changed.
                crate::dialog::rekey_note(RekeyNote::NotChanged, cx);
                self.clear_setup(cx);
                self.finish(status, cx);
            }
        }
        self.start_queued(cx);
    }
}
