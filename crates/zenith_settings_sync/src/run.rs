//! One sync run (plan UI-56 56.5c-2): fetch the gist, open it, read the local files, plan, build
//! and seal the next payload, write the pulled files, send the PATCH, save the state.
//!
//! [`local_pass`] is the blocking middle: everything between the two network calls. It runs inside
//! one `background_spawn`, as do the state save and every other file call. Only the GitHub awaits
//! run on the foreground executor. Order inside a pass (decision O3): open and parse, read local,
//! plan, build and seal the next payload, and only then write local files, so a payload that
//! cannot be built never leaves half a pull behind.
//!
//! Paths a run cannot judge (a case clash, an unreadable file or folder, a kind that is switched
//! off) never reach the planner. Their remote entry and their base are carried over unchanged;
//! otherwise the PATCH would delete them from the gist (56.5c-1 contract 1).
//!
//! The extensions list is planned by `extensions::plan_extensions`. Its new base and ignore list
//! are saved like a push base: only once the PATCH landed (or none was needed), so a run that
//! lost a race starts again from this Mac's own ids.
//!
//! State is saved only when the local pass succeeded and the PATCH landed (or none was needed).
//! A failure after the pulled files were written leaves them without a saved base: the next run
//! settles them as `BaseOnly`.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use chrono::{DateTime, NaiveDateTime, Utc};
use gpui::{AppContext as _, AsyncApp};
use zeroize::Zeroizing;

use crate::{
    KEY_LEN, SALT_LEN, SyncSettings,
    apply::{Applied, ApplyError, LocalChange, LocalOp, apply_local},
    backup::{FsError, PrivateFs},
    classify::ExecChange,
    engine::{
        FileAction, FileInput, FilePlan, Generations, PlanOptions, Resolution, Rollback,
        RunOutcome, Sides, keep_blocked, keeps_older_copy, plan_run, resolve_conflict,
    },
    envelope::{Envelope, SyncError, open, seal},
    extensions::{ExtPlan, ExtSkip, LocalExtensions, plan_extensions},
    files::{FileKind, check_path},
    gist::CheckedGist,
    github::{GithubClient, GithubError},
    local_files::{LocalFile, LocalReadError, LocalSkip, case_clashes, config_root, read_local},
    payload::{Payload, PayloadError, parse_payload, written_at},
    private_fs::DiskPrivateFs,
    runtime::{Deps, WallClock, clock_time, github_status},
    state::{FileBase, SyncState, sha256_hex},
    status::{Failure, NeedsYou, Status},
    triggers::Seen,
    validators::validate_pulled,
};

#[cfg(test)]
mod extension_tests;
#[cfg(test)]
mod tests;

/// Gist writes that lose a race are tried again from the fetch, at most this often.
const MAX_TRIES: usize = 3;

/// The machine tag of a payload: the first 8 hex characters of SHA-256 of the host name.
pub(crate) fn machine_tag(hostname: &str) -> String {
    sha256_hex(hostname).chars().take(8).collect()
}

/// Why a path was kept out of the plan this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    /// Two spellings that differ only in case (one file on a case-insensitive disk).
    CaseClash,
    /// The local file could not be read.
    Unread(LocalSkip),
    /// The folder that holds it could not be listed.
    FolderUnread,
    /// Its kind is switched off, or the kind never syncs (templates).
    NotSynced,
}

/// Names the exact conflict the user saw: SHA-256 over the local, remote and base texts, each
/// length-prefixed (absent differs from empty). An answer counts only while the same three texts
/// are still there, so a file edited since the prompt asks again. `Debug` hides the hash: it is
/// derived from local text that may hold secrets.
#[derive(Clone, PartialEq, Eq)]
pub struct ConflictId(String);

impl fmt::Debug for ConflictId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConflictId").finish_non_exhaustive()
    }
}

impl ConflictId {
    fn of(input: &FileInput<'_>) -> Self {
        let part = |text: Option<&str>| match text {
            Some(text) => format!("+{}:{text}", text.len()),
            None => "-".to_string(),
        };
        let base = input.base.map(|base| base.base_text.as_str());
        Self(sha256_hex(
            &[part(input.local), part(input.remote), part(base)].concat(),
        ))
    }
}

/// Names the exact copy of the gist the user was shown (CWE-345): SHA-256 over the sync id,
/// generation, nonce and ciphertext of the envelope, each length-prefixed. The nonce is fresh for
/// every seal and the ciphertext ends in the authentication tag, so two sealed copies never share
/// it, even at the same generation. An accept counts only for the copy it was given for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyId(String);

impl CopyId {
    pub(crate) fn of(envelope: &Envelope) -> Self {
        let generation = envelope.generation.to_string();
        let part = |text: &str| format!("{}:{text}", text.len());
        Self(sha256_hex(
            &[
                part(&envelope.sync_id),
                part(&generation),
                part(&envelope.nonce),
                part(&envelope.ciphertext),
            ]
            .concat(),
        ))
    }
}

/// What the user answered, kept in memory only and handed to every run. Each answer is bound to
/// what it was given for, so a changed file or payload asks again: a resolution to its
/// [`ConflictId`], an approval to the exact change, a rollback to the generations and the copy
/// shown.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RunAnswers {
    pub resolutions: BTreeMap<String, (ConflictId, Resolution)>,
    pub exec_approved: Vec<(String, ExecChange)>,
    /// The rollback the user chose `Use it anyway` for: it counts only while the remote
    /// generation and the highest one seen are both still what was shown, and only together with
    /// `accept_copy`. It stays recorded across a run that fails for another reason (a network
    /// error, say) and then applies only to that same copy of the gist; sign-out, switch-off, a
    /// new refusal (`settle_rollback`) or a run that ends well (`settle`) clears it.
    pub accept_rollback: Option<Rollback>,
    /// The copy of the gist that was shown with `accept_rollback`: another copy at the same
    /// generations is not accepted.
    pub accept_copy: Option<CopyId>,
    /// `Keep this Mac's copy`: counts only together with `accept_rollback` and `accept_copy`. The
    /// run then republishes this Mac's files and never writes a local one.
    pub keep_local: bool,
}

impl RunAnswers {
    /// Drops what the finished run `sent` used up; an answer given while it ran stays. A
    /// resolution whose file now waits on an exec confirm stays: the approval is the next step.
    pub(crate) fn settle(&mut self, sent: &RunAnswers, plans: &[FilePlan]) {
        let waits = |path: &str| {
            plans.iter().any(|plan| {
                plan.path == path && matches!(plan.action, FileAction::NeedsExecConfirm { .. })
            })
        };
        self.resolutions
            .retain(|path, answer| sent.resolutions.get(path) != Some(answer) || waits(path));
        self.exec_approved
            .retain(|approved| !sent.exec_approved.contains(approved));
        // An accept answers the refusal it was given for; a run that ended well ends it.
        self.accept_rollback = None;
        self.accept_copy = None;
        self.keep_local = false;
    }

    pub(crate) fn settle_rollback(&mut self, sent: &RunAnswers) {
        if self.accept_rollback == sent.accept_rollback
            && self.accept_copy == sent.accept_copy
            && self.keep_local == sent.keep_local
        {
            self.accept_rollback = None;
            self.accept_copy = None;
            self.keep_local = false;
        }
    }
}

/// A conflict the run left open: the id of the texts shown, and which sides hold the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenConflict {
    pub id: ConflictId,
    pub sides: Sides,
}

/// What a run found and did, for the status item and the resolve dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub plans: Vec<FilePlan>,
    /// Each conflict still open: its id for `resolve_conflicts`, and which sides hold the file.
    pub conflict_ids: BTreeMap<String, OpenConflict>,
    pub carried: BTreeMap<String, Carry>,
    pub applied: Applied,
    /// A PATCH landed.
    pub pushed: bool,
    /// Ids on the synced list that this Mac may be offered (56.7b shows them). Never blocks the
    /// status.
    pub extension_offers: Vec<String>,
    /// Why the list was left alone, if it was.
    pub extension_skip: Option<ExtSkip>,
}

/// A run that finished: the state to keep in memory (it is on disk too) and what happened.
pub(crate) struct RunDone {
    pub state: SyncState,
    pub report: RunReport,
    /// What the settings files held when the run ended (for the echo check).
    pub seen: Seen,
    /// The extensions list was planned in full (`ExtPlan::applied`): the ignore answers the run
    /// sent are saved, and the uninstalls it took off the list are used up.
    pub ext_applied: bool,
    /// The ids of the uninstalls this run took off the list.
    pub ext_removed: Vec<String>,
}

impl RunDone {
    /// A conflict comes first, then a pull that waits for confirmation, else done.
    pub(crate) fn status(&self, now: NaiveDateTime) -> Status {
        let any =
            |test: fn(&FileAction) -> bool| self.report.plans.iter().any(|plan| test(&plan.action));
        if any(|action| matches!(action, FileAction::Conflict { .. })) {
            Status::NeedsYou(NeedsYou::Conflict)
        } else if any(|action| matches!(action, FileAction::NeedsExecConfirm { .. })) {
            Status::NeedsYou(NeedsYou::ConfirmExec)
        } else {
            Status::Synced(clock_time(now))
        }
    }
}

#[derive(Debug)]
pub(crate) enum RunError {
    Github(GithubError),
    /// The state names no gist or sync id.
    NotLinked,
    Open(SyncError),
    /// The decrypted payload is not valid.
    RemoteInvalid,
    /// What was refused, which copy of the gist it was, when that copy was saved
    /// (`Payload::written_at_text`), and the paths `Keep this Mac's copy` would refuse
    /// (`keep_blocked`).
    Rollback(Rollback, CopyId, Option<String>, Vec<String>),
    /// The settings folder is missing or not a real folder.
    Folder,
    TooManyFiles,
    Build(PayloadError),
    Seal(SyncError),
    Apply(ApplyError),
    KeptChanging,
    /// The state file could not be saved.
    State,
    /// Sync was switched off or the user signed out while the pass ran: nothing was written. The
    /// run's task is already dropped then, so this status is never shown. `Unexpected` is safe
    /// only because every place that sets the flag (`stop_triggers`) also drops or replaces the
    /// task; a new place that sets it without doing so would show this failure.
    Cancelled,
}

impl RunError {
    /// The fixed text this error shows; nothing a server or the OS said reaches it.
    pub(crate) fn status(&self, clock: &dyn WallClock) -> Status {
        match self {
            Self::Github(GithubError::NotFound) => Status::NeedsYou(NeedsYou::GistGone),
            Self::Github(GithubError::Envelope(SyncError::UnsupportedFormat(_)))
            | Self::Open(SyncError::UnsupportedFormat(_)) => {
                Status::NeedsYou(NeedsYou::UpdateZenith)
            }
            Self::Github(error) => github_status(error, clock),
            Self::NotLinked => Status::NeedsYou(NeedsYou::FinishSetup),
            Self::Open(SyncError::Decrypt) => Status::NeedsYou(NeedsYou::Passphrase),
            Self::Open(_) | Self::RemoteInvalid => Status::Failed(Failure::RemoteInvalid),
            Self::Rollback(..) => Status::NeedsYou(NeedsYou::Rollback),
            Self::Folder => Status::Failed(Failure::Folder),
            Self::TooManyFiles => Status::NeedsYou(NeedsYou::TooManyFiles),
            Self::Build(
                PayloadError::TooLarge | PayloadError::FileTooLarge(_) | PayloadError::TooManyFiles,
            )
            | Self::Seal(SyncError::TooLarge | SyncError::PayloadTooLarge) => {
                Status::Failed(Failure::TooLarge)
            }
            Self::Build(_) | Self::Seal(_) => Status::Failed(Failure::Unexpected),
            Self::Apply(ApplyError::Backup(_)) => Status::Failed(Failure::Backup),
            Self::Apply(ApplyError::Write { .. } | ApplyError::Path(_)) => {
                Status::Failed(Failure::LocalWrite)
            }
            Self::KeptChanging => Status::Failed(Failure::KeptChanging),
            Self::State => Status::Failed(Failure::StateWrite),
            Self::Cancelled => Status::Failed(Failure::Unexpected),
        }
    }
}

/// Everything [`local_pass`] needs; all of it borrowed, so a test can pass fakes.
pub(crate) struct LocalInputs<'a> {
    pub config_fs: &'a dyn PrivateFs,
    pub root: &'a Path,
    pub backups_fs: &'a dyn PrivateFs,
    pub backups_root: &'a Path,
    pub now: DateTime<Utc>,
    pub machine: &'a str,
    pub settings: &'a SyncSettings,
    pub key: &'a [u8; KEY_LEN],
    pub state: &'a SyncState,
    pub remote: &'a Envelope,
    /// Set when sync is switched off or the user signs out: checked once, before the first write.
    pub cancel: &'a AtomicBool,
    pub answers: &'a RunAnswers,
    /// What this Mac knows of its extensions; `None` when there is no extension store. The
    /// extensions kind being off is checked here, not by the caller.
    pub extensions: Option<&'a LocalExtensions>,
}

pub(crate) struct LocalPass {
    pub report: RunReport,
    /// The state with every pull applied (bases of written, deleted and agreeing files). It holds
    /// no push base and keeps the old `generation_seen`.
    pub work: SyncState,
    /// Bases to add once the PATCH landed: `None` removes the base of a deleted remote file.
    pub push_bases: BTreeMap<String, Option<FileBase>>,
    /// The sealed envelope to send; `None` when the remote already holds everything.
    pub next: Option<Envelope>,
    pub new_seen: u64,
    /// What each local file held when the pass ended, written files included.
    pub seen: Seen,
    /// The extensions verdict. Its `base` and `ignored` are not in `work`: they are saved after the
    /// PATCH landed.
    pub ext_plan: ExtPlan,
}

/// Why a path is kept out of the plan, if it is.
fn carry_reason(
    path: &str,
    clashes: &BTreeSet<String>,
    local: &BTreeMap<String, LocalFile>,
    skipped_folders: &[(FileKind, FsError)],
    settings: &SyncSettings,
) -> Option<Carry> {
    let kind = check_path(path).ok();
    if clashes.contains(path) {
        return Some(Carry::CaseClash);
    }
    if let Some(LocalFile::Skipped(skip)) = local.get(path) {
        return Some(Carry::Unread(*skip));
    }
    if kind.is_some_and(|kind| skipped_folders.iter().any(|(folder, _)| *folder == kind)) {
        return Some(Carry::FolderUnread);
    }
    (!kind.is_some_and(|kind| settings.syncs(kind))).then_some(Carry::NotSynced)
}

/// The blocking middle of a run; see the module docs for the order.
pub(crate) fn local_pass(inputs: &LocalInputs<'_>) -> Result<LocalPass, RunError> {
    let plain = open(inputs.key, inputs.remote).map_err(RunError::Open)?;
    let payload = parse_payload(&plain).map_err(|_| RunError::RemoteInvalid)?;
    let local =
        read_local(inputs.config_fs, inputs.root, inputs.settings).map_err(
            |error| match error {
                LocalReadError::TooManyFiles => RunError::TooManyFiles,
                LocalReadError::RootGone(_) => RunError::Folder,
            },
        )?;
    let state = inputs.state;

    let all: BTreeSet<&str> = local
        .files
        .keys()
        .map(String::as_str)
        .chain(payload.paths())
        .chain(state.files.keys().map(String::as_str))
        .collect();
    let clashes = case_clashes(all.iter().copied());
    let mut carried = BTreeMap::new();
    let mut inputs_by_path = BTreeMap::new();
    for path in all {
        if let Some(reason) = carry_reason(
            path,
            &clashes,
            &local.files,
            &local.skipped_folders,
            inputs.settings,
        ) {
            carried.insert(path.to_string(), reason);
            continue;
        }
        inputs_by_path.insert(
            path.to_string(),
            FileInput {
                local: match local.files.get(path) {
                    Some(LocalFile::Text(text)) => Some(text.as_str()),
                    _ => None,
                },
                remote: payload.text(path),
                base: state.files.get(path),
            },
        );
    }

    // `Use it anyway` counts only for the generations and the copy the user was shown.
    let shown = Rollback {
        remote: inputs.remote.generation,
        seen: state.generation_seen,
    };
    let copy = CopyId::of(inputs.remote);
    let accepted = inputs.answers.accept_rollback == Some(shown)
        && inputs.answers.accept_copy.as_ref() == Some(&copy);
    // The paths `Keep this Mac's copy` refuses: the planned ones, and a settings or keymap file this
    // Mac could not read, which stays the older copy's text like a missing one.
    let blocked_now = || {
        let mut blocked = keep_blocked(&inputs_by_path);
        blocked.extend(
            carried
                .iter()
                .filter(|(_, reason)| !matches!(reason, Carry::NotSynced))
                .filter(|(path, _)| {
                    keeps_older_copy(path, payload.text(path), state.files.get(*path))
                })
                .map(|(path, _)| path.clone()),
        );
        blocked
    };
    // `Keep this Mac's copy` is a `Use it anyway` that publishes this Mac's files; a file this Mac
    // shrank since its last sync stops it, here too, so one changed after the prompt is caught.
    let keep = accepted && inputs.answers.keep_local;
    if keep {
        let blocked = blocked_now();
        if !blocked.is_empty() {
            return Err(RunError::Rollback(
                shown,
                copy,
                payload.written_at_text(),
                blocked,
            ));
        }
    }
    let generations = Generations {
        seen: state.generation_seen,
        remote: inputs.remote.generation,
        accept_rollback: accepted,
    };
    // An accepted rollback is republished at a new generation, so every machine follows it.
    let reseal = accepted && generations.remote < generations.seen;
    // Executable-class changes wait for the user's approval: only what was approved is applied.
    let options = PlanOptions {
        validate: &validate_pulled,
        exec_approved: &inputs.answers.exec_approved,
    };
    let (mut plans, new_seen) = match plan_run(&generations, &inputs_by_path, &options) {
        RunOutcome::Rollback(rollback) => {
            return Err(RunError::Rollback(
                rollback,
                copy,
                payload.written_at_text(),
                blocked_now(),
            ));
        }
        RunOutcome::Files { plans, new_seen } => (plans, new_seen),
    };
    // A conflict whose id matches an answer is resolved; any other stays open and says its id.
    let mut conflict_ids = BTreeMap::new();
    for plan in &mut plans {
        // Keep: whatever would take the remote's side or wait for the user publishes this Mac's
        // file instead (or deletes the remote one this Mac lacks); nothing local is touched. A pull
        // that was skipped (the remote text failed a check) would reseal the older text, so it too.
        if keep
            && let Some(input) = inputs_by_path.get(&plan.path)
            && matches!(
                plan.action,
                FileAction::Write { .. }
                    | FileAction::DeleteLocal
                    | FileAction::NeedsExecConfirm { .. }
                    | FileAction::Conflict { .. }
                    | FileAction::Skipped(_)
            )
        {
            plan.action = resolve_conflict(
                &generations,
                &plan.path,
                input,
                &options,
                &Resolution::KeepLocal,
            )
            .map_err(|rollback| {
                RunError::Rollback(
                    rollback,
                    copy.clone(),
                    payload.written_at_text(),
                    blocked_now(),
                )
            })?;
            continue;
        }
        let (FileAction::Conflict { .. }, Some(input)) =
            (&plan.action, inputs_by_path.get(&plan.path))
        else {
            continue;
        };
        let id = ConflictId::of(input);
        if let Some((_, resolution)) = inputs
            .answers
            .resolutions
            .get(&plan.path)
            .filter(|(answered, _)| *answered == id)
        {
            plan.action = resolve_conflict(&generations, &plan.path, input, &options, resolution)
                .map_err(|rollback| {
                RunError::Rollback(
                    rollback,
                    copy.clone(),
                    payload.written_at_text(),
                    blocked_now(),
                )
            })?;
        }
        if matches!(plan.action, FileAction::Conflict { .. }) {
            conflict_ids.insert(
                plan.path.clone(),
                OpenConflict {
                    id,
                    sides: Sides::of(input),
                },
            );
        }
    }

    let ext_plan = plan_extensions(
        inputs.extensions.filter(|_| inputs.settings.extensions),
        payload.extensions(),
        &state.extensions_base,
        &state.extensions_ignored,
    );

    // The next payload: the remote's files, with each push set and each remote delete removed.
    let mut next_files: BTreeMap<String, String> = payload
        .paths()
        .filter_map(|path| Some((path.to_string(), payload.text(path)?.to_string())))
        .collect();
    let mut dirty = reseal || ext_plan.changed;
    for plan in &plans {
        match &plan.action {
            FileAction::Push { text } if next_files.get(&plan.path) != Some(text) => {
                next_files.insert(plan.path.clone(), text.clone());
                dirty = true;
            }
            FileAction::DeleteRemote => dirty |= next_files.remove(&plan.path).is_some(),
            _ => {}
        }
    }
    let next = if dirty {
        let body = Payload::build(
            &written_at(inputs.now),
            inputs.machine,
            next_files,
            ext_plan.remote.clone(),
        )
        .map_err(RunError::Build)?;
        let bytes = body.to_bytes().map_err(RunError::Build)?;
        let mut header = inputs.remote.header().map_err(RunError::Seal)?;
        header.generation = generations.next();
        Some(seal(inputs.key, &header, &bytes).map_err(RunError::Seal)?)
    } else {
        None
    };

    // Nothing is written for a session that has ended; the run's task is dropped by then, but
    // this pass may already be on its background thread.
    if inputs.cancel.load(Ordering::SeqCst) {
        return Err(RunError::Cancelled);
    }
    let mut changes = Vec::new();
    for plan in &plans {
        let expected = match local.files.get(&plan.path) {
            Some(LocalFile::Text(text)) => Some(text),
            _ => None,
        };
        // An unresolved conflict gets no op and no backup (O4); the user resolves it in 56.6.
        let op = match &plan.action {
            FileAction::Write { text, .. } => LocalOp::Write(text),
            FileAction::DeleteLocal => LocalOp::Delete,
            _ => continue,
        };
        changes.push(LocalChange {
            path: &plan.path,
            expected,
            op,
        });
    }
    let applied = apply_local(
        inputs.config_fs,
        inputs.root,
        inputs.backups_fs,
        inputs.backups_root,
        inputs.now,
        &changes,
    )
    .map_err(RunError::Apply)?;

    // A path that changed since it was read keeps its old base: the next run decides it again.
    let mut work = state.clone();
    let mut push_bases = BTreeMap::new();
    for plan in &plans {
        let done = applied.done.contains(&plan.path);
        match &plan.action {
            FileAction::SetBase { base } => set_base(&mut work, &plan.path, base.clone()),
            FileAction::Write { base, .. } if done => {
                set_base(&mut work, &plan.path, Some(base.clone()));
            }
            FileAction::DeleteLocal if done => set_base(&mut work, &plan.path, None),
            FileAction::Push { text } => {
                push_bases.insert(plan.path.clone(), Some(FileBase::new(text)));
            }
            FileAction::DeleteRemote => {
                push_bases.insert(plan.path.clone(), None);
            }
            _ => {}
        }
    }
    let seen = seen_after(&local.files, &plans, &applied);
    Ok(LocalPass {
        report: RunReport {
            plans,
            conflict_ids,
            carried,
            applied,
            pushed: false,
            extension_offers: ext_plan.offers.clone(),
            extension_skip: ext_plan.skip,
        },
        work,
        push_bases,
        next,
        new_seen,
        seen,
        ext_plan,
    })
}

/// The hash of each local file as the pass left it: what was read, then what was written or
/// deleted. A file that changed under the pass, or could not be read, is `None`.
fn seen_after(local: &BTreeMap<String, LocalFile>, plans: &[FilePlan], applied: &Applied) -> Seen {
    let mut seen: Seen = local
        .iter()
        .map(|(path, file)| {
            let hash = match file {
                LocalFile::Text(text) => Some(sha256_hex(text.as_str())),
                LocalFile::Skipped(_) => None,
            };
            (path.clone(), hash)
        })
        .collect();
    for plan in plans
        .iter()
        .filter(|plan| applied.done.contains(&plan.path))
    {
        match &plan.action {
            FileAction::Write { text, .. } => {
                seen.insert(plan.path.clone(), Some(sha256_hex(text.as_str())));
            }
            FileAction::DeleteLocal => {
                seen.remove(&plan.path);
            }
            _ => {}
        }
    }
    for path in &applied.changed {
        seen.insert(path.clone(), None);
    }
    seen
}

fn set_base(state: &mut SyncState, path: &str, base: Option<FileBase>) {
    match base {
        Some(base) => {
            state.files.insert(path.to_string(), base);
        }
        None => {
            state.files.remove(path);
        }
    }
}

/// A PATCH that may have landed: the answer was lost (network) or a 5xx.
pub(crate) fn is_unclear(error: &GithubError) -> bool {
    matches!(error, GithubError::Network | GithubError::Status(500..=599))
}

/// Sends `next` as the one write `gist` allows. An unclear answer is settled by one more GET: the
/// PATCH counts as landed if the gist now holds exactly `next`; otherwise the first error stands.
/// `RemoteChanged` comes back as it is: the caller decides whether to start over.
pub(crate) async fn update_or_confirm(
    client: &GithubClient,
    gist: CheckedGist,
    next: &Envelope,
    gist_id: &str,
    sync_id: &str,
) -> Result<(), GithubError> {
    match client.update_gist(gist, next).await {
        Ok(_) => Ok(()),
        Err(error) if is_unclear(&error) => {
            // The PATCH may have landed: it did if the gist now holds our envelope.
            let landed = client
                .fetch_gist(gist_id, sync_id)
                .await
                .is_ok_and(|checked| checked.envelope() == next);
            if landed { Ok(()) } else { Err(error) }
        }
        Err(error) => Err(error),
    }
}

/// Everything the blocking pass owns, so it can move into `background_spawn`.
struct PassJob {
    config_dir: PathBuf,
    backups_fs: Arc<dyn PrivateFs + Send + Sync>,
    backups_root: PathBuf,
    now: DateTime<Utc>,
    machine: String,
    settings: SyncSettings,
    key: Zeroizing<[u8; KEY_LEN]>,
    state: SyncState,
    remote: Envelope,
    cancel: Arc<AtomicBool>,
    answers: RunAnswers,
    extensions: Option<LocalExtensions>,
    /// Set once the gist's envelope opened with the key (whatever the pass did after).
    opened: Arc<AtomicBool>,
}

impl PassJob {
    fn run(self) -> Result<LocalPass, RunError> {
        let root = config_root(&self.config_dir).map_err(|_| RunError::Folder)?;
        let config_fs = DiskPrivateFs::new(root.clone()).map_err(|_| RunError::Folder)?;
        let result = local_pass(&LocalInputs {
            config_fs: &config_fs,
            root: &root,
            backups_fs: self.backups_fs.as_ref(),
            backups_root: &self.backups_root,
            now: self.now,
            machine: &self.machine,
            settings: &self.settings,
            key: &self.key,
            state: &self.state,
            remote: &self.remote,
            cancel: &self.cancel,
            answers: &self.answers,
            extensions: self.extensions.as_ref(),
        });
        // Only a failed decrypt leaves the question of the key open.
        if !matches!(result, Err(RunError::Open(_))) {
            self.opened.store(true, Ordering::SeqCst);
        }
        result
    }
}

/// One run, at most `MAX_TRIES` fetch, pass and write rounds. Every file call is on the
/// background executor.
/// `opened` is set as soon as a pass opened the gist's envelope with `key`, whatever
/// the run ends with (a conflict, a confirmation, a rollback, a failed write).
pub(crate) async fn run(
    deps: &Deps,
    client: &GithubClient,
    state: SyncState,
    key: Zeroizing<[u8; KEY_LEN]>,
    settings: SyncSettings,
    cancel: Arc<AtomicBool>,
    answers: RunAnswers,
    opened: Arc<AtomicBool>,
    seen_salt: Arc<Mutex<Option<[u8; SALT_LEN]>>>,
    extensions: Option<LocalExtensions>,
    cx: &mut AsyncApp,
) -> Result<RunDone, RunError> {
    let (Some(gist_id), Some(sync_id)) = (state.gist_id.clone(), state.sync_id.clone()) else {
        return Err(RunError::NotLinked);
    };
    let mut work = state;
    for _ in 0..MAX_TRIES {
        let gist = client
            .fetch_gist(&gist_id, &sync_id)
            .await
            .map_err(RunError::Github)?;
        // The salt is public: it tells whether the copy is the one a passphrase change wrote.
        if let (Ok(header), Ok(mut slot)) = (gist.envelope().header(), seen_salt.lock()) {
            *slot = Some(header.salt);
        }
        let job = PassJob {
            config_dir: deps.config_dir.clone(),
            backups_fs: deps.state_fs.clone(),
            backups_root: deps.state_dir.join("backups"),
            now: deps.clock.utc(),
            machine: deps.machine.clone(),
            settings,
            key: key.clone(),
            state: work,
            remote: gist.envelope().clone(),
            cancel: cancel.clone(),
            answers: answers.clone(),
            extensions: extensions.clone(),
            opened: opened.clone(),
        };
        let LocalPass {
            mut report,
            work: pulled,
            push_bases,
            next,
            new_seen,
            seen: seen_files,
            ext_plan,
        } = cx.background_spawn(async move { job.run() }).await?;
        let mut seen = new_seen;
        let mut bases = BTreeMap::new();
        if let Some(next) = next {
            match update_or_confirm(client, gist, &next, &gist_id, &sync_id).await {
                Ok(()) => {}
                Err(GithubError::RemoteChanged) => {
                    work = pulled;
                    continue;
                }
                Err(error) => return Err(RunError::Github(error)),
            }
            report.pushed = true;
            seen = next.generation;
            bases = push_bases;
        }
        let mut saved = pulled;
        for (path, base) in bases {
            set_base(&mut saved, &path, base);
        }
        saved.extensions_base = ext_plan.base;
        saved.extensions_ignored = ext_plan.ignored;
        saved.generation_seen = seen;
        let fs = deps.state_fs.clone();
        let dir = deps.state_dir.clone();
        let (saved, result) = cx
            .background_spawn(async move {
                let result = saved.save(fs.as_ref(), &dir);
                (saved, result)
            })
            .await;
        result.map_err(|_| RunError::State)?;
        return Ok(RunDone {
            state: saved,
            report,
            seen: seen_files,
            ext_applied: ext_plan.applied,
            ext_removed: ext_plan.removed,
        });
    }
    Err(RunError::KeptChanging)
}
