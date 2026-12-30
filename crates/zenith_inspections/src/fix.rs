//! Fix All and its undo. PHPCBF never touches the project's file: it fixes a copy in a
//! folder the tools can't write, and Zenith applies the difference to the buffer and
//! saves it, after checking again that neither the buffer nor the file changed meanwhile.

use crate::{
    FixOutcome, InspectionRun, InspectionSettings, Job, PHP_FILE_MAX, Report, buffer_path,
    failure_text, fix_outcome, inspect_path_with, new_since_branch, notify, phpcbf_command,
    profile_bin, refuse_busy, run_limited_each, run_state, since_base_for, tool_environment,
    tool_process, worktree_folder,
};
use anyhow::{Context as _, Result};
use editor::Editor;
use futures::channel::oneshot;
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, AsyncWindowContext, Entity, WeakEntity,
};
use language::{Buffer, Diff};
use project::{Project, ProjectPath, WorktreeId};
use settings::Settings as _;
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
    sync::Arc,
};
use text::{LineEnding, Rope, TransactionId};
use ui::Color;
use util::{ResultExt as _, rel_path::RelPath};
use workspace::Workspace;

const BOM: char = '\u{feff}';

/// Said when a save failed and left the file other than it was.
const DAMAGED: &str = "the file on disk is damaged or unreadable; its text is kept, unsaved, \
                       in the open project: open it and save it";

/// Whether a buffer is still at the version it had when this was made.
type Unchanged = Box<dyn Fn(&Buffer) -> bool>;

pub(crate) fn unchanged_since(buffer: &Buffer) -> Unchanged {
    let version = buffer.version();
    Box::new(move |buffer: &Buffer| buffer.version() == version)
}

/// A file of the last fix, kept until the next one so that it can be undone.
pub(crate) struct FixedFile {
    worktree_id: WorktreeId,
    path: PathBuf,
    /// Held, so that a closed file keeps its undo history.
    buffer: Entity<Buffer>,
    /// `None` when only the line endings changed.
    transaction: Option<TransactionId>,
    line_ending: LineEnding,
    unchanged: Unchanged,
}

/// What became of one file.
pub(crate) enum Outcome {
    Done,
    /// Fixed, with findings left that need a hand.
    DoneInPart,
    Nothing,
    Unsaved,
    MixedEndings,
    Changed,
    Linked,
    ReadOnly,
    Untrusted,
    /// An undo of a file a failed save damaged, not saved since.
    NotRestored,
    Failed(String),
}

#[derive(Default)]
struct Tally {
    done: usize,
    in_part: usize,
    unsaved: usize,
    mixed: usize,
    changed: usize,
    linked: usize,
    read_only: usize,
    untrusted: usize,
    unrestored: usize,
    failed: Vec<String>,
}

impl Tally {
    fn add(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Done => self.done += 1,
            Outcome::DoneInPart => {
                self.done += 1;
                self.in_part += 1;
            }
            Outcome::Nothing => {}
            Outcome::Unsaved => self.unsaved += 1,
            Outcome::MixedEndings => self.mixed += 1,
            Outcome::Changed => self.changed += 1,
            Outcome::Linked => self.linked += 1,
            Outcome::ReadOnly => self.read_only += 1,
            Outcome::Untrusted => self.untrusted += 1,
            Outcome::NotRestored => self.unrestored += 1,
            Outcome::Failed(message) => self.failed.push(message),
        }
    }

    fn color(&self) -> Color {
        if !self.failed.is_empty() {
            Color::Error
        } else if self.done > 0 {
            Color::Success
        } else {
            Color::Accent
        }
    }

    /// "PHPCBF fixed 2 files.", then a sentence for each reason a file was left.
    fn message(&self, start: &str, changed_one: &str, changed_many: &str) -> String {
        let count = match self.done {
            0 => "no files".to_string(),
            1 => "1 file".to_string(),
            count => format!("{count} files"),
        };
        let mut message = format!("{start} {count}.");
        let reasons = [
            (
                self.unsaved,
                "with unsaved edits was left alone",
                "with unsaved edits were left alone",
            ),
            (
                self.mixed,
                "has mixed line endings and was left alone. \
                 Convert it to one line ending, then run again",
                "have mixed line endings and were left alone. \
                 Convert them to one line ending, then run again",
            ),
            (self.changed, changed_one, changed_many),
            (
                self.linked,
                "is a link and was left alone",
                "are links and were left alone",
            ),
            (
                self.read_only,
                "is read-only and was left alone",
                "are read-only and were left alone",
            ),
            (
                self.untrusted,
                "is not trusted and was left alone",
                "are not trusted and were left alone",
            ),
            (
                self.unrestored,
                "could not be restored yet and is kept unsaved",
                "could not be restored yet and are kept unsaved",
            ),
        ];
        for (count, one, many) in reasons {
            match count {
                0 => {}
                1 => message.push_str(&format!(" 1 file {one}.")),
                count => message.push_str(&format!(" {count} files {many}.")),
            }
        }
        match self.failed.as_slice() {
            [] => {}
            [first] => message.push_str(&format!(" 1 file could not be fixed: {first}")),
            [first, ..] => message.push_str(&format!(
                " {} files could not be fixed. First: {first}",
                self.failed.len()
            )),
        }
        message
    }

    fn fix_message(&self) -> String {
        self.message(
            "PHPCBF fixed",
            "changed while PHPCBF ran and was left alone",
            "changed while PHPCBF ran and were left alone",
        )
    }

    /// What "PHPCBF: fix the whole file" says about its one file.
    fn one_file_message(&self) -> String {
        let left = self.unsaved
            + self.mixed
            + self.changed
            + self.linked
            + self.read_only
            + self.untrusted;
        if let Some(error) = self.failed.first() {
            format!("PHPCBF failed: {error}")
        } else if self.in_part > 0 {
            "PHPCBF fixed what it could; some problems need a hand.".to_string()
        } else if self.done > 0 {
            "PHPCBF fixed the file.".to_string()
        } else if left == 0 {
            "PHPCBF found nothing it can fix.".to_string()
        } else {
            self.fix_message()
        }
    }

    fn undo_message(&self) -> String {
        self.message(
            "Undid the fix in",
            "changed since the fix and was left alone",
            "changed since the fix and were left alone",
        )
    }
}

/// The PHP and tool folders of one fix.
struct Tools {
    php: PathBuf,
    path_dirs: Vec<PathBuf>,
}

/// What one file of a fix or an undo works with.
#[derive(Clone)]
pub(crate) struct Shared {
    pub(crate) project: Entity<Project>,
    pub(crate) state: Entity<InspectionRun>,
    pub(crate) workspace: WeakEntity<Workspace>,
    pub(crate) window: AnyWindowHandle,
}

type Bases = HashMap<WorktreeId, new_since_branch::SharedBase>;

fn bases_for(project: &Entity<Project>, files: &[(WorktreeId, PathBuf)], cx: &mut App) -> Bases {
    let folders: HashSet<WorktreeId> = files.iter().map(|(id, _)| *id).collect();
    folders
        .into_iter()
        .filter_map(|id| Some((id, since_base_for(project, id, cx)?)))
        .collect()
}

/// Fixes `files` with PHPCBF: each through its buffer, never in place.
pub fn fix_files(
    workspace: &mut Workspace,
    files: Vec<(WorktreeId, PathBuf)>,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    fix_and_say(workspace, files, Tally::fix_message, window, cx)
}

/// [`fix_files`] for the one file of "PHPCBF: fix the whole file".
pub(crate) fn fix_the_file(
    workspace: &mut Workspace,
    file: (WorktreeId, PathBuf),
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    fix_and_say(workspace, vec![file], Tally::one_file_message, window, cx)
}

fn fix_and_say(
    workspace: &mut Workspace,
    files: Vec<(WorktreeId, PathBuf)>,
    message: fn(&Tally) -> String,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    if !project.read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    let mut seen = HashSet::new();
    let files: Vec<(WorktreeId, PathBuf)> = files
        .into_iter()
        .filter(|(_, path)| path.extension().is_some_and(|extension| extension == "php"))
        .filter(|file| seen.insert(file.clone()))
        .collect();
    let Some(state) = run_state::start(&project, None, Job::Fix, false, cx) else {
        return refuse_busy(workspace, cx);
    };
    let weak = cx.weak_entity();
    state.update(cx, |run, cx| {
        run.workspace = Some(weak);
        run.stale_fixed = true;
        run.begin(files.clone(), cx);
    });
    let bases = bases_for(&project, &files, cx);
    let environment = tool_environment(cx);
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let handle = window.window_handle();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        let executor = cx.background_executor().clone();
        let tools = cx
            .background_spawn(async move {
                zenith_php_tools::find_php(&executor, &environment.php_candidates)
                    .await
                    .map(|(php, _)| {
                        Arc::new(Tools {
                            php,
                            path_dirs: environment.path_dirs,
                        })
                    })
            })
            .await;
        let Some(tools) = tools else {
            run.update(cx, |run, cx| run.finish(cx));
            workspace
                .update(cx, |workspace, cx| {
                    let message = "PHPCBF failed: PHP was not found".to_string();
                    notify(workspace, message, Color::Error, cx)
                })
                .log_err();
            return;
        };
        let shared = Shared {
            project,
            state: run.clone(),
            workspace: workspace.clone(),
            window: handle,
        };
        let jobs: Vec<_> = files
            .into_iter()
            .map(|(worktree_id, path)| {
                let (shared, tools, mut cx) = (shared.clone(), tools.clone(), cx.clone());
                let base = bases.get(&worktree_id).cloned();
                move || async move {
                    fix_one(&shared, worktree_id, &path, tools, base, &mut cx)
                        .await
                        .unwrap_or_else(|error| failed(&path, &error))
                }
            })
            .collect();
        let mut tally = Tally::default();
        run_limited_each(jobs, max_parallel, |outcome| {
            run.update(cx, |run, cx| run.file_done(cx));
            tally.add(outcome);
        })
        .await;
        run.update(cx, |run, cx| run.finish(cx));
        workspace
            .update(cx, |workspace, cx| {
                let undo = tally.done > 0;
                notify_summary(workspace, message(&tally), tally.color(), undo, cx)
            })
            .log_err();
    });
    run_state::set_task(&state, task, cx);
}

/// Puts back what the last fix changed, in the files not changed since.
pub fn undo_last_fix(
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    let current = run_state::run_state(&project, cx);
    if current.read(cx).is_running() {
        return refuse_busy(workspace, cx);
    }
    let files: Vec<(WorktreeId, PathBuf)> = current
        .read(cx)
        .fixed
        .iter()
        .map(|file| (file.worktree_id, file.path.clone()))
        .collect();
    if files.is_empty() {
        return notify(
            workspace,
            "There is no fix to undo.".into(),
            Color::Accent,
            cx,
        );
    }
    let Some(state) = run_state::start(&project, None, Job::UndoFix, false, cx) else {
        return refuse_busy(workspace, cx);
    };
    state.update(cx, |run, cx| run.begin(files.clone(), cx));
    let bases = bases_for(&project, &files, cx);
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let handle = window.window_handle();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        let shared = Shared {
            project,
            state: run.clone(),
            workspace: workspace.clone(),
            window: handle,
        };
        let jobs: Vec<_> = files
            .into_iter()
            .map(|(worktree_id, path)| {
                let (shared, mut cx) = (shared.clone(), cx.clone());
                let base = bases.get(&worktree_id).cloned();
                move || async move {
                    undo_one(&shared, worktree_id, &path, base, &mut cx)
                        .await
                        .unwrap_or_else(|error| failed(&path, &error))
                }
            })
            .collect();
        let mut tally = Tally::default();
        run_limited_each(jobs, max_parallel, |outcome| {
            run.update(cx, |run, cx| run.file_done(cx));
            tally.add(outcome);
        })
        .await;
        run.update(cx, |run, cx| run.finish(cx));
        workspace
            .update(cx, |workspace, cx| {
                notify_summary(workspace, tally.undo_message(), tally.color(), false, cx)
            })
            .log_err();
    });
    run_state::set_task(&state, task, cx);
}

fn failed(path: &Path, error: &anyhow::Error) -> Outcome {
    log::warn!("phpcbf: {}: {error:#}", path.display());
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    Outcome::Failed(format!("{name}: {error:#}"))
}

/// The buffer's text as it is written to disk.
fn disk_text(rope: &Rope, line_ending: LineEnding, has_bom: bool) -> String {
    let mut text = String::new();
    if has_bom {
        text.push(BOM);
    }
    text.extend(text::chunks_with_line_ending(rope, line_ending));
    text
}

/// From the first line break of the whole text: [`LineEnding::detect`] only looks at
/// the start, and would turn a CRLF file with a long first line into LF.
fn ending_of(text: &str) -> Option<LineEnding> {
    let before = &text[..text.find('\n')?];
    Some(if before.ends_with('\r') {
        LineEnding::Windows
    } else {
        LineEnding::Unix
    })
}

/// The text PHPCBF left in `copy`, if it can be the fixed form of `input`.
fn fixed_text(copy: &Path, input: &str) -> Result<String> {
    let bytes =
        zenith_php_tools::read_regular(copy, PHP_FILE_MAX + 1).context("PHPCBF left no file")?;
    anyhow::ensure!(
        bytes.len() as u64 <= PHP_FILE_MAX,
        "PHPCBF wrote a file too big to apply"
    );
    let text = String::from_utf8(bytes).context("PHPCBF wrote text that is not UTF-8")?;
    anyhow::ensure!(!text.contains('\0'), "PHPCBF wrote a NUL byte");
    anyhow::ensure!(!text.is_empty() || input.is_empty(), "PHPCBF wrote no text");
    Ok(text)
}

/// Runs PHPCBF on a copy of `input`, the text of `file`, and returns the text it made.
/// The fixed text, and whether findings are left that need a hand.
async fn fix_copy(root: &Path, file: &Path, input: &str, tools: &Tools) -> Result<(String, bool)> {
    let relative = file
        .strip_prefix(root)
        .context("the file is outside the project folder")?;
    anyhow::ensure!(
        relative
            .components()
            .all(|part| matches!(part, Component::Normal(_))),
        "the file's path is not a plain one"
    );
    // Removed when dropped, so also when the run is stopped.
    let folder = tool_process::copy_dir(root).context("making a folder for the copy")?;
    let copy = folder.path().join(relative);
    if let Some(parent) = copy.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&copy, input)?;
    let managed = profile_bin(root);
    let (program, args) = phpcbf_command(
        root,
        &copy,
        &tools.php,
        managed.as_deref(),
        &tools.path_dirs,
    )
    .context("phpcbf is not installed for this project")?;
    let output = tool_process::output_in(&program, args, root, folder.path(), Some(&copy))
        .await
        .context("running phpcbf")?;
    let outcome = fix_outcome(output.status.code()).with_context(|| failure_text(&output))?;
    Ok((fixed_text(&copy, input)?, outcome == FixOutcome::FixedSome))
}

/// What PHPCBF made of the copy.
enum Copied {
    Linked,
    MixedEndings,
    Same,
    Changed {
        input: String,
        output: String,
        in_part: bool,
    },
}

/// Whether the two differ, and in their line endings only.
fn only_endings_differ(disk: &str, input: &str) -> bool {
    let unix = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
    disk != input && unix(disk) == unix(input)
}

/// The file system side of one file's fix.
async fn copy_and_fix(
    root: &Path,
    path: &Path,
    input: String,
    disk: Option<String>,
    tools: &Tools,
) -> Result<Copied> {
    anyhow::ensure!(
        input.len() as u64 <= PHP_FILE_MAX,
        "the file is too big to fix"
    );
    if let Err(error) = tool_process::unlinked(root, path) {
        // A file that is not there is not a link.
        if std::fs::symlink_metadata(path).is_err() {
            return Err(error);
        }
        return Ok(Copied::Linked);
    }
    // The buffer has one kind of line ending, so saving it would change the others.
    if disk.is_some_and(|disk| only_endings_differ(&disk, &input)) {
        return Ok(Copied::MixedEndings);
    }
    let (output, in_part) = fix_copy(root, path, &input, tools).await?;
    Ok(if output == input {
        Copied::Same
    } else {
        Copied::Changed {
            input,
            output,
            in_part,
        }
    })
}

async fn fix_one(
    shared: &Shared,
    worktree_id: WorktreeId,
    path: &Path,
    tools: Arc<Tools>,
    base: Option<new_since_branch::SharedBase>,
    cx: &mut AsyncWindowContext,
) -> Result<Outcome> {
    let project = &shared.project;
    let found = cx.update(|_, cx| -> Result<Option<(PathBuf, ProjectPath)>> {
        if !zenith_php_tools::worktree_trusted(project, worktree_id, cx) {
            return Ok(None);
        }
        let project = project.read(cx);
        let worktree = project
            .worktree_for_id(worktree_id, cx)
            .context("the folder is gone")?;
        // Built from the given folder: a search would find an outer folder first.
        let folder = worktree.read(cx);
        let relative = path
            .strip_prefix(folder.abs_path())
            .context("the file is not in the project")?;
        let project_path = ProjectPath {
            worktree_id,
            path: RelPath::new(relative, folder.path_style())?.into_arc(),
        };
        Ok(Some((worktree_folder(&worktree, cx), project_path)))
    })??;
    let Some((root, project_path)) = found else {
        return Ok(Outcome::Untrusted);
    };
    let buffer = project
        .update(cx, |project, cx| project.open_buffer(project_path, cx))
        .await?;

    let opened = buffer.read_with(cx, |buffer, _| {
        if buffer.is_dirty() || buffer.has_conflict() {
            return Err(Outcome::Unsaved);
        }
        if buffer.read_only() {
            return Err(Outcome::ReadOnly);
        }
        Ok((
            buffer.encoding().name(),
            unchanged_since(buffer),
            buffer.as_rope().clone(),
            buffer.line_ending(),
            buffer.has_bom(),
        ))
    });
    let (encoding, unchanged, rope, line_ending, has_bom) = match opened {
        Ok(opened) => opened,
        Err(outcome) => return Ok(outcome),
    };
    anyhow::ensure!(encoding == "UTF-8", "the file is not UTF-8");

    let disk = disk_contents(project, path, cx).await;
    let copied = cx
        .background_spawn({
            let path = path.to_path_buf();
            async move {
                let input = disk_text(&rope, line_ending, has_bom);
                copy_and_fix(&root, &path, input, disk, &tools).await
            }
        })
        .await?;
    let (input, output, in_part) = match copied {
        Copied::Linked => return Ok(Outcome::Linked),
        Copied::MixedEndings => return Ok(Outcome::MixedEndings),
        Copied::Same => return Ok(Outcome::Nothing),
        Copied::Changed {
            input,
            output,
            in_part,
        } => (input, output, in_part),
    };
    let text = output.strip_prefix(BOM).unwrap_or(&output).to_string();
    let new_ending = ending_of(&text).unwrap_or(line_ending);
    let mut diff = cx.update(|_, cx| buffer.read(cx).diff(text, cx))?.await;
    diff.line_ending = new_ending;
    let disk = disk_contents(project, path, cx).await;
    let on_disk = disk.as_ref() == Some(&input);

    // No await from here to the write.
    let written = cx.update(|_, cx| {
        apply_fix(
            shared,
            worktree_id,
            path,
            &buffer,
            diff,
            &unchanged,
            on_disk,
            cx,
        )
    })?;
    match written {
        Ok(saved) => saved_and_checked(shared, worktree_id, path, base, saved, cx)
            .await
            .map(|done| if in_part { Outcome::DoneInPart } else { done }),
        Err(outcome) => Ok(outcome),
    }
}

/// What the file system says `path` holds; `None` when it can't be read.
async fn disk_contents(
    project: &Entity<Project>,
    path: &Path,
    cx: &mut AsyncWindowContext,
) -> Option<String> {
    let fs = project.read_with(cx, |project, _| project.fs().clone());
    let path = path.to_path_buf();
    cx.background_spawn(async move { fs.load(&path).await })
        .await
        .log_err()
}

/// The last checks and the write, in one go on the main thread.
pub(crate) fn apply_fix(
    shared: &Shared,
    worktree_id: WorktreeId,
    path: &Path,
    buffer: &Entity<Buffer>,
    diff: Diff,
    unchanged: &dyn Fn(&Buffer) -> bool,
    on_disk: bool,
    cx: &mut App,
) -> std::result::Result<oneshot::Receiver<Result<()>>, Outcome> {
    if !zenith_php_tools::worktree_trusted(&shared.project, worktree_id, cx) {
        return Err(Outcome::Untrusted);
    }
    let current = buffer.read(cx);
    if !unchanged(current) || diff.base_version != current.version() || !on_disk {
        return Err(Outcome::Changed);
    }
    let line_ending = current.line_ending();
    let before = current.as_rope().clone();
    let saving = checked_path(shared, worktree_id, path, current, cx)?;
    shared
        .state
        .update(cx, |run, _| run.saving.insert(saving.clone()));
    let transaction = buffer.update(cx, |buffer, cx| {
        buffer.finalize_last_transaction();
        let transaction = buffer.apply_diff(diff, cx);
        buffer.finalize_last_transaction();
        transaction
    });
    let file = FixedFile {
        worktree_id,
        path: path.to_path_buf(),
        buffer: buffer.clone(),
        transaction,
        line_ending,
        unchanged: unchanged_since(buffer.read(cx)),
    };
    shared.state.update(cx, |run, _| {
        // The last fix's undo goes only once this one has changed something.
        if std::mem::take(&mut run.stale_fixed) {
            run.fixed.clear();
        }
        run.fixed.push(file);
    });
    let rollback = Rollback {
        before,
        line_ending,
        transaction,
        undone: None,
    };
    Ok(save(shared, buffer, saving, rollback, cx))
}

/// The checks a fix and its undo share. Returns the path the save will report.
fn checked_path(
    shared: &Shared,
    worktree_id: WorktreeId,
    path: &Path,
    buffer: &Buffer,
    cx: &App,
) -> std::result::Result<PathBuf, Outcome> {
    if buffer.is_dirty() || buffer.has_conflict() {
        return Err(Outcome::Unsaved);
    }
    if buffer.read_only() {
        return Err(Outcome::ReadOnly);
    }
    let gone = || Outcome::Failed("a file is no longer in the project".into());
    let worktree = shared
        .project
        .read(cx)
        .worktree_for_id(worktree_id, cx)
        .ok_or_else(gone)?;
    let root = worktree_folder(&worktree, cx);
    let saved_to = buffer_path(&shared.project, buffer, cx).ok_or_else(gone)?;
    // Renamed since: the save would write another file than the one checked.
    if saved_to != path {
        return Err(Outcome::Changed);
    }
    if tool_process::unlinked(&root, path).log_err().is_none() {
        return Err(Outcome::Linked);
    }
    Ok(saved_to)
}

/// What it takes to put a write back when its save fails.
pub(crate) struct Rollback {
    /// The buffer's text and line ending before the write.
    pub(crate) before: Rope,
    pub(crate) line_ending: LineEnding,
    /// The fix's change: taken back after a fix, made again after an undo.
    pub(crate) transaction: Option<TransactionId>,
    /// The undone entry, when the write is an undo.
    pub(crate) undone: Option<FixedFile>,
}

/// Saves in a task of its own: a cancelled write can cut the file short, so stopping
/// the run leaves a started save alone. A failed save is taken back.
fn save(
    shared: &Shared,
    buffer: &Entity<Buffer>,
    saving: PathBuf,
    rollback: Rollback,
    cx: &mut App,
) -> oneshot::Receiver<Result<()>> {
    let current = buffer.read(cx);
    let written = disk_text(current.as_rope(), current.line_ending(), current.has_bom());
    let save = shared
        .project
        .update(cx, |project, cx| project.save_buffer(buffer.clone(), cx));
    let (sender, receiver) = oneshot::channel();
    let (shared, buffer) = (shared.clone(), buffer.clone());
    cx.spawn(async move |cx| {
        let result = match save.await {
            Ok(()) => Ok(()),
            Err(error) => {
                Err(save_failed(&shared, &buffer, &saving, &written, rollback, error, cx).await)
            }
        };
        cx.update(|cx| shared.state.update(cx, |run, _| run.saving.remove(&saving)));
        // Nobody is waiting when the run was stopped: say it here.
        if let Err(Err(error)) = sender.send(result) {
            log::error!("phpcbf: saving {}: {error:#}", saving.display());
            shared
                .workspace
                .update(cx, |workspace, cx| {
                    let message = format!("A file could not be saved: {error:#}");
                    notify(workspace, message, Color::Error, cx)
                })
                .log_err();
        }
    })
    .detach();
    receiver
}

/// The rest of a save that failed, which was to put `written` in `path`. A file it
/// damaged leaves the text unsaved in a tab, or goes back on disk without a window.
pub(crate) async fn save_failed(
    shared: &Shared,
    buffer: &Entity<Buffer>,
    path: &Path,
    written: &str,
    rollback: Rollback,
    error: anyhow::Error,
    cx: &mut AsyncApp,
) -> anyhow::Error {
    let (fs, root, has_bom) = cx.update(|cx| {
        let project = shared.project.read(cx);
        let current = buffer.read(cx);
        let root = current
            .file()
            .and_then(|file| project.worktree_for_id(file.worktree_id(cx), cx))
            .map(|worktree| worktree_folder(&worktree, cx));
        (project.fs().clone(), root, current.has_bom())
    });
    let old = disk_text(&rollback.before, rollback.line_ending, has_bom);
    // A write that fails partway leaves the file cut short: see what it holds.
    let disk = cx
        .background_spawn({
            let (fs, path) = (fs.clone(), path.to_path_buf());
            async move { fs.load(&path).await }
        })
        .await
        .log_err();
    // All of it was written, and only what follows a write failed.
    if disk.as_deref() == Some(written) && written != old {
        cx.update(|cx| {
            let current = buffer.read(cx);
            let text = disk_text(current.as_rope(), current.line_ending(), current.has_bom());
            // Never over what was typed since.
            if text == written {
                buffer.update(cx, |buffer, cx| drop(buffer.reload(cx)));
            }
        });
        return error.context("the file was written, but the save reported an error");
    }
    let damaged =
        cx.update(|cx| after_failed_save(&shared.state, buffer, rollback, disk.as_deref(), cx));
    if !damaged {
        return error;
    }
    let shown = shared
        .window
        .update(cx, |_, window, cx| {
            shared.workspace.update(cx, |workspace, cx| {
                show_unsaved(workspace, buffer, window, cx)
            })
        })
        .and_then(|shown| shown)
        .log_err();
    if shown.is_some() {
        return error.context(DAMAGED);
    }
    // No window to hold a tab, and the run state goes with it: one try at the disk. Not if
    // it holds anything but the start of what was written: another program wrote that.
    if disk.is_some_and(|disk| !written.starts_with(&disk)) {
        return error.context("the save failed, and another program changed the file");
    }
    let path = path.to_path_buf();
    let restored = cx
        .background_spawn(async move {
            let root = root.context("the folder is gone")?;
            tool_process::unlinked(&root, &path)?;
            fs.write(&path, old.as_bytes()).await?;
            anyhow::Ok(())
        })
        .await;
    match restored {
        Ok(()) => error.context("the save failed; the old text was put back on disk"),
        Err(failed) => {
            log::error!("phpcbf: the old text could not be written back: {failed:#}");
            error.context(DAMAGED)
        }
    }
}

/// A tab for a buffer that holds the only good text of its file, so that closing the
/// window or quitting asks about it. The tab is added behind the active one.
pub(crate) fn show_unsaved(
    workspace: &mut Workspace,
    buffer: &Entity<Buffer>,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let open = workspace
        .items_of_type::<Editor>(cx)
        .any(|editor| editor.read(cx).buffer().read(cx).as_singleton().as_ref() == Some(buffer));
    if open {
        return;
    }
    let project = workspace.project().clone();
    let pane = workspace.active_pane().clone();
    pane.update(cx, |pane, cx| {
        let editor = cx.new(|cx| Editor::for_buffer(buffer.clone(), Some(project), window, cx));
        pane.add_item_inner(Box::new(editor), false, false, false, None, window, cx);
    });
}

/// Puts the buffer back to what it was before a write that failed. `disk` is what the
/// file holds now. True when the file was damaged, so that the buffer has the only
/// good copy: it is then kept unsaved, and never reloaded on its own.
pub(crate) fn after_failed_save(
    state: &Entity<InspectionRun>,
    buffer: &Entity<Buffer>,
    rollback: Rollback,
    disk: Option<&str>,
    cx: &mut App,
) -> bool {
    let Rollback {
        before,
        line_ending,
        transaction,
        undone,
    } = rollback;
    let current = buffer.read(cx);
    let expected = disk_text(&before, line_ending, current.has_bom());
    let damaged = disk != Some(expected.as_str());
    // Clean: only the line endings changed, or the damaged file was already reloaded.
    let clean = !current.is_dirty();
    if damaged {
        // Before the text goes back: a buffer that turns clean reloads the file.
        buffer.update(cx, |buffer, _| buffer.set_conflict());
    }
    let mut redone = true;
    if damaged && clean {
        buffer.update(cx, |buffer, cx| {
            buffer.set_text(before.to_string(), cx);
            if buffer.line_ending() != line_ending {
                buffer.set_line_ending(line_ending, cx);
            }
        });
    } else if undone.is_some() {
        buffer.update(cx, |buffer, cx| {
            if let Some(transaction) = transaction {
                // Fails when the user typed meanwhile; what they typed stays.
                redone = buffer.redo_to_transaction(transaction, cx);
            }
            if buffer.line_ending() != line_ending {
                buffer.set_line_ending(line_ending, cx);
            }
        });
    } else {
        restore(buffer, transaction, line_ending, cx);
    }
    let unchanged = unchanged_since(buffer.read(cx));
    state.update(cx, |run, _| {
        match undone {
            Some(mut entry) => {
                if redone {
                    entry.unchanged = unchanged;
                }
                if !run.fixed.iter().any(|file| file.path == entry.path) {
                    run.fixed.push(entry);
                }
            }
            None => run.fixed.retain(|file| file.buffer != *buffer),
        }
        // Held, so that opening the file again finds this text.
        if damaged {
            run.kept.push(buffer.clone());
        }
    });
    damaged
}

/// Takes back a fix's change to the buffer.
pub(crate) fn restore(
    buffer: &Entity<Buffer>,
    transaction: Option<TransactionId>,
    line_ending: LineEnding,
    cx: &mut App,
) {
    buffer.update(cx, |buffer, cx| {
        if let Some(transaction) = transaction {
            buffer.undo_transaction(transaction, cx);
        }
        if buffer.line_ending() != line_ending {
            buffer.set_line_ending(line_ending, cx);
        }
    });
}

/// Waits for the save, then inspects the file again.
async fn saved_and_checked(
    shared: &Shared,
    worktree_id: WorktreeId,
    path: &Path,
    base: Option<new_since_branch::SharedBase>,
    saved: oneshot::Receiver<Result<()>>,
    cx: &mut AsyncWindowContext,
) -> Result<Outcome> {
    saved
        .await
        .context("the save was cancelled")?
        .context("the file could not be saved")?;
    let report: Report = cx
        .update(|_, cx| {
            inspect_path_with(&shared.project, worktree_id, path.to_path_buf(), base, cx)
        })?
        .await;
    for message in report.errors.iter().chain(&report.notes) {
        log::warn!("inspections: {message}");
    }
    shared.state.update(cx, |run, cx| {
        for (analyzer, failure) in report.failures {
            run.fail(analyzer, failure, cx);
        }
    });
    Ok(Outcome::Done)
}

async fn undo_one(
    shared: &Shared,
    worktree_id: WorktreeId,
    path: &Path,
    base: Option<new_since_branch::SharedBase>,
    cx: &mut AsyncWindowContext,
) -> Result<Outcome> {
    let disk = disk_contents(&shared.project, path, cx).await;
    // No await from here to the write.
    let written = cx.update(|_, cx| apply_undo(shared, worktree_id, path, disk, cx))?;
    match written {
        Ok(saved) => saved_and_checked(shared, worktree_id, path, base, saved, cx).await,
        Err(outcome) => Ok(outcome),
    }
}

pub(crate) fn apply_undo(
    shared: &Shared,
    worktree_id: WorktreeId,
    path: &Path,
    disk: Option<String>,
    cx: &mut App,
) -> std::result::Result<oneshot::Receiver<Result<()>>, Outcome> {
    if !zenith_php_tools::worktree_trusted(&shared.project, worktree_id, cx) {
        return Err(Outcome::Untrusted);
    }
    // The entry stays until the damaged file is saved again.
    let run = shared.state.read(cx);
    let damaged = run.fixed.iter().any(|file| {
        file.path == path && run.kept.contains(&file.buffer) && file.buffer.read(cx).has_conflict()
    });
    if damaged {
        return Err(Outcome::NotRestored);
    }
    let file = shared.state.update(cx, |run, _| {
        let index = run.fixed.iter().position(|file| file.path == path)?;
        Some(run.fixed.remove(index))
    });
    let Some(file) = file else {
        return Err(Outcome::Nothing);
    };
    let current = file.buffer.read(cx);
    let expected = disk_text(current.as_rope(), current.line_ending(), current.has_bom());
    if !(file.unchanged)(current) || disk != Some(expected) {
        return Err(Outcome::Changed);
    }
    let saving = checked_path(shared, worktree_id, path, current, cx)?;
    shared
        .state
        .update(cx, |run, _| run.saving.insert(saving.clone()));
    let buffer = file.buffer.clone();
    let current = buffer.read(cx);
    let (before, line_ending) = (current.as_rope().clone(), current.line_ending());
    restore(&buffer, file.transaction, file.line_ending, cx);
    let rollback = Rollback {
        before,
        line_ending,
        transaction: file.transaction,
        undone: Some(file),
    };
    Ok(save(shared, &buffer, saving, rollback, cx))
}

/// Id of the summary of a fix or an undo, apart from the other notices: the "Undo"
/// button dismisses its own notice, not what the undo says.
struct Summary;

/// What was fixed before the run was stopped, with its "Undo".
pub(crate) fn notify_stopped(
    workspace: &mut Workspace,
    done: usize,
    cx: &mut gpui::Context<Workspace>,
) {
    let tally = Tally {
        done,
        ..Tally::default()
    };
    notify_summary(workspace, tally.fix_message(), tally.color(), true, cx)
}

fn notify_summary(
    workspace: &mut Workspace,
    message: String,
    color: Color,
    undo: bool,
    cx: &mut gpui::Context<Workspace>,
) {
    #[cfg(test)]
    crate::tests::NOTICES.with(|notices| notices.borrow_mut().push(message.clone()));
    let this = cx.weak_entity();
    workspace.show_notification(
        workspace::notifications::NotificationId::unique::<Summary>(),
        cx,
        |cx| {
            cx.new(|cx| {
                let notice =
                    workspace::notifications::simple_message_notification::MessageNotification::zenith(
                        message,
                        None,
                        zenith_php_tools::notice_icon(color),
                        color,
                        cx,
                    );
                if !undo {
                    return notice;
                }
                notice
                    .primary_message("Undo")
                    .primary_on_click(move |window, cx| {
                        this.update(cx, |workspace, cx| undo_last_fix(workspace, window, cx))
                            .log_err();
                    })
            })
        },
    );
}
