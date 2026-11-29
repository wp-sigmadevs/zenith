//! "Add Library Path…": pick folders, mark them as libraries (read-only banner, local settings
//! and tasks inside never loaded) and open them in the project.

use fs::Fs;
use gpui::{App, Context, Entity, PathPromptOptions, TaskExt as _, Window, actions};
use project::Project;
use settings::update_settings_file;
use std::{path::PathBuf, sync::Arc};
use workspace::Workspace;

actions!(
    zenith_external_libraries,
    [
        /// Picks folders to treat as external libraries: they are added to
        /// `zenith.external_libraries.paths` and opened in the project.
        AddLibraryPath,
        /// Opens the PHP settings: language level, CLI interpreter and include paths.
        ConfigurePhpIncludePaths,
    ]
);

pub(crate) fn add_library_path(
    workspace: &mut Workspace,
    _: &AddLibraryPath,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: true,
        prompt: Some("Add Library Path".into()),
    });
    let fs = workspace.app_state().fs.clone();
    let project = workspace.project().clone();
    cx.spawn_in(window, async move |workspace, cx| {
        let Ok(Ok(Some(paths))) = picked.await else {
            return;
        };
        workspace
            .update(cx, |_, cx| {
                let strings: Vec<String> = paths
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                update_settings_file(fs, cx, move |content, _| {
                    let list = content
                        .zenith
                        .get_or_insert_default()
                        .external_libraries
                        .get_or_insert_default()
                        .paths
                        .get_or_insert_default();
                    for path in strings {
                        if !list.iter().any(|existing| same_path(existing, &path)) {
                            list.push(path);
                        }
                    }
                });
                open_as_libraries(&paths, &project, cx);
            })
            .ok();
    })
    .detach();
}

/// Marks `paths` as library roots and opens them in `project`. The roots go first, immediately
/// for this run: the settings file round trip is asynchronous and each worktree must already be
/// gated when its first scan lands. The caller records the paths in the settings.
pub fn open_as_libraries(paths: &[PathBuf], project: &Entity<Project>, cx: &mut App) {
    for path in paths {
        zenith_local_settings_trust::add_library_root(path.as_path().into(), cx);
    }
    for path in paths {
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(path, true, cx)
            })
            .detach_and_log_err(cx);
    }
}

/// Unmarks `paths` as session library roots and removes their worktrees from `project`.
/// The caller updates the settings file.
pub fn remove_libraries(paths: &[PathBuf], project: &Entity<Project>, cx: &mut App) {
    for path in paths {
        zenith_local_settings_trust::remove_library_root(path.as_path(), cx);
    }
    for path in paths {
        let worktree_id = project
            .read(cx)
            .find_worktree(path, cx)
            .filter(|(_, relative)| relative.is_empty())
            .map(|(worktree, _)| worktree.read(cx).id());
        if let Some(worktree_id) = worktree_id {
            project.update(cx, |project, cx| {
                project.remove_worktree(worktree_id, cx);
            });
        }
    }
}

/// Removes `abs` from `zenith.external_libraries.paths`, unmarks it as a library root, and
/// removes its worktree from `project`.
pub fn remove_library_path(fs: Arc<dyn Fs>, abs: PathBuf, project: &Entity<Project>, cx: &mut App) {
    let target = abs.to_string_lossy().into_owned();
    update_settings_file(fs, cx, move |content, _| {
        if let Some(list) = content
            .zenith
            .as_mut()
            .and_then(|zenith| zenith.external_libraries.as_mut())
            .and_then(|libraries| libraries.paths.as_mut())
        {
            remove_entry(list, &target);
        }
    });
    remove_libraries(std::slice::from_ref(&abs), project, cx);
}

/// Removes exactly the entry the user picked: `/x/Lib` and `/x/lib` may both be listed, and only
/// the duplicate check on Add compares normalised.
fn remove_entry(list: &mut Vec<String>, target: &str) {
    list.retain(|path| path != target);
}

/// Two settings entries name the same folder when their lexically normalised components match:
/// a trailing slash, `.` and `..` do not matter, and on macOS neither does ASCII case.
/// `~` and symlinks are not expanded.
fn same_path(a: &str, b: &str) -> bool {
    normalised(a) == normalised(b)
}

fn normalised(path: &str) -> Vec<std::ffi::OsString> {
    use std::path::Component;
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in std::path::Path::new(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if matches!(parts.last(), Some(last) if last != ".." && last != "/") =>
            {
                parts.pop();
            }
            Component::Normal(name) if cfg!(target_os = "macos") => {
                parts.push(name.to_ascii_lowercase());
            }
            other => parts.push(other.as_os_str().to_os_string()),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::{remove_entry, same_path};

    #[test]
    fn remove_takes_only_the_exact_entry() {
        let mut list = vec!["/x/Lib".to_string(), "/x/lib".to_string()];
        remove_entry(&mut list, "/x/Lib");
        assert_eq!(list, ["/x/lib"]);
    }

    #[test]
    fn paths_compare_normalised_not_as_strings() {
        assert!(same_path("/libs/pkg/", "/libs/pkg"));
        assert!(same_path("/libs/./pkg", "/libs/pkg"));
        assert!(!same_path("/libs/pkg", "/libs/pkg2"));
        assert!(!same_path("/libs/pkg", "/libs"));
        assert!(same_path("./libs/pkg", "libs/pkg"));
        assert!(same_path("/libs/other/../pkg", "/libs/pkg"));
        assert!(!same_path("/libs/../pkg", "/libs/pkg"));
        assert!(!same_path("/../libs", "/libs/x"));
        assert_eq!(
            same_path("/Libs/Pkg", "/libs/pkg"),
            cfg!(target_os = "macos")
        );
        assert!(
            !same_path("~/libs/pkg", "/Users/me/libs/pkg"),
            "~ is not expanded"
        );
    }
}
