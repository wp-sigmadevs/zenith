//! Puts the Laravel panel into a workspace and keeps its index current.
//!
//! The panel exists only for a local project with a trusted, visible folder that looks like
//! Laravel. Nothing of an untrusted folder is read until the user trusts it. Only what the panel
//! shows is indexed: the route files under `routes/` (read) and the view paths under
//! `resources/views/` (paths only), and `bootstrap/app.php` is read for the prefix of the API
//! routes. `.env` and `config/` are left alone: nothing consumes them, and `.env` holds secrets.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, PoisonError, RwLock, RwLockWriteGuard},
    time::Duration,
};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Subscription, Task, WeakEntity,
};
use project::{
    Project, UpdatedEntriesSet, WorktreeId,
    trusted_worktrees::{TrustedWorktrees, TrustedWorktreesEvent},
};
use settings::{RegisterSetting, Settings, SettingsContent, SettingsStore};
use util::{paths::PathStyle, rel_path::RelPath};
use workspace::{Workspace, dock::DockPosition};
use worktree::{Snapshot, Worktree};
use zenith_php_tools::{
    StringCompletionSource, add_string_completions, read_regular, worktree_trusted,
};

use crate::{
    FileRoutes, LaravelIndex, LaravelPanel, MAX_UNREAD_FILES, ToggleLaravelPanel,
    laravel_panel::{Lists, Reindex, read_index},
    route_name_prefix,
    route_scan::api_prefix,
};

/// Most view files indexed per worktree; the rest are left out.
/// ponytail: a large app has a few hundred views. Raise it if a monorepo needs more.
const MAX_VIEW_FILES: usize = 20_000;

/// Most route files indexed per worktree; the rest are left out.
/// ponytail: an app has a handful of route files. Raise it if a modular monolith needs more.
const MAX_ROUTE_FILES: usize = 2_000;

/// A route file larger than this is not read (and is left out of the index).
/// ponytail: route files are a few KB. Raise it if a generated one is cut off.
const MAX_ROUTE_FILE_BYTES: usize = 1024 * 1024;

/// Files the worker handles per round. The panel fills round by round, and a removed folder or a
/// closed workspace stops the work between rounds.
const FILES_PER_BATCH: usize = 500;

/// The panel gets a new list at the end of the work and at most this often before that.
const PANEL_REFRESH: Duration = Duration::from_millis(500);

/// The most files of each kind indexed per worktree.
#[derive(Clone, Copy)]
struct Caps {
    views: usize,
    route_files: usize,
}

const CAPS: Caps = Caps {
    views: MAX_VIEW_FILES,
    route_files: MAX_ROUTE_FILES,
};

#[derive(Clone, Debug, PartialEq, RegisterSetting)]
pub struct LaravelSettings {
    pub enabled: bool,
    /// Where the tool window docks.
    pub dock: DockPosition,
}

impl Settings for LaravelSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let laravel = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.laravel.as_ref());
        Self {
            enabled: laravel.and_then(|laravel| laravel.enabled).unwrap_or(true),
            dock: match laravel.and_then(|laravel| laravel.dock) {
                Some(settings::DockPosition::Left) => DockPosition::Left,
                Some(settings::DockPosition::Bottom) => DockPosition::Bottom,
                Some(settings::DockPosition::Right) | None => DockPosition::Right,
            },
        }
    }
}

pub fn init(cx: &mut App) {
    LaravelSettings::register(cx);
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        workspace.register_action(|workspace, _: &ToggleLaravelPanel, window, cx| {
            workspace.toggle_panel_focus::<LaravelPanel>(window, cx);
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

/// Per-workspace state: which worktrees are Laravel, the shared index and the panel.
struct Wiring {
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
    project: Entity<Project>,
    index: Arc<RwLock<LaravelIndex>>,
    panel: Option<Entity<LaravelPanel>>,
    /// One detection-and-scan task per worktree that was trusted when seen.
    scans: HashMap<WorktreeId, Task<()>>,
    /// Worktrees found to be Laravel, with their root.
    laravel: HashMap<WorktreeId, Arc<Path>>,
    /// Those of them whose files are not all listed yet.
    unlisted: HashSet<WorktreeId>,
    /// Files waiting for the worker: `true` = (re)index, `false` = forget.
    pending: HashMap<PathBuf, bool>,
    worker: Option<Task<()>>,
    /// A listing changed what is said of the files not read, which the panel is told of even when
    /// it left nothing to read.
    publish_due: bool,
    /// [`CAPS`]; a test sets small ones.
    caps: Caps,
    /// [`PANEL_REFRESH`]; a test shortens it, as its clock does not move during a job.
    publish_every: Duration,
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
        let index: Arc<RwLock<LaravelIndex>> = Arc::default();
        let route_names = Rc::new(RouteNames {
            wiring: cx.weak_entity(),
            index: index.clone(),
        });
        let mut subscriptions = vec![
            cx.subscribe(&project, Self::on_project_event),
            cx.observe_global::<SettingsStore>(|this, cx| this.refresh(cx)),
            add_string_completions(&project, route_names, cx),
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
            index,
            panel: None,
            scans: HashMap::new(),
            laravel: HashMap::new(),
            unlisted: HashSet::new(),
            pending: HashMap::new(),
            worker: None,
            publish_due: false,
            caps: CAPS,
            publish_every: PANEL_REFRESH,
            stale_roots: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    /// Starts a scan for every trusted local folder not seen yet.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !LaravelSettings::get_global(cx).enabled || !self.project.read(cx).is_local() {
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
    }

    /// Detects Laravel off the main thread; if it is one, adds the panel and queues its files.
    fn scan(
        &self,
        worktree: Entity<Worktree>,
        root: Arc<Path>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let detect_root = root.clone();
            let is_laravel = cx
                .background_spawn(async move { LaravelIndex::is_laravel_project(&detect_root) })
                .await;
            if !is_laravel {
                return;
            }
            // The snapshot is taken in the same step that starts following the worktree's
            // changes, so no update falls in between.
            let Ok((id, snapshot)) = this.update(cx, |this, cx| {
                let (id, snapshot) =
                    worktree.read_with(cx, |worktree, _| (worktree.id(), worktree.snapshot()));
                this.laravel.insert(id, root);
                this.unlisted.insert(id);
                this.ensure_panel(cx);
                (id, snapshot)
            }) else {
                return;
            };
            let Ok(caps) = this.read_with(cx, |this, _| this.caps) else {
                return;
            };
            let listed_root = snapshot.abs_path().clone();
            let (files, left_out, views_skipped) = cx
                .background_spawn(async move {
                    // As many again may be indexed already, from changes; one more says there
                    // are more.
                    let routes = caps.route_files.saturating_add(MAX_UNREAD_FILES + 1);
                    let views = caps.views.saturating_add(1);
                    (
                        indexable_files(&snapshot, caps),
                        past_cap(&snapshot, Kind::Route, caps.route_files, routes),
                        past_cap(&snapshot, Kind::View, caps.views, views),
                    )
                })
                .await;
            // Changes that arrived while listing are newer than the listing.
            if this
                .update(cx, |this, cx| {
                    let said = {
                        let mut index = write_index(&this.index);
                        let routes = index.note_left_out(&listed_root, left_out);
                        index.note_views_left_out(&listed_root, views_skipped) || routes
                    };
                    this.queue(files, false, cx);
                    if said {
                        this.publish_due = true;
                        this.start_worker(cx);
                    }
                })
                .is_err()
            {
                return;
            }
            // A folder still being scanned has more to come, as changes.
            let scan = worktree.read_with(cx, |worktree, _| {
                worktree.as_local().map(|local| local.scan_complete())
            });
            if let Some(scan) = scan {
                scan.await;
            }
            this.update(cx, |this, cx| {
                this.unlisted.remove(&id);
                this.end_loading(cx);
                this.list_missing(cx);
            })
            .ok();
        })
    }

    /// Lists again a folder that had more route files not read than are remembered, once none of
    /// those remembered is left: without this it would be said for good.
    fn list_missing(&mut self, cx: &mut Context<Self>) {
        let roots = read_index(&self.index).roots_to_relist();
        if roots.is_empty() {
            return;
        }
        let again: Vec<(WorktreeId, Arc<Path>)> = self
            .laravel
            .iter()
            // One still being listed comes here again when that ends.
            .filter(|(id, root)| {
                !self.unlisted.contains(id) && roots.iter().any(|other| **other == ***root)
            })
            .map(|(id, root)| (*id, root.clone()))
            .collect();
        for (id, root) in again {
            if let Some(worktree) = self.project.read(cx).worktree_for_id(id, cx)
                && worktree_trusted(&self.project, id, cx)
            {
                let task = self.scan(worktree, root, cx);
                self.scans.insert(id, task);
            }
        }
    }

    fn ensure_panel(&mut self, cx: &mut Context<Self>) {
        if self.panel.is_some() {
            return;
        }
        let workspace = self.workspace.clone();
        let index = self.index.clone();
        let panel = self.window.update(cx, |_, window, cx| {
            let panel = cx.new(|cx| {
                let mut panel = LaravelPanel::new(workspace.clone(), index, cx);
                panel.loading = true;
                panel
            });
            workspace
                .update(cx, |workspace, cx| {
                    workspace.add_panel(panel.clone(), window, cx)
                })
                .ok()?;
            Some(panel)
        });
        self.panel = panel.ok().flatten();
        if let Some(panel) = &self.panel {
            let reindex = cx.subscribe(panel, |this, _, _: &Reindex, cx| this.reindex(cx));
            self._subscriptions.push(reindex);
        }
    }

    /// Reads every trusted folder again. What is indexed stays listed meanwhile.
    fn reindex(&mut self, cx: &mut Context<Self>) {
        self.scans.clear();
        // A dropped scan never takes its folder off this list.
        self.unlisted.clear();
        self.refresh(cx);
        // With nothing started again there is nothing left to wait for.
        if self.scans.is_empty() {
            self.end_loading(cx);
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
                self.unlisted.remove(id);
                if let Some(root) = self.laravel.remove(id) {
                    self.pending.retain(|path, _| !path.starts_with(&root));
                    write_index(&self.index).remove_dir(&root);
                    // The worker forgets it once more, after a running batch, and lists anew.
                    self.stale_roots.push(root);
                    self.start_worker(cx);
                }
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
        if !self.laravel.contains_key(&id) {
            return;
        }
        let Some(worktree) = self.project.read(cx).worktree_for_id(id, cx) else {
            return;
        };
        let snapshot = worktree.read(cx).snapshot();
        let changed: Vec<(PathBuf, bool)> = changes
            .iter()
            .filter_map(|(path, ..)| {
                let path = RelPath::new(
                    Path::new(reread_for(path.as_unix_str())?),
                    PathStyle::local(),
                )
                .ok()?;
                let live = snapshot
                    .entry_for_path(&path)
                    .is_some_and(|entry| entry.is_file() && !entry.is_ignored);
                Some((snapshot.absolutize(&path), live))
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
        for (path, live) in files {
            if newer {
                self.pending.insert(path, live);
            } else {
                self.pending.entry(path).or_insert(live);
            }
        }
        if !self.pending.is_empty() {
            self.start_worker(cx);
        }
    }

    /// The one worker: indexes what waits, round by round, and hands the panel its list, both
    /// read in the background.
    fn start_worker(&mut self, cx: &mut Context<Self>) {
        if self.worker.is_some() {
            return;
        }
        let index = self.index.clone();
        let publish_every = self.publish_every;
        let caps = self.caps;
        self.worker = Some(cx.spawn(async move |this, cx| {
            let mut published = cx.background_executor().now();
            // The index holds something the panel has not been given.
            let mut unpublished = false;
            loop {
                let Ok(job) = this.update(cx, |this, cx| this.next_batch(unpublished, cx)) else {
                    return;
                };
                let Some((batch, roots, last)) = job else {
                    return;
                };
                let now = cx.background_executor().now();
                let publish = last || now.duration_since(published) >= publish_every;
                let index = index.clone();
                let lists = cx
                    .background_spawn(async move {
                        apply_changes(&index, batch, &roots, caps);
                        publish.then(|| Lists::read(&index))
                    })
                    .await;
                unpublished = lists.is_none();
                if let Some(lists) = lists {
                    // After the round: a long one must not make the next one publish again.
                    published = cx.background_executor().now();
                    let handed = this.update(cx, |this, cx| {
                        if let Some(panel) = &this.panel {
                            panel.update(cx, |panel, cx| panel.set_lists(lists, cx));
                        }
                    });
                    if handed.is_err() {
                        return;
                    }
                }
            }
        }));
    }

    /// The worker's next round: up to [`FILES_PER_BATCH`] waiting files that lie under a folder
    /// still in the project, those folders, and whether nothing waits after it. `None` ends the
    /// worker; while the panel is behind, an empty round comes first.
    fn next_batch(
        &mut self,
        unpublished: bool,
        cx: &mut Context<Self>,
    ) -> Option<(HashMap<PathBuf, bool>, Vec<Arc<Path>>, bool)> {
        let unpublished = std::mem::take(&mut self.publish_due) || unpublished;
        // Forget before taking more, so a re-added folder's files are queued after it.
        let stale = std::mem::take(&mut self.stale_roots);
        if !stale.is_empty() {
            let mut index = write_index(&self.index);
            for root in &stale {
                index.remove_dir(root);
            }
        }
        let roots: Vec<Arc<Path>> = self.laravel.values().cloned().collect();
        let paths: Vec<PathBuf> = self.pending.keys().take(FILES_PER_BATCH).cloned().collect();
        let mut batch = HashMap::new();
        for path in paths {
            let live = self.pending.remove(&path).unwrap_or(false);
            if roots.iter().any(|root| path.starts_with(root)) {
                batch.insert(path, live);
            }
        }
        if batch.is_empty() && self.pending.is_empty() && stale.is_empty() && !unpublished {
            // Detached on purpose: this task is the worker, and it ends right here.
            if let Some(worker) = self.worker.take() {
                worker.detach();
            }
            self.end_loading(cx);
            self.list_missing(cx);
            return None;
        }
        let last = self.pending.is_empty();
        Some((batch, roots, last))
    }

    /// Once nothing is being listed or indexed, an empty list in the panel is really empty.
    fn end_loading(&self, cx: &mut Context<Self>) {
        if self.unlisted.is_empty()
            && self.worker.is_none()
            && let Some(panel) = &self.panel
        {
            panel.update(cx, |panel, cx| panel.loaded(cx));
        }
    }
}

/// Route names inside `route('…')` and its kin, in a PHP file of a trusted folder this workspace
/// found to be Laravel, while the setting is on.
struct RouteNames {
    wiring: WeakEntity<Wiring>,
    index: Arc<RwLock<LaravelIndex>>,
}

impl StringCompletionSource for RouteNames {
    fn prefix<'a>(
        &self,
        worktree_id: WorktreeId,
        path: &str,
        line: &'a str,
        cx: &mut App,
    ) -> Option<&'a str> {
        if !LaravelSettings::get_global(cx).enabled || !path.ends_with(".php") {
            return None;
        }
        let prefix = route_name_prefix(line)?;
        let wiring = self.wiring.upgrade()?;
        let wiring = wiring.read(cx);
        if !wiring.laravel.contains_key(&worktree_id) {
            return None;
        }
        let project = wiring.project.clone();
        worktree_trusted(&project, worktree_id, cx).then_some(prefix)
    }

    fn candidates(&self, prefix: &str) -> Vec<String> {
        read_index(&self.index).route_completions(prefix)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Route,
    View,
}

/// What the index takes from a path under a worktree root (unix separators): a `.php` file below
/// `routes/` (a route file) or below `resources/views/` (a view), outside `vendor/` and
/// `node_modules/`. Everything else, `.env` and `config/` included, is left alone.
fn classify(rel: &str) -> Option<Kind> {
    if !rel.ends_with(".php")
        || rel
            .split('/')
            .any(|part| part == "vendor" || part == "node_modules")
    {
        return None;
    }
    if rel.starts_with("routes/") {
        Some(Kind::Route)
    } else if rel.starts_with("resources/views/") {
        Some(Kind::View)
    } else {
        None
    }
}

/// The path to read again when `rel` changes. The prefix of `routes/api.php` is written in
/// `bootstrap/app.php`.
fn reread_for(rel: &str) -> Option<&str> {
    if rel == "bootstrap/app.php" {
        Some("routes/api.php")
    } else {
        classify(rel).map(|_| rel)
    }
}

/// What the application under `root` puts in front of `routes/api.php`: empty for nothing (also
/// when there is no `bootstrap/app.php`), `None` when it cannot be read.
fn api_route_prefix(root: &Path) -> Option<String> {
    let Some(bytes) = read_regular(
        &root.join("bootstrap/app.php"),
        MAX_ROUTE_FILE_BYTES as u64 + 1,
    ) else {
        return Some(String::new());
    };
    if bytes.len() > MAX_ROUTE_FILE_BYTES {
        return None;
    }
    api_prefix(&String::from_utf8_lossy(&bytes))
}

/// The first `caps` paths of each kind that the index takes.
fn indexable_paths<'a>(paths: impl Iterator<Item = &'a RelPath>, caps: Caps) -> Vec<&'a RelPath> {
    let (mut views, mut routes) = (0, 0);
    let mut kept = Vec::new();
    for path in paths {
        let (count, cap) = match classify(path.as_unix_str()) {
            Some(Kind::View) => (&mut views, caps.views),
            Some(Kind::Route) => (&mut routes, caps.route_files),
            None => continue,
        };
        if *count < cap {
            *count += 1;
            kept.push(path);
        }
    }
    kept
}

/// Absolute paths of a worktree's route files and views, ignored entries left out.
fn indexable_files(snapshot: &Snapshot, caps: Caps) -> Vec<(PathBuf, bool)> {
    indexable_paths(
        snapshot.files(false, 0).map(|entry| entry.path.as_ref()),
        caps,
    )
    .into_iter()
    .map(|path| (snapshot.absolutize(path), true))
    .collect()
}

/// The files of `kind` in a worktree that the listing leaves out for the cap on their number,
/// `most` of them at the most.
fn past_cap(snapshot: &Snapshot, kind: Kind, cap: usize, most: usize) -> Vec<PathBuf> {
    snapshot
        .files(false, 0)
        .map(|entry| entry.path.as_ref())
        .filter(|path| classify(path.as_unix_str()) == Some(kind))
        .skip(cap)
        .take(most)
        .map(|path| snapshot.absolutize(path))
        .collect()
}

/// Whether there is something at `path`, so that not reading it is worth saying.
fn is_there(path: &Path) -> bool {
    !matches!(
        std::fs::symlink_metadata(path),
        Err(error) if matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
        )
    )
}

/// The batch as a list, removals first, so the room they free is there for the additions of the
/// same batch.
fn removals_first(batch: HashMap<PathBuf, bool>) -> Vec<(PathBuf, bool)> {
    let mut batch: Vec<_> = batch.into_iter().collect();
    batch.sort_by_key(|(_, live)| *live);
    batch
}

/// Indexes (`true`) or forgets (`false`) each file. A route file is read, bounded, refusing pipes
/// and devices (a project can plant `web.php -> /dev/zero`); one that cannot be read or is over
/// the size cap leaves the index, and is noted as not read unless it is gone. A view is a path only, nothing is read. A file outside `roots`
/// or outside `routes/` and `resources/views/` is ignored, and a new file is left out once its
/// root holds the cap of its kind, counted against what is really indexed. The parse runs without
/// the lock; the lock is held only to insert or remove.
fn apply_changes(
    index: &RwLock<LaravelIndex>,
    batch: HashMap<PathBuf, bool>,
    roots: &[Arc<Path>],
    caps: Caps,
) {
    // Room left per root and kind, from what is really indexed (the initial listing, branch
    // switches and later events all end up here).
    let mut room: Vec<(usize, usize)> = {
        let index = read_index(index);
        roots
            .iter()
            .map(|root| {
                (
                    caps.views.saturating_sub(index.view_count_under(root)),
                    caps.route_files
                        .saturating_sub(index.route_file_count_under(root)),
                )
            })
            .collect()
    };
    for (path, live) in removals_first(batch) {
        let Some(slot) = roots.iter().position(|root| path.starts_with(root)) else {
            continue;
        };
        let root = &roots[slot];
        let kind = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| RelPath::new(rel, PathStyle::local()).ok())
            .and_then(|rel| classify(rel.as_unix_str()));
        let Some(kind) = kind else {
            continue;
        };
        let known = read_index(index).contains_file(&path);
        let left = match kind {
            Kind::View => &mut room[slot].0,
            Kind::Route => &mut room[slot].1,
        };
        if live && !known && *left == 0 {
            match kind {
                Kind::Route => write_index(index).note_unread(root, path),
                Kind::View => {
                    write_index(index).views_left_out.insert(root.to_path_buf());
                }
            }
            continue;
        }
        let bytes = (live && kind == Kind::Route)
            .then(|| read_regular(&path, MAX_ROUTE_FILE_BYTES as u64 + 1))
            .flatten();
        let too_large = bytes
            .as_ref()
            .is_some_and(|bytes| bytes.len() > MAX_ROUTE_FILE_BYTES);
        let not_read =
            too_large || (live && kind == Kind::Route && bytes.is_none() && is_there(&path));
        let routes = bytes.filter(|_| !too_large).map(|bytes| {
            let prefix = if path == root.join("routes/api.php") {
                api_route_prefix(root)
            } else {
                Some(String::new())
            };
            FileRoutes::read(&path, &String::from_utf8_lossy(&bytes), prefix.as_deref())
        });
        let mut index = write_index(index);
        match (live, kind, routes) {
            (true, Kind::View, _) => index.index_view_path(&root.join("resources/views"), &path),
            (true, Kind::Route, Some(routes)) => {
                index.insert_route_file(path.clone(), routes);
                // Refused for the total of routes.
                if !index.contains_file(&path) {
                    index.note_unread(root, path.clone());
                }
            }
            _ => {
                index.remove_file(&path);
                if not_read {
                    index.note_unread(root, path.clone());
                }
            }
        }
        match (known, index.contains_file(&path)) {
            (false, true) => *left -= 1,
            (true, false) => *left += 1,
            _ => {}
        }
    }
}

fn write_index(index: &RwLock<LaravelIndex>) -> RwLockWriteGuard<'_, LaravelIndex> {
    index.write().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{BorrowAppContext as _, TestAppContext};
    use serde_json::{Value, json};

    fn rel(path: &str) -> std::borrow::Cow<'_, RelPath> {
        RelPath::new_test(path)
    }

    #[test]
    fn test_settings_default_to_enabled() {
        assert!(LaravelSettings::from_settings(&SettingsContent::default()).enabled);
        let mut content = SettingsContent::default();
        content.zenith = Some(settings::settings_content::ZenithSettingsContent {
            laravel: Some(settings::settings_content::ZenithLaravelSettingsContent {
                enabled: Some(false),
                dock: None,
            }),
            ..Default::default()
        });
        assert!(!LaravelSettings::from_settings(&content).enabled);
    }

    #[test]
    fn test_only_routes_and_views_are_indexable() {
        for (yes, kind) in [
            ("routes/web.php", Kind::Route),
            ("routes/api/v1.php", Kind::Route),
            ("resources/views/welcome.blade.php", Kind::View),
            ("resources/views/a/b.php", Kind::View),
        ] {
            assert_eq!(classify(yes), Some(kind), "{yes}");
        }
        for no in [
            ".env",
            ".env.example",
            "config/app.php",
            "composer.json",
            "app/Http/routes.php",
            "app/routes/web.php",
            "routes/readme.md",
            "routes/web.php.bak",
            "routes",
            "resources/views/app.js",
            "resources/js/views/a.php",
            "vendor/pkg/routes/web.php",
            "routes/vendor/pkg.php",
            "resources/views/vendor/mail/a.blade.php",
            "resources/views/node_modules/a.php",
        ] {
            assert_eq!(classify(no), None, "{no}");
        }
    }

    #[test]
    fn test_listing_stops_at_each_cap_and_skips_what_is_not_indexed() {
        let names: Vec<String> = (0..5)
            .map(|n| format!("routes/r{n}.php"))
            .chain((0..5).map(|n| format!("resources/views/v{n}.blade.php")))
            .chain(["config/app.php".to_string(), "vendor/x.php".to_string()])
            .collect();
        let paths: Vec<_> = names.iter().map(|name| rel(name)).collect();
        let caps = Caps {
            views: 3,
            route_files: 2,
        };
        let kept = indexable_paths(paths.iter().map(|path| path.as_ref()), caps);
        let count = |kind| {
            kept.iter()
                .filter(|path| classify(path.as_unix_str()) == Some(kind))
                .count()
        };
        assert_eq!((count(Kind::Route), count(Kind::View)), (2, 3));
        assert_eq!(kept.len(), 5, "config/ and vendor/ use up no cap");
        // A full kind does not crowd out the other.
        assert!(kept.iter().any(|p| p.as_unix_str() == "routes/r1.php"));
        assert!(
            kept.iter()
                .any(|p| p.as_unix_str() == "resources/views/v2.blade.php")
        );
    }

    fn apply(index: &RwLock<LaravelIndex>, root: &Path, batch: HashMap<PathBuf, bool>, caps: Caps) {
        apply_changes(index, batch, &[Arc::from(root)], caps);
    }

    fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    fn route_names(index: &RwLock<LaravelIndex>) -> Vec<String> {
        read_index(index)
            .routes_sorted()
            .into_iter()
            .map(|route| route.name)
            .collect()
    }

    fn view_names(index: &RwLock<LaravelIndex>) -> Vec<String> {
        read_index(index)
            .views_sorted()
            .into_iter()
            .map(|view| view.dot_name)
            .collect()
    }

    fn route_source(name: &str) -> String {
        format!("<?php\nRoute::get('/{name}', 'C@m')->name('{name}');\n")
    }

    #[test]
    fn test_apply_changes_reads_routes_bounded_and_forgets_what_vanished() {
        let dir = tempfile::tempdir().unwrap();
        let web = write(dir.path(), "routes/web.php", &route_source("web.home"));
        let huge = write(
            dir.path(),
            "routes/huge.php",
            &format!(
                "{}{}",
                route_source("huge.route"),
                " ".repeat(MAX_ROUTE_FILE_BYTES)
            ),
        );
        let missing = dir.path().join("routes/gone.php");
        let index = RwLock::new(LaravelIndex::new());
        let go = |batch| apply(&index, dir.path(), batch, CAPS);
        go(HashMap::from([
            (web.clone(), true),
            (huge, true),
            (missing, true),
        ]));
        assert_eq!(
            route_names(&index),
            ["web.home"],
            "the oversized file is left out"
        );
        go(HashMap::from([(web.clone(), false)]));
        assert!(route_names(&index).is_empty());
        // A file that disappears between the event and the read leaves the index.
        go(HashMap::from([(web.clone(), true)]));
        assert_eq!(route_names(&index), ["web.home"]);
        std::fs::remove_file(&web).unwrap();
        go(HashMap::from([(web.clone(), true)]));
        assert!(route_names(&index).is_empty());
        assert!(!read_index(&index).contains_file(&web));
    }

    #[test]
    fn test_apply_changes_forgets_a_deleted_view() {
        let dir = tempfile::tempdir().unwrap();
        let welcome = dir.path().join("resources/views/welcome.blade.php");
        let card = dir.path().join("resources/views/components/card.blade.php");
        let index = RwLock::new(LaravelIndex::new());
        apply(
            &index,
            dir.path(),
            HashMap::from([(welcome, true), (card.clone(), true)]),
            CAPS,
        );
        assert_eq!(view_names(&index), ["components.card", "welcome"]);
        apply(&index, dir.path(), HashMap::from([(card, false)]), CAPS);
        assert_eq!(view_names(&index), ["welcome"]);
        assert!(read_index(&index).find_component("x-card").is_none());
        assert_eq!(read_index(&index).view_count_under(dir.path()), 1);
    }

    #[cfg(unix)]
    #[test]
    fn test_apply_changes_does_not_read_a_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("routes/web.php");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Would never finish, were it read to the end.
        std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
        let index = RwLock::new(LaravelIndex::new());
        apply(
            &index,
            dir.path(),
            HashMap::from([(path.clone(), true)]),
            CAPS,
        );
        assert!(!read_index(&index).contains_file(&path));
    }

    #[test]
    fn test_apply_changes_leaves_everything_else_alone() {
        let dir = tempfile::tempdir().unwrap();
        let others: Vec<PathBuf> = [
            (".env", "APP_KEY=secret\n"),
            ("config/app.php", "<?php\nreturn ['name' => 'x'];\n"),
            (
                "vendor/pkg/routes/web.php",
                "<?php\nRoute::get('/v')->name('v');\n",
            ),
            (
                "app/routes/web.php",
                "<?php\nRoute::get('/a')->name('a');\n",
            ),
        ]
        .map(|(name, content)| write(dir.path(), name, content))
        .into();
        let index = RwLock::new(LaravelIndex::new());
        apply(
            &index,
            dir.path(),
            others.iter().map(|path| (path.clone(), true)).collect(),
            CAPS,
        );
        let index = read_index(&index);
        assert!(others.iter().all(|path| !index.contains_file(path)));
        assert!(index.find_env("APP_KEY").is_none());
        assert!(index.config_completions("").is_empty());
        assert!(index.routes_sorted().is_empty());
    }

    #[test]
    fn test_new_files_stop_at_the_cap_whatever_path_brings_them() {
        let dir = tempfile::tempdir().unwrap();
        let caps = Caps {
            views: 2,
            route_files: 2,
        };
        let route = |n: &str| write(dir.path(), &format!("routes/{n}.php"), &route_source(n));
        let view = |n: &str| dir.path().join(format!("resources/views/{n}.blade.php"));
        let routes: Vec<PathBuf> = ["a", "b", "c", "d"].map(route).into();
        let views: Vec<PathBuf> = ["a", "b", "c", "d"].map(view).into();
        let index = RwLock::new(LaravelIndex::new());
        let counts = |index: &RwLock<LaravelIndex>| {
            let index = read_index(index);
            (
                index.route_file_count_under(dir.path()),
                index.view_count_under(dir.path()),
            )
        };

        // The first batch (the initial listing) fills each kind up to its cap.
        let first = routes[..3]
            .iter()
            .chain(&views[..3])
            .map(|path| (path.clone(), true))
            .collect();
        apply(&index, dir.path(), first, caps);
        assert_eq!(counts(&index), (2, 2));

        // A later event for a new file finds no room ...
        let later = HashMap::from([(routes[3].clone(), true), (views[3].clone(), true)]);
        apply(&index, dir.path(), later, caps);
        assert!(!read_index(&index).contains_file(&routes[3]));
        assert!(!read_index(&index).contains_file(&views[3]));
        assert_eq!(counts(&index), (2, 2));

        // ... an indexed file may still change, and deleting one makes room again.
        let known_route = routes
            .iter()
            .find(|p| read_index(&index).contains_file(p))
            .unwrap();
        let known_view = views
            .iter()
            .find(|p| read_index(&index).contains_file(p))
            .unwrap();
        let again = HashMap::from([(known_route.clone(), true), (known_view.clone(), true)]);
        apply(&index, dir.path(), again, caps);
        assert_eq!(counts(&index), (2, 2));
        let gone = HashMap::from([(known_route.clone(), false), (known_view.clone(), false)]);
        apply(&index, dir.path(), gone, caps);
        let fresh = HashMap::from([(routes[3].clone(), true), (views[3].clone(), true)]);
        apply(&index, dir.path(), fresh, caps);
        assert!(read_index(&index).contains_file(&routes[3]));
        assert!(read_index(&index).contains_file(&views[3]));
        assert_eq!(counts(&index), (2, 2));

        // A batch that deletes one file and adds another nets out: the delete is counted first.
        let (route_e, view_e) = (route("e"), view("e"));
        let held = |files: &[PathBuf]| {
            files
                .iter()
                .find(|p| read_index(&index).contains_file(p))
                .unwrap()
                .clone()
        };
        let swap = HashMap::from([
            (held(&routes), false),
            (route_e.clone(), true),
            (held(&views), false),
            (view_e.clone(), true),
        ]);
        apply(&index, dir.path(), swap, caps);
        assert!(read_index(&index).contains_file(&route_e));
        assert!(read_index(&index).contains_file(&view_e));
        assert_eq!(counts(&index), (2, 2));
    }

    /// The panel and completion read the index on the main thread, so a parse must not hold it.
    #[test]
    fn test_a_route_file_is_parsed_without_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let web = write(dir.path(), "routes/web.php", &route_source("home"));
        let index: Arc<RwLock<LaravelIndex>> = Arc::default();
        let free = Rc::new(std::cell::Cell::new(None));
        let (probed, seen) = (index.clone(), free.clone());
        crate::route_scan::ON_SCAN.set(Some(Box::new(move || {
            seen.set(Some(probed.try_read().is_ok()));
        })));
        apply(&index, dir.path(), HashMap::from([(web, true)]), CAPS);
        crate::route_scan::ON_SCAN.set(None);
        assert_eq!(free.get(), Some(true));
        assert_eq!(route_names(&index), ["home"]);
    }

    const HALF_TYPED: &str =
        "<?php\nRoute::get('/a', 'C@a')->name('a');\nRoute::get('/x', [C::class, 'x');\n";

    fn save(index: &RwLock<LaravelIndex>, dir: &Path, name: &str, content: &str) {
        let path = write(dir, name, content);
        apply(index, dir, HashMap::from([(path, true)]), CAPS);
    }

    #[test]
    fn test_a_half_typed_save_keeps_the_last_good_routes() {
        let dir = tempfile::tempdir().unwrap();
        let index = RwLock::new(LaravelIndex::new());
        let go = |content: &str| save(&index, dir.path(), "routes/web.php", content);
        go(&format!(
            "{}{}",
            route_source("a"),
            "Route::get('/b', 'C@b')->name('b');\n"
        ));
        go(HALF_TYPED);
        assert_eq!(route_names(&index), ["a", "b"]);
        go(&route_source("c"));
        assert_eq!(route_names(&index), ["c"]);

        go(HALF_TYPED);
        let web = dir.path().join("routes/web.php");
        apply(
            &index,
            dir.path(),
            HashMap::from([(web.clone(), false)]),
            CAPS,
        );
        assert!(!read_index(&index).contains_file(&web));
    }

    #[test]
    fn test_a_first_read_of_a_half_typed_file_lists_what_stands_before() {
        let dir = tempfile::tempdir().unwrap();
        let index = RwLock::new(LaravelIndex::new());
        save(&index, dir.path(), "routes/web.php", HALF_TYPED);
        assert_eq!(route_names(&index), ["a"]);
    }

    /// A half-typed read has nothing good to keep, so the next one takes its place.
    #[test]
    fn test_a_second_half_typed_save_replaces_a_half_typed_first_read() {
        let dir = tempfile::tempdir().unwrap();
        let index = RwLock::new(LaravelIndex::new());
        save(&index, dir.path(), "routes/web.php", HALF_TYPED);
        save(
            &index,
            dir.path(),
            "routes/web.php",
            "<?php\nRoute::get('/a', 'C@a')->name('a');\nRoute::get('/b', 'C@b')->name('b');\nRoute::get('/x', [C::class, 'x');\n",
        );
        assert_eq!(route_names(&index), ["a", "b"]);
    }

    #[test]
    fn test_api_route_names_are_completed_when_the_prefix_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let index = RwLock::new(LaravelIndex::new());
        write(
            dir.path(),
            "bootstrap/app.php",
            "<?php\nreturn A::configure()->withRouting(api: __DIR__.'/../routes/api.php', apiPrefix: env('P'))->create();\n",
        );
        save(&index, dir.path(), "routes/api.php", &route_source("a"));
        assert_eq!(read_index(&index).route_completions(""), ["a"]);
        assert!(read_index(&index).all_routes().is_empty());
    }

    /// The kept list has its addresses from the prefix of the time, so it is not kept past it.
    #[test]
    fn test_a_half_typed_file_is_not_kept_under_a_prefix_that_changed() {
        let dir = tempfile::tempdir().unwrap();
        let index = RwLock::new(LaravelIndex::new());
        save(&index, dir.path(), "routes/api.php", &route_source("a"));
        write(
            dir.path(),
            "bootstrap/app.php",
            "<?php\nreturn A::configure()->withRouting(api: __DIR__.'/../routes/api.php')->create();\n",
        );
        save(&index, dir.path(), "routes/api.php", HALF_TYPED);
        let uri = read_index(&index)
            .find_route("a")
            .map(|route| route.uri.clone());
        assert_eq!(uri, Some("/api/a".into()));
    }

    #[test]
    fn test_removals_come_before_additions() {
        // A HashMap lists in no fixed order; 64 mixed entries put an addition first unless sorted.
        let batch: HashMap<PathBuf, bool> = (0..64)
            .map(|n| (PathBuf::from(format!("/p/routes/{n}.php")), n % 2 == 0))
            .collect();
        let ordered = removals_first(batch);
        assert_eq!(ordered.len(), 64);
        let first_addition = ordered.iter().position(|(_, live)| *live).unwrap();
        assert_eq!(first_addition, 32);
        assert!(ordered[first_addition..].iter().all(|(_, live)| *live));
    }

    fn laravel_tree() -> Value {
        json!({
            "artisan": "#!/usr/bin/env php\n",
            ".env": "APP_KEY=secret\n",
            "config": { "app.php": "<?php\nreturn ['name' => 'x'];\n" },
            "app": { "routes": { "x.php": "<?php\nRoute::get('/x')->name('app.x');\n" } },
            "routes": {
                "web.php": "<?php\nRoute::get('/', 'H@i')->name('home');\n",
                "api.php": "<?php\nRoute::post('/login', 'A@l')->name('api.login');\n",
            },
            "resources": { "views": {
                "welcome.blade.php": "<html>\n",
                "auth": { "login.blade.php": "<form>\n" },
                "vendor": { "mail": { "header.blade.php": "<p>\n" } },
            } },
            "vendor": { "pkg": { "routes": { "web.php": "<?php\nRoute::get('/v')->name('vendor.route');\n" } } },
        })
    }

    fn write_tree(dir: &Path, tree: &Value) {
        for (name, value) in tree.as_object().unwrap() {
            match value {
                Value::String(content) => {
                    write(dir, name, content);
                }
                _ => {
                    std::fs::create_dir_all(dir.join(name)).unwrap();
                    write_tree(&dir.join(name), value);
                }
            }
        }
    }

    struct Env {
        app_state: Arc<workspace::AppState>,
        dir: tempfile::TempDir,
    }

    /// A Laravel app on the real disk (detection and reads use it) mirrored in the fake one
    /// (the project's worktree lives there). Without `laravel` the `artisan` marker is missing.
    async fn setup(
        cx: &mut TestAppContext,
        settings: serde_json::Value,
        trust_store: bool,
        laravel: bool,
    ) -> Env {
        let mut tree = laravel_tree();
        if !laravel {
            tree.as_object_mut().unwrap().remove("artisan");
        }
        setup_with(cx, settings, trust_store, tree).await
    }

    async fn setup_with(
        cx: &mut TestAppContext,
        settings: serde_json::Value,
        trust_store: bool,
        tree: Value,
    ) -> Env {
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
        write_tree(dir.path(), &tree);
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
    ) -> Option<Entity<LaravelPanel>> {
        workspace.read_with(cx, |workspace, cx| workspace.panel::<LaravelPanel>(cx))
    }

    fn index_of(
        panel: &Entity<LaravelPanel>,
        cx: &mut gpui::VisualTestContext,
    ) -> Arc<RwLock<LaravelIndex>> {
        panel.read_with(cx, |panel, _| panel.index.clone())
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

    fn set_enabled(enabled: bool, cx: &mut gpui::VisualTestContext) {
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(
                        &json!({ "zenith": { "laravel": { "enabled": enabled } } }).to_string(),
                        cx,
                    )
                    .unwrap();
            });
        });
    }

    #[gpui::test]
    async fn test_panel_is_added_for_a_trusted_laravel_worktree(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        // Only named routes of routes/ and views of resources/views/; the vendor/ copies stay out.
        assert_eq!(route_names(&index), ["api.login", "home"]);
        assert_eq!(view_names(&index), ["auth.login", "welcome"]);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 2));

        // The command palette action focuses the panel through the keyboard path.
        cx.dispatch_action(ToggleLaravelPanel);
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.right_dock().read(cx).is_open());
        });
    }

    /// A change on disk that the project is not told of shows up after Re-index.
    #[gpui::test]
    async fn test_reindex_reads_the_route_files_again(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        write(env.dir.path(), "routes/web.php", &route_source("about"));
        cx.run_until_parked();
        assert_eq!(route_names(&index), ["api.login", "home"]);

        panel.update(cx, |_, cx| cx.emit(Reindex));
        cx.run_until_parked();
        assert_eq!(route_names(&index), ["about", "api.login"]);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 2));
    }

    #[gpui::test]
    async fn test_env_and_config_are_not_indexed(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        let index = read_index(&index);
        let root = env.dir.path();
        for name in [
            ".env",
            "config/app.php",
            "app/routes/x.php",
            "vendor/pkg/routes/web.php",
        ] {
            assert!(!index.contains_file(&root.join(name)), "{name}");
        }
        assert!(index.find_env("APP_KEY").is_none());
        assert!(index.config_completions("").is_empty());
        assert!(index.find_route("vendor.route").is_none() && index.find_route("app.x").is_none());
        assert!(index.find_view("vendor.mail.header").is_none());
    }

    #[gpui::test]
    async fn test_no_panel_for_a_project_that_is_not_laravel(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none());
    }

    #[gpui::test]
    async fn test_no_panel_when_the_setting_is_off(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none());

        // Turning it on adds the panel without a restart.
        set_enabled(true, cx);
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_some());
    }

    #[gpui::test]
    async fn test_untrusted_worktree_is_not_indexed_until_trusted(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), true, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none(), "restricted worktree");

        trust(&project, cx);
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added once trusted");
        cx.run_until_parked();
        assert_eq!(route_names(&index_of(&panel, cx)), ["api.login", "home"]);
    }

    /// The route names the editor's provider adds at `offset` (the custom ones, so the language
    /// server and buffer words are left out).
    async fn route_completions_at(
        editor: &Entity<editor::Editor>,
        buffer: &Entity<language::Buffer>,
        offset: usize,
        cx: &mut gpui::VisualTestContext,
    ) -> Vec<String> {
        let task = editor.update_in(cx, |editor, window, cx| {
            let provider = editor.completion_provider().expect("a completion provider");
            let position = buffer.read(cx).anchor_before(offset);
            let trigger = editor::CompletionContext {
                trigger_kind: lsp::CompletionTriggerKind::INVOKED,
                trigger_character: None,
            };
            provider.completions(buffer, position, trigger, window, cx)
        });
        task.await
            .unwrap()
            .into_iter()
            .flat_map(|response| response.completions)
            .filter(|completion| matches!(completion.source, project::CompletionSource::Custom))
            .map(|completion| completion.new_text)
            .collect()
    }

    #[gpui::test]
    async fn test_route_names_complete_inside_route_strings_in_an_editor(cx: &mut TestAppContext) {
        use gpui::VisualContext as _;

        let env = setup(cx, json!({}), false, true).await;
        let (project, _workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let buffer = project
            .update(cx, |project, cx| {
                let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
                project.open_buffer(
                    project::ProjectPath {
                        worktree_id,
                        path: util::rel_path::rel_path("config/app.php").into(),
                    },
                    cx,
                )
            })
            .await
            .unwrap();
        let text = "<?php\nreturn redirect()->route('h');\n";
        buffer.update(cx, |buffer, cx| {
            buffer.set_text(text, cx);
        });
        let editor = cx.new_window_entity(|window, cx| {
            editor::Editor::for_buffer(buffer.clone(), Some(project.clone()), window, cx)
        });
        let inside = text.find("('h").unwrap() + 3;
        let outside = text.find("return").unwrap() + 3;

        // `api.login` is in the index too; the typed `h` leaves it out.
        assert_eq!(
            route_completions_at(&editor, &buffer, inside, cx).await,
            ["home"]
        );
        assert!(
            route_completions_at(&editor, &buffer, outside, cx)
                .await
                .is_empty()
        );

        set_enabled(false, cx);
        cx.run_until_parked();
        assert!(
            route_completions_at(&editor, &buffer, inside, cx)
                .await
                .is_empty()
        );
    }

    /// Adds `name` with `content` to both the real disk and the fake one.
    async fn add_file(env: &Env, name: &str, content: &str) {
        let path = write(env.dir.path(), name, content);
        env.app_state
            .fs
            .create_dir(path.parent().unwrap())
            .await
            .unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_file(path.to_str().unwrap(), content.as_bytes().to_vec())
            .await;
    }

    #[gpui::test]
    async fn test_a_change_to_bootstrap_app_reads_the_api_routes_again(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        let login = |index: &RwLock<LaravelIndex>| {
            read_index(index)
                .find_route("api.login")
                .map(|route| route.uri.clone())
        };
        assert_eq!(login(&index), Some("/login".into()));

        add_file(
            &env,
            "bootstrap/app.php",
            "<?php\nreturn A::configure()->withRouting(api: __DIR__.'/../routes/api.php')->create();\n",
        )
        .await;
        cx.run_until_parked();
        assert_eq!(login(&index), Some("/api/login".into()));
    }

    #[gpui::test]
    async fn test_new_files_are_indexed_and_others_ignored(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();

        add_file(&env, "routes/admin.php", &route_source("admin.home")).await;
        add_file(&env, "resources/views/admin/index.blade.php", "<div>\n").await;
        add_file(&env, "config/mail.php", "<?php\nreturn ['a' => 1];\n").await;
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        assert_eq!(route_names(&index), ["admin.home", "api.login", "home"]);
        assert_eq!(view_names(&index), ["admin.index", "auth.login", "welcome"]);
        assert!(!read_index(&index).contains_file(&env.dir.path().join("config/mail.php")));
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 3));
    }

    #[gpui::test]
    async fn test_a_deleted_file_leaves_the_index_while_the_setting_is_off(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        assert_eq!(route_names(&index), ["api.login", "home"]);

        set_enabled(false, cx);
        cx.run_until_parked();
        for name in ["routes/web.php", "resources/views/welcome.blade.php"] {
            std::fs::remove_file(env.dir.path().join(name)).unwrap();
            let deleted = project.update(cx, |project, cx| {
                let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
                project.delete_file(
                    project::ProjectPath {
                        worktree_id,
                        path: util::rel_path::rel_path(name).into(),
                    },
                    cx,
                )
            });
            deleted.expect("the file is in the project").await.unwrap();
        }
        cx.run_until_parked();

        assert_eq!(route_names(&index), ["api.login"]);
        assert_eq!(view_names(&index), ["auth.login"]);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 1));
    }

    #[gpui::test]
    async fn test_removing_an_indexed_worktree_empties_the_panel(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        assert_eq!(route_names(&index).len() + view_names(&index).len(), 4);

        let id = project.read_with(cx, |project, cx| {
            project.worktrees(cx).next().unwrap().read(cx).id()
        });
        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();

        assert!(route_names(&index).is_empty() && view_names(&index).is_empty());
        panel.read_with(cx, |panel, _| assert!(panel.rows.is_empty()));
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

    fn queue_web(
        wiring: &Entity<Wiring>,
        project: &Entity<Project>,
        env: &Env,
        cx: &mut gpui::VisualTestContext,
    ) -> WorktreeId {
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        let web = env.dir.path().join("routes/web.php");
        wiring.update(cx, |wiring, cx| {
            wiring.laravel.insert(id, root);
            wiring.queue([(web, true)], false, cx);
        });
        id
    }

    fn indexed(wiring: &Entity<Wiring>, env: &Env, cx: &mut gpui::VisualTestContext) -> bool {
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        let found = read_index(&index).contains_file(&env.dir.path().join("routes/web.php"));
        found
    }

    #[gpui::test]
    async fn test_removing_a_worktree_drops_the_files_still_queued(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = queue_web(&wiring, &project, &env, cx);
        assert_eq!(wiring.read_with(cx, |wiring, _| wiring.pending.len()), 1);

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        // Dropped on the removal itself, not merely skipped by the worker later.
        assert!(wiring.read_with(cx, |wiring, _| wiring.pending.is_empty()));
        cx.run_until_parked();

        wiring.read_with(cx, |wiring, _| {
            assert!(wiring.pending.is_empty());
            assert!(wiring.worker.is_none(), "the worker has nothing left to do");
            assert!(route_names(&wiring.index).is_empty());
        });
    }

    #[gpui::test]
    async fn test_removing_a_worktree_during_a_running_batch_forgets_what_it_adds(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = queue_web(&wiring, &project, &env, cx);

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
        assert!(!indexed(&wiring, &env, cx), "the batch is still running");

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();

        wiring.read_with(cx, |wiring, _| {
            assert!(wiring.stale_roots.is_empty());
            assert!(route_names(&wiring.index).is_empty());
            assert!(
                !read_index(&wiring.index).contains_file(&env.dir.path().join("routes/web.php"))
            );
        });
    }

    /// Two rounds of files: one list, built once both are in.
    #[gpui::test]
    async fn test_the_list_is_built_once_for_a_round_of_changes(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        // A view is a path only, so these need not exist.
        let files: Vec<(PathBuf, bool)> = (0..600)
            .map(|n| (root.join(format!("resources/views/v{n}.blade.php")), true))
            .collect();
        let panel = wiring.update(cx, |wiring, cx| {
            wiring.laravel.insert(id, root);
            wiring.ensure_panel(cx);
            wiring.panel.clone().expect("panel")
        });
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.published, panel.loading), (0, true));
        });
        wiring.update(cx, |wiring, cx| wiring.queue(files, false, cx));
        cx.run_until_parked();
        panel.update(cx, |panel, cx| {
            panel.set_tab(crate::LaravelPanelTab::Views, cx);
            assert_eq!((panel.published, panel.loading), (1, false));
            assert_eq!(panel.rows.len(), 600);
        });
    }

    /// The list is not read where the folder is removed, on the main thread, but by the worker.
    #[gpui::test]
    async fn test_a_removed_worktree_is_listed_anew_in_the_background(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let id = project.read_with(cx, |project, cx| {
            project.worktrees(cx).next().unwrap().read(cx).id()
        });

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 2));
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert!(panel.rows.is_empty()));
    }

    #[gpui::test]
    async fn test_loading_lasts_while_a_folder_is_being_listed(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (panel, id) = wiring.update(cx, |wiring, cx| {
            wiring.ensure_panel(cx);
            let id = wiring.project.read(cx).worktrees(cx).next().unwrap();
            let id = id.read(cx).id();
            wiring.unlisted.insert(id);
            (wiring.panel.clone().expect("panel"), id)
        });
        // Another folder's files are indexed and listed meanwhile.
        queue_web(&wiring, &project, &env, cx);
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.published, panel.loading), (1, true));
        });

        wiring.update(cx, |wiring, cx| {
            wiring.unlisted.remove(&id);
            wiring.end_loading(cx);
        });
        panel.read_with(cx, |panel, _| assert!(!panel.loading));
    }

    #[gpui::test]
    async fn test_reindex_with_the_setting_off_ends_loading(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let panel = wiring.update(cx, |wiring, cx| {
            wiring.ensure_panel(cx);
            let worktree = wiring.project.read(cx).worktrees(cx).next().unwrap();
            let id = worktree.read(cx).id();
            // A scan that has not listed its files yet.
            wiring.scans.insert(id, Task::ready(()));
            wiring.unlisted.insert(id);
            wiring.panel.clone().expect("panel")
        });
        panel.read_with(cx, |panel, _| assert!(panel.loading));
        wiring.update(cx, |wiring, cx| wiring.reindex(cx));
        panel.read_with(cx, |panel, _| assert!(!panel.loading));
        wiring.read_with(cx, |wiring, _| assert!(wiring.unlisted.is_empty()));
    }

    /// A job longer than the refresh time hands the panel what it has before it ends.
    #[gpui::test]
    async fn test_a_long_job_publishes_before_it_ends(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        // A view is a path only, so these need not exist.
        let files: Vec<(PathBuf, bool)> = (0..600)
            .map(|n| (root.join(format!("resources/views/v{n}.blade.php")), true))
            .collect();
        let panel = wiring.update(cx, |wiring, cx| {
            wiring.publish_every = Duration::ZERO;
            wiring.laravel.insert(id, root);
            wiring.ensure_panel(cx);
            wiring.panel.clone().expect("panel")
        });
        panel.update(cx, |panel, cx| {
            panel.set_tab(crate::LaravelPanelTab::Views, cx)
        });
        wiring.update(cx, |wiring, cx| wiring.queue(files, false, cx));
        cx.run_until_parked();
        // One list after the first 500 files, one at the end.
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.published, panel.rows.len()), (2, 600));
        });
    }

    #[gpui::test]
    async fn test_loading_ends_when_there_is_nothing_to_index(cx: &mut TestAppContext) {
        let tree = json!({ "artisan": "#!/usr/bin/env php\n" });
        let env = setup_with(cx, json!({}), false, tree).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.published, panel.loading), (0, false));
        });
    }

    /// The panel as a screen reader has it.
    fn said(cx: &mut gpui::VisualTestContext) -> String {
        cx.run_until_parked();
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.update(|window, _| window.debug_a11y_tree_json())
            .expect("a tree")
    }

    /// Deletes a file or folder of the app, on disk and through the project.
    async fn delete(
        env: &Env,
        project: &Entity<Project>,
        name: &str,
        cx: &mut gpui::VisualTestContext,
    ) {
        let path = env.dir.path().join(name);
        if path.is_dir() {
            std::fs::remove_dir_all(&path).unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
        let deleted = project.update(cx, |project, cx| {
            let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
            project.delete_file(
                project::ProjectPath {
                    worktree_id,
                    path: util::rel_path::rel_path(name).into(),
                },
                cx,
            )
        });
        deleted.expect("it is in the project").await.unwrap();
    }

    #[gpui::test]
    async fn test_a_route_file_too_large_to_read_is_said_until_it_fits_or_goes(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false, true).await;
        let (project, _, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        cx.dispatch_action(ToggleLaravelPanel);
        let big = format!(
            "{}{}",
            route_source("big"),
            " ".repeat(MAX_ROUTE_FILE_BYTES)
        );
        let footer = |text: &str| format!("\"{text}\"");

        for gone in ["routes/admin/big.php", "routes/admin"] {
            add_file(&env, "routes/admin/big.php", &big).await;
            let tree = said(cx);
            assert!(
                tree.contains(&footer("2 routes · 1 file not read · routes/*.php")),
                "{tree}"
            );
            assert!(cx.debug_bounds("zenith-footer-warning").is_some());

            add_file(&env, "routes/admin/big.php", &route_source("big")).await;
            let tree = said(cx);
            assert!(tree.contains(&footer("3 routes · routes/*.php")), "{tree}");

            add_file(&env, "routes/admin/big.php", &big).await;
            let tree = said(cx);
            assert!(tree.contains("1 file not read"), "{tree}");
            delete(&env, &project, gone, cx).await;
            let tree = said(cx);
            assert!(
                tree.contains(&footer("2 routes · routes/*.php")),
                "{gone}: {tree}"
            );
        }

        // With nothing else to list, the card says it and not that there are no routes.
        add_file(&env, "routes/web.php", &big).await;
        add_file(&env, "routes/api.php", &big).await;
        let tree = said(cx);
        assert!(!tree.contains("No routes found"), "{tree}");
        assert!(
            tree.contains(&footer("0 routes · 2 files not read · routes/*.php")),
            "{tree}"
        );
    }

    #[gpui::test]
    async fn test_route_files_past_the_cap_are_said(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "laravel": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let worktree = project.read_with(cx, |project, cx| project.worktrees(cx).next().unwrap());
        wiring.update(cx, |wiring, cx| {
            wiring.caps = Caps {
                route_files: 1,
                ..CAPS
            };
            let (id, root) =
                worktree.read_with(cx, |worktree, _| (worktree.id(), worktree.abs_path()));
            let task = wiring.scan(worktree.clone(), root, cx);
            wiring.scans.insert(id, task);
        });
        cx.run_until_parked();
        cx.dispatch_action(ToggleLaravelPanel);
        let tree = said(cx);
        assert!(
            tree.contains("1 route · 1 file not read · routes/*.php"),
            "{tree}"
        );
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());

        // One that comes later is left out and said too; deleted, it is not.
        add_file(&env, "routes/zz.php", &route_source("zz")).await;
        let tree = said(cx);
        assert!(
            tree.contains("1 route · 2 files not read · routes/*.php"),
            "{tree}"
        );
        delete(&env, &project, "routes/zz.php", cx).await;
        let tree = said(cx);
        assert!(
            tree.contains("1 route · 1 file not read · routes/*.php"),
            "{tree}"
        );

        // With room for it, a re-index reads it.
        wiring.update(cx, |wiring, cx| {
            wiring.caps = CAPS;
            wiring.scans.clear();
            let (id, root) =
                worktree.read_with(cx, |worktree, _| (worktree.id(), worktree.abs_path()));
            let task = wiring.scan(worktree.clone(), root, cx);
            wiring.scans.insert(id, task);
        });
        let tree = said(cx);
        assert!(tree.contains("\"2 routes · routes/*.php\""), "{tree}");
    }

    /// A manual wiring over `tree` that reads `route_files` route files and remembers
    /// `max_unread` of the others.
    async fn capped(
        tree: Value,
        route_files: usize,
        max_unread: usize,
        cx: &mut TestAppContext,
    ) -> (Env, Entity<Project>, &mut gpui::VisualTestContext) {
        let env = setup_with(cx, json!({ "laravel": { "enabled": false } }), false, tree).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let worktree = project.read_with(cx, |project, cx| project.worktrees(cx).next().unwrap());
        wiring.update(cx, |wiring, cx| {
            wiring.caps = Caps {
                route_files,
                ..CAPS
            };
            write_index(&wiring.index).max_unread = Some(max_unread);
            let (id, root) =
                worktree.read_with(cx, |worktree, _| (worktree.id(), worktree.abs_path()));
            let task = wiring.scan(worktree.clone(), root, cx);
            wiring.scans.insert(id, task);
        });
        // The workspace owns it, as it does the one it makes.
        workspace.update(cx, |_, cx| {
            cx.on_release(move |_, _| drop(wiring)).detach();
        });
        cx.run_until_parked();
        cx.dispatch_action(ToggleLaravelPanel);
        (env, project, cx)
    }

    #[gpui::test]
    async fn test_route_files_past_what_is_remembered_are_looked_for_again(
        cx: &mut TestAppContext,
    ) {
        let routes: serde_json::Map<String, Value> = ["a", "b1", "b2", "b3", "b4", "web"]
            .iter()
            .map(|name| (format!("{name}.php"), Value::String(route_source(name))))
            .collect();
        let tree = json!({ "artisan": "", "routes": routes });
        let (env, project, cx) = capped(tree, 1, 2, cx).await;
        assert!(said(cx).contains("2 or more files not read"));

        for name in ["b1", "b2"] {
            delete(&env, &project, &format!("routes/{name}.php"), cx).await;
        }
        let tree = said(cx);
        assert!(tree.contains("2 or more files not read"), "{tree}");
        for name in ["b3", "b4", "web"] {
            delete(&env, &project, &format!("routes/{name}.php"), cx).await;
        }
        // Bounded steps: a folder listing itself for ever would never run out of work.
        assert!((0..10_000).any(|_| !cx.executor().tick()));
        let tree = said(cx);
        assert!(tree.contains("\"1 route \u{b7} routes/*.php\""), "{tree}");
    }

    /// Nothing is left to read, and the panel is told all the same.
    #[gpui::test]
    async fn test_a_listing_that_finds_nothing_is_handed_to_the_panel(cx: &mut TestAppContext) {
        let big = " ".repeat(MAX_ROUTE_FILE_BYTES + 1);
        let tree = json!({ "artisan": "", "routes": { "a.php": big, "b.php": big } });
        let (env, project, cx) = capped(tree, 10, 1, cx).await;
        assert!(said(cx).contains("1 or more files not read"));

        // Both in one round, so that no file is left for the next listing.
        for name in ["routes/a.php", "routes/b.php"] {
            std::fs::remove_file(env.dir.path().join(name)).unwrap();
        }
        let deleted = project.update(cx, |project, cx| {
            let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
            project.delete_file(
                project::ProjectPath {
                    worktree_id,
                    path: util::rel_path::rel_path("routes").into(),
                },
                cx,
            )
        });
        deleted.expect("it is in the project").await.unwrap();
        let tree = said(cx);
        assert!(!tree.contains("not read"), "{tree}");
        assert!(tree.contains("No routes found"), "{tree}");
    }

    /// A manual wiring over `env` with its own caps, and what `limit` sets on its index.
    async fn limited<'a>(
        env: &Env,
        caps: Caps,
        limit: impl FnOnce(&mut LaravelIndex),
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        Entity<Wiring>,
        &'a mut gpui::VisualTestContext,
    ) {
        let (project, workspace, cx) = open_workspace(env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        wiring.update(cx, |wiring, _| {
            wiring.caps = caps;
            limit(&mut write_index(&wiring.index));
        });
        // The workspace owns it, as it does the one it makes.
        let owned = wiring.clone();
        workspace.update(cx, |_, cx| {
            cx.on_release(move |_, _| drop(owned)).detach();
        });
        rescan(&wiring, &project, cx);
        cx.run_until_parked();
        cx.dispatch_action(ToggleLaravelPanel);
        (project, workspace, wiring, cx)
    }

    fn rescan(
        wiring: &Entity<Wiring>,
        project: &Entity<Project>,
        cx: &mut gpui::VisualTestContext,
    ) {
        let worktree = project.read_with(cx, |project, cx| project.worktrees(cx).next().unwrap());
        wiring.update(cx, |wiring, cx| {
            wiring.scans.clear();
            let (id, root) =
                worktree.read_with(cx, |worktree, _| (worktree.id(), worktree.abs_path()));
            let task = wiring.scan(worktree.clone(), root, cx);
            wiring.scans.insert(id, task);
        });
    }

    /// An app with one route file of one route for each name.
    async fn app_with(names: &[&str], cx: &mut TestAppContext) -> Env {
        let routes: serde_json::Map<String, Value> = names
            .iter()
            .map(|name| (format!("{name}.php"), Value::String(route_source(name))))
            .collect();
        let tree = json!({ "artisan": "", "routes": routes });
        setup_with(cx, json!({ "laravel": { "enabled": false } }), false, tree).await
    }

    #[cfg(unix)]
    #[gpui::test]
    async fn test_a_route_file_that_cannot_be_opened_is_said(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;
        let env = app_with(&["api", "web"], cx).await;
        let api = env.dir.path().join("routes/api.php");
        let mode = |mode| std::fs::set_permissions(&api, std::fs::Permissions::from_mode(mode));
        mode(0o000).unwrap();
        let (_, _, _, cx) = limited(&env, CAPS, |_| {}, cx).await;
        let tree = said(cx);
        assert!(
            tree.contains("\"1 route \u{b7} 1 file not read \u{b7} routes/*.php\""),
            "{tree}"
        );

        mode(0o644).unwrap();
        add_file(&env, "routes/api.php", &route_source("api")).await;
        let tree = said(cx);
        assert!(tree.contains("\"2 routes \u{b7} routes/*.php\""), "{tree}");

        // A link that leads nowhere is there too.
        let link = env.dir.path().join("routes/zz.php");
        std::os::unix::fs::symlink(env.dir.path().join("nowhere"), &link).unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_file(link.to_str().unwrap(), Vec::new())
            .await;
        let tree = said(cx);
        assert!(
            tree.contains("\"2 routes \u{b7} 1 file not read \u{b7} routes/*.php\""),
            "{tree}"
        );
    }

    #[gpui::test]
    async fn test_a_route_file_that_is_gone_is_not_said(cx: &mut TestAppContext) {
        let env = app_with(&["gone", "web"], cx).await;
        // The project still lists it.
        std::fs::remove_file(env.dir.path().join("routes/gone.php")).unwrap();
        let (_, _, _, cx) = limited(&env, CAPS, |_| {}, cx).await;
        let tree = said(cx);
        assert!(tree.contains("\"1 route \u{b7} routes/*.php\""), "{tree}");
    }

    #[gpui::test]
    async fn test_a_file_past_the_total_of_routes_is_said_until_it_fits(cx: &mut TestAppContext) {
        let env = app_with(&["api", "web"], cx).await;
        let (project, _, _, cx) = limited(&env, CAPS, |index| index.max_routes = Some(2), cx).await;
        add_file(&env, "routes/zz.php", &route_source("zz")).await;
        let tree = said(cx);
        assert!(
            tree.contains("\"2 routes \u{b7} 1 file not read \u{b7} routes/*.php\""),
            "{tree}"
        );

        for name in ["routes/api.php", "routes/web.php"] {
            delete(&env, &project, name, cx).await;
        }
        add_file(&env, "routes/zz.php", &route_source("zz")).await;
        let tree = said(cx);
        assert!(tree.contains("\"1 route \u{b7} routes/*.php\""), "{tree}");
    }

    #[gpui::test]
    async fn test_files_past_the_total_of_routes_are_not_listed_for_ever(cx: &mut TestAppContext) {
        let env = app_with(&["a", "b", "c"], cx).await;
        let limit = |index: &mut LaravelIndex| {
            index.max_routes = Some(1);
            index.max_unread = Some(1);
        };
        let (project, _, wiring, cx) = limited(&env, CAPS, limit, cx).await;
        let tree = said(cx);
        assert!(tree.contains("1 or more files not read"), "{tree}");

        // With the one remembered gone, the folder is listed again.
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        let remembered = read_index(&index).unread.iter().next().cloned().unwrap();
        let name = remembered.file_name().unwrap().to_str().unwrap();
        delete(&env, &project, &format!("routes/{name}"), cx).await;
        // Bounded steps: a folder listing itself for ever would never run out of work.
        assert!((0..10_000).any(|_| !cx.executor().tick()));
        let tree = said(cx);
        assert!(
            tree.contains("\"1 route \u{b7} 1 file not read \u{b7} routes/*.php\""),
            "{tree}"
        );
    }

    fn views(names: &[&str]) -> Value {
        let views: serde_json::Map<String, Value> = names
            .iter()
            .map(|name| (format!("{name}.blade.php"), Value::String(String::new())))
            .collect();
        json!({
            "artisan": "",
            "routes": { "web.php": route_source("web") },
            "resources": { "views": views },
        })
    }

    const TWO_VIEWS: Caps = Caps { views: 2, ..CAPS };

    #[gpui::test]
    async fn test_views_past_the_cap_are_said_on_their_tab(cx: &mut TestAppContext) {
        let disabled = json!({ "laravel": { "enabled": false } });
        let env = setup_with(cx, disabled, false, views(&["a", "b"])).await;
        let (project, workspace, wiring, cx) = limited(&env, TWO_VIEWS, |_| {}, cx).await;
        let panel = panel_of(&workspace, cx).expect("panel added");
        let show = |tab, cx: &mut gpui::VisualTestContext| {
            panel.update(cx, |panel, cx| panel.set_tab(tab, cx));
            said(cx)
        };
        use crate::LaravelPanelTab::{Routes, Views};

        let tree = show(Views, cx);
        assert!(
            tree.contains("\"2 views \u{b7} resources/views\""),
            "{tree}"
        );
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());

        // One that comes later.
        add_file(&env, "resources/views/c.blade.php", "").await;
        let cut = "\"2 views \u{b7} not all views read \u{b7} resources/views\"";
        let tree = said(cx);
        assert!(tree.contains(cut), "{tree}");
        let footer = cx.debug_bounds("zenith-footer-warning").expect("a warning");
        cx.simulate_mouse_move(footer.center(), None, gpui::Modifiers::none());
        cx.executor().advance_clock(Duration::from_secs(1));
        said(cx);
        assert!(
            cx.debug_bounds(
                "zenith-tooltip-2 views \u{b7} resources/views \u{b7} not all views read. \
                 Only the first 20,000 views of a folder are read."
            )
            .is_some()
        );

        let tree = show(Routes, cx);
        assert!(tree.contains("\"1 route \u{b7} routes/*.php\""), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());

        // Listed again with all of them still there, and then with one fewer.
        show(Views, cx);
        rescan(&wiring, &project, cx);
        let tree = said(cx);
        assert!(tree.contains(cut), "{tree}");
        delete(&env, &project, "resources/views/c.blade.php", cx).await;
        rescan(&wiring, &project, cx);
        let tree = said(cx);
        assert!(!tree.contains("not all views read"), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());
    }

    #[gpui::test]
    async fn test_views_left_out_by_the_listing_go_with_their_folder(cx: &mut TestAppContext) {
        let disabled = json!({ "laravel": { "enabled": false } });
        let env = setup_with(cx, disabled, false, views(&["a", "b", "c"])).await;
        let (project, workspace, _, cx) = limited(&env, TWO_VIEWS, |_| {}, cx).await;
        let panel = panel_of(&workspace, cx).expect("panel added");
        panel.update(cx, |panel, cx| {
            panel.set_tab(crate::LaravelPanelTab::Views, cx)
        });
        let tree = said(cx);
        assert!(tree.contains("not all views read"), "{tree}");

        let id = project.read_with(cx, |project, cx| {
            project.worktrees(cx).next().unwrap().read(cx).id()
        });
        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        let tree = said(cx);
        assert!(!tree.contains("not all views read"), "{tree}");
    }

    /// Nothing is left to read then, so no file brings the news to the panel.
    #[gpui::test]
    async fn test_a_listing_that_only_clears_the_views_flag_is_published(cx: &mut TestAppContext) {
        let disabled = json!({ "laravel": { "enabled": false } });
        let env = setup_with(cx, disabled, false, views(&["a", "b", "c"])).await;
        let (project, workspace, wiring, cx) = limited(&env, TWO_VIEWS, |_| {}, cx).await;
        let panel = panel_of(&workspace, cx).expect("panel added");
        panel.update(cx, |panel, cx| {
            panel.set_tab(crate::LaravelPanelTab::Views, cx)
        });
        for name in ["resources", "routes"] {
            delete(&env, &project, name, cx).await;
        }
        assert!(said(cx).contains("not all views read"));
        rescan(&wiring, &project, cx);
        let tree = said(cx);
        assert!(!tree.contains("not all views read"), "{tree}");
    }

    #[test]
    fn test_a_file_below_what_became_a_file_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("admin");
        std::fs::write(&file, "").unwrap();
        assert!(is_there(&file));
        assert!(!is_there(&file.join("x.php")));
    }

    /// The order of a listing decides which are skipped, not which are indexed.
    #[test]
    fn test_a_skipped_view_that_is_indexed_is_not_left_out() {
        let mut index = LaravelIndex::new();
        let view = PathBuf::from("/p/resources/views/z.blade.php");
        index.index_view_path(Path::new("/p/resources/views"), &view);
        assert!(!index.note_views_left_out(Path::new("/p"), vec![view]));
        assert!(!index.listing().views_left_out);
    }
}
