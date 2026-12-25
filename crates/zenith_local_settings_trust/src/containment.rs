//! Which repositories the app runs git in read-only (`git::zenith_containment`): the ones in a
//! folder a sandboxed agent command could write to, unless they are approved. macOS only.

use crate::links::follow_links;
use anyhow::{Context as _, Result};
use db::{AppDatabase, kvp::KeyValueStore};
use git::{repository::GitRepository, zenith_containment::zenith_set_contained};
use gpui::{App, AppContext as _, Global, Task};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const KEY: &str = "zenith_agent_containment";

#[derive(Clone, Default, Serialize, Deserialize)]
struct Record {
    /// Real paths of every folder a sandboxed agent command could write to, with what was there,
    /// so that a folder still counts after it is renamed.
    // ponytail: never pruned, and each check looks at all of them; prune old temporary folders
    // if that ever shows.
    agent_folders: BTreeMap<PathBuf, Identity>,
    approved: BTreeMap<PathBuf, Identity>,
}

#[derive(Default)]
struct State {
    record: Option<Record>,
    /// Goes up with every change of the record.
    version: usize,
    /// Repositories opened since launch, by work folder and `.git`.
    /// Never pruned: a missing one stays contained until restart.
    open: BTreeMap<(PathBuf, PathBuf), OpenRepository>,
}

#[derive(Clone)]
struct OpenRepository {
    git_directory: PathBuf,
    common_directory: PathBuf,
    /// Real paths when it was opened.
    real_work_directory: PathBuf,
    real_git_directory: PathBuf,
}

#[derive(Default)]
struct OpenState {
    state: Arc<Mutex<State>>,
    /// The record as it is to be saved. Apart from `state`, so that the database never waits
    /// for it.
    saved: Arc<Mutex<String>>,
}

impl Global for OpenState {}

#[derive(Clone)]
pub struct Containment {
    state: Arc<Mutex<State>>,
    saved: Arc<Mutex<String>>,
    store: KeyValueStore,
}

/// `None` where nothing is ever contained: off macOS, or without an app database.
pub fn handle(cx: &mut App) -> Option<Containment> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let store = KeyValueStore::from_app_db(cx.try_global::<AppDatabase>()?);
    let open_state = cx.default_global::<OpenState>();
    Some(Containment {
        state: open_state.state.clone(),
        saved: open_state.saved.clone(),
        store,
    })
}

/// Call before git can run in a repository.
pub fn mark(
    containment: Option<&Containment>,
    work_directory: &Path,
    dot_git: &Path,
    repository: &dyn GitRepository,
) {
    if let Some(containment) = containment {
        containment.repository_opened(
            work_directory,
            dot_git,
            repository.path(),
            repository.main_repository_path(),
        );
    }
}

/// `search_path` without the folders where the agent could plant a `git`, `ssh` or `git-lfs`: tools
/// such as direnv can put a folder of the project first.
// ponytail: a folder outside this repository only counts once an agent command could write to it,
// so a repository opened before that keeps it until restart.
pub fn safe_search_path(
    containment: &Containment,
    search_path: &str,
    work_directory: &Path,
    home: &Path,
) -> Result<String> {
    let agent_folders = containment
        .current()
        .ok()
        .map(|record| Identities::of(&record));
    let real_work_directory = real(work_directory);
    // A repository of the home folder itself has the user's own tools below it.
    let has_own_tools = home.starts_with(work_directory);
    let folders = std::env::split_paths(search_path).filter(|folder| {
        let real = real(folder);
        let in_repository = folder.starts_with(work_directory)
            || real.starts_with(work_directory)
            || real.starts_with(&real_work_directory);
        folder.is_absolute()
            && (has_own_tools || !in_repository)
            // A missing one counts as the agent's: it could still make it.
            && !agent_folders
                .as_ref()
                .is_some_and(|agent_folders| agent_folders.within(folder))
    });
    let safe = std::env::join_paths(folders)?
        .into_string()
        .map_err(|_| anyhow::anyhow!("PATH is not valid UTF-8"))?;
    // Git reads an empty `PATH` as the current folder.
    Ok(Some(safe)
        .filter(|safe| !safe.is_empty())
        .unwrap_or_else(|| "/usr/bin:/bin".into()))
}

/// Runs `create`, and then approves the repository it made in `work_directory`. One that was
/// already there is not the app's own: `git init` keeps its config.
pub async fn approve_created(
    containment: Option<Containment>,
    work_directory: &Path,
    create: impl Future<Output = Result<()>>,
) -> Result<()> {
    let dot_git = work_directory.join(".git");
    let existed = fs::symlink_metadata(&dot_git).is_ok();
    create.await?;
    if let Some(containment) = containment
        && !existed
        && dot_git.exists()
        && containment.is_contained(work_directory, &dot_git, &dot_git, &dot_git)
        && let Err(error) = containment.approve(&[dot_git]).await
    {
        log::error!("the new repository stays read-only: {error:#}");
    }
    Ok(())
}

/// Saves a sandboxed command's writable folders; the command must not start before this succeeds.
/// Returns the approved paths, which the command must not be able to write.
pub fn record_command(
    writable: Vec<PathBuf>,
    protected: Vec<PathBuf>,
    cx: &mut App,
) -> Task<Result<Vec<PathBuf>>> {
    if !cfg!(target_os = "macos") {
        return Task::ready(Ok(Vec::new()));
    }
    let containment = handle(cx);
    cx.background_spawn(async move {
        async {
            let containment = containment.context("there is no app database")?;
            containment.record(writable, protected).await
        }
        .await
        .context(
            "Not running the command: could not save the list of folders the agent can write to",
        )
    })
}

// The disk is never read with a lock held: a stalled network volume must not stop everything.
impl Containment {
    fn repository_opened(
        &self,
        work_directory: &Path,
        dot_git: &Path,
        git_directory: PathBuf,
        common_directory: PathBuf,
    ) {
        let repository = OpenRepository {
            real_work_directory: real(work_directory),
            real_git_directory: real(&git_directory),
            git_directory,
            common_directory,
        };
        {
            let mut state = self.state.lock();
            state.version += 1;
            state.open.insert(
                (work_directory.to_path_buf(), dot_git.to_path_buf()),
                repository.clone(),
            );
        }
        self.apply(Some((work_directory, &repository)));
    }

    pub fn is_contained(
        &self,
        work_directory: &Path,
        dot_git: &Path,
        git_directory: &Path,
        common_directory: &Path,
    ) -> bool {
        match self.current() {
            Ok(record) => Identities::of(&record).contains(
                work_directory,
                dot_git,
                git_directory,
                common_directory,
            ),
            Err(error) => {
                log::error!("treating repositories as contained: {error:#}");
                true
            }
        }
    }

    /// Approves a repository's paths (`.git`, git directory, common directory). Refused while the
    /// agent could still change them afterwards. The error is shown to the user. Blocks.
    pub async fn approve(&self, paths: &[PathBuf]) -> Result<()> {
        let mut entries = Vec::new();
        for path in paths {
            anyhow::ensure!(
                path.exists(),
                "{} no longer exists. Reopen the project, then approve again.",
                path.display()
            );
            entries.extend(approval(path));
        }
        // Recorded first, so that a command starting from now on can't write to them.
        let before = self.current()?.approved;
        self.change(|record| record.approved.extend(entries.iter().cloned()))?;
        // ponytail: a command recorded just before but not running yet is missed; count the
        // starting ones if that ever matters.
        let settled = match ensure_agent_cannot_change(paths, &Identities::of(&self.current()?)) {
            Ok(()) => self
                .save()
                .await
                .context("Zenith could not save the approval. Restart Zenith, then approve again."),
            refused => refused,
        };
        if settled.is_err() {
            self.change(|record| {
                for (path, _) in &entries {
                    match before.get(path) {
                        Some(identity) => record.approved.insert(path.clone(), *identity),
                        None => record.approved.remove(path),
                    };
                }
            })?;
            // Another command may have saved the approval meanwhile.
            self.save().await.ok();
        }
        self.apply(None);
        settled
    }

    pub async fn drop_approval(&self, paths: &[PathBuf]) -> Result<()> {
        let paths: Vec<_> = paths
            .iter()
            .flat_map(|path| [path.clone(), real(path)])
            .collect();
        self.change(|record| record.approved.retain(|path, _| !paths.contains(path)))?;
        self.apply(None);
        self.save().await
    }

    async fn record(
        &self,
        writable: Vec<PathBuf>,
        protected: Vec<PathBuf>,
    ) -> Result<Vec<PathBuf>> {
        let older = self.current()?;
        let folders: Vec<_> = writable
            .iter()
            .map(|path| real(path))
            .filter_map(|path| Some((entry(&path)?, path)))
            .map(|(identity, path)| (path, identity))
            .collect();
        let is_new = |(path, identity): &(PathBuf, Identity)| {
            older.agent_folders.get(path) != Some(identity)
        };
        let mut approvals = Vec::new();
        if folders.iter().any(is_new) {
            let identities = Identities::of(&older);
            for path in &protected {
                // One approved before is listed again under its present path.
                if path.exists()
                    && (!identities.within(path) || identities.is_approved(&real(path)))
                {
                    approvals.extend(approval(path));
                }
            }
        }
        self.change(|record| {
            record.agent_folders.extend(folders);
            record.approved.extend(approvals);
        })?;
        self.apply(None);
        self.save().await?;
        // One that a link has replaced is left out: the sandbox would protect the whole folder it
        // leads to.
        let approved = self.current()?.approved.into_iter();
        Ok(approved
            .filter(|(path, (_, inode))| {
                !is_symlink(path) && entry(path).is_some_and(|(_, current)| current == *inode)
            })
            .map(|(path, _)| path)
            .collect())
    }

    /// Marks the open repositories that share a folder with `only`, or all of them. A `.git` that
    /// the agent could point at another repository contains its own work folder, not the
    /// repository it points at: else the agent could block the project's own repository.
    fn apply(&self, only: Option<(&Path, &OpenRepository)>) {
        loop {
            let (version, open) = {
                let state = self.state.lock();
                (state.version, state.open.clone())
            };
            let identities = self
                .current()
                .map(|record| Identities::of(&record))
                .inspect_err(|error| log::error!("treating repositories as contained: {error:#}"))
                .ok();
            let mut marks = BTreeMap::new();
            for ((work_directory, dot_git), repository) in &open {
                let shares_folder = only.is_none_or(|(only_work_directory, only)| {
                    work_directory == only_work_directory
                        || repository.git_directory == only.git_directory
                        || repository.real_work_directory == only.real_work_directory
                        || repository.real_git_directory == only.real_git_directory
                });
                if !shares_folder {
                    continue;
                }
                let mut mark = |directory: &Path, contained: &dyn Fn(&Identities) -> bool| {
                    *marks.entry(directory.to_path_buf()).or_insert(false) |=
                        identities.as_ref().is_none_or(contained);
                };
                let OpenRepository {
                    git_directory,
                    common_directory,
                    real_work_directory,
                    real_git_directory,
                } = repository;
                mark(git_directory, &|identities| {
                    identities.exposes(git_directory) || identities.exposes(common_directory)
                });
                mark(work_directory, &|identities| {
                    identities.contains(work_directory, dot_git, git_directory, common_directory)
                });
                // What a link leads to is judged by itself, not by the link.
                let real_repository = |identities: &Identities| {
                    identities.exposes(real_git_directory)
                        || identities.exposes(&real(common_directory))
                };
                mark(real_git_directory, &real_repository);
                mark(real_work_directory, &|identities| {
                    let dot_git = real_work_directory.join(".git");
                    if fs::symlink_metadata(&dot_git).is_ok() {
                        identities.exposes(&dot_git)
                    } else {
                        real_repository(identities)
                    }
                });
            }
            let state = self.state.lock();
            if state.version == version {
                for (directory, contained) in marks {
                    zenith_set_contained(&directory, contained);
                }
                return;
            }
        }
    }

    /// Whether every repository is contained because nobody knows what the agent could write to.
    pub fn is_unreadable(&self) -> bool {
        self.current().is_err()
    }

    fn current(&self) -> Result<Record> {
        Ok(load(&mut self.state.lock().record, &self.store)?.clone())
    }

    fn change(&self, change: impl FnOnce(&mut Record)) -> Result<()> {
        let mut state = self.state.lock();
        let record = load(&mut state.record, &self.store)?;
        change(record);
        *self.saved.lock() = serde_json::to_string(record)?;
        state.version += 1;
        Ok(())
    }

    async fn save(&self) -> Result<()> {
        ensure_saved_to_disk()?;
        let saved = self.saved.clone();
        self.store
            .write(move |connection| {
                // Read on the write thread, so that a later write never holds less.
                let json = saved.lock().clone();
                connection.exec_bound::<(&str, &str)>(
                    "INSERT OR REPLACE INTO kv_store(key, value) VALUES ((?), (?))",
                )?((KEY, &json))
            })
            .await
    }
}

fn ensure_saved_to_disk() -> Result<()> {
    match db::file_db_failure() {
        None => Ok(()),
        Some(db::FileDbFailure::NewerVersion) => {
            anyhow::bail!(
                "A newer version of Zenith changed its database. Open that version, then approve again."
            )
        }
        Some(db::FileDbFailure::Other) => {
            anyhow::bail!("Zenith could not open its database. Restart Zenith, then approve again.")
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn ensure_agent_cannot_change(_: &[PathBuf], _: &Identities) -> Result<()> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn ensure_agent_cannot_change(paths: &[PathBuf], identities: &Identities) -> Result<()> {
    let configs: Vec<_> = paths.iter().map(|path| real(path).join("config")).collect();
    let existing: Vec<_> = paths
        .iter()
        .map(|path| real(path))
        .chain(configs)
        .filter(|path| path.exists())
        .collect();
    let existing: Vec<_> = existing.iter().map(PathBuf::as_path).collect();
    anyhow::ensure!(
        !sandbox::zenith_agent_can_write(&existing)?,
        "An agent command that can change this repository is still running. \
         Stop it, then approve again."
    );
    // The sandbox doesn't protect a link, and git reads a relative target from the folder of a linked
    // `.git`, not from the real one.
    for path in paths {
        anyhow::ensure!(
            !is_symlink(path),
            "{} is a link, so the agent could change what it leads to. Replace it with a copy of \
             what it leads to, then approve again.",
            path.display()
        );
        if let Some(link) = identities.link_the_agent_can_change(path) {
            anyhow::bail!(
                "{} is a link, so the agent could change what it leads to. Open the folder it \
                 leads to, then approve the repository there.",
                link.display()
            );
        }
        if let Some(target) = pointer_target(path)?
            && let Some(link) = identities.link_the_agent_can_change(&target)
        {
            anyhow::bail!(
                "{} leads through {}, a link that the agent could change. Write the real folder \
                 in it instead, restart Zenith, then approve again.",
                path.display(),
                link.display()
            );
        }
    }
    let covered: Vec<_> = paths.iter().map(|path| real(path)).collect();
    // The paths are from when the repository was opened or named to the user. Each has to be where git
    // goes from the first one now: `.git`, the git directory, the common directory.
    let mut used: Vec<_> = covered.first().cloned().into_iter().collect();
    while used.len() < 3
        && let Some(path) = used.last()
        && let Some(target) = pointer_target(path)?
    {
        used.push(real(&target));
    }
    if let Some(unused) = covered.iter().find(|path| !used.contains(path)) {
        anyhow::bail!(
            "This repository no longer uses {}. Restart Zenith, then approve again.",
            unused.display()
        );
    }
    for path in &covered {
        // Where git goes on from here may have changed since the repository was opened.
        if let Some(target) = pointer_target(path)? {
            anyhow::ensure!(
                covered.contains(&real(&target)) || !identities.exposes(&target),
                "{} changed after the project was opened. Restart Zenith, then approve again.",
                path.display()
            );
        }
        if let Some(file) = hard_link_in(path)? {
            anyhow::ensure!(
                !is_symlink(&file),
                "{} is a link, so the agent could change what it leads to. Replace it with a copy \
                 of the file, then approve again.",
                file.display()
            );
            anyhow::bail!(
                "{} is the same file as one in another folder, so the agent could change it after \
                 you approve. Clone the repository again, then approve the new copy.",
                file.display()
            );
        }
    }
    Ok(())
}

/// Where a `.git` file, or a git directory with a `commondir`, sends git. Read exactly as git does:
/// any difference would let the agent send git elsewhere.
#[cfg(target_os = "macos")]
fn pointer_target(path: &Path) -> Result<Option<PathBuf>> {
    use std::os::unix::ffi::OsStrExt as _;
    let is_file = path.is_file();
    let (pointer, base) = if is_file {
        (path.to_path_buf(), path.parent().unwrap_or(path))
    } else {
        (path.join("commondir"), path)
    };
    let content = match fs::read(&pointer) {
        Err(error) if !is_file && error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        content => {
            content.with_context(|| format!("Zenith could not read {}", pointer.display()))?
        }
    };
    let mut target = content.as_slice();
    if is_file {
        target = target
            .strip_prefix(b"gitdir: ")
            .with_context(|| format!("{} is not a Git file.", pointer.display()))?;
    }
    while let [rest @ .., b'\n' | b'\r'] = target {
        target = rest;
    }
    Ok(Some(base.join(std::ffi::OsStr::from_bytes(target))))
}

/// A file in a git directory that has a second name, which protecting the directory doesn't cover.
/// Objects don't count: git checks their content, and local clones link them.
#[cfg(target_os = "macos")]
fn hard_link_in(path: &Path) -> Result<Option<PathBuf>> {
    use std::os::unix::fs::MetadataExt as _;
    let mut pending = vec![path.to_path_buf()];
    while let Some(path) = pending.pop() {
        let metadata =
            fs::symlink_metadata(&path).with_context(|| format!("reading {}", path.display()))?;
        if metadata.is_dir() {
            for entry in
                fs::read_dir(&path).with_context(|| format!("reading {}", path.display()))?
            {
                let entry = entry?;
                if entry.file_name() != "objects" {
                    pending.push(entry.path());
                }
            }
        } else if metadata.nlink() > 1 || metadata.is_symlink() {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn load<'a>(record: &'a mut Option<Record>, store: &KeyValueStore) -> Result<&'a mut Record> {
    let loaded = match record.take() {
        Some(loaded) => loaded,
        None => match store.read_kvp(KEY)? {
            Some(json) => serde_json::from_str(&json).context("reading the agent folder list")?,
            None => {
                // An empty stand-in database doesn't mean that the agent was never used.
                ensure_saved_to_disk()?;
                Record::default()
            }
        },
    };
    Ok(record.insert(loaded))
}

fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink())
}

/// What an approval of `path` covers: what is there now, never a link that leads there.
fn approval(path: &Path) -> Option<(PathBuf, Identity)> {
    let path = real(path);
    let identity = entry(&path)?;
    Some((path, identity))
}

/// Device and inode, which stay the same however a path is spelled: letter case, symlinks.
type Identity = (u64, u64);

/// The identity of what is at `path` itself, link or not.
fn entry(path: &Path) -> Option<Identity> {
    identity(fs::symlink_metadata(path))
}

#[cfg(unix)]
fn identity(metadata: std::io::Result<fs::Metadata>) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt as _;
    metadata
        .ok()
        .map(|metadata| (metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn identity(_: std::io::Result<fs::Metadata>) -> Option<Identity> {
    None
}

/// The record as it is on disk right now.
struct Identities {
    agent_folders: HashSet<Identity>,
    approved: HashSet<Identity>,
    /// A device number can change when a volume is mounted again, so the same file at the same
    /// path counts too.
    approved_paths: BTreeMap<PathBuf, Identity>,
}

impl Identities {
    fn of(record: &Record) -> Self {
        Self {
            // A recorded path is a real one: a link there now was put in its place.
            agent_folders: record
                .agent_folders
                .iter()
                .flat_map(|(path, recorded)| {
                    let present = Some(path).filter(|path| !is_symlink(path));
                    [Some(*recorded), present.and_then(|path| entry(path))]
                })
                .flatten()
                .collect(),
            approved: record.approved.values().copied().collect(),
            approved_paths: record.approved.clone(),
        }
    }

    /// Whether `path`, as spelled or as resolved, is in an agent folder. Unresolvable counts.
    fn within(&self, path: &Path) -> bool {
        if self.agent_folders.is_empty() {
            return false;
        }
        let Ok(resolved) = fs::canonicalize(path) else {
            return true;
        };
        path.ancestors()
            .chain(resolved.ancestors())
            .filter(|ancestor| !ancestor.as_os_str().is_empty())
            .any(|ancestor| {
                identity(fs::metadata(ancestor))
                    .is_none_or(|identity| self.agent_folders.contains(&identity))
            })
    }

    fn is_approved(&self, path: &Path) -> bool {
        entry(path).is_some_and(|identity| {
            self.approved.contains(&identity)
                || self
                    .approved_paths
                    .get(path)
                    .is_some_and(|(_, inode)| *inode == identity.1)
        })
    }

    /// The sandbox does not protect a link, and a command that replaces one does not have the
    /// repository marked again.
    fn link_the_agent_can_change(&self, path: &Path) -> Option<PathBuf> {
        let (_, links) = follow_links(path);
        links
            .into_iter()
            .find(|link| link.parent().is_none_or(|parent| self.within(parent)))
    }

    /// Whether the agent could have made what git would read at `path`.
    fn exposes(&self, path: &Path) -> bool {
        if self.agent_folders.is_empty() {
            return false;
        }
        let Ok(resolved) = fs::canonicalize(path) else {
            return true;
        };
        let repointable = self.link_the_agent_can_change(path).is_some();
        // An approved folder named `.git` covers what is below it.
        let is_git = |path: &Path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(".git"))
        };
        let covered = self.is_approved(&resolved)
            || resolved
                .ancestors()
                .any(|ancestor| is_git(ancestor) && self.is_approved(ancestor));
        repointable || (self.within(&resolved) && !covered)
    }

    fn contains(
        &self,
        work_directory: &Path,
        dot_git: &Path,
        git_directory: &Path,
        common_directory: &Path,
    ) -> bool {
        // A bare repository has no `.git` in its work folder.
        let work_dot_git = work_directory.join(".git");
        let work_dot_git = fs::symlink_metadata(&work_dot_git)
            .is_ok()
            .then_some(work_dot_git.as_path());
        [dot_git, git_directory, common_directory]
            .into_iter()
            .chain(work_dot_git)
            .any(|path| self.exposes(path))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use tempfile::TempDir;

    struct Fixture {
        _root: TempDir,
        root: PathBuf,
        project: PathBuf,
        containment: Containment,
    }

    impl Fixture {
        fn new(cx: &mut TestAppContext) -> Self {
            cx.executor().allow_parking();
            let temp = TempDir::new().unwrap();
            let root = temp.path().canonicalize().unwrap();
            let project = root.join("project");
            fs::create_dir_all(project.join(".git")).unwrap();
            let containment = cx.update(|cx| {
                cx.set_global(AppDatabase::test_new());
                handle(cx).unwrap()
            });
            Self {
                _root: temp,
                root,
                project,
                containment,
            }
        }

        async fn command(&self, protected: &[&Path]) -> Vec<PathBuf> {
            let protected = protected.iter().map(|path| path.to_path_buf()).collect();
            self.containment
                .record(vec![self.project.clone()], protected)
                .await
                .unwrap()
        }

        /// A repository whose `.git` is a plain folder.
        fn contained(&self, work_directory: &Path) -> bool {
            let dot_git = work_directory.join(".git");
            self.containment
                .is_contained(work_directory, &dot_git, &dot_git, &dot_git)
        }

        fn repository(&self, path: &str) -> PathBuf {
            let work_directory = self.root.join(path);
            fs::create_dir_all(work_directory.join(".git")).unwrap();
            work_directory
        }
    }

    #[gpui::test]
    async fn what_existed_is_approved_and_what_appears_is_not(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        let project = fixture.project.clone();
        let existing = fixture.repository("project/existing");
        let elsewhere = fixture.repository("elsewhere");
        assert!(!fixture.contained(&existing), "the agent was never used");

        fixture
            .command(&[&project.join(".git"), &existing.join(".git")])
            .await;
        let planted = fixture.repository("project/planted");
        // A later command listing it must not approve it, even with a new writable folder.
        fixture
            .containment
            .record(vec![fixture.repository("temp")], vec![planted.join(".git")])
            .await
            .unwrap();

        assert!(!fixture.contained(&project));
        assert!(!fixture.contained(&existing));
        assert!(!fixture.contained(&elsewhere));
        assert!(fixture.contained(&planted));
        assert!(fixture.contained(&project.join("missing")), "unresolvable");
        // Below an approved `.git`, such as a submodule's git directory.
        let module = project.join(".git/modules/x");
        fs::create_dir_all(&module).unwrap();
        assert!(!fixture.containment.is_contained(
            &project,
            &project.join(".git"),
            &module,
            &module
        ));
    }

    #[gpui::test]
    async fn an_approved_path_not_named_git_covers_only_itself(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        let bare = fixture.project.join("bare");
        fs::create_dir_all(bare.join("inner")).unwrap();
        fixture.command(&[&bare]).await;

        let is_contained = |path: &Path| {
            fixture
                .containment
                .is_contained(&fixture.project.join("x"), path, path, path)
        };
        assert!(!is_contained(&bare));
        assert!(is_contained(&bare.join("inner")));
    }

    #[gpui::test]
    async fn symlinks_and_letter_case_do_not_hide_a_repository(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        let project = fixture.project.clone();
        let outside = fixture.repository("outside");
        fixture.command(&[&project.join(".git")]).await;

        let planted = fixture.repository("project/planted");
        let link = fixture.root.join("link");
        std::os::unix::fs::symlink(&planted, &link).unwrap();
        assert!(fixture.contained(&link), "a way in from outside");

        // A link the agent can point elsewhere, at something approved or outside.
        for (name, target) in [("to_approved", &project), ("to_outside", &outside)] {
            let inner = project.join(name);
            std::os::unix::fs::symlink(target, &inner).unwrap();
            assert!(fixture.contained(&inner), "{name}");
        }

        let file = project.join("file");
        fs::create_dir_all(&file).unwrap();
        std::os::unix::fs::symlink("../.git", file.join(".git")).unwrap();
        assert!(
            fixture.contained(&file),
            "`.git` is a link to the approved one"
        );

        let shouted = fixture.root.join("PROJECT/planted");
        if shouted.exists() {
            assert!(fixture.contained(&shouted));
            assert!(!fixture.contained(&fixture.root.join("Project")));
        }
    }

    #[gpui::test]
    async fn approval_ends_when_the_path_goes(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        let nested = fixture.repository("project/nested");
        let dot_git = nested.join(".git");
        fixture.command(&[&dot_git]).await;
        assert!(!fixture.contained(&nested));

        fs::remove_dir_all(&dot_git).unwrap();
        let protected = fixture.command(&[]).await;
        assert!(!protected.contains(&dot_git), "nothing to protect");
        fs::create_dir_all(&dot_git).unwrap();
        assert!(fixture.contained(&nested));
    }

    #[gpui::test]
    async fn approve_and_drop_survive_a_restart(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let planted = fixture.repository("project/planted");
        let dot_git = [planted.join(".git")];
        let restart = |cx: &mut TestAppContext| {
            cx.update(|cx| {
                cx.set_global(OpenState::default());
                handle(cx).unwrap()
            })
        };
        let contained = |containment: &Containment| {
            containment.is_contained(&planted, &dot_git[0], &dot_git[0], &dot_git[0])
        };

        assert!(contained(&restart(cx)));
        fixture.containment.approve(&dot_git).await.unwrap();
        assert!(!contained(&fixture.containment));
        assert!(!contained(&restart(cx)));
        fixture.containment.drop_approval(&dot_git).await.unwrap();
        assert!(contained(&restart(cx)));
    }

    #[gpui::test]
    async fn no_approval_while_the_agent_could_change_it_afterwards(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let planted = fixture.repository("project/planted");
        let dot_git = [planted.join(".git")];
        fs::create_dir_all(dot_git[0].join("objects")).unwrap();
        fs::write(dot_git[0].join("config"), "").unwrap();

        // Through a second name, the agent could still write to the approved file.
        let object = dot_git[0].join("objects/one");
        fs::write(&object, "").unwrap();
        fs::hard_link(&object, fixture.project.join("object")).unwrap();
        let alias = fixture.project.join("alias");
        fs::hard_link(dot_git[0].join("config"), &alias).unwrap();
        let error = fixture.containment.approve(&dot_git).await.unwrap_err();
        assert!(
            error.to_string().contains("is the same file as one"),
            "{error}"
        );
        assert!(fixture.contained(&planted));
        assert!(!fixture.command(&[]).await.contains(&dot_git[0]));

        fs::remove_file(alias).unwrap();
        fixture.containment.approve(&dot_git).await.unwrap();
        assert!(!fixture.contained(&planted));
    }

    #[gpui::test]
    async fn a_dot_git_pointing_at_the_project_contains_its_own_folder_only(
        cx: &mut TestAppContext,
    ) {
        let fixture = Fixture::new(cx);
        let shared = fixture.project.join(".git");
        fixture.command(&[&shared]).await;
        let added = fixture.repository("project/added");
        for work_directory in [&added, &fixture.project] {
            fixture.containment.repository_opened(
                work_directory,
                &work_directory.join(".git"),
                shared.clone(),
                shared.clone(),
            );
        }

        for (directory, can_write) in [(&added, false), (&fixture.project, true)] {
            let executor = cx.executor();
            let args = ["init", "elsewhere"];
            let output = git::repository::untrusted_git_command(
                Path::new("git"),
                directory,
                executor,
                &args,
            )
            .output()
            .await
            .unwrap();
            assert_eq!(
                output.status.success(),
                can_write,
                "{directory:?}: {output:?}"
            );
        }
    }

    #[gpui::test]
    async fn no_approval_when_git_would_read_something_else(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let planted = fixture.repository("project/planted");
        let dot_git = [planted.join(".git")];
        let other = fixture.project.join("other");
        fs::create_dir(&other).unwrap();

        let hooks = dot_git[0].join("hooks");
        std::os::unix::fs::symlink(&other, &hooks).unwrap();
        assert!(fixture.containment.approve(&dot_git).await.is_err());
        fs::remove_file(&hooks).unwrap();

        let common = dot_git[0].join("commondir");
        fs::write(&common, "../../other\n").unwrap();
        assert!(fixture.containment.approve(&dot_git).await.is_err());
        fs::remove_file(&common).unwrap();

        let pointer = fixture.project.join("pointer");
        fs::write(&pointer, "gitdir: other\n").unwrap();
        assert!(
            fixture
                .containment
                .approve(std::slice::from_ref(&pointer))
                .await
                .is_err()
        );
        for content in [
            &b"gitdir:  other\n"[..],
            b"gitdir: other\0\xff\n",
            b"other\n",
            b"gitdir: other \n",
        ] {
            fs::write(&pointer, content).unwrap();
            let paths = [pointer.clone(), other.clone()];
            assert!(
                fixture.containment.approve(&paths).await.is_err(),
                "{content:?}"
            );
        }
        fs::write(&pointer, "gitdir: other\n").unwrap();
        fixture
            .containment
            .approve(&[pointer, other])
            .await
            .unwrap();
        fixture.containment.approve(&dot_git).await.unwrap();
        assert!(!fixture.contained(&planted));
    }

    #[gpui::test]
    async fn a_linked_git_file_or_folder_is_not_approved(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let planted = fixture.project.join("planted");
        // What git uses, and what the target would be from the real place of the file.
        for repository in ["evil", "sub/evil"] {
            fs::create_dir_all(planted.join(repository)).unwrap();
        }
        fs::write(planted.join("sub/pointer"), "gitdir: evil\n").unwrap();
        let dot_git = planted.join(".git");
        for (target, git_directory) in [("sub/pointer", "sub/evil"), ("evil", ".git")] {
            std::os::unix::fs::symlink(target, &dot_git).unwrap();
            let paths = [dot_git.clone(), planted.join(git_directory)];
            assert!(
                fixture.containment.approve(&paths).await.is_err(),
                "{target}"
            );
            assert!(fixture.contained(&planted), "{target}");
            fs::remove_file(&dot_git).unwrap();
        }
    }

    #[gpui::test]
    async fn a_git_directory_that_is_no_longer_used_is_not_approved(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let evil = fixture.repository("project/evil");
        let git_directory = evil.join(".git");
        let named = fixture.project.join("named");
        fs::create_dir(&named).unwrap();
        let dot_git = named.join(".git");
        fs::write(&dot_git, "gitdir: ../evil/.git\n").unwrap();
        let paths = [dot_git.clone(), git_directory.clone(), git_directory];

        // What the user looks at before the click is another, harmless repository.
        fs::remove_file(&dot_git).unwrap();
        fs::create_dir(&dot_git).unwrap();
        assert!(fixture.containment.approve(&paths).await.is_err());
        assert!(fixture.contained(&evil));

        fs::remove_dir(&dot_git).unwrap();
        fs::write(&dot_git, "gitdir: ../evil/.git\n").unwrap();
        fixture.containment.approve(&paths).await.unwrap();
    }

    #[gpui::test]
    async fn a_linked_worktree_can_be_approved(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let common = fixture.repository("project/main").join(".git");
        let git_directory = common.join("worktrees/tree");
        fs::create_dir_all(&git_directory).unwrap();
        fs::write(git_directory.join("commondir"), "../..\n").unwrap();
        let tree = fixture.project.join("tree");
        fs::create_dir(&tree).unwrap();
        let dot_git = tree.join(".git");
        fs::write(&dot_git, format!("gitdir: {}\n", git_directory.display())).unwrap();
        let paths = [dot_git, git_directory, common];
        fixture.containment.approve(&paths).await.unwrap();
    }

    #[gpui::test]
    async fn a_repository_behind_a_link_the_agent_can_change_is_not_approved(
        cx: &mut TestAppContext,
    ) {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let planted = fixture.repository("project/planted");
        let inside = fixture.project.join("link");
        symlink(&planted, &inside).unwrap();
        let outside = fixture.root.join("link");
        symlink(&planted, &outside).unwrap();

        let approve = |work_directory: &Path| {
            let paths = [work_directory.join(".git")];
            let containment = &fixture.containment;
            async move { containment.approve(&paths).await }
        };
        assert!(approve(&inside).await.is_err());
        approve(&outside).await.unwrap();
    }

    /// Opens a repository the way the project does: paths as spelled, links kept.
    fn open(fixture: &Fixture, work_directory: &Path, git_directory: PathBuf) {
        fixture.containment.repository_opened(
            work_directory,
            &work_directory.join(".git"),
            git_directory.clone(),
            git_directory,
        );
    }

    fn marked(work_directory: &Path) -> bool {
        git::zenith_containment::is_contained(&work_directory.join(".git"), work_directory)
    }

    #[gpui::test]
    async fn links_cannot_make_the_projects_own_repository_read_only(cx: &mut TestAppContext) {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new(cx);
        let project = fixture.project.clone();
        let outside = fixture.repository("outside");
        fixture.command(&[&project.join(".git")]).await;

        let evil = project.join("evil");
        fs::create_dir(&evil).unwrap();
        symlink("../.git", evil.join(".git")).unwrap();
        let evil_outside = project.join("evil_outside");
        fs::create_dir(&evil_outside).unwrap();
        symlink(outside.join(".git"), evil_outside.join(".git")).unwrap();
        let link = project.join("link");
        symlink(&project, &link).unwrap();
        let pointer = project.join("pointer");
        fs::create_dir(&pointer).unwrap();
        fs::write(pointer.join(".git"), "gitdir: ../link/.git").unwrap();

        for repository in [&project, &outside] {
            open(&fixture, repository, repository.join(".git"));
        }
        for repository in [&evil, &evil_outside, &link] {
            open(&fixture, repository, repository.join(".git"));
            assert!(marked(repository), "{repository:?}");
        }
        open(&fixture, &pointer, link.join(".git"));
        assert!(marked(&pointer));
        assert!(!marked(&project));
        assert!(!marked(&outside));

        // Another spelling of a planted one is still found.
        let planted = fixture.repository("project/planted");
        let alias = fixture.root.join("alias");
        symlink(&planted, &alias).unwrap();
        open(&fixture, &alias, alias.join(".git"));
        assert!(marked(&planted));
        let evil_again = project.join("evil_again");
        fs::create_dir(&evil_again).unwrap();
        symlink("../.git", evil_again.join(".git")).unwrap();
        let alias = fixture.root.join("alias_of_evil");
        symlink(&evil_again, &alias).unwrap();
        open(&fixture, &alias, alias.join(".git"));
        let git_directory = project.join(".git");
        assert!(git::zenith_containment::is_contained(
            &git_directory,
            &evil_again
        ));
        assert!(!marked(&project));
    }

    #[gpui::test]
    async fn a_renamed_project_keeps_what_it_had(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[&fixture.project.join(".git")]).await;
        fixture.repository("project/planted");
        let renamed = fixture.root.join("renamed");
        fs::rename(&fixture.project, &renamed).unwrap();

        assert!(!fixture.contained(&renamed));
        assert!(fixture.contained(&renamed.join("planted")));
        // The next command there must not be able to write the approved one either.
        let approved = fixture
            .containment
            .record(vec![renamed.clone()], vec![renamed.join(".git")])
            .await
            .unwrap();
        assert!(approved.contains(&renamed.join(".git")));
    }

    #[gpui::test]
    async fn a_link_that_was_there_first_is_read_only_before_it_can_be_replaced(
        cx: &mut TestAppContext,
    ) {
        let fixture = Fixture::new(cx);
        let linked = fixture.project.join("linked");
        fs::create_dir(&linked).unwrap();
        let dot_git = linked.join(".git");
        std::os::unix::fs::symlink("../.git", &dot_git).unwrap();
        for work_directory in [&linked, &fixture.project] {
            open(&fixture, work_directory, work_directory.join(".git"));
            assert!(!marked(work_directory), "the agent was never used");
        }
        let protected = fixture
            .command(&[&fixture.project.join(".git"), &dot_git])
            .await;
        assert!(!protected.contains(&dot_git), "links are not protected");
        assert!(marked(&linked), "nothing marks it again after the command");
        assert!(!marked(&fixture.project));

        fs::remove_file(&dot_git).unwrap();
        fs::create_dir(&dot_git).unwrap();
        assert!(fixture.contained(&linked));
    }

    #[gpui::test]
    async fn a_link_that_leads_elsewhere_later_approves_nothing(cx: &mut TestAppContext) {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new(cx);
        fixture.repository("project/release");
        let evil = fixture.repository("project/evil");
        let current = fixture.project.join("current");
        symlink("release", &current).unwrap();
        let linked = fixture.project.join("linked");
        fs::create_dir(&linked).unwrap();
        let dot_git = linked.join(".git");
        symlink("../current/.git", &dot_git).unwrap();
        fixture.command(&[&dot_git]).await;
        assert!(!fixture.contained(&fixture.project.join("release")));
        assert!(fixture.contained(&evil), "nothing listed it");

        fs::remove_file(&current).unwrap();
        symlink("evil", &current).unwrap();
        let another = fixture.root.join("another");
        fs::create_dir(&another).unwrap();
        fixture
            .containment
            .record(vec![another], vec![dot_git, current.join(".git")])
            .await
            .unwrap();
        assert!(fixture.contained(&evil));
    }

    #[gpui::test]
    async fn a_pointer_through_a_link_is_not_approved(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[&fixture.project.join(".git")]).await;
        let outside = fixture.repository("outside").join(".git");
        std::os::unix::fs::symlink("../outside", fixture.project.join("link")).unwrap();
        let pointer = fixture.project.join("pointer");
        fs::create_dir(&pointer).unwrap();
        fs::write(pointer.join(".git"), "gitdir: ../link/.git").unwrap();

        let paths = [pointer.join(".git"), outside];
        let error = fixture
            .containment
            .approve(&paths)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("project/pointer/.git leads through"),
            "{error}"
        );
        assert!(error.contains("project/link, a link"), "{error}");

        // The agent can't change this one.
        let alias = fixture.root.join("alias");
        std::os::unix::fs::symlink("outside/.git", &alias).unwrap();
        fs::write(&paths[0], format!("gitdir: {}", alias.display())).unwrap();
        fixture.containment.approve(&paths).await.unwrap();
        assert!(
            !fixture
                .containment
                .is_contained(&pointer, &paths[0], &alias, &alias)
        );
    }

    #[gpui::test]
    async fn a_link_behind_a_link_counts(cx: &mut TestAppContext) {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new(cx);
        let outside = fixture.repository("outside");
        symlink(&outside, fixture.project.join("current")).unwrap();
        // Neither end is in an agent folder, but the agent decides where it leads.
        let site = fixture.root.join("site");
        symlink("project/current", &site).unwrap();
        let direct = fixture.root.join("direct");
        symlink("outside", &direct).unwrap();
        for repository in [&site, &direct, &outside] {
            open(&fixture, repository, repository.join(".git"));
        }
        fixture.command(&[&site.join(".git")]).await;

        assert!(marked(&site));
        assert!(!marked(&direct));
        assert!(!marked(&outside));
        let refused = fixture.containment.approve(&[site.join(".git")]).await;
        assert!(refused.is_err());
    }

    #[gpui::test]
    async fn a_link_in_place_of_an_agent_folder_adds_nothing(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        let outside = fixture.repository("home/outside");
        fixture.command(&[&fixture.project.join(".git")]).await;
        fs::rename(&fixture.project, fixture.root.join("moved")).unwrap();
        std::os::unix::fs::symlink(fixture.root.join("home"), &fixture.project).unwrap();
        assert!(!fixture.contained(&outside));
    }

    #[gpui::test]
    async fn a_repository_the_app_makes_is_approved(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[&fixture.project.join(".git")]).await;
        let containment = || Some(fixture.containment.clone());
        let created = fixture.project.join("created");
        approve_created(containment(), &created, async {
            fixture.repository("project/created");
            Ok(())
        })
        .await
        .unwrap();
        assert!(!fixture.contained(&created));

        // A linked worktree: its `.git` is a file that leads into the project's own `.git`.
        let linked = fixture.project.join("linked");
        let git_directory = fixture.project.join(".git/worktrees/linked");
        approve_created(containment(), &linked, async {
            fs::create_dir_all(&git_directory)?;
            fs::write(git_directory.join("commondir"), "../..\n")?;
            fs::create_dir(&linked)?;
            let pointer = format!("gitdir: {}\n", git_directory.display());
            Ok(fs::write(linked.join(".git"), pointer)?)
        })
        .await
        .unwrap();
        assert!(!fixture.contained(&linked));

        let planted = fixture.repository("project/planted");
        approve_created(containment(), &planted, async { Ok(()) })
            .await
            .unwrap();
        assert!(fixture.contained(&planted), "it was there before");
    }

    #[gpui::test]
    async fn programs_are_not_looked_up_where_the_agent_can_write(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        let folder = |path: &str| {
            let folder = fixture.root.join(path);
            fs::create_dir_all(&folder).unwrap();
            folder.to_str().unwrap().to_string()
        };
        let own = folder("own");
        let tools = folder("project/tools");
        let link = fixture.root.join("link");
        std::os::unix::fs::symlink(&tools, &link).unwrap();
        let search_path = format!("{tools}:relative:{}:{own}", link.display());
        let safe = |work_directory: &Path, home: &Path| {
            safe_search_path(&fixture.containment, &search_path, work_directory, home).unwrap()
        };
        let nested = fixture.repository("project/nested");
        let home = fixture.root.join("home");

        assert_eq!(safe(&fixture.project, &home), own);
        assert_ne!(safe(&nested, &home), own, "no agent yet, so the user's own");
        assert_ne!(
            safe(&fixture.project, &fixture.project),
            own,
            "the home folder"
        );
        fixture.command(&[]).await;
        assert_eq!(safe(&nested, &home), own);
        assert_eq!(safe(&fixture.project, &fixture.project), own);

        let missing = fixture.project.join("vendor/bin");
        let search_path = format!("{}:{own}", missing.display());
        let safe = safe_search_path(&fixture.containment, &search_path, &nested, &home);
        assert_eq!(safe.unwrap(), own, "the agent could make it");
        let safe = safe_search_path(&fixture.containment, &tools, &nested, &home);
        assert_eq!(safe.unwrap(), "/usr/bin:/bin");
        // Opened through a link, with the real folder in `PATH`.
        let elsewhere = folder("elsewhere/tools");
        let link = fixture.root.join("elsewhere-link");
        std::os::unix::fs::symlink(fixture.root.join("elsewhere"), &link).unwrap();
        let search_path = format!("{elsewhere}:{own}");
        let safe = safe_search_path(&fixture.containment, &search_path, &link, &home);
        assert_eq!(safe.unwrap(), own);
    }

    #[gpui::test]
    async fn an_approval_that_was_not_saved_does_not_count(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture.command(&[]).await;
        let planted = fixture.repository("project/planted");
        open(&fixture, &planted, planted.join(".git"));
        fixture
            .containment
            .store
            .write(|connection| connection.exec("DROP TABLE kv_store")?())
            .await
            .unwrap();
        assert!(
            fixture
                .containment
                .approve(&[planted.join(".git")])
                .await
                .is_err()
        );
        assert!(fixture.contained(&planted));
        assert!(marked(&planted));
    }

    #[gpui::test]
    async fn an_unreadable_record_contains_and_refuses(cx: &mut TestAppContext) {
        let fixture = Fixture::new(cx);
        fixture
            .containment
            .store
            .write_kvp(KEY.into(), "not json".into())
            .await
            .unwrap();

        assert!(fixture.contained(&fixture.project));
        let recorded = fixture
            .containment
            .record(vec![fixture.project.clone()], Vec::new())
            .await;
        assert!(recorded.is_err());
    }
}
