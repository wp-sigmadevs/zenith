//! File > Open Recent at run time: which projects the submenu lists, when the bar is rebuilt, and
//! what a click on one does. The pure list logic is in `recent`.

use std::path::{Path, PathBuf};

use fs::Fs;
use gpui::{App, AppContext as _, Context, Global, Task, TaskExt as _};
use settings::Settings as _;
use ui::{Color, IconName};
use util::{ResultExt as _, path_list::PathList, paths::PathExt as _};
use workspace::{
    AppState, MultiWorkspace, OpenMode, OpenOptions, RecentWorkspace, SerializedWorkspaceLocation,
    Workspace, WorkspaceDb, WorkspaceSettings,
    notifications::{
        NotificationId, show_app_notification, simple_message_notification::MessageNotification,
    },
    open_paths,
};
use zenith_welcome::open_choice::open_with_choice;

use crate::recent::{self, MAX_RECENT, OpenRecentProject};

/// The projects the submenu draws from.
#[derive(Default)]
struct Recents {
    /// Opened since startup, newest first.
    session: Vec<PathList>,
    /// The last read of the workspace database, newest first, local projects only.
    stored: Vec<PathList>,
    /// What the menu bar was last built with, so an unchanged list costs no rebuild.
    built: Vec<PathList>,
    /// The database read in flight; replacing it cancels the older one.
    reload: Option<Task<()>>,
    /// A rebuild is already queued for the end of this effect cycle.
    queued: bool,
}

impl Global for Recents {}

pub(crate) fn init(cx: &mut App) {
    cx.on_action(open_recent_project);
    cx.observe_new(|workspace: &mut Workspace, _, cx| opened(workspace, cx))
        .detach();
    let reload = load(cx);
    cx.default_global::<Recents>().reload = Some(reload);
}

/// The list to build the bar with; remembered as what the bar shows.
pub(crate) fn for_menu_bar(cx: &mut App) -> Vec<PathList> {
    let recents = cx.default_global::<Recents>();
    let shown = recent::visible(&recents.session, &recents.stored);
    recents.built = shown.clone();
    shown
}

/// Replaces the stored projects (what the database read ends in) and rebuilds the bar if the
/// list shown changed.
pub(crate) fn seed(stored: Vec<PathList>, cx: &mut App) {
    cx.default_global::<Recents>().stored = stored;
    refresh(cx);
}

fn refresh(cx: &mut App) {
    let recents = cx.default_global::<Recents>();
    if recent::visible(&recents.session, &recents.stored) != recents.built {
        crate::rebuild_menus(cx);
    }
}

/// `entry` first, once, the list never longer than the submenu.
fn front(list: &mut Vec<PathList>, entry: PathList) {
    list.retain(|other| *other != entry);
    list.insert(0, entry);
    list.truncate(MAX_RECENT);
}

/// The local projects of `found` that have folders: (is local, folders) pairs in, lists out.
fn keep_local<'a>(found: impl Iterator<Item = (bool, &'a PathList)>) -> Vec<PathList> {
    found
        .filter(|(local, paths)| *local && !paths.is_empty())
        .map(|(_, paths)| paths.clone())
        .collect()
}

fn is_local(location: &SerializedWorkspaceLocation) -> bool {
    matches!(location, SerializedWorkspaceLocation::Local)
}

fn local_lists(found: &[RecentWorkspace]) -> Vec<PathList> {
    keep_local(
        found
            .iter()
            .map(|workspace| (is_local(&workspace.location), &workspace.paths)),
    )
}

/// The folders to remember for a new workspace: none when the project is not local, has no
/// roots, or its roots are all single files (the database's recent list drops those too).
/// `roots` pairs each root path with whether it is a folder.
fn tracked_roots(
    is_local: bool,
    roots: impl Iterator<Item = (PathBuf, bool)>,
) -> Option<Vec<PathBuf>> {
    if !is_local {
        return None;
    }
    let roots: Vec<(PathBuf, bool)> = roots.collect();
    if !roots.iter().any(|(_, is_dir)| *is_dir) {
        return None;
    }
    Some(roots.into_iter().map(|(path, _)| path).collect())
}

/// Only a metadata read that succeeded and found nothing means the folder is gone; an error
/// (permission denied, a stalled mount) leaves the entry alone.
fn is_gone<T, E>(metadata: Result<Option<T>, E>) -> bool {
    matches!(metadata, Ok(None))
}

/// Reads the workspace database off the main thread, then seeds `stored` from it.
fn load(cx: &mut App) -> Task<()> {
    // The database is process-wide in tests; a test seeds the list itself.
    if cfg!(test) {
        return Task::ready(());
    }
    let db = WorkspaceDb::global(cx);
    let fs = <dyn Fs>::global(cx);
    cx.spawn(async move |cx| {
        let found = cx
            .background_spawn(async move { db.recent_project_workspaces(fs.as_ref()).await })
            .await
            .log_err();
        if let Some(found) = found {
            cx.update(|cx| seed(local_lists(&found), cx));
        }
    })
}

/// Runs while the new workspace is borrowed, so only state is touched here; the rebuild waits
/// for the end of the effect cycle, one for any number of workspaces.
fn opened(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    let project = workspace.project().read(cx);
    let roots = project.visible_worktrees(cx).map(|worktree| {
        let worktree = worktree.read(cx);
        (
            worktree.abs_path().to_path_buf(),
            !worktree.is_single_file(),
        )
    });
    let Some(roots) = tracked_roots(project.is_local(), roots) else {
        return;
    };
    let recents = cx.default_global::<Recents>();
    front(&mut recents.session, PathList::new(&roots));
    if recents.queued {
        return;
    }
    recents.queued = true;
    cx.defer(|cx| {
        cx.default_global::<Recents>().queued = false;
        refresh(cx);
        let reload = load(cx);
        cx.default_global::<Recents>().reload = Some(reload);
    });
}

pub(crate) fn open_recent_project(action: &OpenRecentProject, cx: &mut App) {
    let paths = action.paths.clone();
    if paths.is_empty() {
        return;
    }
    let fs = <dyn Fs>::global(cx);
    cx.spawn(async move |cx| {
        let to_check = paths.clone();
        let missing = cx
            .background_spawn(async move {
                for path in to_check {
                    if is_gone(fs.metadata(&path).await) {
                        return Some(path);
                    }
                }
                None
            })
            .await;
        cx.update(|cx| match missing {
            Some(path) => forget(&paths, &path, cx),
            None => open(&paths, cx),
        });
    })
    .detach();
}

/// The folder is gone: the entry leaves the menu, and a notice says why. The database row stays.
fn forget(paths: &[PathBuf], missing: &Path, cx: &mut App) {
    let gone = PathList::new(paths);
    let recents = cx.default_global::<Recents>();
    recents.session.retain(|list| *list != gone);
    recents.stored.retain(|list| *list != gone);
    refresh(cx);
    let text = missing_text(missing);
    show_app_notification(missing_notice_id(missing), cx, move |cx| {
        cx.new(|cx| {
            MessageNotification::zenith(text.clone(), None, IconName::Warning, Color::Warning, cx)
        })
    });
}

pub(crate) fn missing_text(path: &Path) -> String {
    format!("Folder not found: {}", path.compact().display())
}

pub(crate) fn missing_notice_id(path: &Path) -> NotificationId {
    NotificationId::named(format!("zenith-menus-missing-{}", path.display()).into())
}

fn open(paths: &[PathBuf], cx: &mut App) {
    front(
        &mut cx.default_global::<Recents>().session,
        PathList::new(paths),
    );
    refresh(cx);
    let Some(app_state) = AppState::try_global(cx) else {
        log::warn!("zenith_menus: no app state, cannot open a recent project");
        return;
    };
    // In the active window through `open_with_choice`, as the project switcher does: it asks which
    // window, unless the choice is remembered, the window is empty or its project is remote; "this
    // window" then asks the old workspace to save or discard its unsaved work before replacing it.
    // A project this window already holds is only switched to, so nothing is asked. The "new
    // window" setting, or no window open, goes to `open_paths`, which leaves any open window alone.
    let open_mode = mode(cx);
    let active = cx
        .active_window()
        .and_then(|window| window.downcast::<MultiWorkspace>())
        .filter(|_| open_mode != OpenMode::NewWindow);
    if let Some(window) = active {
        let paths = paths.to_vec();
        let opened = window.update(cx, |multi_workspace, window, cx| {
            let held = multi_workspace.workspace_for_paths(&PathList::new(&paths), None, cx);
            if held.is_some() {
                multi_workspace
                    .open_project(paths, open_mode, window, cx)
                    .detach_and_log_err(cx);
            } else {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    open_with_choice(paths, workspace, window, cx)
                });
            }
        });
        if opened.log_err().is_some() {
            return;
        }
    }
    let options = OpenOptions {
        open_mode: mode(cx),
        ..Default::default()
    };
    open_paths(paths, app_state, options, cx).detach_and_log_err(cx);
}

/// Where opened projects go, per the `default_open_behavior` setting.
fn mode(cx: &App) -> OpenMode {
    match WorkspaceSettings::get_global(cx).default_open_behavior {
        settings::DefaultOpenBehavior::ExistingWindow => OpenMode::Activate,
        settings::DefaultOpenBehavior::NewWindow => OpenMode::NewWindow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_projects_with_folders_are_kept() {
        let (a, b, c, none) = (
            PathList::new(&["/a"]),
            PathList::new(&["/b"]),
            PathList::new(&["/c"]),
            PathList::new::<&str>(&[]),
        );
        let found = [(true, &a), (false, &b), (true, &none), (true, &c)];
        assert_eq!(keep_local(found.into_iter()), [a, c]);
    }

    #[test]
    fn front_moves_an_entry_up_without_repeats() {
        let mut list = vec![
            PathList::new(&["/a"]),
            PathList::new(&["/b"]),
            PathList::new(&["/c"]),
        ];
        front(&mut list, PathList::new(&["/c"]));
        assert_eq!(
            list,
            [
                PathList::new(&["/c"]),
                PathList::new(&["/a"]),
                PathList::new(&["/b"])
            ]
        );
    }

    #[test]
    fn missing_notice_names_the_folder() {
        assert_eq!(
            missing_text(Path::new("/gone/site")),
            "Folder not found: /gone/site"
        );
    }

    #[test]
    fn local_location_is_local() {
        assert!(is_local(&SerializedWorkspaceLocation::Local));
    }

    fn root(path: &str, is_dir: bool) -> (PathBuf, bool) {
        (PathBuf::from(path), is_dir)
    }

    #[test]
    fn roots_are_tracked_only_for_local_projects_with_a_folder() {
        let kept = tracked_roots(true, [root("/a", true), root("/f.txt", false)].into_iter());
        assert_eq!(
            kept,
            Some(vec![PathBuf::from("/a"), PathBuf::from("/f.txt")])
        );
        // A project that is not local is not remembered.
        assert_eq!(tracked_roots(false, [root("/a", true)].into_iter()), None);
        // Neither is a single file, nor a project without roots.
        assert_eq!(
            tracked_roots(true, [root("/f.txt", false)].into_iter()),
            None
        );
        assert_eq!(tracked_roots(true, std::iter::empty()), None);
    }

    #[test]
    fn only_a_clean_not_found_means_gone() {
        assert!(is_gone::<u8, ()>(Ok(None)));
        assert!(!is_gone::<u8, ()>(Ok(Some(1))));
        // A read that failed, say with permission denied, proves nothing: the entry stays.
        assert!(!is_gone::<u8, _>(Err("permission denied")));
    }
}
