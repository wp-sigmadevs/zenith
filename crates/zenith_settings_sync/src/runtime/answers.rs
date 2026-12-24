//! What the user can answer after a run (plan UI-56 56.6e-2): conflicts, executable-class
//! changes and a refused rollback. An answer only records; the next run (`sync_now`) uses it, and
//! only while it still fits (see `RunAnswers`). Answers live in memory and are dropped by
//! `stop_triggers` (switch off, sign out, reload), so a restart asks again.
use crate::{
    classify::ExecChange,
    engine::{AnswerOutcome, FileAction, Resolution, Rollback, Sides, answer_outcome},
    files::check_path,
    run::{ConflictId, CopyId},
    runtime::SettingsSync,
    shrink::Shrink,
};

/// What the last run refused as a rollback, read together (see `SettingsSync::rollback_held`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackHeld<'a> {
    pub rollback: Rollback,
    /// Names the copy of the gist that was refused.
    pub copy: CopyId,
    /// When that copy was saved, printable ASCII only.
    pub saved_at: Option<&'a str>,
    /// The settings or keymap paths `Keep this Mac's copy` would get wrong: this Mac's file would
    /// shrink the copy it last synced (or the older copy, with no base), or it is missing,
    /// unreadable or refused by the push checks, or the older copy's own text fails the strip
    /// checks, so the older copy's text would stay in place (unless that text equals the base).
    /// Keep is refused while any is listed.
    pub keep_blocked: &'a [String],
}

/// A conflict the last run left open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConflict {
    pub path: String,
    /// The conflicting key paths when `mergeable`; otherwise Keep local or Use remote only.
    pub keys: Vec<String>,
    pub mergeable: bool,
    /// Names the texts the user sees; `resolve_conflicts` takes it back.
    pub id: ConflictId,
    /// Which sides hold the file: with one side missing, the answer that picks it settles the
    /// conflict without copying anything (see [`PendingConflict::outcome`]).
    pub sides: Sides,
    /// Set when the local file would shrink the remote one; `held` says the run stopped a push
    /// for it (Keep local then uploads anyway, Use remote backs up and pulls).
    pub shrink: Option<Shrink>,
}

impl PendingConflict {
    /// What `resolution` does to the files, for the dialog's wording; `None` for a merge or a
    /// path the sync does not handle.
    pub fn outcome(&self, resolution: &Resolution) -> Option<AnswerOutcome> {
        let kind = check_path(&self.path).ok()?;
        answer_outcome(kind, self.sides, resolution)
    }
}

impl SettingsSync {
    /// Answers apply to a session that is on and loaded; after a switch-off or a sign-out the
    /// last run's report is stale.
    fn answerable(&self) -> bool {
        self.enabled && self.session.state.is_some()
    }

    /// The conflicts the last run left open, in path order.
    pub fn pending_conflicts(&self) -> Vec<PendingConflict> {
        let Some(run) = self.last_run().filter(|_| self.answerable()) else {
            return Vec::new();
        };
        run.plans
            .iter()
            .filter(|plan| run.conflict_ids.contains_key(&plan.path))
            .filter_map(|plan| match &plan.action {
                FileAction::Conflict {
                    keys,
                    mergeable,
                    shrink,
                } => {
                    let open = run.conflict_ids.get(&plan.path)?;
                    Some(PendingConflict {
                        path: plan.path.clone(),
                        keys: keys.clone(),
                        mergeable: *mergeable,
                        id: open.id.clone(),
                        sides: open.sides,
                        shrink: shrink.clone(),
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// Records the user's choice per file, bound to the conflict the dialog showed (`id` from
    /// `pending_conflicts`). An answer whose id is not the open conflict's id now, or whose path
    /// is not an open conflict, is ignored, and so is a `Merge` answer for a conflict that is not
    /// mergeable. Returns how many answers were recorded; fewer than
    /// were sent means the dialog is stale. Starts nothing: the caller runs `sync_now` once.
    pub fn resolve_conflicts(&mut self, answers: Vec<(String, ConflictId, Resolution)>) -> usize {
        if !self.answerable() {
            return 0;
        }
        let Some(run) = self.last_run.as_ref() else {
            return 0;
        };
        let mut recorded = 0;
        for (path, id, resolution) in answers {
            // A merge answer needs a mergeable conflict: for a held push it would upload anyway.
            let mergeable = run.plans.iter().any(|plan| {
                plan.path == path
                    && matches!(
                        plan.action,
                        FileAction::Conflict {
                            mergeable: true,
                            ..
                        }
                    )
            });
            if matches!(resolution, Resolution::Merge(_)) && !mergeable {
                continue;
            }
            if run
                .conflict_ids
                .get(&path)
                .is_some_and(|open| open.id == id)
            {
                self.answers.resolutions.insert(path, (id, resolution));
                recorded += 1;
            }
        }
        recorded
    }

    /// The executable-class changes the last run held back: (file path, change).
    pub fn pending_exec(&self) -> Vec<(String, ExecChange)> {
        let Some(run) = self.last_run().filter(|_| self.answerable()) else {
            return Vec::new();
        };
        run.plans
            .iter()
            .filter_map(|plan| match &plan.action {
                FileAction::NeedsExecConfirm { changes, .. } => Some(
                    changes
                        .iter()
                        .map(|change| (plan.path.clone(), change.clone())),
                ),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// Approves `shown` (what the dialog got from `pending_exec`), but only the part that
    /// `pending_exec` still holds: a change that came in since, or one that went, is not approved.
    /// Approvals of other files stay; those of a file in `shown` are replaced. Returns how many of
    /// `shown` were recorded; fewer than were sent means the dialog is stale. Starts nothing.
    pub fn approve_exec(&mut self, shown: &[(String, ExecChange)]) -> usize {
        let now = self.pending_exec();
        let mut valid: Vec<(String, ExecChange)> = Vec::new();
        for change in shown.iter().filter(|change| now.contains(change)) {
            if !valid.contains(change) {
                valid.push(change.clone());
            }
        }
        self.answers
            .exec_approved
            .retain(|(path, _)| !valid.iter().any(|(shown, _)| shown == path));
        self.answers.exec_approved.extend(valid.iter().cloned());
        valid.len()
    }

    /// `Not now` on an exec confirm: forgets the file's recorded choice and approvals, so the file
    /// is a conflict again (and can be answered again) at the next run. Does nothing for a file the
    /// last run does not hold back: a newer answer of that file stays.
    pub fn decline_exec(&mut self, path: &str) {
        if !self.pending_exec().iter().any(|(file, _)| file == path) {
            return;
        }
        self.answers.resolutions.remove(path);
        self.answers.exec_approved.retain(|(file, _)| file != path);
    }

    #[cfg(test)]
    pub(crate) fn answers(&self) -> &crate::run::RunAnswers {
        &self.answers
    }

    /// The rollback the last run refused, read once: the generations, the copy of the gist it was
    /// and when that copy was saved. The dialog takes all three from here so they are of one run.
    pub fn rollback_held(&self) -> Option<RollbackHeld<'_>> {
        let (rollback, copy, saved_at, keep_blocked) =
            self.rollback.as_ref().filter(|_| self.answerable())?;
        Some(RollbackHeld {
            rollback: *rollback,
            copy: copy.clone(),
            saved_at: saved_at.as_deref(),
            keep_blocked,
        })
    }

    /// The rollback the last run refused: the remote generation and the highest one seen.
    pub fn rollback(&self) -> Option<Rollback> {
        self.rollback_held().map(|held| held.rollback)
    }

    /// When the remote copy of the refused rollback was saved, as printable ASCII (the decrypted
    /// `written_at`); `None` when there is no rollback or the date was not printable.
    pub fn rollback_saved_at(&self) -> Option<&str> {
        self.rollback_held()?.saved_at
    }

    /// The login this Mac is linked to while it is signed in: sync is on, the sync key is loaded
    /// (it is set only after the account check, and sign-out and a rejected token clear it) and
    /// the state names the account. Unlike `login`, it stays set while a run holds the GitHub
    /// client, so a view of the link need not flicker during a sync.
    pub fn signed_in_login(&self) -> Option<&str> {
        if !self.answerable() || self.session.key.is_none() {
            return None;
        }
        self.session.state.as_ref()?.login.as_deref()
    }

    /// Whether this Mac is linked and signed in (`signed_in_login` is set).
    pub fn linked(&self) -> bool {
        self.signed_in_login().is_some()
    }

    /// This Mac synced with an account before, whether or not it is signed in now: a sign-out
    /// finished in this run and nothing has connected since, or the state file names a gist this
    /// Mac was linked to (the state stays after a sign-out and an app restart; a first-time user
    /// has neither). The signed-out dialog shows "sync paused" only then.
    pub fn had_account(&self) -> bool {
        self.signed_out
            || self
                .session
                .state
                .as_ref()
                .is_some_and(|state| state.gist_id.is_some() || state.sync_id.is_some())
    }

    /// The gist this Mac is linked to; `github::gist_page` makes the `Open gist` link from it.
    pub fn gist_id(&self) -> Option<&str> {
        let state = self.session.state.as_ref().filter(|_| self.answerable())?;
        state.gist_id.as_deref()
    }

    /// `Use it anyway` for `shown` and `copy` (what `rollback_held` gave the dialog): recorded only
    /// while the last run still refused exactly that, the same copy of the gist included. The
    /// next run republishes the older copy one generation above the highest seen; a remote or a
    /// highest-seen that differs, or another copy of the gist, asks again. Returns whether it was
    /// recorded (false: the dialog is stale). Starts nothing.
    pub fn accept_rollback_copy(&mut self, shown: Rollback, copy: &CopyId) -> bool {
        let fresh = self
            .rollback_held()
            .is_some_and(|held| held.rollback == shown && held.copy == *copy);
        if fresh {
            self.answers.accept_rollback = Some(shown);
            self.answers.accept_copy = Some(copy.clone());
            self.answers.keep_local = false;
        }
        fresh
    }

    /// `Keep this Mac's copy` for `shown` and `copy`, bound exactly like `accept_rollback_copy`,
    /// and refused while `keep_blocked` lists a path. The next run republishes this Mac's files one
    /// generation above the highest seen and writes no local file. Returns whether it was
    /// recorded; a refused call changes nothing. Starts nothing.
    pub fn keep_local_copy(&mut self, shown: Rollback, copy: &CopyId) -> bool {
        let fresh = self.rollback_held().is_some_and(|held| {
            held.rollback == shown && held.copy == *copy && held.keep_blocked.is_empty()
        });
        if fresh {
            self.answers.accept_rollback = Some(shown);
            self.answers.accept_copy = Some(copy.clone());
            self.answers.keep_local = true;
        }
        fresh
    }

    /// Test shorthand: accepts the copy the session holds now, if its generations are `shown`.
    #[cfg(test)]
    pub(crate) fn accept_rollback(&mut self, shown: Rollback) -> bool {
        let copy = self.rollback_held().map(|held| held.copy);
        copy.is_some_and(|copy| self.accept_rollback_copy(shown, &copy))
    }
}

#[cfg(test)]
mod tests;
