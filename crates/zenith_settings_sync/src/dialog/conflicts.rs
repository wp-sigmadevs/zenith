//! The conflict queue of the Settings Sync dialog (plan UI-56 56.6e-3): one step for each file the
//! last run could not decide, in the order `pending_conflicts` gives. The queue is built when the
//! status turns into `NeedsYou(Conflict)` (the dialog opening on it counts), bound to the ids it
//! showed, and sent in ONE `resolve_conflicts` call after the last file; the dialog then calls
//! `sync_now` (an answer never starts a run). Nothing is sent before that: closing the dialog
//! drops the answers.
//!
//! Enter answers `Keep local` (the focus lands on it for each file, and a root handler covers
//! focus that sits elsewhere); for a file that carries a shrink (the synced copy would lose
//! settings) Enter is `Not now` instead, which skips the file, and focus lands on that; Esc skips
//! the file (a skipped file asks again at the next run); all
//! files skipped closes the dialog. The text of the files is never drawn: only the path and the
//! conflicting key paths, and the queue has no `Debug`.
use gpui::{AnyElement, ClickEvent, Context, DismissEvent, ElementId, FocusHandle, Role, Window};
use ui::{ToggleState, prelude::*};
use zenith_ui::{AlertDialog, InlineMessage, Tone, ZButton, ZCheckbox, ZRadio, tokens};

use super::{SYNCING_HINT, SettingsSyncModal, paragraph};
use crate::{
    AnswerOutcome, ConflictId, FileKind, NeedsYou, PendingConflict, Resolution, Side, Sides,
    Status, check_path,
};

/// Said under a file whose `Use remote` can drop local secrets (only `settings.json` holds
/// secrets, and only a file that cannot be merged key by key asks about them).
const USE_REMOTE_SECRETS: &str = "Can remove API keys and tokens that only this Mac \
    has in this file. A backup of your copy is made first.";
const UNMERGEABLE: &str = "This file cannot be merged key by key: keep this Mac's copy or use \
    the remote copy.";
const KEEP_LOCAL_HINT: &str = "Keeps this Mac's copy and uploads it";
const KEEP_LOCAL_DELETES_HINT: &str = "Deletes the remote copy; your other machines then delete \
    theirs at their next sync, each backing up its own copy first. This Mac keeps no copy of the \
    remote file.";
const KEEP_LOCAL_LEAVES_HINT: &str =
    "Leaves this Mac without the file and does not download the remote copy";
const USE_REMOTE_DOWNLOADS_HINT: &str = "Downloads the remote copy to this Mac";
const USE_REMOTE_DELETES_HINT: &str = "Deletes this Mac's copy after making a backup of it";
const USE_REMOTE_LEAVES_HINT: &str = "Leaves this Mac's copy as it is and does not upload it";
/// Under a settings or keymap file that is gone on this Mac (neither file is ever deleted).
const NOTE_LOCAL_GONE: &str =
    "Keep local keeps it deleted on this Mac. Use remote downloads the remote copy.";
/// Under a settings or keymap file that is gone from the remote copy.
const NOTE_REMOTE_GONE: &str = "Keep local uploads this Mac's copy. Use remote leaves it on \
    this Mac without uploading it.";
/// Under a snippet or theme that is gone on this Mac: Keep local deletes the remote copy.
const WARN_LOCAL_GONE: &str = "Keep local deletes the remote copy too, and your other machines \
    delete theirs at their next sync (each makes a backup first). Use remote puts the remote \
    copy back on this Mac.";
/// Under a snippet or theme that is gone from the remote copy: Use remote deletes this Mac's.
const WARN_REMOTE_GONE: &str = "Use remote deletes this Mac's copy after making a backup of it. \
    Keep local uploads it again.";
/// Added to the checkbox text when a later file would be stopped at.
const SAME_EXCEPT: &str = ", except where this would delete a file or remove API keys";
/// The same, when a later file would also shrink the synced copy (such a file is always shown on
/// its own and answered there).
const SAME_EXCEPT_SHRINK: &str = ", except where this would delete a file, remove API keys or \
    upload a file that lost settings or keybindings";
/// Under a file the run did not upload because it would shrink the remote copy.
const NOTE_HELD: &str = "Nothing was uploaded. Not now leaves both copies as they are and sync \
    asks again at the next run.";
/// Under a settings or keymap file that is gone on this Mac, and a held upload: a file that comes
/// back small is held again.
const NOTE_RECREATED: &str = "If Zenith creates the file again, sync asks before uploading it.";
const KEEP_LOCAL_SHRINK_HINT: &str = "Uploads this Mac's copy and replaces the remote copy; your \
    other machines then get it at their next sync";
const NOT_NOW_HINT: &str = "Leaves both copies as they are; sync asks again at the next run";
const USE_REMOTE_HINT: &str =
    "Replaces this Mac's copy with the remote copy; a backup of yours is made first";
const MERGE_HINT: &str = "Choose this Mac's value or the remote value for each key";
const BACK_HINT: &str = "Back to the three choices for this file";
const APPLY_HINT: &str = "Merges this file with your choices, key by key";

/// The queue and the state of the file on show.
pub(super) struct ConflictQueue {
    items: Vec<PendingConflict>,
    at: usize,
    /// What the user answered so far, bound to the ids that were shown.
    answers: Vec<(String, ConflictId, Resolution)>,
    /// The merge choices are open for this file.
    merging: bool,
    /// The side chosen for each conflicting key of this file (`Local` to start with).
    picks: Vec<Side>,
    /// The checkbox: the next `Keep local` or `Use remote` answers the other files too.
    same_for_rest: bool,
    /// Two handles for each key, `Local` then `Remote`.
    radios: Vec<FocusHandle>,
}

impl ConflictQueue {
    /// `None` when there is nothing to ask.
    pub(super) fn new(items: Vec<PendingConflict>) -> Option<Self> {
        let first = items.first()?;
        let picks = vec![Side::Local; first.keys.len()];
        Some(Self {
            items,
            at: 0,
            answers: Vec::new(),
            merging: false,
            picks,
            same_for_rest: false,
            radios: Vec::new(),
        })
    }

    fn current(&self) -> &PendingConflict {
        &self.items[self.at]
    }

    fn rest(&self) -> usize {
        self.items.len() - self.at - 1
    }

    /// The next file starts with nothing opened or picked.
    fn next_file(&mut self, upto: usize) {
        self.at = upto;
        self.merging = false;
        self.same_for_rest = false;
        self.picks = self
            .items
            .get(upto)
            .map(|item| vec![Side::Local; item.keys.len()])
            .unwrap_or_default();
    }

    /// Where an answer to the open file and the ones after it ends: before the first later file
    /// the answer would delete or strip secrets from (see `stops`). That file is shown on its
    /// own, with its warning, and answered there.
    fn batch_end(&self, resolution: &Resolution) -> usize {
        let later = &self.items[self.at + 1..];
        match later
            .iter()
            .position(|conflict| stops(resolution, conflict))
        {
            Some(stop) => self.at + 1 + stop,
            None => self.items.len(),
        }
    }

    /// The checkbox text: the count, and the exception when a later file would be stopped at.
    fn same_text(&self) -> String {
        let mut label = same_label(self.rest());
        let later = &self.items[self.at + 1..];
        if later.iter().any(|conflict| conflict.shrink.is_some()) {
            label.push_str(SAME_EXCEPT_SHRINK);
        } else if later.iter().any(|conflict| {
            stops(&Resolution::KeepLocal, conflict) || stops(&Resolution::UseRemote, conflict)
        }) {
            label.push_str(SAME_EXCEPT);
        }
        label
    }

    fn done(&self) -> bool {
        self.at >= self.items.len()
    }
}

#[cfg(test)]
impl SettingsSyncModal {
    /// The file on show (0-based) and how many files there are; `None` without a queue.
    pub(super) fn queue_position(&self) -> Option<(usize, usize)> {
        self.queue
            .as_ref()
            .map(|queue| (queue.at, queue.items.len()))
    }

    /// The sides picked for the keys of the file on show.
    pub(super) fn queue_picks(&self) -> Vec<Side> {
        self.queue
            .as_ref()
            .map(|queue| queue.picks.clone())
            .unwrap_or_default()
    }

    /// What the step on show says: (message, Keep local description, Use remote description).
    pub(super) fn queue_texts(&self, cx: &App) -> Option<(String, String, &'static str)> {
        let queue = self.queue.as_ref()?;
        let words = texts(
            queue.current(),
            queue.at,
            queue.items.len(),
            self.syncing(cx),
        );
        Some((words.message, words.keep_local, words.use_remote))
    }

    /// The description Not now has for the file on show (empty without a shrink).
    pub(super) fn queue_not_now_description(&self, cx: &App) -> Option<String> {
        let queue = self.queue.as_ref()?;
        Some(
            texts(
                queue.current(),
                queue.at,
                queue.items.len(),
                self.syncing(cx),
            )
            .not_now,
        )
    }

    /// The accessible names of Keep local and Use remote for the file on show.
    pub(super) fn queue_button_names(&self, cx: &App) -> Option<(&'static str, &'static str)> {
        let queue = self.queue.as_ref()?;
        let words = texts(
            queue.current(),
            queue.at,
            queue.items.len(),
            self.syncing(cx),
        );
        Some((words.keep_name, words.use_name))
    }

    /// The note under the message of the file on show when it is not mergeable (`None` when
    /// there is no queue or the file is mergeable), and whether it is a delete warning.
    pub(super) fn queue_note(&self) -> Option<(&'static str, bool)> {
        let conflict = self.queue.as_ref()?.current();
        Some(match note(conflict) {
            Note::Plain(text) => (text, false),
            Note::Deletes(text) => (text, true),
        })
    }

    /// The checkbox text of the file on show.
    pub(super) fn queue_same_label(&self) -> Option<String> {
        self.queue.as_ref().map(ConflictQueue::same_text)
    }

    /// The element id Keep local has for the file on show.
    pub(super) fn queue_keep_local_id(&self) -> Option<ElementId> {
        self.queue.as_ref().map(|queue| keep_local_id(queue.at))
    }

    /// The checkbox state of the file on show.
    pub(super) fn queue_same(&self) -> bool {
        self.queue.as_ref().is_some_and(|queue| queue.same_for_rest)
    }

    /// How many answers wait for the last file.
    pub(super) fn queue_answers(&self) -> usize {
        self.queue.as_ref().map_or(0, |queue| queue.answers.len())
    }

    /// The focus handles of the merge radios, two for each key.
    pub(super) fn queue_radio_handles(&self) -> Vec<FocusHandle> {
        self.queue
            .as_ref()
            .map(|queue| queue.radios.clone())
            .unwrap_or_default()
    }

    /// Gives the first two files each other's id, as a conflict that changed behind the dialog.
    pub(super) fn swap_first_ids(&mut self) {
        if let Some(queue) = self.queue.as_mut() {
            let id = queue.items[1].id.clone();
            queue.items[1].id = std::mem::replace(&mut queue.items[0].id, id);
        }
    }
}

/// The checkbox text for the files after the one on show.
pub(super) fn same_label(rest: usize) -> String {
    if rest == 1 {
        "Do the same for the other file".to_owned()
    } else {
        format!("Do the same for the other {rest} files")
    }
}

/// Whether `Use remote` on this conflict can drop local secrets: a settings file that holds
/// them here (so not one that is gone on this Mac or from the remote copy) and cannot be merged
/// key by key.
fn may_drop_secrets(conflict: &PendingConflict) -> bool {
    conflict.sides == Sides::Both
        && !conflict.mergeable
        && check_path(&conflict.path) == Ok(FileKind::Settings)
}

/// Whether this conflict is a settings file that exists on both sides, mergeable or not: it can
/// hold secrets that `Use remote` would remove, so it is never answered in a batch.
fn may_hold_secrets(conflict: &PendingConflict) -> bool {
    conflict.sides == Sides::Both && check_path(&conflict.path) == Ok(FileKind::Settings)
}

/// Whether "do the same for the rest" must stop before this conflict for this answer: it would
/// delete a file, `Use remote` could remove API keys (fail closed: any settings file on both
/// sides, `may_drop_secrets` only decides the warning), the outcome is unknown, or the file carries
/// a shrink (held upload or not): either answer changes what other Macs get, so it is seen first.
fn stops(resolution: &Resolution, conflict: &PendingConflict) -> bool {
    if conflict.shrink.is_some() {
        return true;
    }
    match conflict.outcome(resolution) {
        None | Some(AnswerOutcome::DeleteRemote | AnswerOutcome::DeleteLocal) => true,
        Some(_) => *resolution == Resolution::UseRemote && may_hold_secrets(conflict),
    }
}

/// What sits under the message of a conflict that is not mergeable key by key.
#[derive(Debug, PartialEq)]
pub(super) enum Note {
    /// Said quietly.
    Plain(&'static str),
    /// A warning: an answer deletes a file.
    Deletes(&'static str),
}

pub(super) fn note(conflict: &PendingConflict) -> Note {
    let deletes = |resolution| {
        matches!(
            conflict.outcome(&resolution),
            Some(AnswerOutcome::DeleteRemote | AnswerOutcome::DeleteLocal)
        )
    };
    if conflict.sides == Sides::Both && conflict.shrink.as_ref().is_some_and(|shrink| shrink.held) {
        return Note::Plain(NOTE_HELD);
    }
    match conflict.sides {
        Sides::Both => Note::Plain(UNMERGEABLE),
        Sides::LocalMissing if deletes(Resolution::KeepLocal) => Note::Deletes(WARN_LOCAL_GONE),
        Sides::LocalMissing => Note::Plain(NOTE_LOCAL_GONE),
        Sides::RemoteMissing if deletes(Resolution::UseRemote) => Note::Deletes(WARN_REMOTE_GONE),
        Sides::RemoteMissing => Note::Plain(NOTE_REMOTE_GONE),
    }
}

/// A second quiet line under the note: a settings or keymap file that is gone here, or that was
/// held, is asked about again when it comes back (the shrink guard), so Keep local does not leave a
/// trap for the next editor write.
fn recreated_note(conflict: &PendingConflict) -> Option<&'static str> {
    let held = conflict.shrink.as_ref().is_some_and(|shrink| shrink.held);
    let gone_here = conflict.sides == Sides::LocalMissing
        && matches!(
            check_path(&conflict.path),
            Ok(FileKind::Settings | FileKind::Keymap)
        );
    (held || gone_here).then_some(NOTE_RECREATED)
}

/// What a file that would shrink the synced copy says, without the file's place in the queue and
/// without a closing full stop; `None` without a shrink. A held upload says it was not uploaded,
/// any other conflict says what Keep local would do.
fn shrink_sentence(conflict: &PendingConflict) -> Option<String> {
    let shrink = conflict.shrink.as_ref()?;
    let path = &conflict.path;
    let (one, many) = match check_path(path) {
        Ok(FileKind::Settings) => ("top-level setting", "top-level settings"),
        Ok(FileKind::Keymap) => ("keybinding", "keybindings"),
        _ => ("entry", "entries"),
    };
    let lacks = if shrink.removed >= shrink.total && shrink.total == 1 {
        format!("the only {one}")
    } else if shrink.removed >= shrink.total {
        format!("all {} {many}", shrink.total)
    } else {
        format!("{} of the {} {many}", shrink.removed, shrink.total)
    };
    let changes = match shrink.changed {
        0 => String::new(),
        changed => format!(" and changes {changed} more"),
    };
    Some(if shrink.held {
        format!(
            "{path} on this Mac lacks {lacks} in the synced copy{changes}, so it was not uploaded"
        )
    } else {
        let drops = changes.replace("changes", "change");
        format!(
            "{path} changed on this Mac and on another machine. Keeping this Mac's copy would \
            drop {lacks} in the synced copy{drops}"
        )
    })
}

/// The "Missing: ..." line of a shrink: the removed top-level keys of a settings file (the list is
/// already safe to show and capped; what is cut off is counted).
pub(super) fn missing_line(conflict: &PendingConflict) -> Option<String> {
    let shrink = conflict
        .shrink
        .as_ref()
        .filter(|shrink| !shrink.names.is_empty())?;
    let mut line = format!("Missing: {}", shrink.names.join(", "));
    if shrink.removed > shrink.names.len() {
        line.push_str(&format!(
            ", and {} more",
            shrink.removed - shrink.names.len()
        ));
    }
    Some(line)
}

/// Keep local is a new element for each file, so the accessibility tree sees a new control (and
/// reads its description) even when focus stays on the same button.
fn keep_local_id(at: usize) -> ElementId {
    ElementId::from(("zenith-settings-sync-conflict-keep-local", at))
}

/// A repeated click (a double click) is not an answer. The next file draws a button at the same
/// spot (Upload anyway is wider than Keep local), so the second click of a double click could
/// answer it before the user has seen it. A key press counts as one click.
pub(super) fn first_click(event: &ClickEvent) -> bool {
    event.click_count() <= 1
}

/// The tab index of each footer button of a step (the checkbox is 1). Not now comes first for a
/// file that shrinks the synced copy and the others move one place.
pub(super) struct TabIndexes {
    pub(super) not_now: isize,
    pub(super) use_remote: isize,
    pub(super) merge: isize,
    pub(super) keep_local: isize,
}

pub(super) fn tab_indexes(shrinks: bool) -> TabIndexes {
    let shift = isize::from(shrinks);
    TabIndexes {
        not_now: 2,
        use_remote: 2 + shift,
        merge: 3 + shift,
        keep_local: 4 + shift,
    }
}

/// Not now (the default of a file that shrinks the synced copy) is a new element for each file for
/// the same reason.
fn not_now_id(at: usize) -> ElementId {
    ElementId::from(("zenith-settings-sync-conflict-not-now", at))
}

/// The words of one conflict step that depend on the file and on whether a run goes.
struct Texts {
    message: String,
    keep_local: String,
    /// The description of Not now (a file that shrinks the synced copy): the file, its place and
    /// what is lost, so a screen reader reads them when focus lands on it. Empty without a shrink.
    not_now: String,
    use_remote: &'static str,
    /// The accessible names of the two buttons: the consequence is in the name (a description is
    /// only a hint to a screen reader), so a deleting answer says so.
    keep_name: &'static str,
    use_name: &'static str,
}

fn texts(conflict: &PendingConflict, at: usize, total: usize, syncing: bool) -> Texts {
    let which = format!("File {} of {total}", at + 1);
    let path = &conflict.path;
    let mut message = match conflict.sides {
        Sides::Both => match shrink_sentence(conflict) {
            Some(sentence) => format!("{sentence}. {which}."),
            None => format!("{path} changed on this Mac and on another machine. {which}."),
        },
        Sides::LocalMissing => {
            format!("{path} was deleted on this Mac and changed on another machine. {which}.")
        }
        Sides::RemoteMissing => {
            format!("{path} changed on this Mac and was deleted from the remote copy. {which}.")
        }
    };
    if syncing {
        message.push(' ');
        message.push_str(SYNCING_HINT);
    }
    let hint = |text: &'static str| if syncing { SYNCING_HINT } else { text };
    let keep_local = match conflict.outcome(&Resolution::KeepLocal) {
        _ if conflict.shrink.is_some() => KEEP_LOCAL_SHRINK_HINT,
        Some(AnswerOutcome::DeleteRemote) => KEEP_LOCAL_DELETES_HINT,
        Some(AnswerOutcome::LeaveBoth) => KEEP_LOCAL_LEAVES_HINT,
        _ => KEEP_LOCAL_HINT,
    };
    let use_remote = match conflict.outcome(&Resolution::UseRemote) {
        Some(AnswerOutcome::DeleteLocal) => USE_REMOTE_DELETES_HINT,
        Some(AnswerOutcome::LeaveBoth) => USE_REMOTE_LEAVES_HINT,
        Some(AnswerOutcome::Download) if conflict.sides == Sides::LocalMissing => {
            USE_REMOTE_DOWNLOADS_HINT
        }
        _ if may_drop_secrets(conflict) => USE_REMOTE_SECRETS,
        _ => USE_REMOTE_HINT,
    };
    Texts {
        message,
        keep_local: format!("{path}, {which}. {}", hint(keep_local)),
        not_now: shrink_sentence(conflict)
            .map(|sentence| format!("{path}, {which}. {sentence}. {}", hint(NOT_NOW_HINT)))
            .unwrap_or_default(),
        use_remote: hint(use_remote),
        keep_name: match conflict.outcome(&Resolution::KeepLocal) {
            _ if conflict.shrink.is_some() => "Upload anyway and replace the remote copy",
            Some(AnswerOutcome::DeleteRemote) => "Keep local and delete the remote copy",
            _ => "Keep local",
        },
        use_name: match conflict.outcome(&Resolution::UseRemote) {
            Some(AnswerOutcome::DeleteLocal) => "Use remote and delete this Mac's copy",
            _ => "Use remote",
        },
    }
}

fn other(side: Side) -> Side {
    match side {
        Side::Local => Side::Remote,
        Side::Remote => Side::Local,
    }
}

impl SettingsSyncModal {
    /// Builds the queue when the status is a conflict (and no sign-in step is open), keeps it while
    /// a run goes (its buttons are off), and drops it for any other status.
    pub(super) fn refresh_queue(&mut self, status: &Status, cx: &mut Context<Self>) {
        let conflict = *status == Status::NeedsYou(NeedsYou::Conflict);
        if conflict {
            let items = self.sync.read(cx).pending_conflicts();
            self.queue = ConflictQueue::new(items);
        } else if *status != Status::Syncing {
            self.queue = None;
        }
    }

    /// Whether the file on show carries a shrink (held or not): its default is Not now.
    pub(super) fn shrinks(&self) -> bool {
        self.queue.as_ref().is_some_and(|queue| {
            queue
                .items
                .get(queue.at)
                .is_some_and(|conflict| conflict.shrink.is_some())
        })
    }

    pub(super) fn syncing(&self, cx: &App) -> bool {
        *self.sync.read(cx).status() == Status::Syncing
    }

    /// Makes the two focus handles each key of the open file needs.
    fn ensure_merge_handles(&mut self, cx: &mut Context<Self>) {
        let Some(queue) = self.queue.as_mut() else {
            return;
        };
        while queue.radios.len() < queue.picks.len() * 2 {
            queue.radios.push(cx.focus_handle());
        }
    }

    /// Answers the open file (and, with the checkbox, the files after it) and moves on.
    pub(super) fn answer(
        &mut self,
        resolution: Resolution,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.syncing(cx) {
            return;
        }
        let Some(queue) = self.queue.as_mut() else {
            return;
        };
        let also_rest = queue.same_for_rest && !matches!(resolution, Resolution::Merge(_));
        let upto = if also_rest {
            queue.batch_end(&resolution)
        } else {
            queue.at + 1
        };
        for item in &queue.items[queue.at..upto] {
            queue
                .answers
                .push((item.path.clone(), item.id.clone(), resolution.clone()));
        }
        queue.next_file(upto);
        self.after_file(window, cx);
    }

    /// Esc: the file keeps its conflict; nothing is sent for it. While a run goes there is
    /// nothing to answer, so Esc closes the dialog as it does everywhere else.
    pub(super) fn skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing(cx) {
            cx.emit(DismissEvent);
            return;
        }
        let Some(queue) = self.queue.as_mut() else {
            return;
        };
        let upto = queue.at + 1;
        queue.next_file(upto);
        self.after_file(window, cx);
    }

    /// Focus for the next file, or the one send after the last.
    fn after_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.queue.as_ref().is_some_and(|queue| !queue.done()) {
            // Keep local and Not now carry a new element id for each file (`keep_local_id`,
            // `not_now_id`), so a screen reader sees a new control and reads its description,
            // which names the file.
            let status = *self.sync.read(cx).status();
            self.landing(&status).clone().focus(window, cx);
            cx.notify();
            return;
        }
        let Some(queue) = self.queue.take() else {
            return;
        };
        if queue.answers.is_empty() {
            cx.emit(DismissEvent);
            return;
        }
        let sent = queue.answers.len();
        let recorded = self
            .sync
            .update(cx, |sync, _| sync.resolve_conflicts(queue.answers));
        if recorded < sent {
            // The conflicts moved since they were shown: ask again from what is open now.
            let status = *self.sync.read(cx).status();
            self.refresh_queue(&status, cx);
        } else {
            self.sync.update(cx, |sync, cx| sync.sync_now(cx));
        }
        let status = *self.sync.read(cx).status();
        self.landing(&status).clone().focus(window, cx);
        cx.notify();
    }

    fn set_merging(&mut self, merging: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_merge_handles(cx);
        let Some(queue) = self.queue.as_mut() else {
            return;
        };
        queue.merging = merging;
        let first = queue.radios.first().cloned();
        if let Some(handle) = first.filter(|_| merging) {
            handle.focus(window, cx);
        } else if !merging {
            // Keep local while it can be pressed, else the dialog (a run goes).
            let status = *self.sync.read(cx).status();
            self.landing(&status).clone().focus(window, cx);
        }
        cx.notify();
    }

    /// Picks the side of one key and moves focus onto that radio.
    fn pick(&mut self, key: usize, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let Some(queue) = self.queue.as_mut() else {
            return;
        };
        let Some(slot) = queue.picks.get_mut(key) else {
            return;
        };
        *slot = side;
        let handle = queue
            .radios
            .get(key * 2 + usize::from(side == Side::Remote))
            .cloned();
        if let Some(handle) = handle {
            handle.focus(window, cx);
        }
        cx.notify();
    }

    fn apply_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(queue) = self.queue.as_ref() else {
            return;
        };
        let choices = queue
            .current()
            .keys
            .iter()
            .cloned()
            .zip(queue.picks.iter().copied())
            .collect();
        self.answer(Resolution::Merge(choices), window, cx);
    }

    /// The root of the queue's steps: Esc skips the file (and stops there, so the dialog does not
    /// close), Enter keeps local (Not now for a file that shrinks the synced copy) when focus is not
    /// on a control that answers it itself.
    fn queue_wrap(&self, dialog: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .on_action(cx.listener(|this, _: &menu::Cancel, window, cx| {
                this.skip(window, cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &menu::Confirm, window, cx| {
                if this.queue.as_ref().is_some_and(|queue| queue.merging) {
                    return;
                }
                // A file that shrinks the synced copy never answers itself: Enter is Not now.
                if this.shrinks() {
                    if !this.syncing(cx) {
                        this.skip(window, cx);
                    }
                } else {
                    this.answer(Resolution::KeepLocal, window, cx);
                }
            }))
            .child(dialog)
            .into_any_element()
    }

    /// One conflict: what it is, the three answers, and (for a mergeable file) the per-key choice.
    pub(super) fn conflict_step(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_merge_handles(cx);
        let syncing = self.syncing(cx);
        let Some(queue) = self.queue.as_ref() else {
            return self.queue_wrap(div(), cx);
        };
        let conflict = queue.current().clone();
        let (at, total, rest) = (queue.at, queue.items.len(), queue.rest());
        let same_text = queue.same_text();
        let (merging, same, picks) = (queue.merging, queue.same_for_rest, queue.picks.clone());
        let handles = queue.radios.clone();
        let colors = cx.theme().colors();
        let (text, muted) = (colors.text, colors.text_muted);
        let this = cx.entity().downgrade();

        let words = texts(&conflict, at, total, syncing);
        let mut dialog = AlertDialog::new(
            "zenith-settings-sync-conflict-step",
            Tone::Warn,
            "Resolve a sync conflict",
            &self.focus_handle,
        )
        .icon(IconName::Warning)
        .message(words.message);

        let mut body = v_flex().pt(px(8.)).gap(px(8.));
        if !merging && let Some(line) = missing_line(&conflict) {
            body = body.child(paragraph(
                "zenith-settings-sync-conflict-missing",
                line,
                text,
            ));
        }
        if merging {
            body = body.child(self.merge_rows(&conflict, &picks, &handles, cx));
        } else if conflict.mergeable {
            body = body.child(paragraph(
                "zenith-settings-sync-conflict-keys",
                format!("Changed on both: {}", conflict.keys.join(", ")),
                text,
            ));
        } else {
            body = body.child(match note(&conflict) {
                Note::Plain(text) => {
                    paragraph("zenith-settings-sync-conflict-note", text, muted).into_any_element()
                }
                Note::Deletes(text) => div()
                    .debug_selector(|| "zenith-settings-sync-conflict-deletes".into())
                    .child(InlineMessage::new(Tone::Warn, text))
                    .into_any_element(),
            });
        }
        if !merging && let Some(note) = recreated_note(&conflict) {
            body = body.child(paragraph(
                "zenith-settings-sync-conflict-recreate",
                note,
                muted,
            ));
        }
        if !merging && may_drop_secrets(&conflict) {
            body = body.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-conflict-secrets".into())
                    .child(InlineMessage::new(Tone::Warn, USE_REMOTE_SECRETS)),
            );
        }
        if !merging && rest > 0 {
            let weak = this;
            body = body.child(
                h_flex()
                    .debug_selector(|| "zenith-settings-sync-conflict-same".into())
                    .child(
                        ZCheckbox::new(
                            "zenith-settings-sync-conflict-same",
                            if same {
                                ToggleState::Selected
                            } else {
                                ToggleState::Unselected
                            },
                        )
                        .label(same_text)
                        .disabled(syncing)
                        .tab_index(1)
                        .on_click(move |state, _, cx| {
                            let on = *state == ToggleState::Selected;
                            weak.update(cx, |this, cx| {
                                if let Some(queue) = this.queue.as_mut() {
                                    queue.same_for_rest = on;
                                }
                                cx.notify();
                            })
                            .ok();
                        }),
                    ),
            );
        }
        dialog = dialog.child(body);

        let hint = |text: &'static str| if syncing { SYNCING_HINT } else { text };
        if merging {
            dialog = dialog
                .footer(
                    div()
                        .debug_selector(|| "zenith-settings-sync-conflict-back".into())
                        .child(
                            ZButton::secondary("zenith-settings-sync-conflict-back", "Back")
                                .medium()
                                .aria_description(BACK_HINT)
                                .tab_index(2)
                                .track_focus(&self.cancel_focus)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.set_merging(false, window, cx)
                                })),
                        ),
                )
                .footer(
                    div()
                        .debug_selector(|| "zenith-settings-sync-conflict-apply".into())
                        .child(
                            ZButton::primary("zenith-settings-sync-conflict-apply", "Apply merge")
                                .medium()
                                .disabled(syncing)
                                .aria_description(hint(APPLY_HINT))
                                .tab_index(3)
                                .track_focus(&self.submit_focus)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.apply_merge(window, cx)),
                                ),
                        ),
                );
        } else {
            // A file that shrinks the synced copy gets Not now first, and the stops after it move
            // one place.
            let shrinks = conflict.shrink.is_some();
            let tabs = tab_indexes(shrinks);
            if shrinks {
                dialog = dialog.footer(
                    div()
                        .debug_selector(|| "zenith-settings-sync-conflict-not-now".into())
                        .child(
                            ZButton::primary(not_now_id(at), "Not now")
                                .medium()
                                .disabled(syncing)
                                .aria_description(words.not_now)
                                .tab_index(tabs.not_now)
                                .track_focus(&self.cancel_focus)
                                .on_click(cx.listener(|this, _, window, cx| this.skip(window, cx))),
                        ),
                );
            }
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-conflict-use-remote".into())
                    .child(
                        ZButton::secondary(
                            "zenith-settings-sync-conflict-use-remote",
                            "Use remote",
                        )
                        .medium()
                        .disabled(syncing)
                        .aria_label(words.use_name)
                        .aria_description(words.use_remote)
                        .tab_index(tabs.use_remote)
                        .track_focus(&self.use_remote_focus)
                        .on_click(cx.listener(
                            |this, event: &ClickEvent, window, cx| {
                                if first_click(event) {
                                    this.answer(Resolution::UseRemote, window, cx)
                                }
                            },
                        )),
                    ),
            );
            if conflict.mergeable {
                dialog = dialog.footer(
                    div()
                        .debug_selector(|| "zenith-settings-sync-conflict-merge".into())
                        .child(
                            ZButton::secondary("zenith-settings-sync-conflict-merge", "Merge...")
                                .medium()
                                .disabled(syncing)
                                .aria_description(hint(MERGE_HINT))
                                .tab_index(tabs.merge)
                                .track_focus(&self.merge_focus)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.set_merging(true, window, cx)
                                })),
                        ),
                );
            }
            let keep_label = if shrinks {
                "Upload anyway"
            } else {
                "Keep local"
            };
            let keep_button = if shrinks {
                ZButton::danger(keep_local_id(at), keep_label)
            } else {
                ZButton::primary(keep_local_id(at), keep_label)
            };
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-conflict-keep-local".into())
                    .child(
                        keep_button
                            .medium()
                            .disabled(syncing)
                            .aria_label(words.keep_name)
                            .aria_description(words.keep_local)
                            .tab_index(tabs.keep_local)
                            .track_focus(&self.keep_local_focus)
                            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                                if first_click(event) {
                                    this.answer(Resolution::KeepLocal, window, cx)
                                }
                            })),
                    ),
            );
        }
        self.queue_wrap(dialog, cx)
    }

    /// One Local/Remote group for each conflicting key; the group is one Tab stop (the picked
    /// radio) and the arrow keys flip it.
    fn merge_rows(
        &self,
        conflict: &PendingConflict,
        picks: &[Side],
        handles: &[FocusHandle],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let rows = conflict.keys.iter().enumerate().map(|(index, key)| {
            let picked = picks.get(index).copied().unwrap_or(Side::Local);
            let radio = |side: Side, label: &'static str, name: &'static str| {
                let weak = this.clone();
                let slot = index * 2 + usize::from(side == Side::Remote);
                let radio =
                    ZRadio::new(("zenith-settings-sync-merge", slot), label, picked == side)
                        .tab_index(1)
                        .tab_stop(picked == side)
                        .on_select(move |window, cx| {
                            weak.update(cx, |this, cx| this.pick(index, side, window, cx))
                                .ok();
                        });
                let radio = match handles.get(slot) {
                    Some(handle) => radio.track_focus(handle),
                    None => radio,
                };
                div()
                    .debug_selector(move || format!("zenith-settings-sync-merge-{index}-{name}"))
                    .child(radio)
            };
            let arrows = this.clone();
            v_flex()
                .id(("zenith-settings-sync-merge-key", index))
                .role(Role::RadioGroup)
                .aria_label(key.clone())
                .gap(px(4.))
                .on_key_down(move |event, window, cx| {
                    if !matches!(
                        event.keystroke.key.as_str(),
                        "left" | "right" | "up" | "down"
                    ) {
                        return;
                    }
                    arrows
                        .update(cx, |this, cx| this.pick(index, other(picked), window, cx))
                        .ok();
                    cx.stop_propagation();
                })
                .child(
                    Label::new(key.clone())
                        .size(LabelSize::Custom(tokens::FS_BASE))
                        .color(Color::Default),
                )
                .child(
                    h_flex()
                        .gap(px(16.))
                        .child(radio(Side::Local, "Local", "local"))
                        .child(radio(Side::Remote, "Remote", "remote")),
                )
        });
        v_flex()
            .id("zenith-settings-sync-merge-rows")
            .max_h(px(240.))
            .overflow_y_scroll()
            .gap(px(8.))
            .children(rows)
    }
}
