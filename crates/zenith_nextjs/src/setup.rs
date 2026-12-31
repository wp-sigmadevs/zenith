//! Puts the Next.js panel into a workspace and keeps its index current.
//!
//! The panel exists only for a local project with a trusted, visible folder that holds a Next.js
//! app, at its root or in a folder below. Nothing of an untrusted folder is read until the user
//! trusts it. Indexed are the App Router special files (`page`, `layout`, `route`, ...), the
//! `pages/` routes and the server actions of other scripts. `route` files are read for their HTTP
//! methods, pages, layouts and error boundaries for `'use client'`; a link leading outside the
//! project is not read.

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
use zenith_php_tools::{StringCompletionSource, add_string_completions, worktree_trusted};

use crate::{
    AppRouterKind, ComponentBoundary, FileRole, Indexed, MAX_LEFT_OUT, Missing, NextApp,
    NextJsIndex, NextJsPanel, PagesRoute, ToggleNextJsPanel,
    actions::{ACTION_HEAD_BYTES, server_actions_cut},
    apps::{MANIFEST_MAX_BYTES, excluded, find_apps_keeping, marker_dir, read_inside},
    classify, detect_component_boundary, file_role, is_script,
    nextjs_panel::{RescanRequested, read_index},
    pages_route_path, route_path_prefix,
};

#[cfg(test)]
use crate::apps::find_apps;

/// Most files indexed per worktree (routes and scripts); the rest are left out.
/// ponytail: a large app has a few hundred. Raise it if a monorepo needs more.
const MAX_APP_FILES: usize = 20_000;

/// Most routes indexed over all worktrees of a workspace.
/// ponytail: five full worktrees. Raise it if people open more at once.
const MAX_TOTAL_ROUTES: usize = 100_000;

/// A route handler or actions file larger than this is not read; a handler is then counted as
/// unread.
/// ponytail: handlers are a few KB. Raise it if a generated one is cut off.
const MAX_ROUTE_FILE_BYTES: usize = 1024 * 1024;

/// A `'use client'` directive is looked for in this much of a page, layout or error boundary.
const PAGE_HEAD_BYTES: u64 = 16 * 1024;

/// Files the worker handles per round. The panel fills round by round, and a removed folder or a
/// closed workspace stops the work between rounds.
const FILES_PER_BATCH: usize = 500;

/// While files are being indexed the panel is told of them at most this often.
const PANEL_REFRESH: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
struct Caps {
    per_worktree: usize,
    total: usize,
}

const CAPS: Caps = Caps {
    per_worktree: MAX_APP_FILES,
    total: MAX_TOTAL_ROUTES,
};

#[derive(Clone, Debug, PartialEq, RegisterSetting)]
pub struct NextJsSettings {
    pub enabled: bool,
    /// Where the tool window docks.
    pub dock: DockPosition,
}

impl Settings for NextJsSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let nextjs = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.nextjs.as_ref());
        Self {
            enabled: nextjs.and_then(|nextjs| nextjs.enabled).unwrap_or(true),
            dock: match nextjs.and_then(|nextjs| nextjs.dock) {
                Some(settings::DockPosition::Left) => DockPosition::Left,
                Some(settings::DockPosition::Bottom) => DockPosition::Bottom,
                Some(settings::DockPosition::Right) | None => DockPosition::Right,
            },
        }
    }
}

pub fn init(cx: &mut App) {
    NextJsSettings::register(cx);
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        workspace.register_action(|workspace, _: &ToggleNextJsPanel, window, cx| {
            workspace.toggle_panel_focus::<NextJsPanel>(window, cx);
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

/// Per-workspace state: which worktrees are Next.js, the shared index and the panel.
struct Wiring {
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
    project: Entity<Project>,
    index: Arc<RwLock<NextJsIndex>>,
    panel: Option<Entity<NextJsPanel>>,
    /// One detection-and-scan task per worktree that was trusted when seen.
    scans: HashMap<WorktreeId, Task<()>>,
    /// Worktrees with a look for apps that has not taken its snapshot yet.
    rediscover: HashSet<WorktreeId>,
    /// Worktrees whose next look for apps starts with no known ones: the user asked to re-scan.
    fresh: HashSet<WorktreeId>,
    /// Worktrees with a changed file that was not taken for lack of room: listed again once the
    /// worker is done.
    skipped: HashSet<WorktreeId>,
    /// Worktrees found to be Next.js, with their root.
    nextjs: HashMap<WorktreeId, Arc<Path>>,
    /// Folders whose latest look has not ended yet, with its number: an earlier look of the same
    /// folder does not count for a later one.
    unlisted: HashMap<WorktreeId, usize>,
    looks: usize,
    /// Folders whose first scan is under way.
    scanning: HashMap<WorktreeId, Task<()>>,
    /// Files waiting for the worker: `true` = (re)index, `false` = forget.
    pending: HashMap<PathBuf, bool>,
    worker: Option<Task<()>>,
    /// [`CAPS`]; a test sets small ones.
    caps: Caps,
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
        let index: Arc<RwLock<NextJsIndex>> = Arc::default();
        let route_paths = Rc::new(RoutePaths {
            wiring: cx.weak_entity(),
            index: index.clone(),
        });
        let mut subscriptions = vec![
            cx.subscribe(&project, Self::on_project_event),
            cx.observe_global::<SettingsStore>(|this, cx| this.refresh(cx)),
            add_string_completions(&project, route_paths, cx),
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
            rediscover: HashSet::new(),
            fresh: HashSet::new(),
            skipped: HashSet::new(),
            nextjs: HashMap::new(),
            unlisted: HashMap::new(),
            looks: 0,
            scanning: HashMap::new(),
            pending: HashMap::new(),
            worker: None,
            caps: CAPS,
            stale_roots: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    /// Starts a scan for every trusted local folder not seen yet.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !NextJsSettings::get_global(cx).enabled || !self.project.read(cx).is_local() {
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
            self.await_scan(id, &worktree, cx);
            self.discover(id, worktree, root, true, cx);
        }
    }

    /// Looks for Next.js apps off the main thread and, when their folders changed (or `force`),
    /// lists the files to index.
    /// Loading waits for the folder's first scan: what is not listed yet comes as changes.
    fn await_scan(&mut self, id: WorktreeId, worktree: &Entity<Worktree>, cx: &mut Context<Self>) {
        let Some(scan) = worktree
            .read(cx)
            .as_local()
            .map(|local| local.scan_complete())
        else {
            return;
        };
        let task = cx.spawn(async move |this, cx| {
            scan.await;
            this.update(cx, |this, cx| {
                // This task ends here, so it is let go, not cancelled.
                if let Some(task) = this.scanning.remove(&id) {
                    task.detach();
                }
                this.end_loading(cx);
            })
            .ok();
        });
        self.scanning.insert(id, task);
    }

    fn discover(
        &mut self,
        id: WorktreeId,
        worktree: Entity<Worktree>,
        root: Arc<Path>,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        // Chained, not cancelled: a listing that is under way must still be queued.
        let previous = self.scans.remove(&id);
        self.rediscover.insert(id);
        self.looks += 1;
        let look = self.looks;
        self.unlisted.insert(id, look);
        let task = cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let listed = async {
                // A change from here on asks for another look.
                let (snapshot, known) = this
                    .update(cx, |this, cx| {
                        this.rediscover.remove(&id);
                        let known = if this.fresh.remove(&id) {
                            Vec::new()
                        } else {
                            read_index(&this.index)
                                .apps_of(&root)
                                .map(<[NextApp]>::to_vec)
                                .unwrap_or_default()
                        };
                        (worktree.read(cx).snapshot(), known)
                    })
                    .ok()?;
                let detect_root = root.clone();
                let apps = cx
                    .background_spawn(async move { apps_in(&snapshot, &detect_root, &known) })
                    .await;
                let snapshot = this
                    .update(cx, |this, cx| {
                        this.apply_apps(id, &worktree, &root, apps.clone(), force, cx)
                    })
                    .ok()??;
                let caps = this.read_with(cx, |this, _| this.caps).ok()?;
                let (files, left_out) = cx
                    .background_spawn(async move { indexable_files(&snapshot, &apps, caps) })
                    .await;
                // Changes that arrived while listing are newer than the listing.
                this.update(cx, |this, cx| {
                    if write_index(&this.index).set_left_out(&root, left_out) {
                        this.notify_panel(cx);
                    }
                    this.queue(files, false, cx)
                })
                .ok()
            };
            listed.await;
            this.update(cx, |this, cx| {
                if this.unlisted.get(&id) == Some(&look) {
                    this.unlisted.remove(&id);
                }
                this.end_loading(cx);
            })
            .ok();
        });
        self.scans.insert(id, task);
    }

    /// Takes over the apps found in a worktree. Returns the snapshot to list, taken in the same
    /// step that starts following the worktree's changes, so no update falls in between.
    fn apply_apps(
        &mut self,
        id: WorktreeId,
        worktree: &Entity<Worktree>,
        root: &Arc<Path>,
        apps: Vec<NextApp>,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Option<Snapshot> {
        let known = read_index(&self.index)
            .apps_of(root)
            .map(<[NextApp]>::to_vec);
        if (known.is_none() && apps.is_empty()) || (!force && known.as_ref() == Some(&apps)) {
            return None;
        }
        let known = known.unwrap_or_default();
        let gone: Vec<&NextApp> = known
            .iter()
            .filter(|old| !apps.iter().any(|app| app.name == old.name))
            .collect();
        let added = apps
            .iter()
            .any(|app| !known.iter().any(|old| old.name == app.name));
        write_index(&self.index).set_apps(root, apps.clone());
        for app in &gone {
            self.forget_under(Arc::from(app.dir.as_path()));
        }
        if apps.is_empty() {
            self.nextjs.remove(&id);
            let others: Vec<Arc<Path>> = self.nextjs.values().cloned().collect();
            write_index(&self.index).forget_left_out_of(root, &others);
            self.notify_panel(cx);
            return None;
        }
        self.nextjs.insert(id, root.clone());
        self.ensure_panel(cx);
        self.notify_panel(cx);
        // A changed version alone needs no new listing.
        (force || added || !gone.is_empty()).then(|| worktree.read(cx).snapshot())
    }

    /// Drops the files below `folder`, waiting or indexed.
    fn forget_under(&mut self, folder: Arc<Path>) {
        self.pending.retain(|path, _| !path.starts_with(&folder));
        write_index(&self.index).remove_dir(&folder);
        if self.worker.is_some() {
            self.stale_roots.push(folder);
        }
    }

    fn ensure_panel(&mut self, cx: &mut Context<Self>) {
        if self.panel.is_some() {
            return;
        }
        let workspace = self.workspace.clone();
        let index = self.index.clone();
        let panel = self.window.update(cx, |_, window, cx| {
            let panel = cx.new(|cx| NextJsPanel::new(workspace.clone(), index, cx));
            workspace
                .update(cx, |workspace, cx| {
                    workspace.add_panel(panel.clone(), window, cx)
                })
                .ok()?;
            Some(panel)
        });
        self.panel = panel.ok().flatten();
        if let Some(panel) = &self.panel {
            panel.update(cx, |panel, _| panel.start_loading());
            let rescan = cx.subscribe(panel, Self::on_rescan);
            self._subscriptions.push(rescan);
        }
    }

    /// "Re-scan": every trusted folder is detected and listed again.
    fn on_rescan(&mut self, _: Entity<NextJsPanel>, _: &RescanRequested, cx: &mut Context<Self>) {
        self.scans.clear();
        self.unlisted.clear();
        self.rediscover.clear();
        self.fresh.extend(self.nextjs.keys().copied());
        self.refresh(cx);
        self.end_loading(cx);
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
                self.scanning.remove(id);
                self.rediscover.remove(id);
                if let Some(root) = self.nextjs.remove(id) {
                    write_index(&self.index).forget_apps(&root);
                    self.forget_under(root.clone());
                    self.notify_panel(cx);
                    self.list_overlapping(&root, cx);
                }
                self.end_loading(cx);
            }
            project::Event::WorktreeUpdatedEntries(id, changes) => {
                self.on_entries_changed(*id, changes, cx)
            }
            _ => {}
        }
    }

    /// Forgetting a removed folder also forgets what a folder around or inside it has there, so
    /// those are listed again.
    fn list_overlapping(&mut self, removed: &Path, cx: &mut Context<Self>) {
        let overlapping: Vec<WorktreeId> = self
            .nextjs
            .iter()
            .filter(|(_, root)| root.starts_with(removed) || removed.starts_with(root))
            .map(|(id, _)| *id)
            .collect();
        self.list_again(overlapping, cx);
    }

    /// Lists these indexed folders again, in full.
    fn list_again(&mut self, ids: impl IntoIterator<Item = WorktreeId>, cx: &mut Context<Self>) {
        for id in ids {
            if let Some(root) = self.nextjs.get(&id).cloned()
                && let Some(worktree) = self.project.read(cx).worktree_for_id(id, cx)
                && worktree_trusted(&self.project, id, cx)
            {
                self.discover(id, worktree, root, true, cx);
            }
        }
    }

    fn on_entries_changed(
        &mut self,
        id: WorktreeId,
        changes: &UpdatedEntriesSet,
        cx: &mut Context<Self>,
    ) {
        let Some(worktree) = self.project.read(cx).worktree_for_id(id, cx) else {
            return;
        };
        let marker_changed = changes
            .iter()
            .any(|(path, ..)| marker_dir(path.as_unix_str()).is_some());
        if marker_changed && self.scans.contains_key(&id) {
            // With the setting off a change picks up no new folder. Its scan is forgotten, so that
            // turning the setting on looks at the folder again. An indexed folder is still
            // followed, on purpose.
            if !self.nextjs.contains_key(&id) && !NextJsSettings::get_global(cx).enabled {
                self.scans.remove(&id);
                self.unlisted.remove(&id);
                self.rediscover.remove(&id);
                self.end_loading(cx);
            } else if !self.rediscover.contains(&id) && worktree_trusted(&self.project, id, cx) {
                let root = worktree.read(cx).abs_path();
                self.discover(id, worktree.clone(), root, false, cx);
            }
        }
        // With nothing indexed the panel says whether a routes folder is there, and an empty one
        // brings no file.
        if self.nextjs.contains_key(&id)
            && read_index(&self.index).file_count() == 0
            && changes
                .iter()
                .any(|(path, ..)| matches!(path.file_name(), Some("app" | "pages")))
        {
            self.notify_panel(cx);
        }
        // Once a folder is indexed its file changes are followed whatever the setting says (the
        // setting only decides whether a folder is picked up) or the index would go stale while it
        // is off. A re-scan while it is off drops the scans: apps are then not looked for again
        // until it is on.
        let Some(root) = self.nextjs.get(&id) else {
            return;
        };
        let snapshot = worktree.read(cx).snapshot();
        // At most a worktree's worth of files waits to be read. Past that only files the index
        // holds or that already wait are taken, and the folder is listed again once the worker has
        // caught up: a listing is bounded and takes routes first. It queues without this limit,
        // so it cannot ask for another.
        let waiting = self.pending.keys().filter(|path| path.starts_with(root));
        let mut room = self.caps.per_worktree.saturating_sub(waiting.count());
        let index = read_index(&self.index);
        let mut skipped = false;
        let changed: Vec<(PathBuf, bool)> = changes
            .iter()
            .filter(|(path, ..)| {
                let path = path.as_unix_str();
                is_script(path) && !excluded(path)
            })
            .filter_map(|(path, ..)| {
                let live = snapshot.entry_for_path(path).is_some_and(|entry| {
                    entry.is_file() && !entry.is_ignored && !entry.is_external
                });
                let path = snapshot.absolutize(path);
                if live && !self.pending.contains_key(&path) && !index.holds(&path) {
                    let Some(left) = room.checked_sub(1) else {
                        skipped = true;
                        return None;
                    };
                    room = left;
                }
                Some((path, live))
            })
            .collect();
        drop(index);
        if skipped {
            self.skipped.insert(id);
        }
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
        if self.pending.is_empty() || self.worker.is_some() {
            return;
        }
        let index = self.index.clone();
        let caps = self.caps;
        self.worker = Some(cx.spawn(async move |this, cx| {
            let mut changed = false;
            // Rounds applied to the index that the panel has not been told about.
            let mut unpublished = false;
            let mut published = None;
            loop {
                let Ok(job) = this.update(cx, |this, cx| {
                    let (round_changed, job) = this.next_batch(changed, cx);
                    unpublished |= round_changed;
                    // The panel rebuilds its list from the index, so it is told at the end and
                    // at most every PANEL_REFRESH, not each round.
                    let now = cx.background_executor().now();
                    let due = job.is_none()
                        || published.is_none_or(|at| now.duration_since(at) >= PANEL_REFRESH);
                    if unpublished && due {
                        unpublished = false;
                        published = Some(now);
                        this.notify_panel(cx);
                    }
                    if job.is_none() {
                        this.end_loading(cx);
                    }
                    job
                }) else {
                    return;
                };
                let Some((batch, roots)) = job else {
                    return;
                };
                let index = index.clone();
                changed = cx
                    .background_spawn(async move { apply_changes(&index, batch, &roots, caps) })
                    .await;
            }
        }));
    }

    /// The worker's next round: up to [`FILES_PER_BATCH`] waiting files that lie under a folder
    /// still in the project, with those folders. `None` ends the worker. `changed` says the
    /// previous round changed the index; the first value returned says so too, or that a removed
    /// folder's files have just been forgotten.
    fn next_batch(
        &mut self,
        mut changed: bool,
        cx: &mut Context<Self>,
    ) -> (bool, Option<(HashMap<PathBuf, bool>, Vec<Arc<Path>>)>) {
        // Forget before taking more, so a re-added folder's files are queued after it.
        let stale = std::mem::take(&mut self.stale_roots);
        if !stale.is_empty() {
            let mut index = write_index(&self.index);
            let before = index.file_count();
            for root in &stale {
                index.remove_dir(root);
            }
            changed |= index.file_count() != before;
        }
        let roots: Vec<Arc<Path>> = self.nextjs.values().cloned().collect();
        let paths: Vec<PathBuf> = self.pending.keys().take(FILES_PER_BATCH).cloned().collect();
        let mut batch = HashMap::new();
        for path in paths {
            let live = self.pending.remove(&path).unwrap_or(false);
            if roots.iter().any(|root| path.starts_with(root)) {
                batch.insert(path, live);
            }
        }
        if batch.is_empty() && self.pending.is_empty() {
            // Detached on purpose: this task is the worker, and it ends right here.
            if let Some(worker) = self.worker.take() {
                worker.detach();
            }
            let mut again = std::mem::take(&mut self.skipped);
            let roots = read_index(&self.index).roots_to_relist();
            again.extend(
                self.nextjs
                    .iter()
                    .filter(|(_, root)| roots.iter().any(|other| **other == ***root))
                    .map(|(id, _)| *id),
            );
            self.list_again(again, cx);
            return (changed, None);
        }
        (changed, Some((batch, roots)))
    }

    fn notify_panel(&self, cx: &mut Context<Self>) {
        if let Some(panel) = &self.panel {
            panel.update(cx, |panel, cx| panel.rebuild_in_background(cx));
        }
    }

    /// Ends the panel's loading state once every folder is scanned and looked at, and no file
    /// waits.
    fn end_loading(&self, cx: &mut Context<Self>) {
        if self.scanning.is_empty()
            && self.unlisted.is_empty()
            && self.worker.is_none()
            && let Some(panel) = &self.panel
        {
            panel.update(cx, |panel, cx| panel.scan_finished(cx));
        }
    }
}

/// Route paths inside `href="…"` and `router.push('…')`, in a JS or TS file of a trusted folder
/// this workspace found to be Next.js, while the setting is on.
struct RoutePaths {
    wiring: WeakEntity<Wiring>,
    index: Arc<RwLock<NextJsIndex>>,
}

impl StringCompletionSource for RoutePaths {
    fn prefix<'a>(
        &self,
        worktree_id: WorktreeId,
        path: &str,
        line: &'a str,
        cx: &mut App,
    ) -> Option<&'a str> {
        let is_script = path
            .rsplit_once('.')
            .is_some_and(|(_, extension)| matches!(extension, "js" | "jsx" | "ts" | "tsx" | "mjs"));
        if !NextJsSettings::get_global(cx).enabled || !is_script {
            return None;
        }
        let prefix = route_path_prefix(line)?;
        let wiring = self.wiring.upgrade()?;
        let wiring = wiring.read(cx);
        if !wiring.nextjs.contains_key(&worktree_id) {
            return None;
        }
        let project = wiring.project.clone();
        worktree_trusted(&project, worktree_id, cx).then_some(prefix)
    }

    fn candidates(&self, prefix: &str) -> Vec<String> {
        read_index(&self.index).route_completions(prefix)
    }
}

/// The first `cap` paths that the index takes.
fn indexable_paths<'a>(paths: impl Iterator<Item = &'a RelPath>, cap: usize) -> Vec<&'a RelPath> {
    paths
        .filter(|path| classify(path.as_unix_str()).is_some())
        .take(cap)
        .collect()
}

/// The apps of a worktree, from what it lists.
fn apps_in(snapshot: &Snapshot, root: &Path, known: &[NextApp]) -> Vec<NextApp> {
    find_apps_keeping(
        known,
        root,
        snapshot
            .files(false, 0)
            .filter(|entry| !entry.is_external)
            .map(|entry| entry.path.as_unix_str()),
        |path| read_inside(root, path, MANIFEST_MAX_BYTES),
    )
}

/// Absolute paths of the files of a worktree's apps to index, ignored entries and links leading
/// outside the project left out. The second list is what the cap on their number leaves out, no
/// longer than the index has a use for.
fn indexable_files(
    snapshot: &Snapshot,
    apps: &[NextApp],
    caps: Caps,
) -> (Vec<(PathBuf, bool)>, Vec<PathBuf>) {
    let files: Vec<&RelPath> = snapshot
        .files(false, 0)
        .filter(|entry| !entry.is_external)
        .map(|entry| entry.path.as_ref())
        .collect();
    let cap = caps.per_worktree;
    // As many again may be indexed already, from changes; one more says there are more.
    let mut kept = indexable_app_files(
        snapshot.abs_path(),
        &files,
        apps,
        cap.saturating_add(cap).saturating_add(MAX_LEFT_OUT + 1),
    );
    let left_out = kept.split_off(cap.min(kept.len()));
    (
        kept.into_iter().map(|path| (path, true)).collect(),
        left_out,
    )
}

/// At most `cap` of `files` that the index takes: App Router files first, then `pages/`, then
/// the other scripts.
fn indexable_app_files(
    root: &Path,
    files: &[&RelPath],
    apps: &[NextApp],
    cap: usize,
) -> Vec<PathBuf> {
    let mut kept = Vec::new();
    for app in apps {
        let Ok(folder) = RelPath::new(Path::new(&app.name), PathStyle::local()) else {
            continue;
        };
        let below = files
            .iter()
            .filter_map(|path| path.strip_prefix(&folder).ok());
        let room = cap - kept.len();
        kept.extend(
            indexable_paths(below, room)
                .into_iter()
                .map(|path| app.dir.join(path.as_std_path())),
        );
    }
    let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
    let pages = files.iter().filter(|path| {
        matches!(
            file_role(&names, path.as_unix_str()),
            Some(FileRole::Pages { .. })
        )
    });
    let scripts = files
        .iter()
        .filter(|path| file_role(&names, path.as_unix_str()) == Some(FileRole::Script));
    let room = cap - kept.len();
    kept.extend(
        pages
            .chain(scripts)
            .take(room)
            .map(|path| root.join(path.as_std_path())),
    );
    kept
}

/// The batch as a list, removals first, so the room they free is there for the additions of the
/// same batch.
fn removals_first(batch: HashMap<PathBuf, bool>) -> Vec<(PathBuf, bool)> {
    let mut batch: Vec<_> = batch.into_iter().collect();
    batch.sort_by_key(|(_, live)| *live);
    batch
}

/// A whole file of at most `max` bytes inside `root`; `None` for a bigger or unreadable one.
fn read_text(root: &Path, path: &Path, max: usize) -> Option<String> {
    read_inside(root, path, max as u64 + 1)
        .filter(|bytes| bytes.len() <= max)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn head_boundary(root: &Path, path: &Path, max: u64) -> Option<ComponentBoundary> {
    read_inside(root, path, max)
        .map(|head| detect_component_boundary(&String::from_utf8_lossy(&head)))
}

/// What the index keeps of a file, reading as little as its role needs.
/// `cut` is set when a file has more server actions than are listed.
fn read_entry(root: &Path, path: &Path, role: FileRole, cut: &mut bool) -> Option<Indexed> {
    match role {
        FileRole::App { app, app_dir, kind } => {
            let (source, boundary) = match kind {
                AppRouterKind::RouteHandler => {
                    match read_text(root, path, MAX_ROUTE_FILE_BYTES) {
                        Some(source) => (source, None),
                        // One that is there but cannot be read is counted; a vanished one is gone.
                        None => return path.symlink_metadata().is_ok().then_some(Indexed::Unread),
                    }
                }
                AppRouterKind::Page | AppRouterKind::Layout | AppRouterKind::Error => {
                    (String::new(), head_boundary(root, path, PAGE_HEAD_BYTES))
                }
                _ => (String::new(), None),
            };
            NextJsIndex::route_for(&root.join(app).join(app_dir), path, &source)
                .map(|route| Indexed::App(route, boundary))
        }
        FileRole::Pages {
            app,
            pages_dir,
            rel,
        } => {
            let (url_path, is_dynamic, dynamic_params) = pages_route_path(rel)?;
            Some(Indexed::Pages(PagesRoute {
                is_api: url_path == "/api" || url_path.starts_with("/api/"),
                url_path,
                file_path: path.to_path_buf(),
                pages_root: root.join(app).join(pages_dir),
                is_dynamic,
                dynamic_params,
            }))
        }
        FileRole::Script => {
            if head_boundary(root, path, ACTION_HEAD_BYTES)? != ComponentBoundary::ServerAction {
                return None;
            }
            let (actions, over) =
                server_actions_cut(path, &read_text(root, path, MAX_ROUTE_FILE_BYTES)?);
            *cut = over;
            let actions: Vec<(String, usize)> = actions
                .into_iter()
                .map(|action| (action.name, action.line))
                .collect();
            (!actions.is_empty()).then_some(Indexed::Actions(actions))
        }
    }
}

/// Indexes (`true`) or forgets (`false`) each file. What is read is bounded, refuses pipes and
/// devices (a project can plant `route.ts -> /dev/zero`) and stays inside its root. A file
/// outside `roots` or that is nothing to the index is ignored, and a new file is left out once
/// its root holds the per-worktree cap or the index the total, counted against what is really
/// indexed. Server actions are held to the same two caps, counted one by one. The parse runs
/// without the lock; the lock is held only to insert or remove. Returns whether the index changed.
fn apply_changes(
    index: &RwLock<NextJsIndex>,
    batch: HashMap<PathBuf, bool>,
    roots: &[Arc<Path>],
    caps: Caps,
) -> bool {
    // Room left per root and in total, from what is really indexed (the initial listing, branch
    // switches and later events all end up here).
    let (mut room, mut total_room, mut action_room, mut total_action_room, apps) = {
        let index = read_index(index);
        let room: Vec<usize> = roots
            .iter()
            .map(|root| {
                caps.per_worktree
                    .saturating_sub(index.file_count_under(root))
            })
            .collect();
        let action_room: Vec<usize> = roots
            .iter()
            .map(|root| {
                caps.per_worktree
                    .saturating_sub(index.action_count_under(root))
            })
            .collect();
        // A root with no list of apps is itself the app.
        let apps: Vec<Vec<String>> = roots
            .iter()
            .map(|root| {
                index.apps_of(root).map_or_else(
                    || vec![String::new()],
                    |apps| apps.iter().map(|app| app.name.clone()).collect(),
                )
            })
            .collect();
        (
            room,
            caps.total.saturating_sub(index.file_count()),
            action_room,
            caps.total.saturating_sub(index.action_count()),
            apps,
        )
    };
    let missing = read_index(index).missing();
    let mut changed = false;
    for (path, live) in removals_first(batch) {
        let Some(slot) = roots.iter().position(|root| path.starts_with(root)) else {
            continue;
        };
        let root = &roots[slot];
        let names: Vec<&str> = apps[slot].iter().map(String::as_str).collect();
        let rel = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| RelPath::new(rel, PathStyle::local()).ok());
        let role = rel
            .as_ref()
            .and_then(|rel| file_role(&names, rel.as_unix_str()));
        let known = read_index(index).holds(&path);
        if live && !known && (room[slot] == 0 || total_room == 0) {
            if role.is_some() {
                write_index(index).note_left_out(root, path, Missing::Files);
            }
            continue;
        }
        let mut cut = false;
        let entry = role
            .filter(|_| live)
            .and_then(|role| read_entry(root, &path, role, &mut cut));
        let mut index = write_index(index);
        let held_actions = index.action_count_of(&path);
        let entry = entry.and_then(|entry| match entry {
            Indexed::Actions(mut actions) => {
                let room = held_actions + action_room[slot].min(total_action_room);
                cut |= actions.len() > room;
                actions.truncate(room);
                (!actions.is_empty()).then_some(Indexed::Actions(actions))
            }
            entry => Some(entry),
        });
        if index.entry(&path) != entry.as_ref() {
            changed = true;
            match entry {
                Some(entry) => index.set(path.clone(), entry),
                None => index.remove_file(&path),
            }
        }
        if cut {
            index.note_left_out(root, path.clone(), Missing::Actions);
        } else {
            index.forget_left_out(&path);
        }
        let actions = index.action_count_of(&path);
        action_room[slot] = action_room[slot] + held_actions - actions;
        total_action_room = total_action_room + held_actions - actions;
        match (known, index.holds(&path)) {
            (false, true) => {
                room[slot] -= 1;
                total_room -= 1;
            }
            (true, false) => {
                room[slot] += 1;
                total_room += 1;
            }
            _ => {}
        }
    }
    changed || missing != read_index(index).missing()
}

fn write_index(index: &RwLock<NextJsIndex>) -> RwLockWriteGuard<'_, NextJsIndex> {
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
        assert!(NextJsSettings::from_settings(&SettingsContent::default()).enabled);
        let mut content = SettingsContent::default();
        content.zenith = Some(settings::settings_content::ZenithSettingsContent {
            nextjs: Some(settings::settings_content::ZenithNextJsSettingsContent {
                enabled: Some(false),
                dock: None,
            }),
            ..Default::default()
        });
        assert!(!NextJsSettings::from_settings(&content).enabled);
    }

    #[test]
    fn test_listing_stops_at_the_cap_and_skips_what_is_not_indexed() {
        let names: Vec<String> = (0..4)
            .map(|n| format!("app/p{n}/page.tsx"))
            .chain(
                [
                    "app/Button.tsx",
                    "pages/index.tsx",
                    "node_modules/a/app/page.tsx",
                ]
                .map(String::from),
            )
            .chain((0..4).map(|n| format!("src/app/q{n}/route.ts")))
            .collect();
        let paths: Vec<_> = names.iter().map(|name| rel(name)).collect();
        let kept = indexable_paths(paths.iter().map(|path| path.as_ref()), 5);
        assert_eq!(kept.len(), 5);
        // The files that are not indexed use up no cap: the fifth is the first `src/app` one.
        assert_eq!(kept[4].as_unix_str(), "src/app/q0/route.ts");
        let all = indexable_paths(paths.iter().map(|path| path.as_ref()), 100);
        assert_eq!(all.len(), 8);
    }

    fn apply(
        index: &RwLock<NextJsIndex>,
        roots: &[&Path],
        batch: HashMap<PathBuf, bool>,
        caps: Caps,
    ) {
        let roots: Vec<Arc<Path>> = roots.iter().map(|root| Arc::from(*root)).collect();
        apply_changes(index, batch, &roots, caps);
    }

    fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    /// The indexed files, relative to `root`.
    fn files(index: &RwLock<NextJsIndex>, root: &Path) -> Vec<String> {
        let mut files: Vec<String> = read_index(index)
            .routes_sorted()
            .into_iter()
            .filter_map(|route| {
                let rel = route.file_path.strip_prefix(root).ok()?;
                Some(rel.to_string_lossy().replace('\\', "/"))
            })
            .collect();
        files.sort();
        files
    }

    const HANDLER: &str = "export async function GET() {}\nexport async function POST() {}\n";

    #[test]
    fn test_apply_changes_reads_only_route_handlers_and_bounds_them() {
        let dir = tempfile::tempdir().unwrap();
        let hook = write(dir.path(), "app/api/hook/route.ts", HANDLER);
        let huge = write(
            dir.path(),
            "app/api/huge/route.ts",
            &format!("{HANDLER}{}", " ".repeat(MAX_ROUTE_FILE_BYTES)),
        );
        let missing_route = dir.path().join("app/api/gone/route.ts");
        // A page is a path only: it is indexed although it cannot be read (it is not on disk).
        let page = dir.path().join("app/about/page.tsx");
        let index = RwLock::new(NextJsIndex::new());
        apply(
            &index,
            &[dir.path()],
            HashMap::from([
                (hook, true),
                (huge, true),
                (missing_route, true),
                (page.clone(), true),
            ]),
            CAPS,
        );
        assert_eq!(
            files(&index, dir.path()),
            ["app/about/page.tsx", "app/api/hook/route.ts"],
            "the oversized and the missing handler are left out"
        );
        let index = read_index(&index);
        assert_eq!(
            index.find_routes_for_path("/api/hook")[0].http_methods,
            ["GET", "POST"]
        );
        assert!(index.contains_file(&page));
    }

    #[test]
    fn test_apply_changes_forgets_a_deleted_or_vanished_file() {
        let dir = tempfile::tempdir().unwrap();
        let hook = write(dir.path(), "app/api/hook/route.ts", HANDLER);
        let about = dir.path().join("app/about/page.tsx");
        let index = RwLock::new(NextJsIndex::new());
        let go = |batch| apply(&index, &[dir.path()], batch, CAPS);
        go(HashMap::from([(hook.clone(), true), (about.clone(), true)]));
        assert_eq!(files(&index, dir.path()).len(), 2);

        // Deleted: the event says it is gone.
        go(HashMap::from([(about, false)]));
        assert_eq!(files(&index, dir.path()), ["app/api/hook/route.ts"]);

        // Vanished between the event and the read.
        std::fs::remove_file(&hook).unwrap();
        go(HashMap::from([(hook.clone(), true)]));
        assert!(files(&index, dir.path()).is_empty());
        assert!(!read_index(&index).contains_file(&hook));
    }

    #[cfg(unix)]
    #[test]
    fn test_apply_changes_does_not_read_a_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app/api/route.ts");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Would never finish, were it read to the end.
        std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
        let index = RwLock::new(NextJsIndex::new());
        apply(
            &index,
            &[dir.path()],
            HashMap::from([(path.clone(), true)]),
            CAPS,
        );
        assert!(!read_index(&index).contains_file(&path));
    }

    #[test]
    fn test_apply_changes_leaves_everything_else_alone() {
        let dir = tempfile::tempdir().unwrap();
        let others: Vec<PathBuf> = [
            "app/components/Button.tsx",
            "app/page.test.tsx",
            "app/page.css",
            "pages/index.tsx",
            "page.tsx",
            "app/node_modules/pkg/page.tsx",
            "node_modules/next/app/page.tsx",
            ".next/app/page.tsx",
            "app/.next/page.tsx",
            "app/vendor/x/route.ts",
        ]
        .map(|name| write(dir.path(), name, HANDLER))
        .into();
        let index = RwLock::new(NextJsIndex::new());
        apply(
            &index,
            &[dir.path()],
            others.iter().map(|path| (path.clone(), true)).collect(),
            CAPS,
        );
        assert!(files(&index, dir.path()).is_empty());
    }

    #[test]
    fn test_a_file_outside_every_root_is_ignored() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let outside = write(b.path(), "app/page.tsx", "");
        let index = RwLock::new(NextJsIndex::new());
        apply(&index, &[a.path()], HashMap::from([(outside, true)]), CAPS);
        assert_eq!(read_index(&index).route_count(), 0);
    }

    #[test]
    fn test_files_with_one_url_survive_the_removal_of_one() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app/about/page.tsx");
        let src = dir.path().join("src/app/about/page.tsx");
        let layout = dir.path().join("app/about/layout.tsx");
        let index = RwLock::new(NextJsIndex::new());
        let go = |batch| apply(&index, &[dir.path()], batch, CAPS);
        go(HashMap::from([
            (app.clone(), true),
            (src.clone(), true),
            (layout, true),
        ]));
        assert_eq!(read_index(&index).find_routes_for_path("/about").len(), 3);
        go(HashMap::from([(app, false)]));
        let index = read_index(&index);
        assert_eq!(index.find_routes_for_path("/about").len(), 2);
        assert!(index.contains_file(&src));
    }

    #[test]
    fn test_new_files_stop_at_the_caps_whatever_path_brings_them() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // Two files per worktree, three over both.
        let caps = Caps {
            per_worktree: 2,
            total: 3,
        };
        let page = |dir: &Path, n: &str| dir.join(format!("app/{n}/page.tsx"));
        let roots = [a.path(), b.path()];
        let index = RwLock::new(NextJsIndex::new());
        let count_under = |dir: &Path| read_index(&index).route_count_under(dir);

        // The first batch (the initial listing) fills worktree A up to its cap.
        let first = ["a1", "a2", "a3"].map(|n| (page(a.path(), n), true));
        apply(&index, &roots, first.into(), caps);
        assert_eq!(count_under(a.path()), 2);

        // A later event for a new file finds no room in A ...
        apply(
            &index,
            &roots,
            HashMap::from([(page(a.path(), "a4"), true)]),
            caps,
        );
        assert_eq!(count_under(a.path()), 2);

        // ... B takes one more (the total is 3), then the total stops it.
        let more = ["b1", "b2"].map(|n| (page(b.path(), n), true));
        apply(&index, &roots, more.into(), caps);
        assert_eq!(
            (count_under(b.path()), read_index(&index).route_count()),
            (1, 3)
        );

        // An indexed file may still change, and deleting one makes room again.
        let known = page(a.path(), "a1");
        let known = [known, page(a.path(), "a2"), page(a.path(), "a3")]
            .into_iter()
            .find(|path| read_index(&index).contains_file(path))
            .unwrap();
        apply(&index, &roots, HashMap::from([(known.clone(), true)]), caps);
        assert_eq!(read_index(&index).route_count(), 3);
        apply(&index, &roots, HashMap::from([(known, false)]), caps);
        // Which of b1/b2 got the slot depends on HashMap order: add the other one.
        let (indexed_b, refused_b) = if read_index(&index).contains_file(&page(b.path(), "b1")) {
            ("b1", "b2")
        } else {
            ("b2", "b1")
        };
        apply(
            &index,
            &roots,
            HashMap::from([(page(b.path(), refused_b), true)]),
            caps,
        );
        assert_eq!(
            (count_under(b.path()), read_index(&index).route_count()),
            (2, 3)
        );

        // A batch that deletes one file and adds another nets out: the delete is counted first.
        let held = page(b.path(), indexed_b);
        let swap = HashMap::from([(held, false), (page(b.path(), "b3"), true)]);
        apply(&index, &roots, swap, caps);
        assert!(read_index(&index).contains_file(&page(b.path(), "b3")));
        assert_eq!(read_index(&index).route_count(), 3);
    }

    #[test]
    fn test_removals_come_before_additions() {
        // A HashMap lists in no fixed order; 64 mixed entries put an addition first unless sorted.
        let batch: HashMap<PathBuf, bool> = (0..64)
            .map(|n| (PathBuf::from(format!("/p/app/{n}/page.tsx")), n % 2 == 0))
            .collect();
        let ordered = removals_first(batch);
        assert_eq!(ordered.len(), 64);
        let first_addition = ordered.iter().position(|(_, live)| *live).unwrap();
        assert_eq!(first_addition, 32);
        assert!(ordered[first_addition..].iter().all(|(_, live)| *live));
    }

    fn next_tree() -> Value {
        let handler = HANDLER;
        json!({
            "package.json": "{\"dependencies\": {\"next\": \"14\"}}",
            "app": {
                "layout.tsx": "export default function L() {}\n",
                "page.tsx": "export default function P() {}\n",
                "about": { "page.tsx": "export default function A() {}\n" },
                "api": { "hook": { "route.ts": handler } },
                "components": { "Button.tsx": "export const B = 1;\n" },
                "node_modules": { "pkg": { "page.tsx": "x\n" } },
            },
            "src": { "app": { "blog": { "[slug]": { "page.tsx": "export default function S() {}\n" } } } },
            ".next": { "app": { "page.tsx": "x\n" } },
            "node_modules": { "next": { "app": { "page.tsx": "x\n" } } },
            "pages": { "index.tsx": "x\n" },
        })
    }

    const NEXT_FILES: [&str; 5] = [
        "app/about/page.tsx",
        "app/api/hook/route.ts",
        "app/layout.tsx",
        "app/page.tsx",
        "src/app/blog/[slug]/page.tsx",
    ];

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

    /// A Next.js app on the real disk (detection and reads use it) mirrored in the fake one
    /// (the project's worktree lives there). Without `nextjs` the `package.json` is missing.
    async fn setup(
        cx: &mut TestAppContext,
        settings: serde_json::Value,
        trust_store: bool,
        nextjs: bool,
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
        let mut tree = next_tree();
        if !nextjs {
            tree.as_object_mut().unwrap().remove("package.json");
        }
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
    ) -> Option<Entity<NextJsPanel>> {
        workspace.read_with(cx, |workspace, cx| workspace.panel::<NextJsPanel>(cx))
    }

    fn index_of(
        panel: &Entity<NextJsPanel>,
        cx: &mut gpui::VisualTestContext,
    ) -> Arc<RwLock<NextJsIndex>> {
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
                        &json!({ "zenith": { "nextjs": { "enabled": enabled } } }).to_string(),
                        cx,
                    )
                    .unwrap();
            });
        });
    }

    #[gpui::test]
    async fn test_panel_is_added_for_a_trusted_nextjs_worktree(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        // Only App Router files below app/ and src/app/; the copies in node_modules/ and .next/
        // and the plain components stay out.
        assert_eq!(files(&index, env.dir.path()), NEXT_FILES);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 6));

        // The command palette action focuses the panel through the keyboard path.
        cx.dispatch_action(ToggleNextJsPanel);
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.right_dock().read(cx).is_open());
        });
    }

    #[gpui::test]
    async fn test_no_panel_for_a_project_that_is_not_nextjs(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none());
    }

    #[gpui::test]
    async fn test_no_panel_when_the_setting_is_off(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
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
        assert_eq!(files(&index_of(&panel, cx), env.dir.path()), NEXT_FILES);
    }

    /// The route paths the editor's provider adds at `offset` (the custom ones, so the language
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
    async fn test_route_paths_complete_inside_href_strings_in_an_editor(cx: &mut TestAppContext) {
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
                        path: util::rel_path::rel_path("app/components/Button.tsx").into(),
                    },
                    cx,
                )
            })
            .await
            .unwrap();
        let text = "export const B = () => <Link href=\"/a\">x</Link>;\n";
        buffer.update(cx, |buffer, cx| {
            buffer.set_text(text, cx);
        });
        let editor = cx.new_window_entity(|window, cx| {
            editor::Editor::for_buffer(buffer.clone(), Some(project.clone()), window, cx)
        });
        let inside = text.find("\"/a").unwrap() + 3;
        let outside = text.find("const").unwrap() + 3;

        // `/` and `/blog/:slug` are in the index too; the typed `/a` leaves them out.
        assert_eq!(
            route_completions_at(&editor, &buffer, inside, cx).await,
            ["/about", "/api/hook"]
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
    async fn test_new_files_are_indexed_and_others_ignored(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();

        add_file(
            &env,
            "app/admin/page.tsx",
            "export default function X() {}\n",
        )
        .await;
        add_file(
            &env,
            "app/admin/route.ts",
            "export async function DELETE() {}\n",
        )
        .await;
        add_file(&env, "app/admin/Form.tsx", "export const F = 1;\n").await;
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        let mut expected: Vec<&str> = NEXT_FILES.to_vec();
        expected.extend(["app/admin/page.tsx", "app/admin/route.ts"]);
        expected.sort();
        assert_eq!(files(&index, env.dir.path()), expected);
        assert_eq!(read_index(&index).find_routes_for_path("/admin").len(), 2);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 8));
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
        assert_eq!(files(&index, env.dir.path()).len(), 5);

        set_enabled(false, cx);
        cx.run_until_parked();
        for name in ["app/page.tsx", "app/api/hook/route.ts"] {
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

        assert_eq!(
            files(&index, env.dir.path()),
            [
                "app/about/page.tsx",
                "app/layout.tsx",
                "src/app/blog/[slug]/page.tsx"
            ]
        );
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 4));
    }

    #[gpui::test]
    async fn test_removing_an_indexed_worktree_empties_the_panel(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        assert_eq!(files(&index, env.dir.path()).len(), 5);

        let id = project.read_with(cx, |project, cx| {
            project.worktrees(cx).next().unwrap().read(cx).id()
        });
        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();

        assert_eq!(read_index(&index).route_count(), 0);
        panel.read_with(cx, |panel, _| assert!(panel.rows.is_empty()));
    }

    #[gpui::test]
    async fn test_rescan_lists_the_folder_again(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        cx.dispatch_action(ToggleNextJsPanel);
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        // A file the index has lost, with no event to bring it back.
        write_index(&index).remove_file(&env.dir.path().join("app/about/page.tsx"));
        assert_eq!(files(&index, env.dir.path()).len(), 4);

        let button = cx
            .debug_bounds("zenith-nextjs-rescan")
            .expect("re-scan button");
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(files(&index, env.dir.path()), NEXT_FILES);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 6));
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

    fn queue_hook(
        wiring: &Entity<Wiring>,
        project: &Entity<Project>,
        env: &Env,
        cx: &mut gpui::VisualTestContext,
    ) -> WorktreeId {
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        let hook = env.dir.path().join("app/api/hook/route.ts");
        wiring.update(cx, |wiring, cx| {
            wiring.nextjs.insert(id, root);
            wiring.queue([(hook, true)], false, cx);
        });
        id
    }

    fn hook_indexed(wiring: &Entity<Wiring>, env: &Env, cx: &mut gpui::VisualTestContext) -> bool {
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        let found = read_index(&index).contains_file(&env.dir.path().join("app/api/hook/route.ts"));
        found
    }

    #[gpui::test]
    async fn test_removing_a_worktree_drops_the_files_still_queued(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = queue_hook(&wiring, &project, &env, cx);
        assert_eq!(wiring.read_with(cx, |wiring, _| wiring.pending.len()), 1);

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        // Dropped on the removal itself, not merely skipped by the worker later.
        assert!(wiring.read_with(cx, |wiring, _| wiring.pending.is_empty()));
        cx.run_until_parked();

        wiring.read_with(cx, |wiring, _| {
            assert!(wiring.pending.is_empty());
            assert!(wiring.worker.is_none(), "the worker has nothing left to do");
            assert_eq!(read_index(&wiring.index).route_count(), 0);
        });
    }

    #[gpui::test]
    async fn test_removing_a_worktree_during_a_running_batch_forgets_what_it_adds(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = queue_hook(&wiring, &project, &env, cx);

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
        assert!(
            !hook_indexed(&wiring, &env, cx),
            "the batch is still running"
        );

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();

        wiring.read_with(cx, |wiring, _| {
            assert!(wiring.stale_roots.is_empty());
            assert_eq!(read_index(&wiring.index).route_count(), 0);
        });
    }

    const MANIFEST: &str = r#"{"dependencies":{"next":"15.1.0"}}"#;

    /// Writes `files`, finds the apps among them and indexes what is listed of them.
    fn scan_tree(files: &[(&str, &str)]) -> (tempfile::TempDir, RwLock<NextJsIndex>) {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            write(dir.path(), name, content);
        }
        let apps = find_apps(dir.path(), files.iter().map(|(name, _)| *name), |path| {
            read_inside(dir.path(), path, MANIFEST_MAX_BYTES)
        });
        let paths: Vec<_> = files.iter().map(|(name, _)| rel(name)).collect();
        let paths: Vec<&RelPath> = paths.iter().map(|path| path.as_ref()).collect();
        let listed = indexable_app_files(dir.path(), &paths, &apps, CAPS.per_worktree);
        let index = RwLock::new(NextJsIndex::new());
        write_index(&index).set_apps(dir.path(), apps);
        apply(
            &index,
            &[dir.path()],
            listed.into_iter().map(|path| (path, true)).collect(),
            CAPS,
        );
        (dir, index)
    }

    fn urls(index: &RwLock<NextJsIndex>) -> Vec<String> {
        read_index(index)
            .routes_sorted()
            .into_iter()
            .map(|route| route.url_path)
            .collect()
    }

    #[test]
    fn test_apps_in_folders_are_indexed() {
        let (dir, index) = scan_tree(&[
            ("apps/web/package.json", MANIFEST),
            ("apps/web/app/page.tsx", ""),
            ("lib/app/page.tsx", ""),
        ]);
        assert_eq!(urls(&index), ["/"]);
        {
            let index = read_index(&index);
            let apps: Vec<_> = index.apps().map(|app| app.name.as_str()).collect();
            assert_eq!(apps, ["apps/web"]);
            assert_eq!(index.next_version(), Some("15.1"));
            assert_eq!(
                index.find_routes_for_path("/")[0].app_root,
                dir.path().join("apps/web/app")
            );
        }

        let (_dir, index) = scan_tree(&[
            ("apps/web/next.config.ts", ""),
            ("apps/web/src/app/a/page.tsx", ""),
        ]);
        assert_eq!(urls(&index), ["/a"]);
    }

    #[test]
    fn test_pages_router_files_are_listed_apart() {
        let (dir, index) = scan_tree(&[
            ("package.json", MANIFEST),
            ("pages/legacy/faq.tsx", ""),
            ("pages/index.tsx", ""),
            ("pages/api/health.ts", "export function GET() {}\n"),
            ("pages/_app.tsx", ""),
            ("pages/_document.tsx", ""),
            ("pages/_error.tsx", ""),
        ]);
        assert!(urls(&index).is_empty());
        let index = read_index(&index);
        let pages: Vec<_> = index
            .pages_routes_sorted()
            .into_iter()
            .map(|route| (route.url_path, route.is_api))
            .collect();
        assert_eq!(
            pages,
            [
                ("/".to_string(), false),
                ("/api/health".to_string(), true),
                ("/legacy/faq".to_string(), false),
            ]
        );
        assert_eq!(
            index.boundary(&dir.path().join("pages/legacy/faq.tsx")),
            Some(ComponentBoundary::ClientComponent)
        );
        assert_eq!(
            index.boundary(&dir.path().join("pages/api/health.ts")),
            None
        );
    }

    #[test]
    fn test_pages_and_layouts_are_read_for_use_client_in_their_head_only() {
        let late = format!("//{}\n'use client'\n", " ".repeat(PAGE_HEAD_BYTES as usize));
        let (dir, index) = scan_tree(&[
            ("package.json", MANIFEST),
            ("app/page.tsx", "\"use client\"; // why\n"),
            ("app/layout.tsx", "export default function L() {}\n"),
            ("app/late/page.tsx", &late),
        ]);
        let index = read_index(&index);
        let boundary = |name: &str| index.boundary(&dir.path().join(name));
        assert_eq!(
            boundary("app/page.tsx"),
            Some(ComponentBoundary::ClientComponent)
        );
        assert_eq!(
            boundary("app/layout.tsx"),
            Some(ComponentBoundary::ServerComponent)
        );
        assert_eq!(
            boundary("app/late/page.tsx"),
            Some(ComponentBoundary::ServerComponent)
        );
    }

    #[test]
    fn test_error_boundaries_are_read_for_use_client() {
        let (dir, index) = scan_tree(&[
            ("package.json", MANIFEST),
            ("app/error.tsx", "'use client'\n"),
        ]);
        let index = read_index(&index);
        assert_eq!(
            index.boundary(&dir.path().join("app/error.tsx")),
            Some(ComponentBoundary::ClientComponent)
        );
    }

    #[test]
    fn test_server_actions_are_found_in_use_server_files() {
        let actions = "'use server'\n\n\n\n\n\n\nexport async function addToCart(id) {}\nexport const placeOrder = async (\n  cart,\n) => {};\n";
        // The directive past the first 512 bytes, and a file over 1 MiB.
        let late = format!(
            "//{}\n'use server'\nexport async function no() {{}}\n",
            " ".repeat(ACTION_HEAD_BYTES as usize)
        );
        let big = format!(
            "'use server'\nexport async function no() {{}}\n{}",
            " ".repeat(MAX_ROUTE_FILE_BYTES)
        );
        let (dir, index) = scan_tree(&[
            ("package.json", MANIFEST),
            ("actions/cart.ts", actions),
            ("actions/late.ts", &late),
            ("actions/big.ts", &big),
        ]);
        let index = read_index(&index);
        let found: Vec<_> = index
            .server_actions_sorted()
            .into_iter()
            .map(|action| (action.name, action.file_path, action.line))
            .collect();
        let cart = dir.path().join("actions/cart.ts");
        assert_eq!(
            found,
            [
                ("addToCart".to_string(), cart.clone(), 8),
                ("placeOrder".to_string(), cart, 9),
            ]
        );
    }

    #[test]
    fn test_unread_handlers_are_counted_until_they_go() {
        let big = " ".repeat(MAX_ROUTE_FILE_BYTES + 1);
        let (dir, index) = scan_tree(&[
            ("package.json", MANIFEST),
            ("app/b/route.ts", &big),
            ("app/c/route.ts", &big),
            ("app/d/route.ts", ""),
        ]);
        let first = dir.path().join("app/b/route.ts");
        {
            let index = read_index(&index);
            assert_eq!(index.unread_count(), 2);
            assert_eq!(index.first_unread(), Some(first.as_path()));
        }
        assert_eq!(urls(&index), ["/d"]);
        apply(&index, &[dir.path()], HashMap::from([(first, false)]), CAPS);
        assert_eq!(read_index(&index).unread_count(), 1);
    }

    /// A linked `route.ts` pointing out of the project is counted, not read.
    #[cfg(unix)]
    #[test]
    fn test_a_handler_linked_from_outside_is_not_read() {
        let outside = tempfile::tempdir().unwrap();
        let target = write(outside.path(), "route.ts", HANDLER);
        let dir = tempfile::tempdir().unwrap();
        let route = dir.path().join("app/api/route.ts");
        std::fs::create_dir_all(route.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, &route).unwrap();
        let index = RwLock::new(NextJsIndex::new());
        apply(&index, &[dir.path()], HashMap::from([(route, true)]), CAPS);
        assert!(urls(&index).is_empty());
        assert_eq!(read_index(&index).unread_count(), 1);
    }

    #[test]
    fn test_listing_of_apps_stops_at_the_cap_routes_first() {
        let names = [
            "apps/web/lib/a.ts",
            "apps/web/pages/p.tsx",
            "apps/web/app/page.tsx",
            "other/b.ts",
        ];
        let paths: Vec<_> = names.iter().map(|name| rel(name)).collect();
        let paths: Vec<&RelPath> = paths.iter().map(|path| path.as_ref()).collect();
        let root = Path::new("/p");
        let apps = [NextApp {
            dir: root.join("apps/web"),
            name: "apps/web".into(),
            version: None,
        }];
        assert_eq!(
            indexable_app_files(root, &paths, &apps, 2),
            [
                root.join("apps/web/app/page.tsx"),
                root.join("apps/web/pages/p.tsx")
            ]
        );
        assert_eq!(indexable_app_files(root, &paths, &apps, 10).len(), 3);
    }

    #[gpui::test]
    async fn test_an_app_in_a_folder_appears_once_its_manifest_asks_for_next(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false, false).await;
        add_file(&env, "apps/web/package.json", "{}").await;
        add_file(&env, "apps/web/app/page.tsx", "").await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none());

        add_file(&env, "apps/web/package.json", MANIFEST).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        let index = index_of(&panel, cx);
        assert_eq!(files(&index, env.dir.path()), ["apps/web/app/page.tsx"]);
    }

    #[cfg(unix)]
    #[gpui::test]
    async fn test_a_page_linked_from_outside_the_project_is_not_listed(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        env.app_state
            .fs
            .as_fake()
            .insert_tree("/outside", json!({ "page.tsx": "" }))
            .await;
        env.app_state
            .fs
            .create_dir(&env.dir.path().join("app/linked"))
            .await
            .unwrap();
        env.app_state
            .fs
            .as_fake()
            .insert_symlink(
                env.dir.path().join("app/linked/page.tsx"),
                PathBuf::from("/outside/page.tsx"),
            )
            .await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        let index = index_of(&panel, cx);
        assert_eq!(files(&index, env.dir.path()), NEXT_FILES);
    }

    #[gpui::test]
    async fn test_a_manifest_added_while_the_setting_is_off_is_looked_at_once_it_is_on(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false, false).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();

        set_enabled(false, cx);
        add_file(&env, "package.json", MANIFEST).await;
        cx.run_until_parked();
        assert!(panel_of(&workspace, cx).is_none(), "the setting is off");

        set_enabled(true, cx);
        cx.run_until_parked();
        assert!(
            panel_of(&workspace, cx).is_some(),
            "the setting is on again"
        );
    }

    #[test]
    fn test_server_actions_stop_at_the_caps_too() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let caps = Caps {
            per_worktree: 2,
            total: 3,
        };
        let many: String = std::iter::once("'use server'\n".to_string())
            .chain((0..500).map(|n| format!("export async function a{n}() {{}}\n")))
            .collect();
        let file = |dir: &Path, name: &str| write(dir, name, &many);
        let (a1, a2) = (file(a.path(), "a1.ts"), file(a.path(), "a2.ts"));
        let (b1, b2) = (file(b.path(), "b1.ts"), file(b.path(), "b2.ts"));
        let roots = [a.path(), b.path()];
        let index = RwLock::new(NextJsIndex::new());
        let actions_under = |dir: &Path| -> Vec<crate::ServerAction> {
            let mut actions = read_index(&index).server_actions_sorted();
            actions.retain(|action| action.file_path.starts_with(dir));
            actions
        };
        let go = |batch: &[(&PathBuf, bool)]| {
            let batch = batch.iter().map(|(path, live)| ((*path).clone(), *live));
            apply(&index, &roots, batch.collect(), caps);
        };

        go(&[(&a1, true), (&a2, true)]);
        assert_eq!(actions_under(a.path()).len(), 2, "per worktree");
        go(&[(&b1, true), (&b2, true)]);
        assert_eq!(
            (actions_under(a.path()).len(), actions_under(b.path()).len()),
            (2, 1),
            "in total"
        );

        // A known file that changes is read again, within the room it has.
        let held: PathBuf = actions_under(a.path())[0].file_path.to_path_buf();
        std::fs::write(
            &held,
            "'use server'\nexport async function x() {}\nexport async function y() {}\nexport async function z() {}\n",
        )
        .unwrap();
        go(&[(&held, true)]);
        let names: Vec<String> = actions_under(a.path())
            .into_iter()
            .map(|action| action.name)
            .collect();
        assert_eq!(names, ["x", "y"]);

        // Removing it frees the room for the other file.
        go(&[(&held, false)]);
        go(&[(if held == a1 { &a2 } else { &a1 }, true)]);
        assert_eq!(actions_under(a.path()).len(), 2);
    }

    /// A further Next.js folder, on both file systems and not yet in the project.
    async fn next_folder(env: &Env, mut tree: Value) -> tempfile::TempDir {
        tree.as_object_mut()
            .unwrap()
            .insert("package.json".to_string(), MANIFEST.into());
        let dir = tempfile::tempdir().unwrap();
        write_tree(dir.path(), &tree);
        env.app_state
            .fs
            .as_fake()
            .insert_tree(dir.path(), tree)
            .await;
        dir
    }

    async fn add_folder(project: &Entity<Project>, path: &Path, cx: &mut gpui::VisualTestContext) {
        project
            .update(cx, |project, cx| project.create_worktree(path, true, cx))
            .await
            .unwrap();
    }

    #[gpui::test]
    async fn test_loading_ends_in_a_folder_with_nothing_to_list(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let folder = next_folder(&env, json!({})).await;
        add_folder(&project, folder.path(), cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        panel.read_with(cx, |panel, _| {
            assert!(!panel.is_loading());
            assert!(panel.shows_empty_card());
        });

        // An empty routes folder brings no file, and the card goes all the same.
        let app = folder.path().join("app");
        std::fs::create_dir(&app).unwrap();
        env.app_state.fs.create_dir(&app).await.unwrap();
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert!(!panel.shows_empty_card()));
    }

    #[gpui::test]
    async fn test_loading_waits_for_the_scan_of_every_folder(cx: &mut TestAppContext) {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        use std::task::Poll;

        let env = setup(cx, json!({}), false, false).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let slow = next_folder(&env, json!({ "app": { "page.tsx": "x\n" } })).await;
        let bare = next_folder(&env, json!({})).await;
        // `app/` is not read until let go, so this folder's first scan stays under way.
        let let_go = Arc::new(AtomicBool::new(false));
        let held = let_go.clone();
        env.app_state.fs.as_fake().before_read_dir(
            slow.path().join("app"),
            Box::pin(std::future::poll_fn(move |cx| {
                if held.load(SeqCst) {
                    Poll::Ready(())
                } else {
                    cx.waker().wake_by_ref();
                    Poll::Pending
                }
            })),
        );
        add_folder(&project, slow.path(), cx).await;
        add_folder(&project, bare.path(), cx).await;
        // A held scan never parks, so the executor is stepped a fixed number of times.
        for _ in 0..100_000 {
            cx.executor().tick();
        }
        let panel = panel_of(&workspace, cx).expect("panel added");
        panel.read_with(cx, |panel, _| assert!(panel.is_loading()));

        let_go.store(true, SeqCst);
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert!(!panel.is_loading()));
        let index = index_of(&panel, cx);
        assert_eq!(files(&index, slow.path()), ["app/page.tsx"]);
    }

    #[gpui::test]
    async fn test_loading_does_not_wait_for_a_removed_folder(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let id = project.read_with(cx, |project, cx| {
            project.worktrees(cx).next().unwrap().read(cx).id()
        });
        wiring.update(cx, |wiring, cx| {
            wiring.unlisted.insert(id, 1);
            wiring.ensure_panel(cx);
            wiring.end_loading(cx);
        });
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        panel.read_with(cx, |panel, _| assert!(panel.is_loading()));

        project.update(cx, |project, cx| project.remove_worktree(id, cx));
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert!(!panel.is_loading()));
    }

    #[gpui::test]
    async fn test_the_panel_is_told_only_when_the_index_changes(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let told = Rc::new(std::cell::Cell::new(0));
        let _subscription = cx.update(|_, cx| {
            let told = told.clone();
            cx.observe(&panel, move |_, _| told.set(told.get() + 1))
        });

        add_file(&env, "lib/util.ts", "export const a = 1;\n").await;
        cx.run_until_parked();
        assert_eq!(told.get(), 0, "a plain script is nothing to the panel");

        add_file(&env, "app/page.tsx", "export default function P() {}\n").await;
        cx.run_until_parked();
        assert_eq!(told.get(), 0, "a page saved as it was indexed");

        add_file(&env, "app/page.tsx", "'use client'\n").await;
        cx.run_until_parked();
        assert_eq!(told.get(), 1, "a page that now runs on the client");
    }

    #[gpui::test]
    async fn test_changes_queue_new_files_only_while_few_enough_wait(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root, changes) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            let snapshot = worktree.snapshot();
            let changes: UpdatedEntriesSet = ["app/about/page.tsx", "app/page.tsx"]
                .into_iter()
                .map(|name| {
                    let path = util::rel_path::rel_path(name);
                    let entry = snapshot.entry_for_path(path).unwrap().id;
                    (path.into(), entry, worktree::PathChange::Updated)
                })
                .collect();
            (worktree.id(), worktree.abs_path(), changes)
        });
        let known = root.join("app/about/page.tsx");
        let new = root.join("app/page.tsx");

        wiring.update(cx, |wiring, cx| {
            wiring.nextjs.insert(id, root.clone());
            write_index(&wiring.index).set(known.clone(), Indexed::Unread);
            wiring.pending.extend(
                (0..CAPS.per_worktree).map(|n| (root.join(format!("app/waiting{n}.ts")), true)),
            );
            wiring.on_entries_changed(id, &changes, cx);
            assert!(!wiring.pending.contains_key(&new), "no room for a new file");
            assert!(
                wiring.pending.contains_key(&known),
                "an indexed file is read again"
            );

            wiring.pending.clear();
            wiring.on_entries_changed(id, &changes, cx);
            assert!(wiring.pending.contains_key(&new), "a later save is taken");
        });
        cx.run_until_parked();
    }

    /// Opens a folder and `apps/web` inside it, both with the one app, and closes one of them.
    async fn close_one_of_two_overlapping_folders(close_outer: bool, cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, false).await;
        add_file(&env, "apps/web/package.json", MANIFEST).await;
        add_file(&env, "apps/web/app/page.tsx", "").await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        let inner = env.dir.path().join("apps/web");
        project
            .update(cx, |project, cx| project.create_worktree(&inner, true, cx))
            .await
            .unwrap();
        cx.run_until_parked();
        assert_eq!(
            project.read_with(cx, |project, cx| project.worktrees(cx).count()),
            2
        );
        let panel = panel_of(&workspace, cx).expect("panel added");
        let index = index_of(&panel, cx);
        assert_eq!(files(&index, env.dir.path()), ["apps/web/app/page.tsx"]);

        let closed = if close_outer {
            env.dir.path()
        } else {
            inner.as_path()
        };
        project.update(cx, |project, cx| {
            let id = project
                .worktrees(cx)
                .find(|worktree| worktree.read(cx).abs_path().as_ref() == closed)
                .map(|worktree| worktree.read(cx).id())
                .expect("the folder is open");
            project.remove_worktree(id, cx);
        });
        cx.run_until_parked();
        assert_eq!(files(&index, env.dir.path()), ["apps/web/app/page.tsx"]);
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 1));
    }

    #[gpui::test]
    async fn test_closing_an_inner_folder_keeps_the_outer_ones_routes(cx: &mut TestAppContext) {
        close_one_of_two_overlapping_folders(false, cx).await;
    }

    #[gpui::test]
    async fn test_closing_an_outer_folder_keeps_the_inner_ones_routes(cx: &mut TestAppContext) {
        close_one_of_two_overlapping_folders(true, cx).await;
    }

    #[gpui::test]
    async fn test_a_manifest_that_does_not_parse_keeps_the_app(cx: &mut TestAppContext) {
        let env = setup(cx, json!({}), false, true).await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        let index = index_of(&panel, cx);

        add_file(&env, "package.json", "{\"dependencies\": {").await;
        cx.run_until_parked();
        assert_eq!(files(&index, env.dir.path()), NEXT_FILES);
        assert_eq!(read_index(&index).next_version(), Some("14"));

        add_file(&env, "package.json", "{}").await;
        cx.run_until_parked();
        assert!(files(&index, env.dir.path()).is_empty(), "next is gone");
    }

    /// An indexed folder, its wiring holding `per_worktree` files at most, told in one update of
    /// `scripts` new plain scripts and then a new page.
    async fn one_update_of_new_files(
        scripts: usize,
        per_worktree: usize,
        cx: &mut TestAppContext,
    ) -> (Env, Entity<Wiring>, &mut gpui::VisualTestContext) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
        let mut names: Vec<String> = (0..scripts).map(|n| format!("a/x{n}.ts")).collect();
        names.push("app/new/page.tsx".into());
        for name in &names {
            add_file(&env, name, "export default 1;\n").await;
        }
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root, changes) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            let snapshot = worktree.snapshot();
            let changes: UpdatedEntriesSet = names
                .iter()
                .map(|name| {
                    let path = util::rel_path::rel_path(name);
                    let entry = snapshot.entry_for_path(path).unwrap().id;
                    (path.into(), entry, worktree::PathChange::Added)
                })
                .collect();
            (worktree.id(), worktree.abs_path(), changes)
        });
        wiring.update(cx, |wiring, cx| {
            wiring.caps = Caps {
                per_worktree,
                total: 100,
            };
            wiring.nextjs.insert(id, root);
            wiring.on_entries_changed(id, &changes, cx);
        });
        (env, wiring, cx)
    }

    #[gpui::test]
    async fn test_a_page_left_out_for_lack_of_room_is_listed_after_the_queue(
        cx: &mut TestAppContext,
    ) {
        let (env, wiring, cx) = one_update_of_new_files(8, 8, cx).await;
        cx.run_until_parked();
        let page = env.dir.path().join("app/new/page.tsx");
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        assert!(read_index(&index).contains_file(&page));
    }

    #[gpui::test]
    async fn test_a_folder_over_the_cap_is_listed_again_only_once(cx: &mut TestAppContext) {
        let (_env, wiring, cx) = one_update_of_new_files(3, 2, cx).await;
        // Bounded steps: a folder listing itself for ever would never run out of work.
        let settled = (0..10_000).any(|_| !cx.executor().tick());
        assert!(settled, "the folder is listed again and again");
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        assert_eq!(read_index(&index).file_count(), 2, "listed, up to the cap");
    }

    #[gpui::test]
    async fn test_rescan_drops_an_app_that_only_a_broken_manifest_remembers(
        cx: &mut TestAppContext,
    ) {
        let env = setup(cx, json!({}), false, false).await;
        add_file(&env, "package.json", "{").await;
        add_file(&env, "next.config.js", "").await;
        let (_, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let panel = panel_of(&workspace, cx).expect("panel added");
        cx.run_until_parked();
        cx.dispatch_action(ToggleNextJsPanel);
        cx.run_until_parked();
        let index = index_of(&panel, cx);
        assert_eq!(files(&index, env.dir.path()), NEXT_FILES);

        let config = env.dir.path().join("next.config.js");
        std::fs::remove_file(&config).unwrap();
        env.app_state
            .fs
            .remove_file(&config, Default::default())
            .await
            .unwrap();
        cx.run_until_parked();

        let button = cx
            .debug_bounds("zenith-nextjs-rescan")
            .expect("re-scan button");
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(files(&index, env.dir.path()).is_empty());
    }

    /// The panel of a wiring that holds `per_worktree` files of the folder and `total` in all,
    /// after it has listed the folder.
    async fn capped(
        per_worktree: usize,
        total: usize,
        cx: &mut TestAppContext,
    ) -> (
        Env,
        Entity<Wiring>,
        WorktreeId,
        &mut gpui::VisualTestContext,
    ) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, true).await;
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        wiring.update(cx, |wiring, cx| {
            wiring.caps = Caps {
                per_worktree,
                total,
            };
            wiring.nextjs.insert(id, root);
            wiring.list_again([id], cx);
        });
        cx.run_until_parked();
        cx.dispatch_action(ToggleNextJsPanel);
        (env, wiring, id, cx)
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

    async fn delete(env: &Env, name: &str) {
        let path = env.dir.path().join(name);
        std::fs::remove_file(&path).unwrap();
        env.app_state
            .fs
            .remove_file(&path, Default::default())
            .await
            .unwrap();
    }

    #[gpui::test]
    async fn test_files_past_the_folder_cap_are_said(cx: &mut TestAppContext) {
        // Seven files are listed; five of them are App Router files.
        let (env, wiring, id, cx) = capped(5, 100, cx).await;
        let tree = said(cx);
        assert!(tree.contains("not all files read \u{b7} "), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());

        // The two that were left out are deleted: nothing is missing.
        delete(&env, "pages/index.tsx").await;
        cx.run_until_parked();
        assert!(
            said(cx).contains("not all files read"),
            "one is still left out"
        );
        delete(&env, "app/components/Button.tsx").await;
        let tree = said(cx);
        assert!(!tree.contains("not all files read"), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());

        // Left out again, then read with room for it.
        add_file(&env, "app/extra.ts", "export default 1;\n").await;
        assert!(said(cx).contains("not all files read"));
        wiring.update(cx, |wiring, cx| {
            wiring.caps.per_worktree = 100;
            wiring.list_again([id], cx);
        });
        let tree = said(cx);
        assert!(!tree.contains("not all files read"), "{tree}");
    }

    #[gpui::test]
    async fn test_files_past_the_total_cap_are_said(cx: &mut TestAppContext) {
        let (_env, _wiring, _, cx) = capped(100, 3, cx).await;
        let tree = said(cx);
        assert!(tree.contains("not all files read \u{b7} "), "{tree}");
    }

    #[gpui::test]
    async fn test_server_actions_past_the_cap_are_said(cx: &mut TestAppContext) {
        let (env, _wiring, _, cx) = capped(10, 100, cx).await;
        assert!(!said(cx).contains("not all files read"));
        let actions: String = (0..12)
            .map(|n| format!("export async function a{n}() {{}}\n"))
            .collect();
        add_file(&env, "app/actions.ts", &format!("'use server';\n{actions}")).await;
        let tree = said(cx);
        assert!(tree.contains("not all actions listed \u{b7} "), "{tree}");
        assert!(!tree.contains("not all files read"), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());
    }

    #[gpui::test]
    async fn test_a_file_of_more_actions_than_are_listed_is_said(cx: &mut TestAppContext) {
        let (env, _wiring, _, cx) = capped(1_000, 1_000, cx).await;
        let file = |count: usize| {
            let actions: String = (0..count)
                .map(|n| format!("export async function a{n}() {{}}\n"))
                .collect();
            format!("'use server';\n{actions}")
        };
        add_file(&env, "app/actions.ts", &file(501)).await;
        let tree = said(cx);
        assert!(tree.contains("not all actions listed \u{b7} "), "{tree}");
        add_file(&env, "app/actions.ts", &file(500)).await;
        let tree = said(cx);
        assert!(!tree.contains("not all"), "{tree}");
    }

    #[gpui::test]
    async fn test_nothing_is_said_to_be_left_out_once_no_app_is_left(cx: &mut TestAppContext) {
        let env = setup(cx, json!({ "nextjs": { "enabled": false } }), false, false).await;
        let manifest = "{\"dependencies\": {\"next\": \"14\"}}";
        add_file(&env, "apps/web/package.json", manifest).await;
        for name in ["app/page.tsx", "a.ts", "b.ts", "c.ts"] {
            add_file(&env, &format!("apps/web/{name}"), "export default 1;\n").await;
        }
        let (project, workspace, cx) = open_workspace(&env, cx).await;
        cx.run_until_parked();
        let wiring = manual_wiring(&workspace, &project, cx);
        let (id, root) = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap().read(cx);
            (worktree.id(), worktree.abs_path())
        });
        // Room for one file, and only one of the others is remembered.
        wiring.update(cx, |wiring, cx| {
            write_index(&wiring.index).max_left_out = Some(1);
            wiring.caps = Caps {
                per_worktree: 1,
                total: 100,
            };
            wiring.nextjs.insert(id, root);
            wiring.list_again([id], cx);
        });
        cx.run_until_parked();
        cx.dispatch_action(ToggleNextJsPanel);
        assert!(said(cx).contains("not all files read"));

        add_file(&env, "apps/web/package.json", "{}").await;
        let tree = said(cx);
        assert!(!tree.contains("not all files read"), "{tree}");
        let index = wiring.read_with(cx, |wiring, _| wiring.index.clone());
        assert!(read_index(&index).missing().is_none());
    }

    #[gpui::test]
    async fn test_files_past_what_is_remembered_are_looked_for_again(cx: &mut TestAppContext) {
        let (env, wiring, id, cx) = capped(100, 100, cx).await;
        // One file is read and two of the six left out are remembered.
        wiring.update(cx, |wiring, cx| {
            write_index(&wiring.index).max_left_out = Some(2);
            write_index(&wiring.index).remove_dir(env.dir.path());
            wiring.caps.per_worktree = 1;
            wiring.list_again([id], cx);
        });
        assert!(said(cx).contains("not all files read"));
        for name in [
            "app/api/hook/route.ts",
            "app/layout.tsx",
            "app/page.tsx",
            "src/app/blog/[slug]/page.tsx",
            "pages/index.tsx",
            "app/components/Button.tsx",
        ] {
            delete(&env, name).await;
            cx.run_until_parked();
        }
        // Bounded steps: a folder listing itself for ever would never run out of work.
        assert!((0..10_000).any(|_| !cx.executor().tick()));
        let tree = said(cx);
        assert!(!tree.contains("not all files read"), "{tree}");
    }
}
