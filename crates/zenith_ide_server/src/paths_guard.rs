//! Path guard for tools that touch files. Every path an agent names is resolved to a project path
//! and then checked against the real file system, so a symlink inside the project cannot reach a
//! file outside it or a private file (`private_files`, e.g. `.env`). Fails closed. The one wider
//! route is [`check_selected`], for the file the user is selecting in: it may be a scratch, which
//! lies outside the project, but must not be private.

use gpui::{App, AsyncApp, Entity};
use project::{LocalWorktree, Project, ProjectPath, Worktree, WorktreeSettings};
use settings::Settings;
use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};
use util::{paths::PathStyle, rel_path::RelPath};

use crate::ScratchFolder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    ParentDir,
    OutsideProject,
    Private,
}

impl PathError {
    pub fn message(&self) -> &'static str {
        match self {
            PathError::ParentDir => "path must not contain ..",
            PathError::OutsideProject => "path is outside the project",
            PathError::Private => "path is private",
        }
    }
}

/// A single-file worktree has an empty relative path, which no private glob matches, and a path
/// relative to a folder outside the project hides the folders above it. So the whole absolute path
/// (minus the leading `/`) is checked instead: `is_path_private` tests every ancestor, so a
/// private-named parent directory counts too. A path that cannot be built fails closed.
fn root_name_private(root: &Path, is_private: impl Fn(&RelPath) -> bool) -> bool {
    root.strip_prefix("/")
        .ok()
        .and_then(|rest| rest.to_str())
        .filter(|rest| !rest.is_empty())
        .and_then(|rest| RelPath::from_unix_str(rest).ok())
        .is_none_or(is_private)
}

/// Private for every tool: a `private_files` match, or a path the project scan excludes (`.git`, whose
/// `config` can hold a token in a remote URL). `file_scan_exclusions` is a `SplicingVec`, so a project
/// list without `"..."` replaces the inherited one: the global list is tested too, and a missing one
/// fails closed.
fn is_private(local: &LocalWorktree, path: &RelPath, cx: &App) -> bool {
    local.is_path_private(path)
        || local.settings().is_path_excluded(path)
        || WorktreeSettings::try_get(cx).is_none_or(|global| global.is_path_excluded(path))
}

/// The worktree must be a visible local one and the link path itself must not be private.
fn check_link(
    project: &Project,
    path: &ProjectPath,
    cx: &App,
) -> Result<(Entity<Worktree>, PathBuf, bool), PathError> {
    let worktree = project
        .worktree_for_id(path.worktree_id, cx)
        .ok_or(PathError::OutsideProject)?;
    let (abs, private, single_file) = {
        let tree = worktree.read(cx);
        let local = tree.as_local().filter(|_| tree.is_visible());
        let local = local.ok_or(PathError::OutsideProject)?;
        (
            tree.abs_path().join(path.path.as_std_path()),
            is_private(local, &path.path, cx)
                || (path.path.is_empty()
                    && tree.is_single_file()
                    && root_name_private(&tree.abs_path(), |name| is_private(local, name, cx))),
            tree.is_single_file(),
        )
    };
    if private {
        return Err(PathError::Private);
    }
    Ok((worktree, abs, single_file))
}

/// Checks `path` and returns its canonical absolute path (symlinks resolved).
pub async fn check(
    project: Entity<Project>,
    path: ProjectPath,
    cx: &mut AsyncApp,
) -> Result<PathBuf, PathError> {
    check_canonical(project, path, cx)
        .await
        .map(|(canonical, _)| canonical)
}

/// [`check`], also returning the canonical path relative to its worktree root.
async fn check_canonical(
    project: Entity<Project>,
    path: ProjectPath,
    cx: &mut AsyncApp,
) -> Result<(PathBuf, Arc<RelPath>), PathError> {
    let (worktree, link, single_file, root, fs) = cx.update(|cx| {
        let project = project.read(cx);
        let (worktree, link, single_file) = check_link(project, &path, cx)?;
        let root = worktree.read(cx).abs_path();
        Ok((worktree, link, single_file, root, project.fs().clone()))
    })?;
    let canonical = fs
        .canonicalize(&link)
        .await
        .map_err(|_| PathError::OutsideProject)?;
    let canonical_root = fs
        .canonicalize(&root)
        .await
        .map_err(|_| PathError::OutsideProject)?;
    let relative = canonical
        .strip_prefix(&canonical_root)
        .map_err(|_| PathError::OutsideProject)?;
    let relative =
        RelPath::new(relative, PathStyle::local()).map_err(|_| PathError::OutsideProject)?;
    let private = cx.update(|cx| {
        worktree.read(cx).as_local().is_none_or(|local| {
            is_private(local, &relative, cx)
                || (relative.is_empty()
                    && single_file
                    && root_name_private(&canonical_root, |name| is_private(local, name, cx)))
        })
    });
    if private {
        return Err(PathError::Private);
    }
    let relative = relative.into_arc();
    Ok((canonical, relative))
}

/// Whether a scratch is private, judged by its whole absolute path.
fn outside_private(worktree: &Entity<Worktree>, path: &Path, cx: &App) -> bool {
    worktree.read(cx).as_local().is_none_or(|local| {
        root_name_private(path, |name| {
            // A glob that starts at a folder (`secret/**`) matches from that folder down, so
            // every tail of the path is tested.
            (1..=name.len()).any(|count| {
                name.last_n_components(count)
                    .is_none_or(|tail| is_private(local, tail, cx))
            })
        })
    })
}

/// Whether `folder` is too wide to be the scratches folder: `/`, the home folder, Zenith's data
/// folder, or a folder above one of them, compared name by name. A `..` is refused too, as it
/// can climb to any of those. The same rule as in
/// `zenith_scratches`; neither crate may depend on the other.
fn too_wide(folder: &Path, home: &Path, data: &Path) -> bool {
    // macOS shows the data volume a second time here, and resolving a path does not fold that.
    const DATA_VOLUME: &str = "/System/Volumes/Data";
    if folder.components().any(|part| part == Component::ParentDir)
        || Path::new(DATA_VOLUME).starts_with(folder)
        // Also taken in front of a path on macOS, and resolving does not drop them.
        || ["/.nofollow", "/.resolve", "/.vol"]
            .iter()
            .any(|prefix| folder.starts_with(prefix))
    {
        return true;
    }
    let folder = folder
        .strip_prefix(DATA_VOLUME)
        .map_or_else(|_| folder.to_path_buf(), |rest| Path::new("/").join(rest));
    home.starts_with(&folder) || data.starts_with(&folder)
}

/// The guard for the selection route only (`selection.rs`): the file in the editor the user is
/// selecting in, never a path an agent named. A file in a visible worktree goes through [`check`].
/// A file in an invisible local one passes only if it is a scratch: the link and what it resolves
/// to both lie in the scratches folder. Any other is outside the project, as is every one while
/// that folder is missing or [`too_wide`], or the home or data folder cannot be resolved. A
/// scratch must still not be private, as linked or as resolved.
pub(crate) async fn check_selected(
    project: Entity<Project>,
    path: ProjectPath,
    cx: &mut AsyncApp,
) -> Result<(), PathError> {
    let outside = cx.update(|cx| {
        let project = project.read(cx);
        let worktree = project.worktree_for_id(path.worktree_id, cx)?;
        let tree = worktree.read(cx);
        if tree.is_visible() || tree.as_local().is_none() {
            return None;
        }
        let root = tree.abs_path();
        // Joining an empty path would add a trailing `/` to a single file's name.
        let link = if path.path.is_empty() {
            root.to_path_buf()
        } else {
            root.join(path.path.as_std_path())
        };
        let folders: Vec<_> = project
            .visible_worktrees(cx)
            .map(|folder| {
                let root = folder.read(cx).abs_path();
                (folder, root)
            })
            .collect();
        let scratches = ScratchFolder::get_global(cx).path.clone();
        Some((
            worktree.clone(),
            link,
            folders,
            scratches,
            project.fs().clone(),
        ))
    });
    let Some((worktree, link, folders, scratches, fs)) = outside else {
        return check(project, path, cx).await.map(drop);
    };
    let folder = fs
        .canonicalize(&scratches)
        .await
        .map_err(|_| PathError::OutsideProject)?;
    let home = fs
        .canonicalize(paths::home_dir())
        .await
        .map_err(|_| PathError::OutsideProject)?;
    let data = fs
        .canonicalize(paths::data_dir())
        .await
        .map_err(|_| PathError::OutsideProject)?;
    // As set and as resolved: a link may spell a narrow folder for a wide one, or the reverse.
    if too_wide(&scratches, paths::home_dir(), paths::data_dir()) || too_wide(&folder, &home, &data)
    {
        return Err(PathError::OutsideProject);
    }
    let canonical = fs
        .canonicalize(&link)
        .await
        .map_err(|_| PathError::OutsideProject)?;
    // `starts_with` compares whole names, so `scratches-old` is not in `scratches`. The link may
    // spell the folder as set or as resolved.
    let linked_inside = link.starts_with(&scratches) || link.starts_with(&folder);
    if !linked_inside || !canonical.starts_with(&folder) {
        return Err(PathError::OutsideProject);
    }
    if cx.update(|cx| {
        outside_private(&worktree, &link, cx) || outside_private(&worktree, &canonical, cx)
    }) {
        return Err(PathError::Private);
    }
    // A target inside a project folder also obeys that folder's rules, which name relative paths.
    for (folder, root) in folders {
        // A folder that is not on disk holds nothing.
        let Ok(root) = fs.canonicalize(&root).await else {
            continue;
        };
        let Ok(inside) = canonical.strip_prefix(&root) else {
            continue;
        };
        let inside =
            RelPath::new(inside, PathStyle::local()).map_err(|_| PathError::OutsideProject)?;
        let private = cx.update(|cx| {
            folder
                .read(cx)
                .as_local()
                .is_none_or(|local| is_private(local, &inside, cx))
        });
        if private {
            return Err(PathError::Private);
        }
    }
    Ok(())
}

/// Largest file opened for its contents, in bytes.
pub(crate) const MAX_FILE_BYTES: u64 = 16 << 20;

/// The path guard, then the file itself: a directory, pipe or huge file is not opened.
pub(crate) async fn check_file(
    project: &Entity<Project>,
    path: &ProjectPath,
    cx: &mut AsyncApp,
) -> Result<(), &'static str> {
    let canonical = check(project.clone(), path.clone(), cx)
        .await
        .map_err(|err| err.message())?;
    let fs = cx.update(|cx| project.read(cx).fs().clone());
    match fs.metadata(&canonical).await {
        Ok(Some(meta)) if meta.is_dir || meta.is_fifo => Err("path is not a file"),
        Ok(Some(meta)) if meta.len > MAX_FILE_BYTES => Err("file is too large"),
        Ok(Some(_)) => Ok(()),
        _ => Err("could not open file"),
    }
}

/// The path of a `file:///` URI, percent-decoded once. Anything else is `None`: another scheme, a
/// host (`file://evil/..`, `file://localhost/..`), bad UTF-8 or a bare path. Deliberately not
/// `Url::parse`, which would fold `..` (also as `%2e%2e`) away before [`resolve`] can refuse it.
pub fn uri_path(uri: &str) -> Option<String> {
    let rest = uri
        .strip_prefix("file://")
        .filter(|rest| rest.starts_with('/'))?;
    let decoded = percent_encoding::percent_decode_str(rest)
        .decode_utf8()
        .ok()?;
    Some(decoded.into_owned())
}

/// The project path of an agent-supplied absolute path, before the file system has been asked.
fn link_path(
    project: &Entity<Project>,
    raw: &str,
    cx: &mut AsyncApp,
) -> Result<ProjectPath, PathError> {
    let raw = Path::new(raw);
    if raw.components().any(|part| part == Component::ParentDir) {
        return Err(PathError::ParentDir);
    }
    if !raw.is_absolute() {
        return Err(PathError::OutsideProject);
    }
    cx.update(|cx| project.read(cx).find_project_path(raw, cx))
        .ok_or(PathError::OutsideProject)
}

/// Turns an agent-supplied absolute path into a checked project path.
pub async fn resolve(
    project: Entity<Project>,
    raw: &str,
    cx: &mut AsyncApp,
) -> Result<ProjectPath, PathError> {
    let path = link_path(&project, raw, cx)?;
    check(project, path.clone(), cx).await?;
    Ok(path)
}

/// Like [`resolve`], but returns the canonical path (symlinks resolved) relative to its worktree,
/// so the requested link cannot redirect the open; a local process swapping the canonical file or a
/// parent directory between the check and the load is out of scope.
pub async fn resolve_target(
    project: Entity<Project>,
    raw: &str,
    cx: &mut AsyncApp,
) -> Result<ProjectPath, PathError> {
    resolve_existing(project, raw, cx)
        .await
        .map(|(path, _)| path)
}

/// [`resolve_target`], also returning the canonical absolute path.
pub async fn resolve_existing(
    project: Entity<Project>,
    raw: &str,
    cx: &mut AsyncApp,
) -> Result<(ProjectPath, PathBuf), PathError> {
    let path = link_path(&project, raw, cx)?;
    let worktree_id = path.worktree_id;
    let (canonical, relative) = check_canonical(project, path, cx).await?;
    Ok((
        ProjectPath {
            worktree_id,
            path: relative,
        },
        canonical,
    ))
}

/// Like [`resolve_existing`], for a file that does not exist yet: nothing may be at the path, not
/// even a dangling link, and the nearest existing ancestor (a directory) must resolve inside the
/// worktree. The path returned is that canonical ancestor plus the names below it, checked as
/// private in full.
pub async fn resolve_new(
    project: Entity<Project>,
    raw: &str,
    cx: &mut AsyncApp,
) -> Result<(ProjectPath, PathBuf), PathError> {
    let path = link_path(&project, raw, cx)?;
    let worktree_id = path.worktree_id;
    let (worktree, link, root, fs) = cx.update(|cx| {
        let project = project.read(cx);
        let (worktree, link, _) = check_link(project, &path, cx)?;
        let root = worktree.read(cx).abs_path();
        Ok::<_, PathError>((worktree, link, root, project.fs().clone()))
    })?;
    // Nothing there: `metadata` follows links, so a dangling one needs its own question. An
    // existing entry, a dangling link or an unreadable one all fail closed.
    let gone = async |path: &Path| {
        matches!(fs.metadata(path).await, Ok(None)) && !fs.is_symlink(path).await.unwrap_or(false)
    };
    if !gone(&link).await {
        return Err(PathError::OutsideProject);
    }
    let mut ancestor = link;
    let mut below = Vec::new();
    loop {
        let name = ancestor.file_name().ok_or(PathError::OutsideProject)?;
        below.push(name.to_owned());
        ancestor.pop();
        match fs.metadata(&ancestor).await {
            Ok(Some(meta)) if meta.is_dir => break,
            Ok(None) if gone(&ancestor).await => {}
            _ => return Err(PathError::OutsideProject),
        }
    }
    let canonical_ancestor = fs
        .canonicalize(&ancestor)
        .await
        .map_err(|_| PathError::OutsideProject)?;
    let canonical_root = fs
        .canonicalize(&root)
        .await
        .map_err(|_| PathError::OutsideProject)?;
    let inside = canonical_ancestor
        .strip_prefix(&canonical_root)
        .map_err(|_| PathError::OutsideProject)?;
    let canonical = below
        .iter()
        .rev()
        .fold(canonical_ancestor.clone(), |path, name| path.join(name));
    let relative = below
        .iter()
        .rev()
        .fold(inside.to_path_buf(), |path, name| path.join(name));
    let relative =
        RelPath::new(&relative, PathStyle::local()).map_err(|_| PathError::OutsideProject)?;
    let private = cx.update(|cx| {
        worktree
            .read(cx)
            .as_local()
            .is_none_or(|local| is_private(local, &relative, cx))
    });
    if private {
        return Err(PathError::Private);
    }
    Ok((
        ProjectPath {
            worktree_id,
            path: relative.into_arc(),
        },
        canonical,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext};
    use serde_json::json;
    use workspace::AppState;

    /// The same rows as in `zenith_scratches`: the two copies of the rule must agree.
    #[test]
    fn too_wide_compares_whole_names() {
        let home = Path::new("/Users/me");
        let data = Path::new("/Users/me/Library/Application Support/Zenith");
        for folder in [
            "/",
            "/Users",
            "/Users/me",
            "/Users/me/",
            "/Users/me/Library",
            "/Users/me/Library/Application Support",
            "/Users/me/Library/Application Support/Zenith",
            "/Users/me/notes/..",
            "/System",
            "/System/Volumes/Data",
            "/System/Volumes/Data/Users/me",
            "/.nofollow/Users/me",
            "/.resolve/1/Users/me",
            "/.vol/16777220/2",
        ] {
            assert!(too_wide(Path::new(folder), home, data), "{folder}");
        }
        for folder in [
            "/Users/m",
            "/Users/me/notes",
            "/Users/me/Lib",
            "/Users/me/Library/Application Support/Zenith/scratches",
            "/System/Volumes/Data/Users/me/notes",
            "/srv/scratches",
        ] {
            assert!(!too_wide(Path::new(folder), home, data), "{folder}");
        }
    }

    async fn project(cx: &mut TestAppContext) -> Entity<Project> {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree(
            "/dir",
            json!({ "a.php": "", "b.php": "", ".env": "SECRET=1" }),
        )
        .await;
        fs.insert_tree("/etc", json!({ "hosts": "" })).await;
        fs.insert_tree("/other", json!({ "x.txt": "" })).await;
        fs.insert_symlink("/dir/config.txt", PathBuf::from("/dir/.env"))
            .await;
        fs.insert_symlink("/dir/notes.md", PathBuf::from("/etc/hosts"))
            .await;
        fs.insert_symlink("/dir/dangling.md", PathBuf::from("/nope"))
            .await;
        Project::test(app_state.fs.clone(), [Path::new("/dir")], cx).await
    }

    async fn resolve_in(
        cx: &mut TestAppContext,
        project: &Entity<Project>,
        raw: &'static str,
    ) -> Result<ProjectPath, PathError> {
        let project = project.clone();
        cx.spawn(async move |mut cx| resolve(project, raw, &mut cx).await)
            .await
    }

    #[gpui::test]
    async fn resolve_rejects_parent_dir(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let result = resolve_in(cx, &project, "/dir/../etc/passwd").await;
        assert_eq!(result, Err(PathError::ParentDir));
    }

    #[gpui::test]
    async fn resolve_rejects_outside(cx: &mut TestAppContext) {
        let project = project(cx).await;
        for raw in ["/etc/passwd", "/other/x.txt", "a.php"] {
            let result = resolve_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::OutsideProject), "{raw}");
        }
    }

    #[gpui::test]
    async fn resolve_rejects_private(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let result = resolve_in(cx, &project, "/dir/.env").await;
        assert_eq!(result, Err(PathError::Private));
    }

    #[gpui::test]
    async fn default_secret_files_are_private(cx: &mut TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let names = [
            "auth.json",
            ".npmrc",
            ".netrc",
            ".htpasswd",
            "id_rsa",
            "id_ed25519",
        ];
        let tree: serde_json::Map<String, serde_json::Value> = names
            .iter()
            .map(|name| (name.to_string(), json!("")))
            .collect();
        app_state
            .fs
            .as_fake()
            .insert_tree("/dir", serde_json::Value::Object(tree))
            .await;
        let project = Project::test(app_state.fs.clone(), [Path::new("/dir")], cx).await;
        let raws = [
            "/dir/auth.json",
            "/dir/.npmrc",
            "/dir/.netrc",
            "/dir/.htpasswd",
            "/dir/id_rsa",
            "/dir/id_ed25519",
        ];
        for raw in raws {
            let result = resolve_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::Private), "{raw}");
        }
    }

    #[gpui::test]
    async fn resolve_ok(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let found = resolve_in(cx, &project, "/dir/a.php").await.unwrap();
        assert_eq!(found.path.as_unix_str(), "a.php");
        let worktree_id =
            cx.read(|cx| project.read(cx).worktrees(cx).next().unwrap().read(cx).id());
        assert_eq!(found.worktree_id, worktree_id);
    }

    #[gpui::test]
    async fn resolve_rejects_symlink_escape(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let result = resolve_in(cx, &project, "/dir/notes.md").await;
        assert_eq!(result, Err(PathError::OutsideProject));
    }

    #[gpui::test]
    async fn resolve_rejects_symlink_to_private(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let result = resolve_in(cx, &project, "/dir/config.txt").await;
        assert_eq!(result, Err(PathError::Private));
    }

    #[gpui::test]
    async fn resolve_dangling_fails_closed(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let result = resolve_in(cx, &project, "/dir/dangling.md").await;
        assert_eq!(result, Err(PathError::OutsideProject));
    }

    async fn file_root_project(cx: &mut TestAppContext, root: &'static str) -> Entity<Project> {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree(
            "/dir",
            json!({
                ".env": "S=1",
                "wp-config.php": "",
                "a.php": "",
                ".envs": { "a.php": "", ".production": { ".django": "" } },
            }),
        )
        .await;
        fs.insert_symlink("/dir/link.txt", PathBuf::from("/dir/.env"))
            .await;
        fs.insert_symlink("/dir/.env.local", PathBuf::from("/dir/a.php"))
            .await;
        Project::test(app_state.fs.clone(), [Path::new(root)], cx).await
    }

    #[gpui::test]
    async fn single_file_root_private_is_refused(cx: &mut TestAppContext) {
        // The last root is a link with a private name to a plain file: only the link-root check sees it.
        let roots = [
            "/dir/.env",
            "/dir/wp-config.php",
            "/dir/link.txt",
            "/dir/.env.local",
        ];
        for root in roots {
            let project = file_root_project(cx, root).await;
            let result = resolve_in(cx, &project, root).await;
            assert_eq!(result, Err(PathError::Private), "{root}");
        }
    }

    #[gpui::test]
    async fn single_file_root_plain_is_allowed(cx: &mut TestAppContext) {
        let project = file_root_project(cx, "/dir/a.php").await;
        assert!(resolve_in(cx, &project, "/dir/a.php").await.is_ok());
    }

    #[gpui::test]
    async fn check_rejects_hidden_worktree(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let (worktree, _) = project
            .update(cx, |project, cx| {
                project.find_or_create_worktree("/other/x.txt", false, cx)
            })
            .await
            .unwrap();
        let path = ProjectPath {
            worktree_id: cx.read(|cx| worktree.read(cx).id()),
            path: RelPath::empty().into(),
        };
        let project = project.clone();
        let result = cx
            .spawn(async move |mut cx| check(project, path, &mut cx).await)
            .await;
        assert_eq!(result, Err(PathError::OutsideProject));
    }

    #[gpui::test]
    async fn resolve_rejects_private_link_name(cx: &mut TestAppContext) {
        let project = file_root_project(cx, "/dir").await;
        let result = resolve_in(cx, &project, "/dir/.env.local").await;
        assert_eq!(result, Err(PathError::Private));
    }

    #[gpui::test]
    async fn single_file_root_in_private_dir_is_refused(cx: &mut TestAppContext) {
        let raw = "/dir/.envs/.production/.django";
        let project = file_root_project(cx, raw).await;
        let result = resolve_in(cx, &project, raw).await;
        assert_eq!(result, Err(PathError::Private));
    }

    #[gpui::test]
    async fn file_in_private_dir_under_plain_root_is_refused(cx: &mut TestAppContext) {
        let project = file_root_project(cx, "/dir").await;
        let result = resolve_in(cx, &project, "/dir/.envs/.production/.django").await;
        assert_eq!(result, Err(PathError::Private));
    }

    #[gpui::test]
    async fn directory_root_with_private_name_is_not_refused(cx: &mut TestAppContext) {
        // A directory worktree's own name is never tested (only the relative path is), so this stays allowed.
        let project = file_root_project(cx, "/dir/.envs").await;
        let result = resolve_in(cx, &project, "/dir/.envs/a.php").await;
        assert!(result.is_ok(), "{result:?}");
    }

    async fn project_with_local_settings(
        cx: &mut TestAppContext,
        local_settings: &'static str,
    ) -> Entity<Project> {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree(
            "/dir",
            json!({
                ".zed": { "settings.json": local_settings },
                "a.php": "",
                ".env": "SECRET=1",
                "secret.txt": "",
            }),
        )
        .await;
        fs.insert_symlink("/dir/config.txt", PathBuf::from("/dir/.env"))
            .await;
        let project = Project::test(app_state.fs.clone(), [Path::new("/dir")], cx).await;
        cx.run_until_parked();
        project
    }

    fn worktree_thinks_private(
        cx: &mut TestAppContext,
        project: &Entity<Project>,
        rel: &str,
    ) -> bool {
        cx.read(|cx| {
            let worktree = project.read(cx).worktrees(cx).next().unwrap();
            let tree = worktree.read(cx);
            tree.as_local()
                .unwrap()
                .is_path_private(RelPath::from_unix_str(rel).unwrap())
        })
    }

    #[gpui::test]
    async fn project_cannot_remove_private_files(cx: &mut TestAppContext) {
        let project = project_with_local_settings(cx, r#"{ "private_files": [] }"#).await;
        // `private_files` is an `ExtendingVec`: a project list is appended to the user/default globs,
        // never a replacement. If upstream ever changes that, this premise (and the guard) must change.
        assert!(worktree_thinks_private(cx, &project, ".env"));
        for raw in ["/dir/.env", "/dir/config.txt"] {
            let result = resolve_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::Private), "{raw}");
        }
        assert!(resolve_in(cx, &project, "/dir/a.php").await.is_ok());
    }

    #[gpui::test]
    async fn project_can_add_private_files(cx: &mut TestAppContext) {
        let project =
            project_with_local_settings(cx, r#"{ "private_files": ["**/secret.txt"] }"#).await;
        assert!(worktree_thinks_private(cx, &project, "secret.txt"));
        let result = resolve_in(cx, &project, "/dir/secret.txt").await;
        assert_eq!(result, Err(PathError::Private));
        assert!(resolve_in(cx, &project, "/dir/a.php").await.is_ok());
    }

    async fn git_project(
        cx: &mut TestAppContext,
        local_settings: &'static str,
        root: &'static str,
    ) -> Entity<Project> {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree(
            "/dir",
            json!({
                ".zed": { "settings.json": local_settings },
                ".git": { "config": "[remote \"o\"]\n\turl = https://tok@example.com/r.git\n" },
                "a.php": "",
                "vendor": { "x.php": "" },
                "git.php": "",
                ".gitignore": "",
                ".github": { "x.yml": "" },
            }),
        )
        .await;
        fs.insert_symlink("/dir/gitlink", PathBuf::from("/dir/.git/config"))
            .await;
        // An excluded link name whose target is a plain file: only the link-path check sees it.
        fs.insert_symlink("/dir/.svn", PathBuf::from("/dir/a.php"))
            .await;
        let project = Project::test(app_state.fs.clone(), [Path::new(root)], cx).await;
        cx.run_until_parked();
        project
    }

    async fn check_in(
        cx: &mut TestAppContext,
        project: &Entity<Project>,
        raw: &'static str,
    ) -> Result<PathBuf, PathError> {
        let project = project.clone();
        cx.spawn(async move |mut cx| {
            let path = link_path(&project, raw, &mut cx)?;
            check(project, path, &mut cx).await
        })
        .await
    }

    #[gpui::test]
    async fn excluded_paths_are_private(cx: &mut TestAppContext) {
        let project = git_project(cx, "{}", "/dir").await;
        for raw in ["/dir/.git/config", "/dir/gitlink", "/dir/.svn"] {
            let result = resolve_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::Private), "resolve {raw}");
            assert_eq!(
                check_in(cx, &project, raw).await,
                Err(PathError::Private),
                "check {raw}"
            );
        }
    }

    #[gpui::test]
    async fn paths_named_like_excluded_ones_are_allowed(cx: &mut TestAppContext) {
        let project = git_project(cx, "{}", "/dir").await;
        for raw in [
            "/dir/a.php",
            "/dir/git.php",
            "/dir/.gitignore",
            "/dir/.github/x.yml",
        ] {
            assert!(resolve_in(cx, &project, raw).await.is_ok(), "{raw}");
        }
    }

    #[gpui::test]
    async fn single_file_root_in_excluded_dir_is_refused(cx: &mut TestAppContext) {
        // The last root is an excluded link name to a plain file: only the link-root check sees it.
        for raw in ["/dir/.git/config", "/dir/.svn"] {
            let project = git_project(cx, "{}", raw).await;
            let result = resolve_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::Private), "{raw}");
        }
    }

    #[gpui::test]
    async fn project_can_add_excluded_paths(cx: &mut TestAppContext) {
        // `"..."` keeps the inherited list; the project's own extra glob is private too.
        let project = git_project(
            cx,
            r#"{ "file_scan_exclusions": ["...", "**/vendor"] }"#,
            "/dir",
        )
        .await;
        let result = resolve_in(cx, &project, "/dir/vendor/x.php").await;
        assert_eq!(result, Err(PathError::Private));
        assert!(resolve_in(cx, &project, "/dir/a.php").await.is_ok());
    }

    #[gpui::test]
    async fn project_cannot_remove_excluded_paths(cx: &mut TestAppContext) {
        // `file_scan_exclusions` is a `SplicingVec`: a project list without `"..."` REPLACES the
        // inherited one, so the worktree's own list is empty here and only the global one protects `.git`.
        let project = git_project(cx, r#"{ "file_scan_exclusions": [] }"#, "/dir").await;
        let worktree_excludes = cx.read(|cx| {
            let worktree = project.read(cx).worktrees(cx).next().unwrap();
            let tree = worktree.read(cx);
            tree.as_local()
                .unwrap()
                .settings()
                .is_path_excluded(RelPath::from_unix_str(".git/config").unwrap())
        });
        assert!(!worktree_excludes, "premise: the project list replaced");
        for raw in ["/dir/.git/config", "/dir/gitlink"] {
            let result = resolve_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::Private), "{raw}");
        }
        assert!(resolve_in(cx, &project, "/dir/a.php").await.is_ok());
    }

    async fn new_in(
        cx: &mut TestAppContext,
        project: &Entity<Project>,
        raw: &'static str,
    ) -> Result<(ProjectPath, PathBuf), PathError> {
        let project = project.clone();
        cx.spawn(async move |mut cx| resolve_new(project, raw, &mut cx).await)
            .await
    }

    #[gpui::test]
    async fn resolve_new_cases(cx: &mut TestAppContext) {
        let project = project(cx).await;
        let fs = cx.update(|cx| project.read(cx).fs().clone());
        fs.as_fake()
            .insert_symlink("/dir/linkdir", PathBuf::from("/other"))
            .await;
        // A link inside the project that leads to a private place.
        fs.as_fake()
            .insert_tree("/dir/.git", json!({ "config": "" }))
            .await;
        fs.as_fake()
            .insert_symlink("/dir/gitlink", PathBuf::from("/dir/.git"))
            .await;
        // A file that is not there yet, also below directories that are not.
        for (raw, relative) in [("/dir/new.php", "new.php"), ("/dir/x/y/z.php", "x/y/z.php")] {
            let (path, abs) = new_in(cx, &project, raw).await.unwrap();
            assert_eq!(path.path.as_unix_str(), relative, "{raw}");
            assert_eq!(abs, PathBuf::from(raw), "{raw}");
        }
        // Anything already there, even a link to nowhere, is not new.
        for raw in [
            "/dir/a.php",
            "/dir/dangling.md",
            "/dir/notes.md",
            "/dir/config.txt",
        ] {
            let result = new_in(cx, &project, raw).await;
            assert_eq!(result, Err(PathError::OutsideProject), "{raw}");
        }
        // Private in full, new directories included; and the ways out of the project.
        for (raw, error) in [
            ("/dir/sub/.env", PathError::Private),
            ("/dir/.git/hooks/pre-commit", PathError::Private),
            ("/dir/gitlink/hooks/pre-commit", PathError::Private),
            ("/other/new.txt", PathError::OutsideProject),
            ("/dir/linkdir/new.txt", PathError::OutsideProject),
            ("/dir/a.php/x", PathError::OutsideProject),
            ("/dir/../etc/x", PathError::ParentDir),
            ("dir/x", PathError::OutsideProject),
        ] {
            let result = new_in(cx, &project, raw).await;
            assert_eq!(result.map(|(path, _)| path.path), Err(error), "{raw}");
        }
    }

    #[test]
    fn uri_path_shapes() {
        let some = |raw: &str| Some(raw.to_string());
        assert_eq!(uri_path("file:///a%20b/c.php"), some("/a b/c.php"));
        // Decoded once only: the result may still hold `%2e`, which is then just a file name.
        assert_eq!(uri_path("file:///%252e%252e"), some("/%2e%2e"));
        // `..` survives decoding, so `resolve` can refuse it.
        assert_eq!(uri_path("file:///d/%2E%2E/x"), some("/d/../x"));
        for raw in [
            "file://evil/x",
            "file://localhost/x",
            "http://x/y",
            "/a/b",
            "file:///%FF",
            "untitled:Untitled-1",
        ] {
            assert_eq!(uri_path(raw), None, "{raw}");
        }
    }

    #[test]
    fn root_name_private_unbuildable_fails_closed() {
        assert!(root_name_private(Path::new("/"), |_| false));
    }

    #[test]
    fn message_strings() {
        assert_eq!(PathError::ParentDir.message(), "path must not contain ..");
        assert_eq!(
            PathError::OutsideProject.message(),
            "path is outside the project"
        );
        assert_eq!(PathError::Private.message(), "path is private");
    }
}
