//! One inspection or fix run per project: what it does, how far it is and what failed.
//! The palette actions and the Problems panel both go through it, so both can stop it.

use crate::{
    Analyzer, InspectionSettings, Running,
    fix::{self, FixedFile},
};
use gpui::{
    App, AppContext as _, Context, Entity, EntityId, Global, Instant, Subscription, Task,
    WeakEntity,
};
use language::Buffer;
use project::{
    Project, WorktreeId,
    trusted_worktrees::{PathTrust, TrustedWorktrees, TrustedWorktreesEvent},
};
use settings::Settings as _;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};
use workspace::Workspace;

/// Why a run is refused while another one is active.
pub(crate) const BUSY: &str =
    "An inspection is already running. Stop it in the Problems panel first.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    CurrentFile,
    Project,
    SinceBranch,
    ChangedFiles,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Job {
    #[default]
    Inspect,
    Fix,
    UndoFix,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    /// Finding the files to run on.
    Listing,
    Running,
    Finished(Duration),
    Stopped,
}

/// Why an analyzer failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The tool's exit code, when it ran to an end.
    pub code: Option<i32>,
    pub text: String,
}

/// What a "since branch" run compares with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    pub name: String,
    /// The full commit id.
    pub merge_base: Option<String>,
    /// Whether PHPStan's baseline file is applied.
    pub baseline: bool,
}

#[derive(Default)]
pub struct InspectionRun {
    /// `None` for a run on a folder or a re-run after the branch switch.
    pub scope: Option<Scope>,
    pub job: Job,
    pub phase: Phase,
    pub files: Vec<(WorktreeId, PathBuf)>,
    pub done: usize,
    /// The analyzers of the run, each with its first failure.
    pub analyzers: Vec<(Analyzer, Option<Failure>)>,
    pub base: Option<Result<Base, String>>,
    /// Why the files of a run could not all be listed.
    pub listing_error: Option<String>,
    /// The files a fix is saving now; saving them starts no run of its own.
    pub(crate) saving: HashSet<PathBuf>,
    /// What the last fix changed, for its undo.
    pub(crate) fixed: Vec<FixedFile>,
    /// `fixed` is still the fix before the running one.
    pub(crate) stale_fixed: bool,
    /// Buffers whose file a failed save damaged: they hold the only good text.
    pub(crate) kept: Vec<Entity<Buffer>>,
    /// Where a stopped fix says what it had done.
    pub(crate) workspace: Option<WeakEntity<Workspace>>,
    _task: Option<Task<()>>,
    _trust: Option<Subscription>,
    /// The trusted worktrees of the run: losing trust in one of them stops it.
    worktrees: HashSet<WorktreeId>,
    started: Option<Instant>,
}

impl InspectionRun {
    pub fn is_running(&self) -> bool {
        matches!(self.phase, Phase::Listing | Phase::Running)
    }

    /// The files are known and the tools start.
    pub fn begin(&mut self, files: Vec<(WorktreeId, PathBuf)>, cx: &mut Context<Self>) {
        self.files = files;
        self.done = 0;
        self.phase = Phase::Running;
        if self.started.is_none() {
            self.started = Some(cx.background_executor().now());
        }
        cx.notify();
    }

    pub fn file_done(&mut self, cx: &mut Context<Self>) {
        self.done += 1;
        cx.notify();
    }

    /// Keeps the first failure of each analyzer.
    pub fn fail(&mut self, analyzer: Analyzer, failure: Failure, cx: &mut Context<Self>) {
        match self.analyzers.iter_mut().find(|(ran, _)| *ran == analyzer) {
            Some((_, first)) => {
                if first.is_none() {
                    *first = Some(failure);
                }
            }
            None => self.analyzers.push((analyzer, Some(failure))),
        }
        cx.notify();
    }

    /// Leaves the task alone: the task itself calls this, and must not drop itself.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        if !self.is_running() {
            return;
        }
        let now = cx.background_executor().now();
        let elapsed = self
            .started
            .map_or(Duration::ZERO, |started| now.duration_since(started));
        self.phase = Phase::Finished(elapsed);
        cx.notify();
    }

    /// Ends the run and, by dropping its task, the tools it started.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.is_running() {
            return;
        }
        self._task = None;
        self._trust = None;
        self.phase = Phase::Stopped;
        if self.job == Job::Fix
            && !self.stale_fixed
            && !self.fixed.is_empty()
            && let Some(workspace) = self.workspace.take()
        {
            let done = self.fixed.len();
            // Later: the caller may be in the middle of updating the workspace.
            cx.defer(move |cx| {
                // Gone when the window closed.
                workspace
                    .update(cx, |workspace, cx| fix::notify_stopped(workspace, done, cx))
                    .ok();
            });
        }
        cx.notify();
    }

    fn reset(&mut self, scope: Option<Scope>, job: Job, cx: &mut Context<Self>) {
        // A fix keeps what the panel shows about the inspection before it.
        if job == Job::Inspect {
            self.scope = scope;
            self.base = None;
            self.listing_error = None;
        }
        self.job = job;
        self.phase = Phase::Listing;
        self.files.clear();
        self.done = 0;
        self.analyzers = InspectionSettings::get_global(cx)
            .analyzers()
            .into_iter()
            .map(|analyzer| (analyzer, None))
            .collect();
        self.started = Some(cx.background_executor().now());
        cx.notify();
    }

    fn on_trust(&mut self, event: &TrustedWorktreesEvent, cx: &mut Context<Self>) {
        // The trust gate is not asked here: asking can send this event again.
        if let TrustedWorktreesEvent::Restricted(_, paths) = event
            && paths
                .iter()
                .any(|path| matches!(path, PathTrust::Worktree(id) if self.worktrees.contains(id)))
        {
            self.stop(cx);
        }
    }
}

/// One run state per project.
#[derive(Default)]
struct Runs(HashMap<EntityId, Entity<InspectionRun>>);

impl Global for Runs {}

/// Set by `init` when inspections are switched on.
pub(crate) struct Enabled;

impl Global for Enabled {}

/// Whether inspections are switched on, so there is something to run.
pub fn available(cx: &App) -> bool {
    cx.has_global::<Enabled>()
}

/// The run state of `project`.
pub fn run_state(project: &Entity<Project>, cx: &mut App) -> Entity<InspectionRun> {
    let id = project.entity_id();
    if let Some(state) = existing(id, cx) {
        return state;
    }
    let state = cx.new(|_| InspectionRun::default());
    cx.default_global::<Runs>().0.insert(id, state.clone());
    state
}

pub(crate) fn existing(project: EntityId, cx: &App) -> Option<Entity<InspectionRun>> {
    cx.try_global::<Runs>()
        .and_then(|runs| runs.0.get(&project).cloned())
}

/// Whether a fix or its undo is under way, which no other run may replace.
pub(crate) fn is_fixing(project: &Entity<Project>, cx: &App) -> bool {
    existing(project.entity_id(), cx).is_some_and(|state| {
        let run = state.read(cx);
        run.is_running() && run.job != Job::Inspect
    })
}

/// Starts a run; the caller then hands its task to [`set_task`]. `None` while another
/// run is active, unless `replace` is given and that one only inspects.
pub(crate) fn start(
    project: &Entity<Project>,
    scope: Option<Scope>,
    job: Job,
    replace: bool,
    cx: &mut App,
) -> Option<Entity<InspectionRun>> {
    let state = run_state(project, cx);
    let run = state.read(cx);
    if run.is_running() && !(replace && run.job == Job::Inspect) {
        return None;
    }
    let worktrees: Vec<WorktreeId> = project
        .read(cx)
        .visible_worktrees(cx)
        .map(|worktree| worktree.read(cx).id())
        .collect();
    let trusted: HashSet<WorktreeId> = worktrees
        .into_iter()
        .filter(|id| zenith_php_tools::worktree_trusted(project, *id, cx))
        .collect();
    let store = TrustedWorktrees::try_get_global(cx);
    state.update(cx, |run, cx| {
        // Dropping the replaced run's task ends its tools.
        run._task = None;
        run.reset(scope, job, cx);
        run.worktrees = trusted;
        run._trust = store.map(|store| {
            cx.subscribe(&store, |run: &mut InspectionRun, _, event, cx| {
                run.on_trust(event, cx)
            })
        });
    });
    Some(state)
}

pub(crate) fn set_task(state: &Entity<InspectionRun>, task: Task<()>, cx: &mut App) {
    state.update(cx, |run, _| run._task = Some(task));
}

/// The project's window closed: its runs end and their state is forgotten.
pub(crate) fn release(project: EntityId, cx: &mut App) {
    if let Some(state) = cx.default_global::<Runs>().0.remove(&project) {
        state.update(cx, |run, cx| run.stop(cx));
    }
    drop_on_save(project, cx);
}

/// Drops the runs that saving a file of `project` started, which ends their tools.
pub(crate) fn drop_on_save(project: EntityId, cx: &mut App) {
    cx.default_global::<Running>()
        .tasks
        .retain(|(id, _), _| *id != project);
}
