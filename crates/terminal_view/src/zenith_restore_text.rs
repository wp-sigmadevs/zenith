//! Zenith: the old text of a terminal tab comes back after a restart
//! (`zenith.terminal.restore_text`, plan 38 "Restore", mockup 36b).
//!
//! One file per tab in `<data dir>/terminal_text`, readable only by the user's account, named
//! after the workspace and the tab's item id. A tab is saved a few seconds after its text
//! changed, when its window closes, and at quit. Item ids change with every launch, so the first
//! restored tab of a workspace moves that workspace's files aside (`.prev`); each tab reads its
//! own from there and saves it again under its new id.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use futures::{
    StreamExt as _,
    channel::{mpsc, oneshot},
};
use gpui::{App, AppContext as _, Context, EntityId, Global, Task, WeakEntity};
use settings::SettingsStore;
use terminal::{Event, clean_saved_text, restored_line, without_restored_lines};
use util::ResultExt as _;
use workspace::{ItemId, Workspace, WorkspaceId};
use zed_actions::zenith_terminal::ClearSavedText;

use crate::{TerminalView, zenith_resume, zenith_resume::Session};

const MAX_ROWS: usize = 1000;
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// Text of a project that was not opened for this long is deleted.
const KEEP_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Far more than `MAX_ROWS` rows need; a larger file is not ours.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

type FileJob = Box<dyn FnOnce() + Send>;

struct SavedText {
    dir: PathBuf,
    on: bool,
    /// File work runs in order, one job at a time, away from the main thread.
    jobs: mpsc::UnboundedSender<FileJob>,
    /// Workspaces whose files were moved aside; until the workspace closes.
    restoring: HashSet<WorkspaceId>,
    views: HashMap<EntityId, View>,
}

impl Global for SavedText {}

#[derive(Default)]
struct View {
    view: Option<WeakEntity<TerminalView>>,
    /// Changed since the last save.
    changed: bool,
    save_scheduled: bool,
    closed: bool,
    /// "Clear saved terminal text" was used while this tab was open: what it shows stays out of
    /// the file until the tab itself is cleared.
    paused: bool,
    /// The old text and the "Restored" line, until the shell is there to show them above.
    above: Option<Arc<str>>,
    /// The Claude Code session of last time, while the tab offers to resume it.
    session: Option<Session>,
}

fn enabled(cx: &App) -> bool {
    crate::zenith_restore::restore_panel(cx)
        && cx
            .global::<SettingsStore>()
            .merged_settings()
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.terminal.as_ref()?.restore_text)
            .unwrap_or(true)
}

pub(crate) fn init(cx: &mut App) {
    // Tests of this and other crates must not touch the user's real files.
    if !cfg!(any(test, feature = "test-support")) {
        init_in(paths::data_dir().join("terminal_text"), cx);
    }
}

pub(crate) fn init_in(dir: PathBuf, cx: &mut App) {
    let (jobs, mut queue) = mpsc::unbounded::<FileJob>();
    cx.background_spawn(async move {
        while let Some(job) = queue.next().await {
            job();
        }
    })
    .detach();
    let on = enabled(cx);
    cx.set_global(SavedText {
        dir,
        on,
        jobs,
        restoring: HashSet::new(),
        views: HashMap::new(),
    });
    run(cx, |dir| make_private(dir));
    if on {
        run(cx, |dir| remove_files(dir, is_old));
    } else {
        remove_all(cx);
    }

    cx.observe_global::<SettingsStore>(|cx| {
        let on = enabled(cx);
        if std::mem::replace(&mut cx.global_mut::<SavedText>().on, on) && !on {
            remove_all(cx);
        }
    })
    .detach();
    cx.on_action(|_: &ClearSavedText, cx| clear_all(cx));
    cx.observe_new(|_: &mut TerminalView, _, cx| watch(cx))
        .detach();
    cx.on_app_quit(finish).detach();
}

fn run(cx: &App, job: impl FnOnce(&Path) + Send + 'static) {
    if let Some(saved) = cx.try_global::<SavedText>() {
        let dir = saved.dir.clone();
        saved.jobs.unbounded_send(Box::new(move || job(&dir))).ok();
    }
}

fn watch(cx: &mut Context<TerminalView>) {
    let id = cx.entity_id();
    // The entry may be there already: a restored tab gets its old text before this runs.
    let view = cx.weak_entity();
    cx.global_mut::<SavedText>()
        .views
        .entry(id)
        .or_default()
        .view = Some(view);
    cx.subscribe_self(|view, event: &Event, cx| {
        if matches!(event, Event::Wakeup) {
            // Running another command answers the offer.
            if view.terminal.read(cx).command_was_sent() {
                take_session(view, cx);
            }
            changed(cx);
        }
    })
    .detach();
    cx.on_release(move |view, cx| {
        // Closing a window or a project keeps the text for next time; closing the tab does not.
        save_or_delete(view, id, cx);
        cx.global_mut::<SavedText>().views.remove(&id);
    })
    .detach();
}

/// The tab left its pane, or was put into one. Moving a tab does both, in this order.
pub(crate) fn set_closed(closed: bool, cx: &mut Context<TerminalView>) {
    let id = cx.entity_id();
    if cx.try_global::<SavedText>().is_some()
        && let Some(entry) = cx.global_mut::<SavedText>().views.get_mut(&id)
    {
        entry.closed = closed;
    }
}

fn save_or_delete(view: &TerminalView, id: EntityId, cx: &mut App) {
    let entry = cx.global::<SavedText>().views.get(&id);
    if !entry.is_some_and(|entry| entry.closed) {
        save(view, id, cx);
    } else if let Some(file) = file_name(view, id) {
        run(cx, move |dir| {
            remove(&dir.join(session_file(&file)));
            remove(&dir.join(file));
        });
    }
}

fn changed(cx: &mut Context<TerminalView>) {
    let id = cx.entity_id();
    let saved = cx.global_mut::<SavedText>();
    let Some(entry) = saved.views.get_mut(&id).filter(|_| saved.on) else {
        return;
    };
    entry.changed = true;
    if std::mem::replace(&mut entry.save_scheduled, true) {
        return;
    }
    cx.spawn(async move |view, cx| {
        cx.background_executor().timer(SAVE_EVERY).await;
        view.update(cx, |view, cx| {
            if let Some(entry) = cx.global_mut::<SavedText>().views.get_mut(&id) {
                entry.save_scheduled = false;
            }
            save(view, id, cx);
        })
        .ok();
    })
    .detach();
}

/// `None` for a tab that is not restored after a restart, such as a terminal in the agent panel.
fn file_name(view: &TerminalView, id: EntityId) -> Option<String> {
    if view.show_workspace_actions == Some(false) {
        return None;
    }
    Some(name(view.workspace_id?, id.as_u64()))
}

fn name(workspace_id: WorkspaceId, item_id: ItemId) -> String {
    format!("{}-{item_id}.txt", i64::from(workspace_id))
}

/// The work of saving the tab, if something changed that belongs in its file.
fn save_job(
    view: &TerminalView,
    id: EntityId,
    cx: &mut App,
) -> Option<impl FnOnce(&Path) + Send + 'static + use<>> {
    let file = file_name(view, id)?;
    let saved = cx.global::<SavedText>();
    let entry = saved.views.get(&id)?;
    if !saved.on || !entry.changed || entry.paused || entry.closed {
        return None;
    }
    let terminal = view.terminal.read(cx);
    let read = terminal.saved_text_reader(MAX_ROWS, crate::zenith_agent_tab::is_shell)?;
    // An offer that was not answered yet stays as it is.
    let session = entry
        .session
        .is_none()
        .then(|| zenith_resume::running(view, cx));
    let config = zenith_resume::config_dir(cx);
    cx.global_mut::<SavedText>().views.get_mut(&id)?.changed = false;
    Some(move |dir: &Path| {
        let session = session.map(|running| {
            running.filter(|session| {
                !config
                    .as_deref()
                    .is_some_and(|config| session.is_unused(config))
            })
        });
        match session {
            None => {}
            Some(None) => remove(&dir.join(session_file(&file))),
            Some(Some(session)) => {
                write_session(dir, &file, &session);
            }
        }
        match read() {
            None => {}
            Some(text) if text.is_empty() => remove(&dir.join(file)),
            Some(text) => {
                write(dir, &file, &text);
            }
        }
    })
}

fn save(view: &TerminalView, id: EntityId, cx: &mut App) {
    if let Some(job) = save_job(view, id, cx) {
        run(cx, job);
    }
}

/// At quit: saves what changed. The future is ready when all file work is done, also what was
/// waiting already; the app waits a moment for it.
pub(crate) fn finish(cx: &mut App) -> impl Future<Output = ()> + use<> {
    let views: Vec<_> = cx
        .global::<SavedText>()
        .views
        .values()
        .filter_map(|entry| entry.view.as_ref()?.upgrade())
        .collect();
    for view in views {
        let id = view.entity_id();
        // A closed tab can still be here: a waiting save of its workspace holds it for a moment.
        view.update(cx, |view, cx| save_or_delete(view, id, cx));
    }
    let (sender, done) = oneshot::channel();
    run(cx, move |_| {
        sender.send(()).ok();
    });
    async move {
        done.await.ok();
    }
}

/// The text, and the Claude Code session, saved for a tab of the last launch.
pub(crate) fn load(
    workspace: &WeakEntity<Workspace>,
    workspace_id: WorkspaceId,
    item_id: ItemId,
    cx: &mut App,
) -> Task<(Option<String>, Option<Session>)> {
    if !cx.try_global::<SavedText>().is_some_and(|saved| saved.on) {
        return Task::ready((None, None));
    }
    if cx.global_mut::<SavedText>().restoring.insert(workspace_id) {
        run(cx, move |dir| set_aside(dir, workspace_id));
        if let Some(workspace) = workspace.upgrade() {
            cx.observe_release(&workspace, move |_, cx| {
                cx.global_mut::<SavedText>().restoring.remove(&workspace_id);
            })
            .detach();
        }
    }
    let (sender, receiver) = oneshot::channel();
    run(cx, move |dir| {
        let path = dir.join(name(workspace_id, item_id)).with_extension("prev");
        let session = read_session(&path.with_extension(SESSION_PREV));
        sender.send((read(&path), session)).ok();
    });
    cx.background_spawn(async move { receiver.await.unwrap_or_default() })
}

/// Moves the text saved for `item_id` to the tab's new id and keeps `text`, with the "Restored" line, for `show_above`.
/// Returns both, to show until the shell is ready.
pub(crate) fn restored(
    view: &TerminalView,
    item_id: ItemId,
    text: String,
    cx: &mut Context<TerminalView>,
) -> Arc<str> {
    let id = cx.entity_id();
    let when = chrono::Local::now().format("%b %-d, %-I:%M %p").to_string();
    let above: Arc<str> = format!(
        "{}\n{}",
        without_restored_lines(&text),
        restored_line(&when)
    )
    .into();
    let saved = cx.global_mut::<SavedText>();
    saved.views.entry(id).or_default().above = Some(above.clone());
    if let Some((workspace_id, file)) = view.workspace_id.zip(file_name(view, id)) {
        run(cx, move |dir| {
            // Read again: the saved text may have been cleared since `load`.
            let path = dir.join(name(workspace_id, item_id)).with_extension("prev");
            if let Some(text) = read(&path)
                && write(dir, &file, &text)
            {
                remove(&path);
            }
        });
    }
    above
}

/// Whether the tab keeps its text out of the file, and the old text it has not shown yet.
pub(crate) fn closed(id: EntityId, cx: &App) -> (bool, Option<Arc<str>>) {
    let entry = cx
        .try_global::<SavedText>()
        .and_then(|saved| saved.views.get(&id));
    entry.map_or((false, None), |entry| (entry.paused, entry.above.clone()))
}

/// For a reopened tab: keeps `text`, with the "Restored" line, and `note` for `show_above`, and
/// saves `text` under the tab's id. Returns what goes above the shell.
pub(crate) fn reopened(
    view: &TerminalView,
    text: Option<&str>,
    note: Option<&str>,
    cx: &mut Context<TerminalView>,
) -> Option<Arc<str>> {
    cx.try_global::<SavedText>()?;
    let id = cx.entity_id();
    let text = text
        .map(without_restored_lines)
        .filter(|text| !text.trim().is_empty());
    let restored = text.as_ref().map(|text| {
        let when = chrono::Local::now().format("%b %-d, %-I:%M %p").to_string();
        format!("{text}\n{}", restored_line(&when))
    });
    let above: Arc<str> = match (restored, note) {
        (Some(restored), Some(note)) => format!("{restored}\n{note}"),
        (restored, note) => restored.or_else(|| note.map(str::to_string))?,
    }
    .into();
    let saved = cx.global_mut::<SavedText>();
    saved.views.entry(id).or_default().above = Some(above.clone());
    let on = saved.on;
    if on && let Some((text, file)) = text.zip(file_name(view, id)) {
        run(cx, move |dir| {
            write(dir, &file, &text);
        });
    }
    Some(above)
}

/// Offers to resume `session` in this tab, and moves its file to the tab's new id.
pub(crate) fn offer_session(
    view: &TerminalView,
    item_id: ItemId,
    session: Session,
    cx: &mut Context<TerminalView>,
) {
    let id = cx.entity_id();
    let saved = cx.global_mut::<SavedText>();
    // Turned off while the file was read.
    if !saved.on {
        return;
    }
    saved.views.entry(id).or_default().session = Some(session);
    if let Some((workspace_id, file)) = view.workspace_id.zip(file_name(view, id)) {
        run(cx, move |dir| {
            let path = dir
                .join(name(workspace_id, item_id))
                .with_extension(SESSION_PREV);
            if let Some(session) = read_session(&path)
                && write_session(dir, &file, &session)
            {
                remove(&path);
            }
        });
    }
    cx.emit(workspace::item::ItemEvent::UpdateTab);
    cx.notify();
}

pub(crate) fn session(id: EntityId, cx: &App) -> Option<&Session> {
    let saved = cx.try_global::<SavedText>()?;
    saved.views.get(&id)?.session.as_ref()
}

/// The offer was answered, one way or the other.
pub(crate) fn take_session(view: &TerminalView, cx: &mut Context<TerminalView>) -> Option<Session> {
    let id = cx.entity_id();
    session(id, cx)?;
    let entry = cx.global_mut::<SavedText>().views.get_mut(&id)?;
    let session = entry.session.take();
    if let Some(file) = file_name(view, id) {
        run(cx, move |dir| remove(&dir.join(session_file(&file))));
    }
    cx.emit(workspace::item::ItemEvent::UpdateTab);
    cx.notify();
    session
}

/// Puts the old text above the output of the shell that just started.
pub(crate) fn show_above(view: &TerminalView, cx: &mut Context<TerminalView>) {
    let id = cx.entity_id();
    let Some(above) = cx
        .try_global::<SavedText>()
        .is_some()
        .then(|| {
            cx.global_mut::<SavedText>()
                .views
                .get_mut(&id)?
                .above
                .take()
        })
        .flatten()
    else {
        return;
    };
    view.terminal
        .update(cx, |terminal, cx| terminal.put_text_above(&above, cx));
}

/// `at_startup` leaves restoring a tab to Zed's code; this adds the old text afterwards.
pub(crate) fn restore_into(view: &TerminalView, item_id: ItemId, cx: &mut Context<TerminalView>) {
    let Some(workspace_id) = view.workspace_id else {
        return;
    };
    let text = load(&view.workspace, workspace_id, item_id, cx);
    cx.spawn(async move |view, cx| {
        let (text, session) = text.await;
        view.update(cx, |view, cx| {
            if let Some(text) = text {
                restored(view, item_id, text, cx);
                show_above(view, cx);
            }
            if let Some(session) = session {
                offer_session(view, item_id, session, cx);
            }
        })
        .ok();
    })
    .detach();
}

/// Clearing a tab also clears what was saved for it.
pub(crate) fn cleared(view: &TerminalView, cx: &mut Context<TerminalView>) {
    let id = cx.entity_id();
    if cx.try_global::<SavedText>().is_none() {
        return;
    }
    if let Some(entry) = cx.global_mut::<SavedText>().views.get_mut(&id) {
        entry.paused = false;
        entry.above = None;
    }
    if let Some(file) = file_name(view, id) {
        run(cx, move |dir| remove(&dir.join(file)));
    }
}

fn clear_all(cx: &mut App) {
    for entry in cx.global_mut::<SavedText>().views.values_mut() {
        entry.paused = true;
    }
    crate::zenith_reopen::forget_text(cx);
    remove_all(cx);
}

fn remove_all(cx: &mut App) {
    let entries = cx.global_mut::<SavedText>().views.values_mut();
    let offers: Vec<_> = entries
        .filter_map(|entry| entry.session.take().and(entry.view.clone()))
        .collect();
    for view in offers {
        view.update(cx, |_, cx| {
            cx.emit(workspace::item::ItemEvent::UpdateTab);
            cx.notify();
        })
        .ok();
    }
    run(cx, |dir| remove_files(dir, |_| true));
}

fn is_old(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > KEEP_FOR))
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new(); // Nothing was saved yet.
    };
    entries.flatten().map(|entry| entry.path()).collect()
}

fn remove_files(dir: &Path, which: impl Fn(&Path) -> bool) {
    for path in files(dir).iter().filter(|path| which(path)) {
        remove(path);
    }
}

fn remove(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            log::error!("could not delete saved terminal text: {error}");
        }
        _ => {}
    }
}

/// Moves the files of the last session out of the way of this session's item ids.
fn set_aside(dir: &Path, workspace_id: WorkspaceId) {
    let prefix = format!("{}-", i64::from(workspace_id));
    let (text, rest): (Vec<_>, Vec<_>) = files(dir)
        .into_iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(&prefix))
        })
        .partition(|path| {
            path.extension()
                .is_some_and(|extension| extension == "txt" || extension == SESSION)
        });
    // Left by a tab that never came back. Its id may now belong to another tab.
    rest.iter().for_each(|path| remove(path));
    for path in text {
        let session = path
            .extension()
            .is_some_and(|extension| extension == SESSION);
        let aside = path.with_extension(if session { SESSION_PREV } else { "prev" });
        fs::rename(&path, aside).log_err();
    }
}

fn read(path: &Path) -> Option<String> {
    // Not a link, and not a pipe, which would block every later job.
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = fs::read(path).log_err()?;
    let text = clean_saved_text(&String::from_utf8_lossy(&bytes));
    (!text.trim().is_empty()).then_some(text)
}

const SESSION: &str = "session";
const SESSION_PREV: &str = "session-prev";

/// Next to the tab's text, so that everything that deletes the text deletes it too.
fn session_file(file: &str) -> PathBuf {
    Path::new(file).with_extension(SESSION)
}

fn read_session(path: &Path) -> Option<Session> {
    Session::from_json(&read(path)?)
}

fn write_session(dir: &Path, file: &str, session: &Session) -> bool {
    let json = serde_json::to_string(session).log_err();
    json.is_some_and(|json| write(dir, &session_file(file).to_string_lossy(), &json))
}

/// A folder that is there already keeps its own access rights otherwise.
fn make_private(_dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if _dir.is_dir() {
            fs::set_permissions(_dir, fs::Permissions::from_mode(0o700)).log_err();
        }
    }
}

fn write(dir: &Path, file: &str, text: &str) -> bool {
    write_private(dir, file, text).log_err().is_some()
}

/// Only the user's own account can read the folder and the files. The text goes to a new file
/// that then replaces the old one, so a crash never leaves half a text.
fn write_private(dir: &Path, file: &str, text: &str) -> io::Result<()> {
    let mut folder = fs::DirBuilder::new();
    folder.recursive(true);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
        folder.mode(0o700);
        options.mode(0o600);
    }
    folder.create(dir)?;
    let path = dir.join(file);
    let new = dir.join(format!("{file}.new"));
    remove(&new);
    io::Write::write_all(&mut options.open(&new)?, text.as_bytes())?;
    fs::rename(&new, &path)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::os::unix::fs::PermissionsExt as _;

    fn start(cx: &mut TestAppContext, dir: &Path) {
        cx.update(|cx| {
            let settings = SettingsStore::test(cx);
            cx.set_global(settings);
            init_in(dir.to_path_buf(), cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn launch_makes_the_folder_private_and_deletes_old_text(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        for (file, days) in [("1-1.txt", 31), ("1-2.prev", 31), ("1-3.txt", 29)] {
            let file = fs::File::create(dir.path().join(file)).unwrap();
            let age = Duration::from_secs(days * 24 * 60 * 60);
            file.set_modified(std::time::SystemTime::now() - age)
                .unwrap();
        }
        start(cx, dir.path());
        let mode = fs::metadata(dir.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert_eq!(files(dir.path()), [dir.path().join("1-3.txt")]);
    }

    #[gpui::test]
    async fn text_cleared_while_a_tab_comes_back_is_not_written_again(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        start(cx, dir.path());
        let workspace_id = WorkspaceId::from_i64(1);
        let path = dir.path().join("1-7.txt");
        fs::write(&path, "secret").unwrap();
        let load = cx.update(|cx| load(&WeakEntity::new_invalid(), workspace_id, 7, cx));
        assert_eq!(load.await.0.as_deref(), Some("secret"));
        // Still there under its old name, so clearing finds it.
        assert_eq!(files(dir.path()), [path.with_extension("prev")]);
        cx.update(clear_all);
        cx.run_until_parked();
        assert_eq!(files(dir.path()), Vec::<PathBuf>::new());
    }

    #[test]
    fn only_ordinary_files_of_a_sane_size_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        fs::write(&file, "text").unwrap();
        assert_eq!(read(&file).as_deref(), Some("text"));
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(read(&link), None);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        assert_eq!(read(&file), None);
    }
}
