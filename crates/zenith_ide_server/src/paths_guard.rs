//! Path guard for tools that touch files. Every path an agent names is resolved to a project path
//! and then checked against the real file system, so a symlink inside the project cannot reach a
//! file outside it or a private file (`private_files`, e.g. `.env`). Fails closed.

use gpui::{App, AsyncApp, Entity};
use project::{Project, ProjectPath, Worktree};
use std::path::{Component, Path, PathBuf};
use util::{paths::PathStyle, rel_path::RelPath};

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

/// The worktree must be a visible local one and the link path itself must not be private.
fn check_link(
    project: &Project,
    path: &ProjectPath,
    cx: &App,
) -> Result<(Entity<Worktree>, PathBuf), PathError> {
    let worktree = project
        .worktree_for_id(path.worktree_id, cx)
        .ok_or(PathError::OutsideProject)?;
    let (abs, private) = {
        let tree = worktree.read(cx);
        let local = tree.as_local().filter(|_| tree.is_visible());
        let local = local.ok_or(PathError::OutsideProject)?;
        (
            tree.abs_path().join(path.path.as_std_path()),
            local.is_path_private(&path.path),
        )
    };
    if private {
        return Err(PathError::Private);
    }
    Ok((worktree, abs))
}

/// Checks `path` and returns its canonical absolute path (symlinks resolved).
pub async fn check(
    project: Entity<Project>,
    path: ProjectPath,
    cx: &mut AsyncApp,
) -> Result<PathBuf, PathError> {
    let (worktree, link, root, fs) = cx.update(|cx| {
        let project = project.read(cx);
        let (worktree, link) = check_link(project, &path, cx)?;
        let root = worktree.read(cx).abs_path();
        Ok((worktree, link, root, project.fs().clone()))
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
        worktree
            .read(cx)
            .as_local()
            .is_none_or(|local| local.is_path_private(&relative))
    });
    if private {
        return Err(PathError::Private);
    }
    Ok(canonical)
}

/// Turns an agent-supplied absolute path into a checked project path.
pub async fn resolve(
    project: Entity<Project>,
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
    let path = cx
        .update(|cx| project.read(cx).find_project_path(raw, cx))
        .ok_or(PathError::OutsideProject)?;
    check(project, path.clone(), cx).await?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext};
    use serde_json::json;
    use workspace::AppState;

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
