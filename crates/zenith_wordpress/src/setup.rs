//! Puts the WordPress Hooks panel into a workspace and keeps its index current.
//!
//! The panel exists only for a local project with a trusted, visible folder that looks like
//! WordPress. Reading a project's PHP is harmless, but the trust gate keeps this in line with
//! the other tools: nothing of an untrusted folder is read until the user trusts it.

use std::{
    collections::{BTreeMap, HashMap, HashSet, btree_map},
    path::{Path, PathBuf},
    sync::{Arc, PoisonError, RwLock, RwLockWriteGuard},
};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Subscription, Task, WeakEntity,
};
use project::{
    Project, UpdatedEntriesSet, WorktreeId,
    trusted_worktrees::{TrustedWorktrees, TrustedWorktreesEvent},
};
use settings::{RegisterSetting, Settings, SettingsContent, SettingsStore};
use util::rel_path::RelPath;
use workspace::{Workspace, dock::DockPosition};
use worktree::{Snapshot, Worktree};
use zenith_php_tools::{ProjectKind, detect_project, read_regular, worktree_trusted};

use crate::{
    IndexProgress, MAX_INDEXED_FILE_BYTES, ToggleWpHooksPanel, WordPressIndex, WpHooksPanel,
    core_version_in, scan_php_source,
    wp_hooks_panel::{FolderKind, ReindexRequested, read_index},
};

/// Most PHP files indexed per worktree; the rest are left out.
/// ponytail: a core install plus plugins is a few thousand files. Raise it, or index in the
/// background by directory, if a monorepo needs more.
const MAX_INDEXED_FILES: usize = 20_000;

/// Files the worker reads per round. The panel fills round by round, and a removed folder or a
/// closed workspace stops the work between rounds.
pub(crate) const FILES_PER_BATCH: usize = 500;

/// Longest the panel waits for a new hook list while the worker is busy. Rebuilding its rows is
/// work on the main thread, so it is done a few times, not once per round.
const PANEL_REFRESH: std::time::Duration = std::time::Duration::from_millis(500);

/// One round of the worker: what to forget and read, and whether the panel is told afterwards.
struct Round {
    batch: HashMap<PathBuf, bool>,
    roots: Vec<Arc<Path>>,
    stale: Vec<Arc<Path>>,
    /// Nothing else is waiting.
    last: bool,
    /// Waiting files this round took.
    taken: usize,
}

#[derive(Clone, Debug, PartialEq, RegisterSetting)]
pub struct WordPressSettings {
    pub enabled: bool,
    /// Where the tool window docks.
    pub dock: DockPosition,
}

impl Settings for WordPressSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let wordpress = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.wordpress.as_ref());
        Self {
            enabled: wordpress
                .and_then(|wordpress| wordpress.enabled)
                .unwrap_or(true),
            dock: match wordpress.and_then(|wordpress| wordpress.dock) {
                Some(settings::DockPosition::Left) => DockPosition::Left,
                Some(settings::DockPosition::Bottom) => DockPosition::Bottom,
                Some(settings::DockPosition::Right) | None => DockPosition::Right,
            },
        }
    }
}

pub fn init(cx: &mut App) {
    WordPressSettings::register(cx);
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        workspace.register_action(|workspace, _: &ToggleWpHooksPanel, window, cx| {
            workspace.toggle_panel_focus::<WpHooksPanel>(window, cx);
        });
        let Some(window) = window else {
            return;
        };
        let this = cx.entity().downgrade();
        let window = window.window_handle();
        let project = workspace.project().clone();
        let wiring = cx.new(|cx| Wiring::new(this, window, project, cx));
        // The workspace owns the wiring; it goes when the workspace does.
        cx.on_release(move |_, _| drop(wiring)).detach();
    })
    .detach();
}

/// Per-workspace state: which worktrees are WordPress, the shared index and the panel.
struct Wiring {
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
    project: Entity<Project>,
    index: Arc<RwLock<WordPressIndex>>,
    panel: Option<Entity<WpHooksPanel>>,
    /// One detection-and-scan task per worktree that was trusted when seen.
    scans: HashMap<WorktreeId, Task<()>>,
    /// Worktrees whose scan is still running, from its start (before it is known whether the
    /// folder is WordPress) to its end; while there is one, the panel says nothing about what
    /// the folders hold.
    scanning: HashSet<WorktreeId>,
    /// Worktrees found to be WordPress, with their root.
    wordpress: HashMap<WorktreeId, Arc<Path>>,
    /// What each of those was found to be, once scanned to the end.
    kinds: BTreeMap<WorktreeId, FolderKind>,
    /// Those of `wordpress` whose latest look found them to be no WordPress folder any more,
    /// kept while a folder nested with them has not left too.
    left: HashSet<WorktreeId>,
    /// Files waiting for the worker: `true` = (re)index, `false` = forget. Sorted, so that the
    /// files of a folder are read together.
    pending: BTreeMap<PathBuf, bool>,
    progress: IndexProgress,
    /// Most files indexed per folder: [`MAX_INDEXED_FILES`], less only in tests.
    max_files: usize,
    /// The progress after each round that read files.
    #[cfg(test)]
    progress_log: Vec<IndexProgress>,
    worker: Option<Task<()>>,
    /// Roots removed while the worker was busy: its running batch may have put their files back,
    /// so they are forgotten again once it is done.
    stale_roots: Vec<Arc<Path>>,
    _subscriptions: Vec<Subscription>,
}

impl Wiring {
    fn new(
        workspace: WeakEntity<Workspace>,
        window: AnyWindowHandle,
        project: Entity<Project>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![
            cx.subscribe(&project, Self::on_project_event),
            cx.observe_global::<SettingsStore>(|this, cx| this.refresh(cx)),
        ];
        if let Some(store) = TrustedWorktrees::try_get_global(cx) {
            subscriptions.push(cx.subscribe(
                &store,
                |this, _, event: &TrustedWorktreesEvent, cx| {
                    if matches!(event, TrustedWorktreesEvent::Trusted(..)) {
                        this.refresh(cx);
                    }
                },
            ));
        }
        let mut this = Self {
            workspace,
            window,
            project,
            index: Arc::default(),
            panel: None,
            scans: HashMap::new(),
            scanning: HashSet::new(),
            wordpress: HashMap::new(),
            kinds: BTreeMap::new(),
            left: HashSet::new(),
            pending: BTreeMap::new(),
            progress: IndexProgress::default(),
            max_files: MAX_INDEXED_FILES,
            #[cfg(test)]
            progress_log: Vec::new(),
            worker: None,
            stale_roots: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    /// Starts a scan for every trusted local folder not seen yet.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !WordPressSettings::get_global(cx).enabled || !self.project.read(cx).is_local() {
            return;
        }
        let worktrees: Vec<Entity<Worktree>> =
            self.project.read(cx).visible_worktrees(cx).collect();
        for worktree in worktrees {
            let (id, is_local_folder) = worktree.read_with(cx, |worktree, _| {
                (
                    worktree.id(),
                    worktree.is_local() && !worktree.is_single_file(),
                )
            });
            if !is_local_folder
                || self.scans.contains_key(&id)
                || !worktree_trusted(&self.project, id, cx)
            {
                continue;
            }
            let root = worktree.read(cx).abs_path();
            let task = self.scan(worktree, root, cx);
            self.scans.insert(id, task);
        }
        // From here until its scan ends, nothing is known of a folder.
        self.hand_scanning(cx);
    }

    /// Detects WordPress off the main thread; if it is one, adds the panel and queues its files.
    fn scan(
        &mut self,
        worktree: Entity<Worktree>,
        root: Arc<Path>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let id = worktree.read(cx).id();
        self.scanning.insert(id);
        cx.spawn(async move |this, cx| {
            let detect_root = root.clone();
            // `Err` says whether the folder could be listed: one that cannot be says nothing
            // about itself.
            let found = cx
                .background_spawn(async move {
                    if detect_project(&detect_root) == ProjectKind::WordPress {
                        Ok(folder_kind(&detect_root))
                    } else {
                        Err(std::fs::read_dir(&detect_root).is_ok())
                    }
                })
                .await;
            let folder = match found {
                Ok(folder) => folder,
                Err(listed) => {
                    this.update(cx, |this, cx| {
                        if listed {
                            this.left_wordpress(id, cx);
                        }
                        this.scanning.remove(&id);
                        this.forget_left(cx);
                        this.hand_scanning(cx);
                    })
                    .ok();
                    return;
                }
            };
            // The snapshot is taken in the same step that starts following the worktree's
            // changes, so no update falls in between.
            let Ok((snapshot, max_files)) = this.update(cx, |this, cx| {
                let snapshot = worktree.read_with(cx, |worktree, _| worktree.snapshot());
                write_index(&this.index).add_root(&root);
                this.wordpress.insert(id, root);
                this.left.remove(&id);
                this.ensure_panel(cx);
                this.hand_scanning(cx);
                (snapshot, this.max_files)
            }) else {
                return;
            };
            let (files, left_out) = cx
                .background_spawn(async move {
                    let paths = snapshot.files(false, 0).map(|entry| entry.path.as_ref());
                    let left_out: Vec<PathBuf> = past_cap(paths, max_files)
                        .into_iter()
                        .map(|path| snapshot.absolutize(path))
                        .collect();
                    (php_files(&snapshot, max_files), left_out)
                })
                .await;
            // Changes that arrived while listing are newer than the listing.
            if this
                .update(cx, |this, cx| {
                    {
                        let mut index = write_index(&this.index);
                        // Indexed already (a re-index lists in another order) is not left out.
                        let left_out: Vec<PathBuf> = left_out
                            .into_iter()
                            .filter(|path| !index.contains_file(path))
                            .collect();
                        index.capped.extend(left_out);
                    }
                    this.queue(files, false, cx);
                    // The progress goes along, so the panel does not call a folder that is still
                    // being read an empty one.
                    this.hand_progress(cx);
                })
                .is_err()
            {
                return;
            }
            // A folder still being scanned has more to come, as changes. It is not named until
            // then, so the panel does not call it empty.
            let scan = worktree.read_with(cx, |worktree, _| {
                worktree.as_local().map(|local| local.scan_complete())
            });
            if let Some(scan) = scan {
                scan.await;
            }
            this.update(cx, |this, cx| {
                // The last changes of the scan are queued by now.
                this.hand_progress(cx);
                this.scanning.remove(&id);
                this.hand_scanning(cx);
                this.kinds.insert(id, folder);
                if let Some(panel) = &this.panel {
                    panel.update(cx, |panel, cx| panel.set_folder(folder, cx));
                }
            })
            .ok();
        })
    }

    fn ensure_panel(&mut self, cx: &mut Context<Self>) {
        if self.panel.is_some() {
            return;
        }
        let workspace = self.workspace.clone();
        let index = self.index.clone();
        let panel = self.window.update(cx, |_, window, cx| {
            let panel = cx.new(|cx| WpHooksPanel::new(workspace.clone(), index, cx));
            workspace
                .update(cx, |workspace, cx| {
                    workspace.add_panel(panel.clone(), window, cx)
                })
                .ok()?;
            Some(panel)
        });
        self.panel = panel.ok().flatten();
        if let Some(panel) = &self.panel {
            self._subscriptions
                .push(cx.subscribe(panel, |this, _, _: &ReindexRequested, cx| this.reindex(cx)));
        }
    }

    /// Reads every WordPress folder again: the scans are forgotten, so `refresh` starts them anew.
    fn reindex(&mut self, cx: &mut Context<Self>) {
        // Dropping a scan cancels it, so a replaced one cannot end the entry of its successor.
        self.scans.clear();
        self.scanning.clear();
        self.refresh(cx);
        // `refresh` does nothing while the setting is off, and the panel still has to be told.
        self.hand_scanning(cx);
    }

    /// Drops what was read of the folder `id`, if it was a WordPress one.
    fn forget_folder(&mut self, id: WorktreeId, cx: &mut Context<Self>) {
        self.kinds.remove(&id);
        self.left.remove(&id);
        let Some(root) = self.wordpress.remove(&id) else {
            return;
        };
        let waiting = self.pending.len();
        self.pending.retain(|path, _| !path.starts_with(&root));
        self.progress.queued = self
            .progress
            .queued
            .saturating_sub(waiting - self.pending.len());
        {
            let mut index = write_index(&self.index);
            index.remove_dir(&root);
            index.remove_root(&root);
        }
        if self.worker.is_some() {
            self.stale_roots.push(root);
        }
        self.notify_panel(cx);
    }

    /// A folder read again that is no WordPress one any more: it is no longer spoken of.
    fn left_wordpress(&mut self, id: WorktreeId, cx: &mut Context<Self>) {
        if !self.wordpress.contains_key(&id) {
            return;
        }
        self.kinds.remove(&id);
        self.left.insert(id);
        if let Some(panel) = &self.panel {
            let kind = self.kinds.values().next_back().copied();
            panel.update(cx, |panel, cx| panel.set_folder(kind, cx));
        }
    }

    /// Forgets the folders that left WordPress. Nested folders share files, which forgetting one
    /// would take from another, so all that are nested with each other, directly or through
    /// another, go together, and only once all of them have left and none is being looked at
    /// again. One that could not be listed, or whose first scan has not ended, has not left.
    fn forget_left(&mut self, cx: &mut Context<Self>) {
        for id in self.left.iter().copied().collect::<Vec<_>>() {
            let mut nested = vec![id];
            let mut next = 0;
            while let Some(root) = nested.get(next).and_then(|id| self.wordpress.get(id)) {
                for (other, path) in &self.wordpress {
                    if !nested.contains(other) && (path.starts_with(root) || root.starts_with(path))
                    {
                        nested.push(*other);
                    }
                }
                next += 1;
            }
            // One forgotten with an earlier group is no longer in `left`.
            if nested
                .iter()
                .all(|other| self.left.contains(other) && !self.scanning.contains(other))
            {
                for folder in nested {
                    self.forget_folder(folder, cx);
                }
            }
        }
    }

    fn on_project_event(
        &mut self,
        _: Entity<Project>,
        event: &project::Event,
        cx: &mut Context<Self>,
    ) {
        match event {
            project::Event::WorktreeAdded(_) => self.refresh(cx),
            project::Event::WorktreeRemoved(id) => {
                self.scans.remove(id);
                self.scanning.remove(id);
                self.hand_scanning(cx);
                self.forget_folder(*id, cx);
                self.forget_left(cx);
            }
            project::Event::WorktreeUpdatedEntries(id, changes) => {
                self.on_entries_changed(*id, changes, cx)
            }
            _ => {}
        }
    }

    fn on_entries_changed(
        &mut self,
        id: WorktreeId,
        changes: &UpdatedEntriesSet,
        cx: &mut Context<Self>,
    ) {
        // Once a folder is indexed its changes are followed whatever the setting says (the setting
        // only decides whether a folder is picked up) or the index would go stale while it is off.
        if !self.wordpress.contains_key(&id) {
            return;
        }
        let Some(worktree) = self.project.read(cx).worktree_for_id(id, cx) else {
            return;
        };
        let snapshot = worktree.read(cx).snapshot();
        let changed: Vec<(PathBuf, bool)> = changes
            .iter()
            .filter(|(path, ..)| is_indexable(path))
            .map(|(path, ..)| {
                let live = snapshot
                    .entry_for_path(path)
                    .is_some_and(|entry| entry.is_file() && !entry.is_ignored);
                (snapshot.absolutize(path), live)
            })
            .collect();
        self.queue(changed, true, cx);
    }

    /// Hands files to the one worker. `newer` says the entries win over ones already waiting.
    /// The worker is single so two reads of one file cannot finish out of order.
    fn queue(
        &mut self,
        files: impl IntoIterator<Item = (PathBuf, bool)>,
        newer: bool,
        cx: &mut Context<Self>,
    ) {
        if self.worker.is_none() {
            self.progress = IndexProgress::default();
        }
        for (path, live) in files {
            match self.pending.entry(path) {
                btree_map::Entry::Vacant(entry) => {
                    entry.insert(live);
                    self.progress.queued += 1;
                }
                btree_map::Entry::Occupied(mut entry) => {
                    if newer {
                        entry.insert(live);
                    }
                }
            }
        }
        if self.pending.is_empty() || self.worker.is_some() {
            return;
        }
        let index = self.index.clone();
        let max_files = self.max_files;
        self.worker = Some(cx.spawn(async move |this, cx| {
            let mut published = cx.background_executor().now();
            // Rounds applied to the index that the panel has not been told about.
            let mut unpublished = false;
            loop {
                let Ok(job) = this.update(cx, |this, cx| {
                    let job = this.next_batch(unpublished);
                    // Before the first round, so that a long job says so at once.
                    if this.progress.done == 0 {
                        this.hand_progress(cx);
                    }
                    job
                }) else {
                    return;
                };
                let Some(Round {
                    batch,
                    roots,
                    stale,
                    last,
                    taken,
                }) = job
                else {
                    return;
                };
                // The panel rebuilds its list from the hooks, so the hooks are read in the
                // background and handed over; that happens at the end and at most every
                // PANEL_REFRESH, not each round.
                let now = cx.background_executor().now();
                let publish = last || now.duration_since(published) >= PANEL_REFRESH;
                let index = index.clone();
                let hooks = cx
                    .background_spawn(async move {
                        for root in &stale {
                            write_index(&index).remove_dir(root);
                        }
                        apply_changes(&index, batch, &roots, max_files);
                        publish.then(|| read_index(&index).hook_summaries())
                    })
                    .await;
                if taken > 0
                    && this
                        .update(cx, |this, _| {
                            this.progress.done += taken;
                            #[cfg(test)]
                            this.progress_log.push(this.progress.clone());
                        })
                        .is_err()
                {
                    return;
                }
                unpublished = true;
                if let Some(hooks) = hooks {
                    unpublished = false;
                    // After the round: a long one must not make the next one publish again.
                    published = cx.background_executor().now();
                    if this
                        .update(cx, |this, cx| {
                            this.hand_progress(cx);
                            if let Some(panel) = &this.panel {
                                panel.update(cx, |panel, cx| panel.set_hooks(hooks, cx));
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }));
    }

    /// The worker's next round: up to [`FILES_PER_BATCH`] waiting files that lie under a folder
    /// still in the project, with those folders and the roots to forget first. `None` ends the
    /// worker; while `unpublished`, an empty round comes first so the panel gets the final index.
    fn next_batch(&mut self, unpublished: bool) -> Option<Round> {
        // Forgotten in the same background step, before the batch, so a re-added folder's files
        // (queued after it left) are read after it is forgotten.
        let stale = std::mem::take(&mut self.stale_roots);
        let roots: Vec<Arc<Path>> = self.wordpress.values().cloned().collect();
        let paths: Vec<PathBuf> = self.pending.keys().take(FILES_PER_BATCH).cloned().collect();
        let taken = paths.len();
        if let Some(first) = paths.first() {
            self.progress.folder = top_folder(first, &roots);
        }
        let mut batch = HashMap::new();
        for path in paths {
            let live = self.pending.remove(&path).unwrap_or(false);
            if roots.iter().any(|root| path.starts_with(root)) {
                batch.insert(path, live);
            }
        }
        let last = self.pending.is_empty();
        // Files taken but lying in no known folder still count as done, in a round of their own.
        if taken == 0 && stale.is_empty() && !unpublished {
            // Detached on purpose: this task is the worker, and it ends right here.
            if let Some(worker) = self.worker.take() {
                worker.detach();
            }
            return None;
        }
        Some(Round {
            batch,
            roots,
            stale,
            last,
            taken,
        })
    }

    fn hand_progress(&self, cx: &mut Context<Self>) {
        if let Some(panel) = &self.panel {
            let progress = self.progress.clone();
            panel.update(cx, |panel, cx| panel.set_progress(progress, cx));
        }
    }

    fn hand_scanning(&self, cx: &mut Context<Self>) {
        if let Some(panel) = &self.panel {
            let scanning = !self.scanning.is_empty();
            panel.update(cx, |panel, cx| panel.set_scanning(scanning, cx));
        }
    }

    fn notify_panel(&self, cx: &mut Context<Self>) {
        if let Some(panel) = &self.panel {
            panel.update(cx, |panel, cx| panel.index_changed(cx));
        }
    }
}

/// The folder directly under its project folder that `path` lies in; `None` for a file of the
/// project folder itself.
fn top_folder(path: &Path, roots: &[Arc<Path>]) -> Option<String> {
    let inside = roots.iter().find_map(|root| path.strip_prefix(root).ok())?;
    let mut parts = inside.components();
    let first = parts.next()?;
    parts.next()?;
    Some(first.as_os_str().to_string_lossy().into_owned())
}

/// Whether there is something at `path`, so that not reading it is worth saying.
fn is_there(path: &Path) -> bool {
    !matches!(
        std::fs::symlink_metadata(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
    )
}

/// Whether the index takes this path: a `.php` file outside `vendor/` and `node_modules/`.
fn is_indexable(path: &RelPath) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("php"))
        && !path
            .components()
            .any(|part| part == "vendor" || part == "node_modules")
}

/// The indexable paths that [`indexable_paths`] leaves out: all of them, so that the cap stays
/// said for as long as one is left.
fn past_cap<'a>(paths: impl Iterator<Item = &'a RelPath>, cap: usize) -> Vec<&'a RelPath> {
    paths.filter(|path| is_indexable(path)).skip(cap).collect()
}

/// Which header makes `root` a WordPress folder. A site root, or a folder that holds several
/// projects, is a site.
fn folder_kind(root: &Path) -> FolderKind {
    let says = |path: &Path, header: &str| {
        // WordPress reads headers from the first 8 KB.
        read_regular(path, 8192)
            .is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains(header))
    };
    if root.join("wp-config.php").exists() || root.join("wp-content").is_dir() {
        FolderKind::Site
    } else if says(&root.join("style.css"), "Theme Name:") {
        FolderKind::Theme
    } else if std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "php"))
        // ponytail: a plugin keeps a few files at its top; raise it if a header is missed.
        .take(200)
        .any(|path| says(&path, "Plugin Name:"))
    {
        FolderKind::Plugin
    } else {
        FolderKind::Site
    }
}

/// The first `cap` indexable paths.
fn indexable_paths<'a>(paths: impl Iterator<Item = &'a RelPath>, cap: usize) -> Vec<&'a RelPath> {
    paths.filter(|path| is_indexable(path)).take(cap).collect()
}

/// Absolute paths of a worktree's PHP files, ignored entries left out.
fn php_files(snapshot: &Snapshot, max_files: usize) -> Vec<(PathBuf, bool)> {
    indexable_paths(
        snapshot.files(false, 0).map(|entry| entry.path.as_ref()),
        max_files,
    )
    .into_iter()
    .map(|path| (snapshot.absolutize(path), true))
    .collect()
}

/// Reads and indexes (`true`) or forgets (`false`) each file. The read is bounded and refuses
/// pipes and devices: a project can plant `x.php -> /dev/zero`. A file that cannot be read or
/// is over the size cap leaves the index and is counted as unread. A file outside `roots` is ignored, and a new file is
/// left out once its root holds `max_files` indexed files. The parse runs without the lock; the
/// lock is held only to insert or remove.
fn apply_changes(
    index: &RwLock<WordPressIndex>,
    batch: HashMap<PathBuf, bool>,
    roots: &[Arc<Path>],
    max_files: usize,
) {
    // Room left per root, from what is really indexed (the initial listing, branch switches and
    // later events all end up here).
    let mut room: Vec<usize> = {
        let index = read_index(index);
        roots
            .iter()
            .map(|root| max_files.saturating_sub(index.file_count_under(root)))
            .collect()
    };
    for (path, live) in batch {
        let Some(slot) = roots.iter().position(|root| path.starts_with(root)) else {
            continue;
        };
        let known = read_index(index).contains_file(&path);
        // At the cap a new file is read only if it is marked unread, to see whether it still is.
        let left_out = live && !known && room[slot] == 0;
        if left_out {
            write_index(index).capped.insert(path.clone());
        }
        if left_out && !read_index(index).unread.contains(&path) {
            continue;
        }
        let read = live.then(|| read_regular(&path, MAX_INDEXED_FILE_BYTES as u64 + 1));
        let unread = match &read {
            Some(Some(bytes)) => bytes.len() > MAX_INDEXED_FILE_BYTES,
            Some(None) => is_there(&path),
            None => false,
        };
        if left_out {
            if !unread {
                write_index(index).unread.remove(&path);
            }
            continue;
        }
        // A broken link, a pipe or a device: there is nothing for an editor to open.
        let opens = !unread || path.is_file();
        let scanned = read
            .flatten()
            .filter(|bytes| bytes.len() <= MAX_INDEXED_FILE_BYTES)
            .map(|bytes| {
                let content = String::from_utf8_lossy(&bytes);
                (
                    scan_php_source(&path, &content),
                    core_version_in(&path, &content),
                )
            });
        let mut index = write_index(index);
        let indexed = match scanned {
            Some(((definitions, listeners), version)) => {
                let indexed = index.insert_scanned(path.clone(), definitions, listeners);
                if indexed {
                    index.set_core_version(path, version);
                }
                indexed
            }
            None => {
                index.remove_file(&path);
                if unread {
                    if !opens {
                        index.unopenable.insert(path.clone());
                    }
                    index.mark_unread(path);
                }
                false
            }
        };
        match (known, indexed) {
            (false, true) => room[slot] -= 1,
            (true, false) => room[slot] += 1,
            _ => {}
        }
    }
}

fn write_index(index: &RwLock<WordPressIndex>) -> RwLockWriteGuard<'_, WordPressIndex> {
    index.write().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wp_hooks_panel::read_index;
    use gpui::{BorrowAppContext as _, TestAppContext};
    use serde_json::json;

    fn rel(path: &str) -> std::borrow::Cow<'_, RelPath> {
        RelPath::new_test(path)
    }

    #[test]
    fn test_settings_default_to_enabled() {
        assert!(WordPressSettings::from_settings(&SettingsContent::default()).enabled);
        let mut content = SettingsContent::default();
        content.zenith = Some(settings::settings_content::ZenithSettingsContent {
            wordpress: Some(settings::settings_content::ZenithWordPressSettingsContent {
                enabled: Some(false),
                dock: None,
            }),
            ..Default::default()
        });
        assert!(!WordPressSettings::from_settings(&content).enabled);
    }

    #[test]
    fn test_only_php_outside_vendor_and_node_modules_is_indexable() {
        for yes in ["a.php", "wp-content/plugins/p/p.php", "A.PHP", "vendor.php"] {
            assert!(is_indexable(&rel(yes)), "{yes}");
        }
        for no in [
            "a.js",
            "a.php.bak",
            "php",
            "vendor/a.php",
            "wp-content/plugins/p/vendor/autoload.php",
            "theme/node_modules/x/y.php",
            "composer.json",
        ] {
            assert!(!is_indexable(&rel(no)), "{no}");
        }
    }

    #[test]
    fn test_indexable_paths_stop_at_the_cap() {
        let names: Vec<String> = (0..10).map(|n| format!("f{n}.php")).collect();
        let paths: Vec<_> = names.iter().map(|name| rel(name)).collect();
        let kept = indexable_paths(paths.iter().map(|path| path.as_ref()), 3);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[2].as_unix_str(), "f2.php");
        // Paths that are filtered out do not use up the cap.
        let mixed = [rel("vendor/x.php"), rel("a.txt"), rel("b.php")];
        let kept = indexable_paths(mixed.iter().map(|path| path.as_ref()), 1);
        assert_eq!(kept[0].as_unix_str(), "b.php");
    }

    /// `apply_changes` for a single root that covers every path, with the real cap.
    fn apply(index: &RwLock<WordPressIndex>, batch: HashMap<PathBuf, bool>) {
        apply_changes(
            index,
            batch,
            &[Arc::from(Path::new("/"))],
            MAX_INDEXED_FILES,
        );
    }

    #[test]
    fn test_apply_changes_reads_bounded_and_forgets_what_vanished() {
        let dir = tempfile::tempdir().unwrap();
        let hook = dir.path().join("hook.php");
        let huge = dir.path().join("huge.php");
        std::fs::write(&hook, "<?php\ndo_action('my_hook');\n").unwrap();
        std::fs::write(
            &huge,
            format!(
                "<?php\ndo_action('huge_hook');\n{}",
                " ".repeat(MAX_INDEXED_FILE_BYTES)
            ),
        )
        .unwrap();
        let index = RwLock::new(WordPressIndex::new());
        let names = |index: &RwLock<WordPressIndex>| {
            let mut names: Vec<String> = read_index(index)
                .completions("")
                .into_iter()
                .map(|completion| completion.name)
                .filter(|name| name.ends_with("_hook"))
                .collect();
            names.sort();
            names
        };
        let missing = dir.path().join("gone.php");
        apply(
            &index,
            HashMap::from([(hook.clone(), true), (huge, true), (missing, true)]),
        );
        assert_eq!(names(&index), ["my_hook"], "the oversized file is left out");
        apply(&index, HashMap::from([(hook.clone(), false)]));
        assert!(names(&index).is_empty());
        // A file that disappears between the event and the read leaves the index.
        apply(&index, HashMap::from([(hook.clone(), true)]));
        std::fs::remove_file(&hook).unwrap();
        apply(&index, HashMap::from([(hook, true)]));
        assert!(names(&index).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn test_apply_changes_does_not_read_a_device() {
        let index = RwLock::new(WordPressIndex::new());
        // Would never finish, were it read to the end.
        apply(&index, HashMap::from([(PathBuf::from("/dev/zero"), true)]));
        assert!(read_index(&index).find_listeners("x").is_empty());
    }

    struct Env {
        app_state: Arc<workspace::AppState>,
        dir: tempfile::TempDir,
    }

    /// A WordPress plugin folder on the real disk (detection and reads use it) mirrored in the
    /// fake one (the project's worktree lives there).
    async fn setup(cx: &mut TestAppContext, settings: serde_json::Value, trust_store: bool) -> Env {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            if trust_store {
                project::trusted_worktrees::init(Default::default(), cx);
            }
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(&json!({ "zenith": settings }).to_string(), cx)
                    .unwrap();
            });
            app_state
        });
        let dir = tempfile::tempdir().unwrap();
        let tree = json!({
            "wp-config.php": "<?php\n",
            "plugin.php": "<?php\ndo_action('plugin_loaded_hook');\nadd_action('init', 'boot');\n",
            "vendor": { "lib.php": "<?php\ndo_action('vendor_hook');\n" },
        });
        for (name, content) in [
            ("wp-config.php", "<?php\n"),
            (
                "plugin.php",
                "<?php\ndo_action('plugin_loaded_hook');\nadd_action('init', 'boot');\n",
            ),
            ("vendor/lib.php", "<?php\ndo_action('vendor_hook');\n"),
        ] {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        app_state
            .fs
            .as_fake()
            .insert_tree(dir.path().to_str().unwrap(), tree)
            .await;
        Env { app_state, dir }
    }

    async fn open_workspace<'a>(
        env: &Env,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        &'a mut gpui::VisualTestContext,
    ) {
        let project =
            Project::test_with_worktree_trust(env.app_state.fs.clone(), [env.dir.path()], cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        (project, workspace, cx)
    }

    fn panel_of(
        workspace: &Entity<Workspace>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<Entity<WpHooksPanel>> {
        workspace.read_with(cx, |workspace, cx| workspace.panel::<WpHooksPanel>(cx))
    }

    fn hook_names(panel: &Entity<WpHooksPanel>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
        let index = panel.read_with(cx, |panel, _| panel.index.clone());
        let mut names: Vec<String> = read_index(&index)
            .completions("")
            .into_iter()
            .map(|completion| completion.name)
            .filter(|name| name.ends_with("_hook") || name.ends_with("_loaded_hook"))
            .collect();
        names.sort();
        names
    }

    fn trust(project: &Entity<Project>, cx: &mut gpui::VisualTestContext) {
        cx.update(|_, cx| {
            let id = project.read(cx).worktrees(cx).next().unwrap().read(cx).id();
            let store = TrustedWorktrees::try_get_global(cx).expect("trust store");
            let worktree_store = project.read(cx).worktree_store();
            store.update(cx, |store, cx| {
                store.trust(
                    &worktree_store,
                    [project::trusted_worktrees::PathTrust::Worktree(id)]
                        .into_iter()
                        .collect(),
                    cx,
                )
            });
        });
    }

    #[gpui::test]
    async fn test_panel_is_added_for_a_trusted_wordpress_worktree(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        // The vendor/ copy stays out.
        assert_eq!(hook_names(&panel, cx), ["plugin_loaded_hook"]);

        // The command palette action focuses the panel through the keyboard path.
        cx.dispatch_action(ToggleWpHooksPanel);
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.right_dock().read(cx).is_open());
        });
    }

    #[gpui::test]
    async fn test_no_panel_when_the_setting_is_off(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none());

        // Turning it on adds the panel without a restart.
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(
                        &json!({ "zenith": { "wordpress": { "enabled": true } } }).to_string(),
                        cx,
                    )
                    .unwrap();
            });
        });
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_some());
    }

    #[gpui::test]
    async fn test_untrusted_worktree_is_not_indexed_until_trusted(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none(), "restricted worktree");

        trust(&project, cx);
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added once trusted");
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["plugin_loaded_hook"]);
    }

    #[gpui::test]
    async fn test_a_changed_file_is_reindexed(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();

        let path = env.dir.path().join("new.php");
        let source = "<?php\ndo_action('fresh_hook');\n";
        std::fs::write(&path, source).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_file(path.to_str().unwrap(), source.as_bytes().to_vec())
            .await;
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["fresh_hook", "plugin_loaded_hook"]);
    }

    #[gpui::test]
    async fn test_a_big_index_does_not_rebuild_the_panel_every_round(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let files: usize = 1_200;
        let mut tree = serde_json::Map::new();
        std::fs::create_dir_all(env.dir.path().join("gen")).unwrap();
        for n in 0..files {
            let source = format!("<?php\ndo_action('gen_{n}_hook');\n");
            std::fs::write(env.dir.path().join(format!("gen/f{n}.php")), &source).unwrap();
            tree.insert(format!("f{n}.php"), json!(source));
        }
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                env.dir.path().join("gen").to_str().unwrap(),
                serde_json::Value::Object(tree),
            )
            .await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();

        // 1,201 files are read in three rounds of at most 500; the panel is rebuilt once when it
        // is created and once when the last round is done.
        let rounds = (files + 1).div_ceil(FILES_PER_BATCH);
        assert_eq!(rounds, 3);
        assert_eq!(panel.read_with(cx, |panel, _| panel.rebuilds), 2);
        let names = hook_names(&panel, cx);
        assert_eq!(names.len(), files + 1);
        // The panel shows what the index holds.
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.hooks, read_index(&panel.index).hook_summaries());
        });
    }

    #[gpui::test]
    async fn the_reindex_button_reads_the_files_again(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();

        // Changed on the real disk only, so no worktree event tells the index.
        std::fs::write(
            env.dir.path().join("plugin.php"),
            "<?php\ndo_action('reindexed_hook');\n",
        )
        .unwrap();
        cx.dispatch_action(ToggleWpHooksPanel);
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["plugin_loaded_hook"]);

        let button = cx.debug_bounds("zenith-wp-reindex").expect("re-index");
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["reindexed_hook"]);
    }

    /// A second wiring for the test to drive by hand. The setting is off, so it does nothing by
    /// itself (nor does the workspace's own); it still follows the project's events.
    fn manual_wiring(
        workspace: &Entity<Workspace>,
        project: &Entity<Project>,
        cx: &mut gpui::VisualTestContext,
    ) -> Entity<Wiring> {
        let this = workspace.downgrade();
        let project = project.clone();
        cx.update(|window, cx| {
            let handle = window.window_handle();
            cx.new(|cx| Wiring::new(this, handle, project, cx))
        })
    }

    fn queue_plugin(
        wiring: &Entity<Wiring>,
        project: &Entity<Project>,
        env: &Env,
        cx: &mut gpui::VisualTestContext,
    ) -> WorktreeId {
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        let plugin = env.dir.path().join("plugin.php");
        wiring.update(cx, |wiring, cx| {
            wiring.wordpress.insert(id, root);
            wiring.queue([(plugin, true)], false, cx);
        });
        id
    }

    fn indexed(wiring: &Entity<Wiring>, cx: &mut gpui::VisualTestContext) -> bool {
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        let found = read_index(&index).contains_file(
            &wiring
                .read_with(cx, |wiring, _| wiring.wordpress.values().next().cloned())
                .map(|root| root.join("plugin.php"))
                .unwrap_or_default(),
        );
        found
    }

    #[gpui::test]
    async fn test_removing_a_worktree_drops_the_files_still_queued(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = queue_plugin(&wiring, &project, &env, cx);
        assert_eq!(wiring.read_with(cx, |wiring, _| wiring.pending.len()), 1);

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();

        wiring.read_with(cx, |wiring, _| {
            assert!(wiring.pending.is_empty());
            assert!(wiring.worker.is_none(), "the worker has nothing left to do");
            assert!(
                read_index(&wiring.index)
                    .hook_summaries()
                    .iter()
                    .all(|hook| { hook.name != "plugin_loaded_hook" })
            );
        });
    }

    #[gpui::test]
    async fn test_removing_a_worktree_during_a_running_batch_forgets_what_it_adds(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = queue_plugin(&wiring, &project, &env, cx);

        // Step the executor until the worker has taken the batch but not yet applied it.
        let mut taken = false;
        for _ in 0..200 {
            cx.executor().tick();
            if wiring.read_with(cx, |wiring, _| wiring.pending.is_empty()) {
                taken = true;
                break;
            }
        }
        assert!(taken, "the worker took the batch");
        assert!(!indexed(&wiring, cx), "the batch is still running");

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();

        wiring.read_with(cx, |wiring, _| {
            assert!(wiring.stale_roots.is_empty());
            assert!(
                read_index(&wiring.index)
                    .hook_summaries()
                    .iter()
                    .all(|hook| { hook.name != "plugin_loaded_hook" })
            );
            assert_eq!(
                read_index(&wiring.index).file_count_under(Path::new("/")),
                0
            );
        });
    }

    #[gpui::test]
    async fn test_a_deleted_file_leaves_the_index_while_the_setting_is_off(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["plugin_loaded_hook"]);

        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(
                        &json!({ "zenith": { "wordpress": { "enabled": false } } }).to_string(),
                        cx,
                    )
                    .unwrap();
            });
        });
        cx.run_until_parked();
        std::fs::remove_file(env.dir.path().join("plugin.php")).unwrap();
        let deleted = project.update(cx, |project, cx| {
            let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
            project.delete_file(
                project::ProjectPath {
                    worktree_id,
                    path: util::rel_path::rel_path("plugin.php").into(),
                },
                cx,
            )
        });
        deleted.expect("the file is in the project").await.unwrap();
        cx.run_until_parked();

        assert!(hook_names(&panel, cx).is_empty());
    }

    #[test]
    fn test_new_files_stop_at_the_cap_whatever_path_brings_them() {
        let dir = tempfile::tempdir().unwrap();
        let root: Arc<Path> = Arc::from(dir.path());
        let roots = [root.clone()];
        let write = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, format!("<?php\ndo_action('{name}_hook');\n")).unwrap();
            path
        };
        let paths: Vec<PathBuf> = ["a.php", "b.php", "c.php", "d.php"].map(write).into();
        let index = RwLock::new(WordPressIndex::new());
        let files = |index: &RwLock<WordPressIndex>| read_index(index).file_count_under(&root);

        // The first batch (the initial listing) fills the root up to the cap.
        let first = paths[..3].iter().map(|path| (path.clone(), true)).collect();
        apply_changes(&index, first, &roots, 2);
        assert_eq!(files(&index), 2);

        // A later event for a new file finds no room ...
        apply_changes(&index, HashMap::from([(paths[3].clone(), true)]), &roots, 2);
        assert!(!read_index(&index).contains_file(&paths[3]));
        assert_eq!(files(&index), 2);

        // ... an indexed file may still change, and deleting one makes room again.
        let indexed_path = paths
            .iter()
            .find(|path| read_index(&index).contains_file(path))
            .unwrap()
            .clone();
        apply_changes(
            &index,
            HashMap::from([(indexed_path.clone(), true)]),
            &roots,
            2,
        );
        assert_eq!(files(&index), 2);
        apply_changes(&index, HashMap::from([(indexed_path, false)]), &roots, 2);
        apply_changes(&index, HashMap::from([(paths[3].clone(), true)]), &roots, 2);
        assert!(read_index(&index).contains_file(&paths[3]));
        assert_eq!(files(&index), 2);
    }

    #[test]
    fn test_apply_changes_stops_at_the_total_hook_cap() {
        let dir = tempfile::tempdir().unwrap();
        let roots = [Arc::<Path>::from(dir.path())];
        let two_hooks = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, "<?php\ndo_action('x');\ndo_action('y');\n").unwrap();
            path
        };
        let (a, b, c) = (two_hooks("a.php"), two_hooks("b.php"), two_hooks("c.php"));
        let index = RwLock::new(WordPressIndex::with_hook_cap(4));
        let batch = [&a, &b, &c].map(|path| (path.clone(), true)).into();
        apply_changes(&index, batch, &roots, MAX_INDEXED_FILES);
        let held = [&a, &b, &c]
            .iter()
            .filter(|path| read_index(&index).contains_file(path))
            .count();
        assert_eq!(held, 2, "two files of two hooks fill a cap of four");
    }

    #[gpui::test]
    async fn test_a_hook_is_named_after_its_project_folder_while_it_is_open(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = panel.read_with(cx, |panel, _| panel.index.clone());
        let source = |name: &str| {
            read_index(&index)
                .hook_summaries()
                .into_iter()
                .find(|hook| hook.name == name)
                .expect(name)
                .source
        };
        let folder = env
            .dir
            .path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        assert_eq!(source("plugin_loaded_hook"), folder);

        // Once the folder leaves the project it names nothing.
        let id = cx.update(|_, cx| project.read(cx).worktrees(cx).next().unwrap().read(cx).id());
        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();
        write_index(&index).index_source(
            env.dir.path().join("late.php"),
            "<?php\ndo_action('late_hook');\n",
        );
        assert_eq!(source("late_hook"), None);
    }

    #[gpui::test]
    async fn test_progress_counts_the_rounds_in_folder_order(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        // Queued with the later folder first; nothing has to exist to be counted.
        let files: Vec<(PathBuf, bool)> = ["zz", "wp-includes"]
            .into_iter()
            .flat_map(|folder| {
                let root = root.clone();
                (0..600).map(move |n| (root.join(folder).join(format!("f{n}.php")), true))
            })
            .collect();
        wiring.update(cx, |wiring, cx| {
            wiring.wordpress.insert(id, root);
            wiring.queue(files, false, cx);
        });
        cx.run_until_parked();

        let progress = |done: usize, folder: &str| IndexProgress {
            done,
            queued: 1_200,
            folder: Some(folder.to_string()),
        };
        wiring.read_with(cx, |wiring, _| {
            assert_eq!(
                wiring.progress_log,
                [
                    progress(500, "wp-includes"),
                    progress(1_000, "wp-includes"),
                    progress(1_200, "zz"),
                ]
            );
            assert_eq!(read_index(&wiring.index).unread_count(), 0);
        });
    }

    #[test]
    fn test_a_file_in_the_project_folder_itself_has_no_top_folder() {
        let roots = [Arc::<Path>::from(Path::new("/p"))];
        let folder = |path: &str| top_folder(Path::new(path), &roots);
        assert_eq!(
            folder("/p/wp-includes/a/b.php").as_deref(),
            Some("wp-includes")
        );
        assert_eq!(folder("/p/a.php"), None);
        assert_eq!(folder("/q/x/a.php"), None);
    }

    #[test]
    fn test_files_that_cannot_be_read_are_counted() {
        let dir = tempfile::tempdir().unwrap();
        let large = dir.path().join("a.php");
        let folder = dir.path().join("b.php");
        let gone = dir.path().join("gone.php");
        std::fs::write(&large, " ".repeat(MAX_INDEXED_FILE_BYTES + 1)).unwrap();
        std::fs::create_dir(&folder).unwrap();
        let index = RwLock::new(WordPressIndex::new());
        let unread = |index: &RwLock<WordPressIndex>| {
            let index = read_index(index);
            (
                index.unread_count(),
                index.first_unread().map(Path::to_path_buf),
            )
        };
        apply(
            &index,
            HashMap::from([(large.clone(), true), (folder.clone(), true), (gone, true)]),
        );
        assert_eq!(unread(&index), (2, Some(large.clone())));

        // Readable again, it is no longer counted.
        std::fs::write(&large, "<?php\n").unwrap();
        apply(&index, HashMap::from([(large, true)]));
        assert_eq!(unread(&index), (1, Some(folder.clone())));
        apply(&index, HashMap::from([(folder, false)]));
        assert_eq!(unread(&index), (0, None));
    }

    #[test]
    fn test_the_core_version_comes_from_the_files_read() {
        let dir = tempfile::tempdir().unwrap();
        let core = dir.path().join("wp-includes");
        std::fs::create_dir(&core).unwrap();
        let file = core.join("version.php");
        std::fs::write(&file, "<?php\n$wp_version = '6.8.1';\n").unwrap();
        let index = RwLock::new(WordPressIndex::new());
        apply(&index, HashMap::from([(file.clone(), true)]));
        assert_eq!(read_index(&index).core_version(), Some("6.8.1"));
        apply(&index, HashMap::from([(file, false)]));
        assert_eq!(read_index(&index).core_version(), None);
    }

    #[gpui::test]
    async fn test_files_outside_the_project_folders_still_count_as_done(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        wiring.update(cx, |wiring, cx| {
            wiring.wordpress.insert(id, root);
            wiring.queue([(PathBuf::from("/elsewhere/a.php"), true)], false, cx);
        });
        cx.run_until_parked();
        wiring.read_with(cx, |wiring, _| {
            let last = wiring.progress_log.last();
            assert_eq!(
                last.map(|progress| (progress.done, progress.queued)),
                Some((1, 1))
            );
        });
    }

    #[test]
    fn test_a_readable_file_at_the_cap_is_no_longer_unread() {
        let dir = tempfile::tempdir().unwrap();
        let roots = [Arc::<Path>::from(dir.path())];
        let first = dir.path().join("a.php");
        let large = dir.path().join("b.php");
        std::fs::write(&first, "<?php\n").unwrap();
        std::fs::write(&large, " ".repeat(MAX_INDEXED_FILE_BYTES + 1)).unwrap();
        let index = RwLock::new(WordPressIndex::new());
        let apply = |path: &PathBuf| {
            apply_changes(&index, HashMap::from([(path.clone(), true)]), &roots, 1);
            read_index(&index).unread_count()
        };
        assert_eq!(apply(&large), 1);
        assert_eq!(apply(&first), 1);
        assert_eq!(apply(&large), 1, "still too large");
        std::fs::write(&large, "<?php\n").unwrap();
        assert_eq!(apply(&large), 0, "readable, only left out by the cap");
        assert_eq!(read_index(&index).file_count(), 1);
    }

    #[test]
    fn test_the_folder_is_named_by_its_header() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, content: &str| {
            std::fs::write(dir.path().join(name), content).unwrap();
        };
        assert_eq!(folder_kind(dir.path()), FolderKind::Site);
        write("main.php", "<?php\n/*\n * Plugin Name: Acme\n */\n");
        assert_eq!(folder_kind(dir.path()), FolderKind::Plugin);
        write("style.css", "/*\nTheme Name: Acme\n*/\n");
        assert_eq!(folder_kind(dir.path()), FolderKind::Theme);
        write("wp-config.php", "<?php\n");
        assert_eq!(folder_kind(dir.path()), FolderKind::Site);
    }

    #[test]
    fn test_the_paths_past_the_cap_are_told() {
        let paths = [
            rel("vendor/x.php"),
            rel("a.php"),
            rel("b.php"),
            rel("c.php"),
        ];
        let paths = || paths.iter().map(|path| path.as_ref());
        let past = |cap| {
            past_cap(paths(), cap)
                .into_iter()
                .map(|path| path.as_unix_str().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(past(1), ["b.php", "c.php"]);
        assert_eq!(past(3), Vec::<String>::new());
    }

    #[test]
    fn test_a_file_left_out_by_the_cap_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.php"), dir.path().join("b.php"));
        std::fs::write(&a, "<?php\ndo_action('a_hook');\n").unwrap();
        std::fs::write(&b, "<?php\ndo_action('b_hook');\n").unwrap();
        let index = RwLock::new(WordPressIndex::new());
        let roots: [Arc<Path>; 1] = [Arc::from(dir.path())];
        apply_changes(&index, HashMap::from([(a.clone(), true)]), &roots, 1);
        assert_eq!(read_index(&index).capped.len(), 0);
        apply_changes(&index, HashMap::from([(b.clone(), true)]), &roots, 1);
        assert_eq!(read_index(&index).capped.len(), 1);
        // Once there is room for it, it is no longer left out.
        apply_changes(&index, HashMap::from([(a, false)]), &roots, 1);
        apply_changes(&index, HashMap::from([(b, true)]), &roots, 1);
        assert_eq!(read_index(&index).capped.len(), 0);
    }

    #[gpui::test]
    async fn test_a_long_job_reaches_the_panel_as_it_runs(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let mut tree = serde_json::Map::new();
        std::fs::create_dir_all(env.dir.path().join("gen")).unwrap();
        for n in 0..1_200 {
            let source = format!("<?php\ndo_action('gen_{n}_hook');\n");
            std::fs::write(env.dir.path().join(format!("gen/f{n}.php")), &source).unwrap();
            tree.insert(format!("f{n}.php"), json!(source));
        }
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                env.dir.path().join("gen").to_str().unwrap(),
                serde_json::Value::Object(tree),
            )
            .await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.progress.done, panel.progress.queued), (1_202, 1_202));
            assert!(!panel.loading());
            // The folder has a `wp-config.php`.
            assert_eq!(panel.folder, Some(FolderKind::Site));
        });

        panel.update(cx, |_, cx| cx.emit(ReindexRequested));
        let mut seen = false;
        for _ in 0..100_000 {
            seen = panel.read_with(cx, |panel, _| {
                panel.loading() && panel.progress.folder.as_deref() == Some("gen")
            });
            if seen || !cx.executor().tick() {
                break;
            }
        }
        assert!(seen, "the running job was never shown");
        cx.run_until_parked();
        assert!(!panel.read_with(cx, |panel, _| panel.loading()));
    }

    #[gpui::test]
    async fn test_the_card_opens_the_file_that_was_not_read(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let path = env.dir.path().join("big.php");
        std::fs::write(&path, " ".repeat(MAX_INDEXED_FILE_BYTES + 1)).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_file(path.to_str().unwrap(), b"<?php\n".to_vec())
            .await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        cx.dispatch_action(ToggleWpHooksPanel);
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_none());
        });

        let button = cx.debug_bounds("zenith-wp-open").expect("Open file");
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item_as::<editor::Editor>(cx).is_some());
        });
    }

    #[gpui::test]
    async fn test_the_folder_is_not_named_while_it_is_still_being_scanned(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        // Enough folders that the scan outlasts the first listing.
        let tree: serde_json::Map<String, serde_json::Value> = (0..300)
            .map(|n| (format!("d{n}"), json!({ "x.txt": "" })))
            .collect();
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                env.dir.path().join("deep").to_str().unwrap(),
                serde_json::Value::Object(tree),
            )
            .await;
        // No folder yet, so that its scan starts with the workspace watching.
        let project =
            Project::test(env.app_state.fs.clone(), std::iter::empty::<&Path>(), cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let _added = project.update(cx, |project, cx| {
            project.find_or_create_worktree(env.dir.path(), true, cx)
        });
        let mut seen_scanning = false;
        for _ in 0..1_000_000 {
            let scanning = project.read_with(cx, |project, cx| {
                project.worktrees(cx).next().is_some_and(|worktree| {
                    let worktree = worktree.read(cx);
                    worktree.completed_scan_id() < worktree.scan_id()
                })
            });
            if scanning && let Some(panel) = panel_of(&workspace, cx) {
                seen_scanning = true;
                panel.read_with(cx, |panel, _| assert_eq!(panel.folder, None));
            }
            if !cx.executor().tick() {
                break;
            }
        }
        assert!(seen_scanning, "the panel never saw the scan running");
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.folder, Some(FolderKind::Site));
        });
    }

    /// The names of the files the index says were left out by the cap.
    fn left_out(index: &RwLock<WordPressIndex>) -> Vec<String> {
        read_index(index)
            .capped
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    #[gpui::test]
    async fn test_every_file_left_out_keeps_the_cap_said(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let extra = env.dir.path().join("zz.php");
        std::fs::write(&extra, "<?php\n").unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_file(extra.to_str().unwrap(), b"<?php\n".to_vec())
            .await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let worktree = project.read_with(cx, |project, cx| {
            project.worktrees(cx).next().expect("a worktree")
        });
        let scan = |cx: &mut gpui::VisualTestContext| {
            wiring.update(cx, |wiring, cx| {
                wiring.max_files = 1;
                let (id, root) = {
                    let worktree = worktree.read(cx);
                    (worktree.id(), worktree.abs_path())
                };
                let task = wiring.scan(worktree.clone(), root, cx);
                wiring.scans.insert(id, task);
            });
            cx.run_until_parked();
        };
        scan(cx);
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        assert_eq!(left_out(&index), ["wp-config.php", "zz.php"]);

        // A new file that sorts first is left out too, and a second listing, which now has the
        // indexed file past the cap, does not count that one.
        let early = env.dir.path().join("a.php");
        env.app_state
            .fs
            .as_fake()
            .insert_file(early.to_str().unwrap(), b"<?php\n".to_vec())
            .await;
        cx.run_until_parked();
        scan(cx);
        assert_eq!(left_out(&index), ["a.php", "wp-config.php", "zz.php"]);

        for (name, rest) in [
            ("wp-config.php", vec!["a.php", "zz.php"]),
            ("zz.php", vec!["a.php"]),
            ("a.php", vec![]),
        ] {
            env.app_state
                .fs
                .remove_file(&env.dir.path().join(name), Default::default())
                .await
                .unwrap();
            cx.run_until_parked();
            assert_eq!(left_out(&index), rest, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_only_what_an_editor_can_open_is_offered() {
        let dir = tempfile::tempdir().unwrap();
        let large = dir.path().join("a.php");
        let broken = dir.path().join("b.php");
        std::fs::write(&large, " ".repeat(MAX_INDEXED_FILE_BYTES + 1)).unwrap();
        std::os::unix::fs::symlink(dir.path().join("nowhere"), &broken).unwrap();
        let index = RwLock::new(WordPressIndex::new());
        apply(
            &index,
            HashMap::from([(large.clone(), true), (broken.clone(), true)]),
        );
        {
            let index = read_index(&index);
            assert_eq!(index.unread_count(), 2);
            assert!(!index.unopenable.contains(&large));
            assert!(index.unopenable.contains(&broken));
        }
        // The link leads somewhere now.
        std::fs::write(dir.path().join("nowhere"), "<?php\n").unwrap();
        apply(&index, HashMap::from([(broken, true)]));
        assert!(read_index(&index).unopenable.is_empty());
    }

    /// Adds a theme folder without PHP, whose scan takes long, and runs until the wiring has
    /// taken it up. The folder on the disk goes with the returned guard.
    async fn start_theme_scan(
        env: &Env,
        project: &Entity<Project>,
        wiring: &Entity<Wiring>,
        cx: &mut gpui::VisualTestContext,
    ) -> (WorktreeId, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let style = "/*\nTheme Name: Slow\n*/";
        std::fs::write(dir.path().join("style.css"), style).unwrap();
        let mut tree: serde_json::Map<String, serde_json::Value> = (0..300)
            .map(|n| (format!("d{n}"), json!({ "x.txt": "" })))
            .collect();
        tree.insert("style.css".to_string(), json!(style));
        env.app_state
            .fs
            .as_fake()
            .insert_tree(dir.path(), serde_json::Value::Object(tree))
            .await;
        let (worktree, _) = project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(dir.path(), true, cx)
            })
            .await
            .unwrap();
        let id = wiring.update(cx, |wiring, cx| {
            let (id, root) = {
                let worktree = worktree.read(cx);
                (worktree.id(), worktree.abs_path())
            };
            let task = wiring.scan(worktree.clone(), root, cx);
            wiring.scans.insert(id, task);
            id
        });
        for _ in 0..100_000 {
            if wiring.read_with(cx, |wiring, _| wiring.wordpress.contains_key(&id))
                || !cx.executor().tick()
            {
                break;
            }
        }
        assert!(wiring.read_with(cx, |wiring, _| wiring.wordpress.contains_key(&id)));
        assert!(still_scanning(project, id, cx), "the scan is over already");
        (id, dir)
    }

    fn still_scanning(
        project: &Entity<Project>,
        id: WorktreeId,
        cx: &mut gpui::VisualTestContext,
    ) -> bool {
        project.read_with(cx, |project, cx| {
            project.worktree_for_id(id, cx).is_some_and(|worktree| {
                let worktree = worktree.read(cx);
                worktree.completed_scan_id() < worktree.scan_id()
            })
        })
    }

    #[gpui::test]
    async fn test_nothing_is_said_of_a_folder_while_another_is_being_scanned(
        cx: &mut TestAppContext,
    ) {
        const SAYS: Option<&str> = Some("This folder has a theme header but the index is empty.");
        // Off, so that only the scans started here run.
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let project =
            Project::test(env.app_state.fs.clone(), std::iter::empty::<&Path>(), cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let wiring = manual_wiring(&workspace, &project, cx);
        let says = |cx: &mut gpui::VisualTestContext| {
            let panel = panel_of(&workspace, cx).expect("panel added");
            panel.read_with(cx, |panel, _| panel.empty_description())
        };

        // One empty theme folder says so once it is scanned.
        let (_, _first) = start_theme_scan(&env, &project, &wiring, cx).await;
        cx.run_until_parked();
        assert_eq!(says(cx), SAYS);

        // Not while another is in its first scan.
        let (second, _second) = start_theme_scan(&env, &project, &wiring, cx).await;
        while still_scanning(&project, second, cx) {
            assert_eq!(says(cx), None);
            if !cx.executor().tick() {
                break;
            }
        }
        cx.run_until_parked();
        assert_eq!(says(cx), SAYS);

        // A folder removed in its first scan leaves nothing behind.
        let (removed, _removed) = start_theme_scan(&env, &project, &wiring, cx).await;
        assert_eq!(says(cx), None);
        project.update(cx, |project, cx| project.remove_worktree(removed, cx));
        cx.run_until_parked();
        assert_eq!(says(cx), SAYS);

        // Nor does a re-index that drops a running scan and, being off, starts none.
        let (_, _dropped) = start_theme_scan(&env, &project, &wiring, cx).await;
        assert_eq!(says(cx), None);
        wiring.update(cx, |wiring, cx| wiring.reindex(cx));
        cx.run_until_parked();
        assert_eq!(says(cx), SAYS);
    }

    /// Adds the env folder with enough in it that its first scan outlasts the listing.
    async fn slow_folder(env: &Env) {
        let tree: serde_json::Map<String, serde_json::Value> = (0..300)
            .map(|n| (format!("d{n}"), json!({ "x.txt": "" })))
            .collect();
        env.app_state
            .fs
            .as_fake()
            .insert_tree(env.dir.path().join("deep"), serde_json::Value::Object(tree))
            .await;
    }

    const THEME_SAYS: &str = "This folder has a theme header but the index is empty.";

    /// A workspace with one theme folder, its `functions.php` a hook, scanned to its end.
    async fn theme_scanned<'a>(
        env: &Env,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        Entity<WpHooksPanel>,
        tempfile::TempDir,
        &'a mut gpui::VisualTestContext,
    ) {
        let theme = tempfile::tempdir().unwrap();
        let style = "/*\nTheme Name: Gone\n*/";
        let functions = "<?php\ndo_action('theme_hook');\n";
        std::fs::write(theme.path().join("style.css"), style).unwrap();
        std::fs::write(theme.path().join("functions.php"), functions).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                theme.path(),
                json!({ "style.css": style, "functions.php": functions }),
            )
            .await;
        let project =
            Project::test(env.app_state.fs.clone(), std::iter::empty::<&Path>(), cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(theme.path(), true, cx)
            })
            .await
            .unwrap();
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        assert_eq!(says(&panel, cx), Some(THEME_SAYS), "the theme is scanned");
        (project, workspace, panel, theme, cx)
    }

    fn says(
        panel: &Entity<WpHooksPanel>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<&'static str> {
        panel.read_with(cx, |panel, _| panel.empty_description())
    }

    fn reindex(panel: &Entity<WpHooksPanel>, cx: &mut gpui::VisualTestContext) {
        panel.update(cx, |_, cx| cx.emit(ReindexRequested));
    }

    #[gpui::test]
    async fn test_a_rescan_says_nothing_before_it_has_looked(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (_, _, panel, _theme, cx) = theme_scanned(&env, cx).await;
        reindex(&panel, cx);
        assert_eq!(says(&panel, cx), None);
        cx.run_until_parked();
        assert_eq!(says(&panel, cx), Some(THEME_SAYS));
    }

    #[gpui::test]
    async fn test_nothing_is_said_before_an_added_folder_is_looked_at(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (project, _, panel, _theme, cx) = theme_scanned(&env, cx).await;
        let _added = project.update(cx, |project, cx| {
            project.find_or_create_worktree(env.dir.path(), true, cx)
        });
        while project.read_with(cx, |project, cx| project.worktrees(cx).count()) < 2
            && cx.executor().tick()
        {}
        assert_eq!(says(&panel, cx), None);
    }

    #[gpui::test]
    async fn test_a_folder_that_left_wordpress_is_forgotten(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (_, _, panel, theme, cx) = theme_scanned(&env, cx).await;
        assert_eq!(hook_names(&panel, cx), ["theme_hook"]);
        std::fs::remove_file(theme.path().join("style.css")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        assert_eq!(says(&panel, cx), None);
        assert_eq!(hook_names(&panel, cx), Vec::<String>::new());
        let index = panel.read_with(cx, |panel, _| panel.index.clone());
        assert_eq!(read_index(&index).roots, Vec::<PathBuf>::new());
    }

    #[cfg(unix)]
    #[gpui::test]
    async fn test_the_other_folder_is_spoken_of_when_one_leaves_wordpress(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;
        let env = setup(cx, json!({}), false).await;
        let (project, _, panel, theme, cx) = theme_scanned(&env, cx).await;
        // The second folder cannot be listed during the re-index, so its own scan says nothing:
        // only what was kept of it can name it once the theme has left.
        let (first, _theme_worktree) = {
            let added = project.update(cx, |project, cx| {
                project.find_or_create_worktree(env.dir.path(), true, cx)
            });
            added.await.unwrap()
        };
        cx.run_until_parked();
        let first = first.read_with(cx, |worktree, _| worktree.abs_path());
        std::fs::remove_file(theme.path().join("style.css")).unwrap();
        let mode = |mode| {
            std::fs::set_permissions(env.dir.path(), std::fs::Permissions::from_mode(mode))
                .unwrap();
        };
        mode(0o000);
        reindex(&panel, cx);
        cx.run_until_parked();
        mode(0o700);
        assert_eq!(says(&panel, cx), Some("No PHP files were found."));
        assert_eq!(hook_names(&panel, cx), ["plugin_loaded_hook"]);
        let index = panel.read_with(cx, |panel, _| panel.index.clone());
        assert_eq!(read_index(&index).roots, [first.to_path_buf()]);
    }

    #[cfg(unix)]
    #[gpui::test]
    async fn test_a_folder_that_cannot_be_listed_keeps_what_was_read(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;
        let env = setup(cx, json!({}), false).await;
        let (_, _, panel, theme, cx) = theme_scanned(&env, cx).await;
        let mode = |mode| {
            std::fs::set_permissions(theme.path(), std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o000);
        reindex(&panel, cx);
        cx.run_until_parked();
        mode(0o700);
        assert_eq!(says(&panel, cx), Some(THEME_SAYS));
        assert_eq!(hook_names(&panel, cx), ["theme_hook"]);
    }

    #[gpui::test(iterations = 20)]
    async fn test_a_nested_folder_that_leaves_wordpress_takes_no_file_of_the_outer_one(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false).await;
        let inner = env.dir.path().join("a/b");
        let style = "/*\nTheme Name: Inner\n*/";
        let functions = "<?php\ndo_action('inner_hook');\n";
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("style.css"), style).unwrap();
        std::fs::write(inner.join("functions.php"), functions).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                &inner,
                json!({ "style.css": style, "functions.php": functions }),
            )
            .await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        project
            .update(cx, |project, cx| project.create_worktree(&inner, true, cx))
            .await
            .unwrap();
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        std::fs::remove_file(inner.join("style.css")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);
        assert_eq!(says(&panel, cx), Some("No PHP files were found."));
    }

    /// The env folder (a site) with a theme in `a/b`, both open and scanned.
    async fn site_with_a_theme_inside<'a>(
        env: &Env,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<WpHooksPanel>,
        PathBuf,
        &'a mut gpui::VisualTestContext,
    ) {
        let inner = env.dir.path().join("a/b");
        let style = "/*\nTheme Name: Inner\n*/";
        let functions = "<?php\ndo_action('inner_hook');\n";
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("style.css"), style).unwrap();
        std::fs::write(inner.join("functions.php"), functions).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                &inner,
                json!({ "style.css": style, "functions.php": functions }),
            )
            .await;
        let (project, workspace, cx) = open_workspace(env, cx).await;
        cx.run_until_parked();
        project
            .update(cx, |project, cx| project.create_worktree(&inner, true, cx))
            .await
            .unwrap();
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);
        (panel, inner, cx)
    }

    #[gpui::test(iterations = 20)]
    async fn test_nested_folders_that_both_leave_wordpress_are_forgotten(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (panel, inner, cx) = site_with_a_theme_inside(&env, cx).await;
        std::fs::remove_file(env.dir.path().join("wp-config.php")).unwrap();
        std::fs::remove_file(inner.join("style.css")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), Vec::<String>::new());
        let index = panel.read_with(cx, |panel, _| panel.index.clone());
        assert_eq!(read_index(&index).roots, Vec::<PathBuf>::new());
    }

    #[gpui::test(iterations = 20)]
    async fn test_an_outer_folder_that_leaves_wordpress_takes_no_file_of_the_inner_one(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false).await;
        let (panel, _, cx) = site_with_a_theme_inside(&env, cx).await;
        std::fs::remove_file(env.dir.path().join("wp-config.php")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);
    }

    /// A theme folder scanned to its end, then the slow env folder still in its first scan, then
    /// the theme's header gone (with `both`, the env folder's WordPress files too) and a re-index.
    async fn reindex_after_the_header_left<'a>(
        env: &Env,
        both: bool,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Project>,
        WorktreeId,
        Entity<WpHooksPanel>,
        // Kept by the caller: a folder that is gone is another thing than one without a header.
        tempfile::TempDir,
        &'a mut gpui::VisualTestContext,
    ) {
        slow_folder(env).await;
        let (project, _, panel, theme, cx) = theme_scanned(env, cx).await;
        let added = project.update(cx, |project, cx| {
            project.find_or_create_worktree(env.dir.path(), true, cx)
        });
        let (slow, _) = added.await.unwrap();
        let slow = slow.read_with(cx, |worktree, _| worktree.id());
        let index = panel.read_with(cx, |panel, _| panel.index.clone());
        while read_index(&index).roots.len() < 2 && cx.executor().tick() {}
        assert_eq!(read_index(&index).roots.len(), 2, "the second is detected");
        assert_eq!(says(&panel, cx), None, "the second scan is running");
        assert!(
            still_scanning(&project, slow, cx),
            "the scan is over already"
        );

        std::fs::remove_file(theme.path().join("style.css")).unwrap();
        if both {
            std::fs::remove_file(env.dir.path().join("wp-config.php")).unwrap();
        }
        reindex(&panel, cx);
        (project, slow, panel, theme, cx)
    }

    #[gpui::test]
    async fn test_a_rescan_that_finds_no_wordpress_still_ends(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false).await;
        let (_, _, panel, _theme, cx) = reindex_after_the_header_left(&env, true, cx).await;
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert!(!panel.scanning, "the panel still says a scan is running");
            // Neither folder is a WordPress one now, so there is nothing to say of one.
            assert_eq!(panel.empty_description(), None);
        });
        assert_eq!(hook_names(&panel, cx), Vec::<String>::new());
    }

    #[gpui::test(iterations = 20)]
    async fn test_a_rescan_that_ends_early_does_not_speak_for_one_still_running(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false).await;
        let (project, slow, panel, _theme, cx) =
            reindex_after_the_header_left(&env, false, cx).await;
        while still_scanning(&project, slow, cx) {
            panel.read_with(cx, |panel, _| assert_eq!(panel.empty_description(), None));
            if !cx.executor().tick() {
                break;
            }
        }
        cx.run_until_parked();
        assert_eq!(says(&panel, cx), Some("No PHP files were found."));
    }

    /// The theme cannot be listed and its first scan never ended, so nothing says it left.
    #[cfg(unix)]
    #[gpui::test(iterations = 20)]
    async fn test_a_nested_folder_never_scanned_to_its_end_keeps_its_hooks(
        cx: &mut TestAppContext,
    ) {
        use std::os::unix::fs::PermissionsExt as _;
        // Off, so that only the scans started here run.
        let env = setup(cx, json!({ "wordpress": { "enabled": false } }), false).await;
        let inner = env.dir.path().join("a/b");
        let style = "/*\nTheme Name: Inner\n*/";
        let functions = "<?php\ndo_action('inner_hook');\n";
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("style.css"), style).unwrap();
        std::fs::write(inner.join("functions.php"), functions).unwrap();
        // Many folders, so that the theme's first scan takes long.
        let mut tree: serde_json::Map<String, serde_json::Value> = (0..300)
            .map(|n| (format!("d{n}"), json!({ "x.txt": "" })))
            .collect();
        tree.insert("style.css".into(), style.into());
        tree.insert("functions.php".into(), functions.into());
        env.app_state
            .fs
            .as_fake()
            .insert_tree(&inner, serde_json::Value::Object(tree))
            .await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let start = |worktree: &Entity<Worktree>, cx: &mut gpui::VisualTestContext| {
            wiring.update(cx, |wiring, cx| {
                let (id, root) =
                    worktree.read_with(cx, |worktree, _| (worktree.id(), worktree.abs_path()));
                let task = wiring.scan(worktree.clone(), root, cx);
                wiring.scans.insert(id, task);
                id
            })
        };
        let site = project.read_with(cx, |project, cx| project.worktrees(cx).next().unwrap());
        start(&site, cx);
        cx.run_until_parked();

        let added = project.update(cx, |project, cx| project.create_worktree(&inner, true, cx));
        let theme = added.await.unwrap();
        let theme_id = start(&theme, cx);
        // Until the theme's one file has been listed and read.
        while wiring.read_with(cx, |wiring, _| {
            !(wiring.wordpress.contains_key(&theme_id)
                && wiring.worker.is_none()
                && wiring.progress.done == 1
                && wiring.progress.queued == 1)
        }) && cx.executor().tick()
        {}
        assert!(
            still_scanning(&project, theme_id, cx),
            "its scan is over already"
        );

        let mode = |mode| {
            std::fs::set_permissions(&inner, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o000);
        std::fs::remove_file(env.dir.path().join("wp-config.php")).unwrap();
        // As a re-index does it.
        wiring.update(cx, |wiring, _| {
            wiring.scans.clear();
            wiring.scanning.clear();
        });
        start(&site, cx);
        start(&theme, cx);
        cx.run_until_parked();
        mode(0o700);
        let panel = panel_of(&workspace, cx).expect("panel added");
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);
    }

    /// A site with a theme in `a/b`, both scanned, with the project that holds them.
    async fn site_and_theme<'a>(
        env: &Env,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<WpHooksPanel>,
        PathBuf,
        &'a mut gpui::VisualTestContext,
    ) {
        let inner = env.dir.path().join("a/b");
        let style = "/*\nTheme Name: Inner\n*/";
        let functions = "<?php\ndo_action('inner_hook');\n";
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("style.css"), style).unwrap();
        std::fs::write(inner.join("functions.php"), functions).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_tree(
                &inner,
                json!({ "style.css": style, "functions.php": functions }),
            )
            .await;
        let (project, workspace, cx) = open_workspace(env, cx).await;
        cx.run_until_parked();
        project
            .update(cx, |project, cx| project.create_worktree(&inner, true, cx))
            .await
            .unwrap();
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);
        (project, panel, inner, cx)
    }

    #[gpui::test(iterations = 20)]
    async fn test_a_folder_that_left_is_forgotten_once_its_nested_one_is_closed(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false).await;
        let (project, panel, _, cx) = site_and_theme(&env, cx).await;
        std::fs::remove_file(env.dir.path().join("wp-config.php")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);

        let theme = project.read_with(cx, |project, cx| {
            project.worktrees(cx).nth(1).unwrap().read(cx).id()
        });
        project.update(cx, |project, cx| project.remove_worktree(theme, cx));
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), Vec::<String>::new());
    }

    /// The theme left first; when the site leaves, the theme cannot be listed, which says nothing
    /// new of it, so both go whichever scan ends first.
    #[cfg(unix)]
    #[gpui::test(iterations = 20)]
    async fn test_a_folder_that_left_earlier_goes_with_the_next_in_any_order(
        cx: &mut TestAppContext,
    ) {
        use std::os::unix::fs::PermissionsExt as _;
        let env = setup(cx, json!({}), false).await;
        let (_, panel, inner, cx) = site_and_theme(&env, cx).await;
        std::fs::remove_file(inner.join("style.css")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        assert_eq!(hook_names(&panel, cx), ["inner_hook", "plugin_loaded_hook"]);

        let mode = |mode| {
            std::fs::set_permissions(&inner, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o000);
        std::fs::remove_file(env.dir.path().join("wp-config.php")).unwrap();
        reindex(&panel, cx);
        cx.run_until_parked();
        mode(0o700);
        assert_eq!(hook_names(&panel, cx), Vec::<String>::new());
    }
}
