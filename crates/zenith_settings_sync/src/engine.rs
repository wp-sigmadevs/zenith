//! One sync run's decisions (plan UI-56 §5.2, 56.3). Pure: texts and hashes in, actions out.
//!
//! The runtime (56.5) reads and writes files, backs up with `backup_files` before it executes a
//! write, and updates `SyncState` after the PATCH. Nothing here carries remote or user text in an
//! error: skips hold a `StripError`/`PathError`, which show key paths only.
use std::{borrow::Cow, collections::BTreeMap, fmt};

use crate::{
    classify::{ExecChange, exec_changes, keymap_exec_changes},
    files::{FileKind, PathError, check_path},
    merge::{MergeError, Merged, Side, merge_json},
    shrink::{Shrink, shrink_of},
    state::{FileBase, sha256_hex},
    strip::{Dropped, StripError, hidden_added, prepare_for_push},
    validators::effective_text,
};

#[cfg(test)]
mod tests;

/// What to do with one file, from its local, remote and base hashes (`None` = absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Nothing,
    Push,
    Pull,
    /// Both sides already agree: only the base moves.
    BaseOnly,
    Conflict,
    DeleteRemote,
    DeleteLocal,
}

/// The §5.2 table. `deletable` is true for snippets, themes and templates only:
/// `settings.json` and `keymap.json` are never deleted on either side.
pub fn decide(l: Option<&str>, r: Option<&str>, b: Option<&str>, deletable: bool) -> Decision {
    if l == r {
        return if l == b {
            Decision::Nothing
        } else {
            Decision::BaseOnly
        };
    }
    if l == b {
        return match (r, deletable) {
            (None, true) => Decision::DeleteLocal,
            (None, false) => Decision::Nothing,
            _ => Decision::Pull,
        };
    }
    if r == b {
        return match (l, deletable) {
            (None, true) => Decision::DeleteRemote,
            (None, false) => Decision::Nothing,
            _ => Decision::Push,
        };
    }
    Decision::Conflict
}

/// Everything known about one path at the start of a run.
#[derive(Clone, Copy, Default)]
pub struct FileInput<'a> {
    /// The local file as it is on disk (secrets included).
    pub local: Option<&'a str>,
    /// The file text from the decrypted payload.
    pub remote: Option<&'a str>,
    pub base: Option<&'a FileBase>,
}

/// Lengths only: `local` holds secrets and must never reach a log through `{:?}`.
impl fmt::Debug for FileInput<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileInput")
            .field("local_bytes", &self.local.map(str::len))
            .field("remote_bytes", &self.remote.map(str::len))
            .field("has_base", &self.base.is_some())
            .finish()
    }
}

/// Text that may hold local secrets: `Debug` shows its length only.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted(String);

impl Redacted {
    pub(crate) fn new(text: String) -> Self {
        Self(text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} bytes>", self.0.len())
    }
}

/// Why a file is left alone this run. Texts are safe to show: key paths only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    Path(PathError),
    /// The local file failed the secret re-scan or does not parse.
    Local(StripError),
    /// The remote file failed the same checks (it may hold a secret or be malformed).
    Remote(StripError),
    /// The remote text is valid JSON but the app's own type rejects it.
    Invalid,
    /// After the app's migration the pulled text adds or changes a secret or machine-local value
    /// at this path (key path only, never the value). Never approvable: the strip only sees the
    /// pre-migration shape.
    Hidden(String),
    /// The local file, as the app reads it after its migration, holds a secret or machine-local
    /// value at this path that the strip did not remove (key path only, never the value). Nothing
    /// is pushed; never approvable.
    LocalHidden(String),
    /// The app's migration fails on the local file. The app then runs the raw text, but every
    /// peer refuses a file whose migration fails (`validate_pulled`), so nothing is pushed.
    LocalMigration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    Nothing,
    /// Nothing is written; the base becomes `base` (the stripped remote text), `None` = no base.
    SetBase {
        base: Option<FileBase>,
    },
    /// Push `text`, the stripped local file. For `settings.json` it passed the push check on the
    /// text the app reads after its migration; the text itself is not migrated.
    Push {
        text: String,
    },
    DeleteRemote,
    /// Replace the local file with `text` (local secret and machine-local values kept).
    /// `backup`: the old local bytes must be copied first. `dropped` names remote paths removed
    /// from the pulled text (R1); `lost_hidden` names local secret or machine-local paths that
    /// disappear because the remote removed their parent (only after `Use remote` or a merge
    /// choice). `base` is the stripped remote text to store.
    Write {
        text: Redacted,
        base: FileBase,
        backup: bool,
        merged: bool,
        dropped: Vec<Dropped>,
        lost_hidden: Vec<String>,
    },
    /// Back up, then delete the local file.
    DeleteLocal,
    /// The pull changes executable-class values the user has not approved: nothing is written.
    NeedsExecConfirm {
        changes: Vec<ExecChange>,
        dropped: Vec<Dropped>,
    },
    /// Both sides changed. Local is backed up first. `keys` are the conflicting key paths when
    /// `mergeable`; otherwise the choices are Keep local or Use remote only. `shrink` is set when
    /// the local file would shrink the remote one (see `Shrink`); `held` says the run turned a
    /// plain push into this conflict.
    Conflict {
        keys: Vec<String>,
        mergeable: bool,
        shrink: Option<Shrink>,
    },
    Skipped(Skip),
}

impl FileAction {
    /// True when the runtime must copy the local file to the backup folder before anything else.
    pub fn backs_up_local(&self) -> bool {
        matches!(
            self,
            Self::Write { backup: true, .. } | Self::DeleteLocal | Self::Conflict { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePlan {
    pub path: String,
    pub action: FileAction,
}

/// The remote generation is lower than the highest seen (T6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rollback {
    pub remote: u64,
    pub seen: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// Nothing is written.
    Rollback(Rollback),
    /// `new_seen` is the value for `generation_seen` once the run succeeds.
    Files { plans: Vec<FilePlan>, new_seen: u64 },
}

/// The generations a run is judged by. A remote below `seen` is a rollback unless the user chose
/// `Use it anyway`.
#[derive(Debug, Clone, Copy)]
pub struct Generations {
    pub seen: u64,
    pub remote: u64,
    pub accept_rollback: bool,
}

impl Generations {
    pub fn check(&self) -> Result<(), Rollback> {
        if self.remote < self.seen && !self.accept_rollback {
            return Err(Rollback {
                remote: self.remote,
                seen: self.seen,
            });
        }
        Ok(())
    }

    /// The highest generation seen so far, never lower than before.
    pub fn new_seen(&self) -> u64 {
        self.seen.max(self.remote)
    }

    /// The generation to write: `max(seen, remote) + 1` (§5.2 step 5).
    pub fn next(&self) -> u64 {
        self.new_seen().saturating_add(1)
    }
}

/// How the user resolved a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    KeepLocal,
    UseRemote,
    /// Per-key choices; a conflicting key not listed keeps the local value.
    Merge(Vec<(String, Side)>),
}

/// Whether a pulled text is acceptable to the app's own settings types (`SettingsContent`,
/// `KeymapFile`): injected by the runtime, which can depend on those crates.
pub type Validator<'a> = &'a dyn Fn(FileKind, &str) -> bool;

/// Required, with no `Default`: a missing validator must not mean "accept everything".
#[derive(Clone, Copy)]
pub struct PlanOptions<'a> {
    pub validate: Validator<'a>,
    /// Executable-class changes the user approved: (file path, change). A change counts only if
    /// the exact change is listed, so a payload that changed after the prompt asks again.
    pub exec_approved: &'a [(String, ExecChange)],
}

/// Plans a whole run. `files` has every path from the local set, the payload and the state.
pub fn plan_run(
    generations: &Generations,
    files: &BTreeMap<String, FileInput<'_>>,
    options: &PlanOptions<'_>,
) -> RunOutcome {
    if let Err(rollback) = generations.check() {
        return RunOutcome::Rollback(rollback);
    }
    RunOutcome::Files {
        plans: files
            .iter()
            .map(|(path, input)| FilePlan {
                path: path.clone(),
                action: plan_file(path, input, options),
            })
            .collect(),
        new_seen: generations.new_seen(),
    }
}

struct Prepared {
    path: String,
    kind: FileKind,
    /// Stripped local text, or `None` when there is no local file.
    local: Option<String>,
    remote: Option<(String, Vec<Dropped>)>,
}

fn prepare(path: &str, input: &FileInput<'_>) -> Result<Prepared, Skip> {
    let kind = check_path(path).map_err(Skip::Path)?;
    let local = input
        .local
        .map(|text| prepare_for_push(path, text))
        .transpose()
        .map_err(Skip::Local)?
        .map(|stripped| stripped.text);
    let remote = input
        .remote
        .map(|text| prepare_for_push(path, text))
        .transpose()
        .map_err(Skip::Remote)?
        .map(|stripped| (stripped.text, stripped.dropped));
    Ok(Prepared {
        path: path.to_string(),
        kind,
        local,
        remote,
    })
}

fn deletable(kind: FileKind) -> bool {
    !matches!(kind, FileKind::Settings | FileKind::Keymap)
}

/// The one place a push is built. The pushed text is the stripped local file, never the migrated
/// one; for `settings.json` it first has to pass `check_pushed_settings`.
fn push(prepared: &Prepared) -> FileAction {
    let Some(text) = prepared.local.clone() else {
        return FileAction::Nothing;
    };
    if prepared.kind == FileKind::Settings
        && let Err(skip) = check_pushed_settings(&text)
    {
        return FileAction::Skipped(skip);
    }
    FileAction::Push { text }
}

/// The strip only knows the pre-migration shape, so the stripped local text is judged as the app
/// reads it: after its migration, nothing secret or machine-local may be left in it. A file the
/// migration cannot read is not pushed either.
fn check_pushed_settings(text: &str) -> Result<(), Skip> {
    if text.trim().is_empty() {
        return Ok(());
    }
    match effective_text(FileKind::Settings, text) {
        Some(Cow::Borrowed(_)) => Ok(()),
        Some(Cow::Owned(migrated)) => match hidden_added("{}", &migrated) {
            Ok(None) => Ok(()),
            Ok(Some(path)) => Err(Skip::LocalHidden(path)),
            Err(error) => Err(Skip::Local(error)),
        },
        None => Err(Skip::LocalMigration),
    }
}

/// The decision for one file, and for a pull or a clean merge the text to write. Not public:
/// `plan_run` is the entry point and does the rollback check.
pub(crate) fn plan_file(
    path: &str,
    input: &FileInput<'_>,
    options: &PlanOptions<'_>,
) -> FileAction {
    let prepared = match prepare(path, input) {
        Ok(prepared) => prepared,
        Err(skip) => return FileAction::Skipped(skip),
    };
    let l = prepared.local.as_deref().map(sha256_hex);
    let r = prepared.remote.as_ref().map(|(text, _)| sha256_hex(text));
    let b = input.base.map(|base| base.base_sha256.as_str());
    let action = match decide(l.as_deref(), r.as_deref(), b, deletable(prepared.kind)) {
        Decision::Nothing => FileAction::Nothing,
        Decision::Push => push(&prepared),
        Decision::BaseOnly => FileAction::SetBase {
            base: prepared
                .remote
                .as_ref()
                .map(|(text, _)| FileBase::new(text)),
        },
        Decision::DeleteRemote => FileAction::DeleteRemote,
        Decision::DeleteLocal => FileAction::DeleteLocal,
        Decision::Pull => pull(input, &prepared, options, false),
        Decision::Conflict => conflict(input, &prepared, options),
    };
    guard(&prepared, action, true)
}

/// The push shrink guard, applied last so every route to a push sees it. An automatic push that
/// would shrink the remote file is held as a conflict that offers Keep local or Use remote; a
/// conflict that is open anyway carries the same facts. An answer (`automatic` = false) is never
/// held: Keep local is the user's word. Not part of `push`, which `Keep local`, `leave_both` and
/// `finish` share.
fn guard(prepared: &Prepared, action: FileAction, automatic: bool) -> FileAction {
    let (Some(local), Some((remote, _))) = (&prepared.local, &prepared.remote) else {
        return action;
    };
    match action {
        FileAction::Push { .. } if automatic => match shrink_of(prepared.kind, local, remote) {
            Some(shrink) => FileAction::Conflict {
                keys: Vec::new(),
                mergeable: false,
                shrink: Some(Shrink {
                    held: true,
                    ..shrink
                }),
            },
            None => action,
        },
        FileAction::Conflict {
            keys,
            mergeable,
            shrink: None,
        } => FileAction::Conflict {
            keys,
            mergeable,
            shrink: shrink_of(prepared.kind, local, remote),
        },
        other => other,
    }
}

/// The paths `Keep this Mac's copy` must refuse, so that it never loses what this Mac does not
/// hold. Only settings and keymap are judged. A file that would replace the older copy is refused
/// when it shrinks this Mac's last-synced copy (the base), or, with no base, the older copy itself.
/// A file that would not replace it (missing, unreadable, or turned back by the push checks) leaves
/// the older copy's text in the gist, so it is refused unless that text is the base.
pub(crate) fn keep_blocked(files: &BTreeMap<String, FileInput<'_>>) -> Vec<String> {
    files
        .iter()
        .filter(|(path, input)| keep_refused(path, input))
        .map(|(path, _)| path.clone())
        .collect()
}

/// A settings or keymap path that `Keep this Mac's copy` cannot replace (the local file is missing,
/// unreadable or turned back by the push checks) keeps the older copy's text, which the run then
/// reseals as the newest. Harmless only when that text is the base this Mac last synced.
pub(crate) fn keeps_older_copy(path: &str, remote: Option<&str>, base: Option<&FileBase>) -> bool {
    let guarded = check_path(path).is_ok_and(|kind| !deletable(kind));
    guarded
        && remote.is_some_and(|remote| match prepare_for_push(path, remote) {
            Ok(stripped) => base.is_none_or(|base| base.base_text != stripped.text),
            Err(_) => true,
        })
}

fn keep_refused(path: &str, input: &FileInput<'_>) -> bool {
    let Ok(kind) = check_path(path) else {
        return false;
    };
    if deletable(kind) {
        return false;
    }
    let replacing = prepare(path, input)
        .ok()
        .filter(|prepared| matches!(push(prepared), FileAction::Push { .. }));
    let Some(prepared) = replacing else {
        return keeps_older_copy(path, input.remote, input.base);
    };
    let Some(local) = prepared.local.as_deref() else {
        return false;
    };
    let yardstick = match input.base {
        Some(base) => Some(base.base_text.as_str()),
        None => prepared.remote.as_ref().map(|(text, _)| text.as_str()),
    };
    yardstick.is_some_and(|older| shrink_of(kind, local, older).is_some())
}

/// Applies the user's answer to a conflict reported by `plan_run`. The rollback check applies
/// here too.
pub fn resolve_conflict(
    generations: &Generations,
    path: &str,
    input: &FileInput<'_>,
    options: &PlanOptions<'_>,
    resolution: &Resolution,
) -> Result<FileAction, Rollback> {
    generations.check()?;
    let prepared = match prepare(path, input) {
        Ok(prepared) => prepared,
        Err(skip) => return Ok(FileAction::Skipped(skip)),
    };
    let action = match resolution {
        Resolution::KeepLocal => match (&prepared.local, deletable(prepared.kind)) {
            (Some(_), _) => push(&prepared),
            (None, true) => FileAction::DeleteRemote,
            (None, false) => leave_both(&prepared),
        },
        Resolution::UseRemote => match (&prepared.remote, deletable(prepared.kind)) {
            (Some(_), _) => pull(input, &prepared, options, true),
            (None, true) => FileAction::DeleteLocal,
            (None, false) => leave_both(&prepared),
        },
        Resolution::Merge(choices) => {
            let pick = |key: &str| {
                choices
                    .iter()
                    .find(|(name, _)| name == key)
                    .map_or(Side::Local, |(_, side)| *side)
            };
            match merge_file(input, &prepared, &pick) {
                Ok(merged) => finish(
                    input,
                    &prepared,
                    options,
                    merged.text,
                    true,
                    merged.lost_hidden,
                ),
                Err(action) => action,
            }
        }
    };
    // A merge that ends in a push is automatic: only `Keep local` uploads a shrinking file.
    let automatic = matches!(resolution, Resolution::Merge(_));
    Ok(guard(&prepared, action, automatic))
}

/// Which sides of a conflict hold the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sides {
    Both,
    LocalMissing,
    RemoteMissing,
}

impl Sides {
    /// A path missing on both sides is never a conflict; it reads as `Both`.
    pub(crate) fn of(input: &FileInput<'_>) -> Self {
        match (input.local, input.remote) {
            (None, Some(_)) => Self::LocalMissing,
            (Some(_), None) => Self::RemoteMissing,
            _ => Self::Both,
        }
    }
}

/// What an answer does to the files, for the dialog's wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerOutcome {
    /// The local file replaces the remote one.
    Upload,
    /// The remote file replaces the local one.
    Download,
    DeleteRemote,
    DeleteLocal,
    /// Nothing is copied: the answer picks the side that has no file, and `settings.json` and
    /// `keymap.json` are never deleted, so the conflict settles with the base moved to the
    /// side that has the file.
    LeaveBoth,
}

/// The INTENDED outcome of `resolution` on a conflict of `kind` with `sides`; `None` for a merge
/// (it needs both files). `resolve_conflict` takes the matching action, but the run can still end
/// differently: an `Upload` may be `Skipped` by the push check, and a `Download` may wait for an
/// exec confirm or be `Skipped`.
pub fn answer_outcome(
    kind: FileKind,
    sides: Sides,
    resolution: &Resolution,
) -> Option<AnswerOutcome> {
    let deletable = deletable(kind);
    Some(match (resolution, sides) {
        (Resolution::Merge(_), _) => return None,
        (Resolution::KeepLocal, Sides::Both | Sides::RemoteMissing) => AnswerOutcome::Upload,
        (Resolution::KeepLocal, Sides::LocalMissing) if deletable => AnswerOutcome::DeleteRemote,
        (Resolution::KeepLocal, Sides::LocalMissing) => AnswerOutcome::LeaveBoth,
        (Resolution::UseRemote, Sides::Both | Sides::LocalMissing) => AnswerOutcome::Download,
        (Resolution::UseRemote, Sides::RemoteMissing) if deletable => AnswerOutcome::DeleteLocal,
        (Resolution::UseRemote, Sides::RemoteMissing) => AnswerOutcome::LeaveBoth,
    })
}

/// The answer picks the side that has no file, and the file is never deleted: nothing is copied
/// and the saved base moves to the side that has the file, so the next run finds nothing to
/// decide. A local file goes through `push`, so the push check still applies.
fn leave_both(prepared: &Prepared) -> FileAction {
    match (&prepared.local, &prepared.remote) {
        (None, Some((text, _))) => FileAction::SetBase {
            base: Some(FileBase::new(text)),
        },
        (Some(_), None) => match push(prepared) {
            FileAction::Push { text } => FileAction::SetBase {
                base: Some(FileBase::new(&text)),
            },
            FileAction::Nothing => unmergeable(),
            other => other,
        },
        _ => unmergeable(),
    }
}

fn empty_base(kind: FileKind) -> &'static str {
    if kind == FileKind::Keymap { "[]" } else { "{}" }
}

/// Merges the stripped remote into the raw local file against the saved base.
fn merge_file(
    input: &FileInput<'_>,
    prepared: &Prepared,
    pick: &dyn Fn(&str) -> Side,
) -> Result<Merged, FileAction> {
    let (Some(local), Some((remote, _))) = (input.local, &prepared.remote) else {
        return Err(unmergeable());
    };
    let base = input
        .base
        .map_or(empty_base(prepared.kind), |base| base.base_text.as_str());
    match merge_remote(prepared.kind, base, local, remote, pick) {
        Ok(merged) => Ok(merged),
        Err(MergeError::Strip(error)) => Err(FileAction::Skipped(Skip::Local(error))),
        Err(MergeError::Unmergeable) => Err(unmergeable()),
    }
}

/// Merges the stripped remote into `local`. The remote merges as it is when it can: the file
/// keeps the remote's own spelling and the app migrates it when it loads. A pre-migration shape
/// that cannot merge (an old `assistant` block against the `agent` block the local file already
/// holds) merges in its migrated form instead.
fn merge_remote(
    kind: FileKind,
    base: &str,
    local: &str,
    remote: &str,
    pick: &dyn Fn(&str) -> Side,
) -> Result<Merged, MergeError> {
    let hide = kind == FileKind::Settings;
    match merge_json(base, local, remote, hide, pick) {
        Err(MergeError::Unmergeable) => match effective_text(kind, remote) {
            Some(Cow::Owned(migrated)) => merge_json(base, local, &migrated, hide, pick),
            _ => Err(MergeError::Unmergeable),
        },
        other => other,
    }
}

fn unmergeable() -> FileAction {
    FileAction::Conflict {
        keys: Vec::new(),
        mergeable: false,
        shrink: None,
    }
}

fn is_json(kind: FileKind) -> bool {
    kind != FileKind::Template
}

fn conflict(input: &FileInput<'_>, prepared: &Prepared, options: &PlanOptions<'_>) -> FileAction {
    if !is_json(prepared.kind) || prepared.local.is_none() || prepared.remote.is_none() {
        return unmergeable();
    }
    match merge_file(input, prepared, &|_| Side::Local) {
        // A clean merge that would drop local secrets is not automatic: the user chooses.
        Ok(merged) if merged.conflicts.is_empty() && merged.lost_hidden.is_empty() => {
            finish(input, prepared, options, merged.text, true, Vec::new())
        }
        Ok(merged) if merged.conflicts.is_empty() => unmergeable(),
        Ok(merged) => FileAction::Conflict {
            keys: merged.conflicts,
            mergeable: true,
            shrink: None,
        },
        Err(action) => action,
    }
}

/// A pull (or `Use remote`): the remote text wins everywhere, local hidden values stay unless
/// the remote removed their parent. An automatic pull then asks instead (`backup` = false);
/// `Use remote` goes ahead and names the lost paths.
fn pull(
    input: &FileInput<'_>,
    prepared: &Prepared,
    options: &PlanOptions<'_>,
    use_remote: bool,
) -> FileAction {
    let Some((remote, _)) = &prepared.remote else {
        return FileAction::Nothing;
    };
    let (text, lost) = match (&prepared.local, input.local) {
        (Some(stripped), Some(local)) if is_json(prepared.kind) => {
            // The stripped local text is the base, so every remote difference is remote-only.
            match merge_remote(prepared.kind, stripped, local, remote, &|_| Side::Remote) {
                Ok(merged) => (merged.text, merged.lost_hidden),
                Err(MergeError::Strip(error)) => return FileAction::Skipped(Skip::Local(error)),
                Err(MergeError::Unmergeable) => return unmergeable(),
            }
        }
        _ => (remote.clone(), Vec::new()),
    };
    if !use_remote && !lost.is_empty() {
        return unmergeable();
    }
    let mut action = finish(input, prepared, options, text, false, lost);
    if let FileAction::Write { backup, .. } = &mut action {
        *backup |= use_remote;
    }
    action
}

/// Validates the text to write and asks first when it changes executable-class values the user
/// has not approved.
fn finish(
    input: &FileInput<'_>,
    prepared: &Prepared,
    options: &PlanOptions<'_>,
    text: String,
    merged: bool,
    lost_hidden: Vec<String>,
) -> FileAction {
    let Some((remote, dropped)) = &prepared.remote else {
        return FileAction::Nothing;
    };
    if !(options.validate)(prepared.kind, &text) {
        return FileAction::Skipped(Skip::Invalid);
    }
    if input.local == Some(text.as_str()) {
        // The merge changed nothing. After a conflict the remote still differs from local, so
        // the local file must go up; moving only the base would let the next run pull remote.
        // Otherwise only formatting differs: leave the base alone. Moving it to the remote text
        // would make the next run push local's formatting, and two machines would swap
        // formatting forever. Later runs plan the same pull and again do nothing.
        return if merged {
            push(prepared)
        } else {
            FileAction::Nothing
        };
    }
    // Executable-class changes are judged on the text the app will run: both sides after its
    // migration. The text written stays as merged; the app migrates it again when it loads.
    let Some(effective) = effective_text(prepared.kind, &text) else {
        return FileAction::Skipped(Skip::Invalid);
    };
    let local_effective = input
        .local
        .map(|local| effective_text(prepared.kind, local).unwrap_or(Cow::Borrowed(local)));
    if prepared.kind == FileKind::Settings {
        // The strip only knows the pre-migration shape: a pulled file can move a value under a
        // name it drops (`profiles.<p>.terminal.env` becomes `profiles.<p>.settings.terminal.env`).
        // A secret or machine-local member that the pull adds or changes is refused, never asked.
        let before = local_effective
            .as_deref()
            .filter(|local| !local.trim().is_empty())
            .unwrap_or("{}");
        match hidden_added(before, &effective) {
            Ok(None) => {}
            Ok(Some(path)) => return FileAction::Skipped(Skip::Hidden(path)),
            Err(error) => return FileAction::Skipped(Skip::Local(error)),
        }
    }
    let after = match prepare_for_push(&prepared.path, &effective) {
        Ok(stripped) => stripped.text,
        Err(error) => return FileAction::Skipped(Skip::Local(error)),
    };
    let before = match &local_effective {
        Some(local) => match prepare_for_push(&prepared.path, local) {
            Ok(stripped) => stripped.text,
            Err(error) => return FileAction::Skipped(Skip::Local(error)),
        },
        None => empty_base(prepared.kind).to_string(),
    };
    let changes = match prepared.kind {
        FileKind::Settings => exec_changes(&before, &after),
        FileKind::Keymap => keymap_exec_changes(&before, &after),
        _ => Ok(Vec::new()),
    };
    match changes {
        Ok(changes) => {
            let approved = |change: &ExecChange| {
                options
                    .exec_approved
                    .iter()
                    .any(|(path, ok)| *path == prepared.path && ok == change)
            };
            if !changes.iter().all(approved) {
                return FileAction::NeedsExecConfirm {
                    changes,
                    dropped: dropped.clone(),
                };
            }
        }
        Err(error) => return FileAction::Skipped(Skip::Local(error)),
    }
    FileAction::Write {
        text: Redacted(text),
        base: FileBase::new(remote),
        backup: input.local.is_some(),
        merged,
        dropped: dropped.clone(),
        lost_hidden,
    }
}
