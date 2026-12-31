//! Selection push, getCurrentSelection, getLatestSelection, getOpenEditors (06.3c). Each test
//! runs a whole workspace with a fake file system; a client is a bare outbox (no sockets).

use crate::{
    server::{CallsTap, LockDirOverride, ServerTap},
    ws::{self, Call},
};
use editor::{Editor, MultiBuffer, actions::SelectAll};
use fs::RemoveOptions;
use futures::channel::{mpsc, oneshot};
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, EventEmitter, FocusHandle,
    Focusable, IntoElement, Render, SharedString, Task, TestAppContext, VisualTestContext,
    WeakEntity, Window,
};
use language::{Capability, Language, LanguageConfig, LanguageMatcher, Point};
use project::Project;
use serde_json::{Value, json};
use settings::SettingsStore;
use std::{ops::Range, path::PathBuf, sync::Arc, time::Duration};
use util::rel_path::rel_path;
use workspace::{
    AppState, Item, MultiWorkspace, SaveIntent, SerializableItem, Workspace, WorkspaceId,
    item::test::TestItem,
};

/// A tab saved as a terminal is, which is all the server knows a terminal by.
struct FakeTerminal(FocusHandle);

impl Focusable for FakeTerminal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl EventEmitter<()> for FakeTerminal {}

impl Render for FakeTerminal {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

impl Item for FakeTerminal {
    type Event = ();

    fn tab_content_text(&self, _: usize, _: &App) -> SharedString {
        "Terminal".into()
    }
}

impl SerializableItem for FakeTerminal {
    fn serialized_item_kind() -> &'static str {
        "Terminal"
    }

    fn cleanup(
        _: WorkspaceId,
        _: Vec<u64>,
        _: &mut Window,
        _: &mut App,
    ) -> Task<anyhow::Result<()>> {
        Task::ready(Ok(()))
    }

    fn deserialize(
        _: Entity<Project>,
        _: WeakEntity<Workspace>,
        _: WorkspaceId,
        _: u64,
        _: &mut Window,
        _: &mut App,
    ) -> Task<anyhow::Result<Entity<Self>>> {
        Task::ready(Err(anyhow::anyhow!("never restored")))
    }

    fn serialize(
        &mut self,
        _: &mut Workspace,
        _: u64,
        _: bool,
        _: &mut Context<Self>,
    ) -> Option<Task<anyhow::Result<()>>> {
        None
    }

    fn should_serialize(&self, _: &()) -> bool {
        false
    }
}

/// Opens a terminal tab and makes it the active item.
pub(crate) fn open_terminal(f: &Fixture, cx: &mut VisualTestContext) {
    f.workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(|cx| FakeTerminal(cx.focus_handle()));
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    cx.run_until_parked();
}

pub(crate) struct Fixture {
    pub(crate) workspace: Entity<Workspace>,
    pub(crate) project: Entity<Project>,
    pub(crate) calls: mpsc::Sender<Call>,
    _root: tempfile::TempDir,
}

pub(crate) async fn setup(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let root = tempfile::tempdir().unwrap();
    let ide_dir = root.path().join("ide");
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        workspace::init(app_state.clone(), cx);
        editor::init(cx);
        workspace::register_serializable_item::<FakeTerminal>(cx);
        crate::init(cx);
        cx.set_global(LockDirOverride(ide_dir));
        cx.set_global(CallsTap(Vec::new()));
        cx.set_global(ServerTap(Vec::new()));
        app_state
    });
    let fs = app_state.fs.as_fake();
    fs.insert_tree(
        "/dir",
        json!({
            "a.php": "hello world\nsecond line\n",
            "b.php": "bee\n",
            "u.php": "a\u{1F600}b\n",
            // Short lines: one line of a MiB makes the editor itself crawl.
            "big.php": format!("{}\n", "x".repeat(1023)).repeat(1025),
            ".env": "SECRET=1\n",
        }),
    )
    .await;
    fs.insert_tree("/etc", json!({ "hosts": "127.0.0.1\n" }))
        .await;
    fs.insert_tree("/other", json!({ "x.txt": "outside\n" }))
        .await;
    fs.insert_symlink("/dir/config.txt", PathBuf::from("/dir/.env"))
        .await;
    fs.insert_symlink("/dir/notes.md", PathBuf::from("/etc/hosts"))
        .await;
    fs.insert_symlink("/dir/link.php", PathBuf::from("/dir/a.php"))
        .await;
    let project = Project::test(app_state.fs.clone(), ["/dir".as_ref()], cx).await;
    project.read_with(cx, |project, _| {
        project.languages().add(Arc::new(Language::new(
            LanguageConfig {
                name: "PHP".into(),
                matcher: (LanguageMatcher {
                    path_suffixes: vec!["php".into()],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            },
            None,
        )));
    });
    let (multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .ide_server
                    .get_or_insert_default()
                    .enabled = Some(true);
            });
        });
    });
    cx.run_until_parked();
    let calls = cx.update(|_, cx| cx.global::<CallsTap>().0[0].clone());
    let fixture = Fixture {
        workspace,
        project,
        calls,
        _root: root,
    };
    (fixture, cx)
}

pub(crate) type Outbox = mpsc::Receiver<Arc<str>>;

pub(crate) fn connect(f: &mut Fixture, cx: &mut VisualTestContext) -> Outbox {
    let (tx, rx) = mpsc::channel(ws::OUTBOX);
    f.calls.try_send(Call::Ready(tx)).unwrap();
    cx.run_until_parked();
    rx
}

pub(crate) fn notes(outbox: &mut Outbox) -> Vec<Value> {
    let mut found = Vec::new();
    while let Ok(note) = outbox.try_recv() {
        found.push(serde_json::from_str(&note).unwrap());
    }
    found
}

pub(crate) fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
}

pub(crate) fn call(f: &mut Fixture, cx: &mut VisualTestContext, name: &str) -> Value {
    call_as(f, cx, "client", name)
}

pub(crate) fn call_as(
    f: &mut Fixture,
    cx: &mut VisualTestContext,
    client: &str,
    name: &str,
) -> Value {
    call_args_as(f, cx, client, name, json!({}))
}

pub(crate) fn call_args(
    f: &mut Fixture,
    cx: &mut VisualTestContext,
    name: &str,
    args: Value,
) -> Value {
    call_args_as(f, cx, "client", name, args)
}

fn call_args_as(
    f: &mut Fixture,
    cx: &mut VisualTestContext,
    client: &str,
    name: &str,
    args: Value,
) -> Value {
    let (reply, mut rx) = oneshot::channel();
    f.calls
        .try_send(Call::Tool {
            client: client.into(),
            conn: 0,
            generation: 0,
            name: name.into(),
            args,
            reply,
        })
        .unwrap();
    cx.run_until_parked();
    rx.try_recv().unwrap().unwrap()
}

pub(crate) async fn open(f: &Fixture, name: &str, cx: &mut VisualTestContext) -> Entity<Editor> {
    let id = f.project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    f.workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_path((id, rel_path(name)), None, true, window, cx)
        })
        .await
        .unwrap()
        .downcast::<Editor>()
        .unwrap()
}

/// `/other/x.txt`, which lives in a worktree the user cannot see.
pub(crate) async fn open_hidden(f: &Fixture, cx: &mut VisualTestContext) -> Entity<Editor> {
    let (worktree, path) = f
        .project
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/other/x.txt", false, cx)
        })
        .await
        .unwrap();
    let id = worktree.read_with(cx, |worktree, _| worktree.id());
    f.workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_path((id, path), None, true, window, cx)
        })
        .await
        .unwrap()
        .downcast::<Editor>()
        .unwrap()
}

pub(crate) async fn open_untitled(f: &Fixture, cx: &mut VisualTestContext) -> Entity<Editor> {
    let project = f.project.clone();
    let buffer = project.update(cx, |project, cx| {
        project.create_local_buffer("hello", None, false, cx)
    });
    f.workspace.update_in(cx, |workspace, window, cx| {
        let editor = cx.new(|cx| Editor::for_buffer(buffer, Some(project), window, cx));
        workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
        editor
    })
}

/// Opens `file` below an invisible worktree at `root`; an empty `file` is the root itself.
pub(crate) async fn open_outside(
    f: &Fixture,
    root: &str,
    file: &str,
    cx: &mut VisualTestContext,
) -> Entity<Editor> {
    let (worktree, _) = f
        .project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(root, false, cx)
        })
        .await
        .unwrap();
    let id = worktree.read_with(cx, |worktree, _| worktree.id());
    f.workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_path((id, rel_path(file)), None, true, window, cx)
        })
        .await
        .unwrap()
        .downcast::<Editor>()
        .unwrap()
}

pub(crate) const SCRATCHES: &str = "/Users/me/Library/Application Support/Zenith/scratches";

fn set_scratches(folder: &str, cx: &mut VisualTestContext) {
    let folder = folder.to_string();
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .scratches
                    .get_or_insert_default()
                    .directory = Some(folder.clone());
            });
        });
    });
    cx.run_until_parked();
}

/// Sets the scratches folder to [`SCRATCHES`] and creates it with `tree` in it.
pub(crate) async fn insert_scratches(f: &Fixture, tree: Value, cx: &mut VisualTestContext) {
    set_scratches(SCRATCHES, cx);
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    // The guard resolves both, and refuses every scratch without them.
    for folder in [paths::home_dir(), paths::data_dir()] {
        fs.as_fake().insert_tree(folder, json!({})).await;
    }
    fs.as_fake().insert_tree(SCRATCHES, tree).await;
    cx.run_until_parked();
}

async fn insert_link(f: &Fixture, link: &str, target: &str, cx: &mut VisualTestContext) {
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_symlink(link, PathBuf::from(target))
        .await;
    cx.run_until_parked();
}

/// One editor over the first rows of each named file.
pub(crate) async fn open_multi(
    f: &Fixture,
    names: &[&str],
    cx: &mut VisualTestContext,
) -> Entity<Editor> {
    let mut buffers = Vec::new();
    for name in names {
        let path = format!("/dir/{name}");
        let buffer = f
            .project
            .update(cx, |project, cx| project.open_local_buffer(path, cx))
            .await
            .unwrap();
        buffers.push(buffer);
    }
    let multi = cx.new(|cx| {
        let mut multi = MultiBuffer::new(Capability::ReadWrite);
        for buffer in buffers {
            multi.set_excerpts_for_buffer(buffer, [Point::new(0, 0)..Point::new(0, 3)], 0, cx);
        }
        multi
    });
    let project = f.project.clone();
    f.workspace.update_in(cx, |workspace, window, cx| {
        let editor = cx.new(|cx| Editor::for_multibuffer(multi, Some(project), window, cx));
        workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
        editor
    })
}

pub(crate) fn select(editor: &Entity<Editor>, cx: &mut VisualTestContext, range: Range<Point>) {
    editor.update_in(cx, |editor, window, cx| {
        editor.change_selections(Default::default(), window, cx, |s| s.select_ranges([range]));
    });
}

pub(crate) fn select_all(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    editor.update_in(cx, |editor, window, cx| {
        editor.select_all(&SelectAll, window, cx);
    });
}

fn failure(message: &str) -> Value {
    json!({"success": false, "message": message})
}

fn selection_changed(params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "selection_changed", "params": params})
}

#[gpui::test]
async fn notify_selection(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(0, 0)..Point::new(0, 5));
    settle(cx);
    assert_eq!(
        notes(&mut outbox),
        [json!({
            "jsonrpc": "2.0",
            "method": "selection_changed",
            "params": {
                "text": "hello",
                "filePath": "/dir/a.php",
                "fileUrl": "file:///dir/a.php",
                "selection": {
                    "start": {"line": 0, "character": 0},
                    "end": {"line": 0, "character": 5},
                    "isEmpty": false,
                },
            },
        })]
    );
}

#[gpui::test]
async fn notify_cursor_only(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(1, 3)..Point::new(1, 3));
    settle(cx);
    let found = notes(&mut outbox);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["params"]["text"], "");
    assert_eq!(
        found[0]["params"]["selection"],
        json!({
            "start": {"line": 1, "character": 3},
            "end": {"line": 1, "character": 3},
            "isEmpty": true,
        })
    );
}

#[gpui::test]
async fn notify_utf16(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let u = open(&f, "u.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    // `b` sits after one byte of `a` and four bytes of the emoji.
    select(&u, cx, Point::new(0, 5)..Point::new(0, 6));
    settle(cx);
    let found = notes(&mut outbox);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["params"]["text"], "b");
    assert_eq!(
        found[0]["params"]["selection"]["start"],
        json!({"line": 0, "character": 3})
    );
    assert_eq!(
        found[0]["params"]["selection"]["end"],
        json!({"line": 0, "character": 4})
    );
}

#[gpui::test]
async fn notify_debounced(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(0, 0)..Point::new(0, 1));
    cx.executor().advance_clock(Duration::from_millis(30));
    select(&a, cx, Point::new(0, 0)..Point::new(0, 2));
    cx.executor().advance_clock(Duration::from_millis(30));
    select(&a, cx, Point::new(0, 0)..Point::new(0, 3));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(99));
    cx.run_until_parked();
    assert_eq!(notes(&mut outbox), Vec::<Value>::new(), "still waiting");
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    let found = notes(&mut outbox);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["params"]["text"], "hel");
}

#[gpui::test]
async fn notify_on_ready(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    let found = notes(&mut outbox);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["method"], "selection_changed");
    assert_eq!(found[0]["params"]["filePath"], "/dir/a.php");
    assert_eq!(found[0]["params"]["selection"]["isEmpty"], true);
}

#[gpui::test]
async fn notify_skips_private(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let env = open(&f, ".env", cx).await;
    let mut outbox = connect(&mut f, cx);
    select(&env, cx, Point::new(0, 0)..Point::new(0, 6));
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is private")
    );
}

/// `/dir/.git/config`, which the project scan excludes: private to every tool.
pub(crate) async fn insert_git_config(f: &Fixture, cx: &mut VisualTestContext) {
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_tree(
            "/dir/.git",
            json!({ "config": "url = https://tok@example.com/r.git\n" }),
        )
        .await;
    fs.as_fake()
        .insert_symlink("/dir/gitlink", PathBuf::from("/dir/.git/config"))
        .await;
    cx.run_until_parked();
}

#[gpui::test]
async fn excluded_path_is_private_for_selection_and_tabs(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_git_config(&f, cx).await;
    open(&f, "b.php", cx).await;
    let git = open(&f, ".git/config", cx).await;
    let mut outbox = connect(&mut f, cx);
    select(&git, cx, Point::new(0, 0)..Point::new(0, 6));
    settle(cx);
    // The excluded editor is active: nothing at all is pushed.
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is private")
    );
    let tabs = call(&mut f, cx, "getOpenEditors");
    let uris: Vec<&str> = tabs["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tab| tab["uri"].as_str().unwrap())
        .collect();
    assert_eq!(uris, ["file:///dir/b.php"]);
}

#[gpui::test]
async fn notify_skips_outside(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_hidden(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
}

const SCRATCH: &str = "/Users/me/Library/Application Support/Zenith/scratches/scratch.php";
const SCRATCH_URI: &str =
    "file:///Users/me/Library/Application%20Support/Zenith/scratches/scratch.php";
const SCRATCH_ONE: &str = "/Users/me/Library/Application Support/Zenith/scratches/one.php";
const SCRATCH_X: &str = "/Users/me/Library/Application Support/Zenith/scratches/x.txt";

async fn open_scratch(f: &Fixture, cx: &mut VisualTestContext) -> Entity<Editor> {
    insert_scratches(f, json!({ "scratch.php": "one\ntwo words\nthree\n" }), cx).await;
    open_outside(f, SCRATCHES, "scratch.php", cx).await
}

async fn open_x(f: &Fixture, cx: &mut VisualTestContext) -> Entity<Editor> {
    insert_scratches(f, json!({ "x.txt": "outside\n" }), cx).await;
    open_outside(f, SCRATCHES, "x.txt", cx).await
}

#[gpui::test]
async fn notify_reports_scratch_file(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(
        &f,
        json!({ "scratch.php": "one\ntwo words\nthree\n", "one.php": "solo\n" }),
        cx,
    )
    .await;
    // A scratch opened as a single file, before anything holds the whole folder.
    open_outside(&f, SCRATCH_ONE, "", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection")["filePath"],
        SCRATCH_ONE
    );
    let scratch = open_outside(&f, SCRATCHES, "scratch.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&scratch, cx, Point::new(1, 0)..Point::new(1, 3));
    settle(cx);
    let range = json!({
        "start": {"line": 1, "character": 0},
        "end": {"line": 1, "character": 3},
        "isEmpty": false,
    });
    assert_eq!(
        notes(&mut outbox),
        [selection_changed(json!({
            "text": "two",
            "filePath": SCRATCH,
            "fileUrl": SCRATCH_URI,
            "selection": range,
        }))]
    );
    let found = json!({
        "success": true,
        "text": "two",
        "filePath": SCRATCH,
        "selection": range,
    });
    assert_eq!(call(&mut f, cx, "getCurrentSelection"), found);
    assert_eq!(call(&mut f, cx, "getLatestSelection"), found);
}

/// With no folder set, the scratches folder is the one in the data dir.
#[gpui::test]
async fn default_scratches_folder_is_shared(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let folder = paths::data_dir().join("scratches");
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_tree(&folder, json!({ "a.txt": "a\n" }))
        .await;
    cx.run_until_parked();
    open_outside(&f, folder.to_str().unwrap(), "a.txt", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection")["filePath"],
        folder.join("a.txt").to_str().unwrap()
    );
}

/// Reporting a scratch's selection opens no tool to its path.
#[gpui::test]
async fn reported_outside_file_stays_refused_to_tools(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open_scratch(&f, cx).await;
    assert_eq!(call(&mut f, cx, "getCurrentSelection")["filePath"], SCRATCH);
    assert_eq!(
        call_args(&mut f, cx, "openFile", json!({ "filePath": SCRATCH })),
        failure("path is outside the project")
    );
    assert_eq!(
        call_args(&mut f, cx, "getDiagnostics", json!({ "uri": SCRATCH_URI })),
        failure("path is outside the project")
    );
    let diff = call_args(
        &mut f,
        cx,
        "openDiff",
        json!({
            "old_file_path": SCRATCH,
            "new_file_path": SCRATCH,
            "new_file_contents": "new\n",
            "tab_name": "t",
        }),
    );
    assert_eq!(diff["isError"], true);
    assert_eq!(diff["content"][0]["text"], "path is outside the project");
    assert_eq!(call(&mut f, cx, "getOpenEditors"), json!({"tabs": []}));
}

/// Not scratches: a sibling folder, a link that leaves the scratches folder, a link into it from
/// elsewhere, and a file elsewhere with a private name.
#[gpui::test]
async fn only_scratches_are_shared_outside(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(&f, json!({ "links": {}, "real.txt": "in\n" }), cx).await;
    let old = format!("{SCRATCHES}-old");
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_tree(&old, json!({ "old.txt": "old\n" }))
        .await;
    fs.as_fake()
        .insert_tree("/outside", json!({ "real.txt": "out\n", ".env": "S=1\n" }))
        .await;
    insert_link(
        &f,
        &format!("{SCRATCHES}/links/out.txt"),
        "/outside/real.txt",
        cx,
    )
    .await;
    insert_link(&f, "/outside/in.txt", &format!("{SCRATCHES}/real.txt"), cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    for (root, file) in [
        (old.as_str(), "old.txt"),
        (SCRATCHES, "links/out.txt"),
        ("/outside", "in.txt"),
        ("/outside", ".env"),
    ] {
        let editor = open_outside(&f, root, file, cx).await;
        select_all(&editor, cx);
        settle(cx);
        assert_eq!(notes(&mut outbox), Vec::<Value>::new(), "{root} {file}");
        assert_eq!(
            call(&mut f, cx, "getCurrentSelection"),
            failure("path is outside the project"),
            "{root} {file}"
        );
    }
}

/// Scratches that are private: by name, by a folder above them, or by what a link points to.
#[gpui::test]
async fn private_scratches_are_refused(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(
        &f,
        json!({
            ".env": "SECRET=2\n",
            ".env.d": { "notes.txt": "deep\n" },
            "links": {},
            "real.txt": "plain\n",
            "repo": { ".git": { "config": "[core]\n" } },
        }),
        cx,
    )
    .await;
    for (link, target) in [("secret.txt", ".env"), (".env.link", "real.txt")] {
        insert_link(
            &f,
            &format!("{SCRATCHES}/links/{link}"),
            &format!("{SCRATCHES}/{target}"),
            cx,
        )
        .await;
    }
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    // The two roots below the folder come first: later they would be found inside it.
    for (root, file) in [
        (format!("{SCRATCHES}/.env.d"), "notes.txt"),
        (format!("{SCRATCHES}/repo/.git/config"), ""),
        (SCRATCHES.to_string(), ".env"),
        (SCRATCHES.to_string(), "links/secret.txt"),
        (SCRATCHES.to_string(), "links/.env.link"),
    ] {
        let editor = open_outside(&f, &root, file, cx).await;
        select_all(&editor, cx);
        settle(cx);
        assert_eq!(notes(&mut outbox), Vec::<Value>::new(), "{root} {file}");
        for tool in ["getCurrentSelection", "getLatestSelection"] {
            assert_eq!(
                call(&mut f, cx, tool),
                failure("path is private"),
                "{tool} {root} {file}"
            );
        }
    }
}

/// A user glob that starts at a folder holds for a folder of that name among the scratches.
#[gpui::test]
async fn outside_private_glob_that_starts_at_a_folder(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.project.worktree.private_files =
                    Some(settings::ExtendingVec(vec!["secret/**".into()]));
            });
        });
    });
    insert_scratches(
        &f,
        json!({ "secret": { "key.txt": "k\n" }, "links": {} }),
        cx,
    )
    .await;
    insert_link(
        &f,
        &format!("{SCRATCHES}/links/plain.txt"),
        &format!("{SCRATCHES}/secret/key.txt"),
        cx,
    )
    .await;
    for (root, file) in [
        (format!("{SCRATCHES}/secret"), "key.txt"),
        (SCRATCHES.to_string(), "links/plain.txt"),
    ] {
        open_outside(&f, &root, file, cx).await;
        assert_eq!(
            call(&mut f, cx, "getCurrentSelection"),
            failure("path is private"),
            "{root} {file}"
        );
    }
}

/// A project folder among the scratches: a link to one of its files obeys the project's rules.
#[gpui::test]
async fn scratch_link_into_a_project_obeys_its_rules(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(
        &f,
        json!({
            "links": {},
            "repo": {
                ".zed": { "settings.json": r#"{ "private_files": ["secret/**"] }"# },
                "secret": { "key.txt": "k\n" },
            },
        }),
        cx,
    )
    .await;
    f.project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(format!("{SCRATCHES}/repo"), true, cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
    let links = format!("{SCRATCHES}/links");
    insert_link(
        &f,
        &format!("{links}/plain.txt"),
        &format!("{SCRATCHES}/repo/secret/key.txt"),
        cx,
    )
    .await;
    open_outside(&f, &links, "plain.txt", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is private")
    );
}

#[gpui::test]
async fn latest_outside_selection_ends_at_another_editor(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let b = open(&f, "b.php", cx).await;
    let x = open_x(&f, cx).await;
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    assert_eq!(call(&mut f, cx, "getLatestSelection")["text"], "out");
    // b.php becomes active and nothing is selected in it: x.txt stays the latest editor.
    f.workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_item(&b, true, true, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        call(&mut f, cx, "getLatestSelection"),
        failure("path is outside the project")
    );
    // A terminal does not bring back a scratch that was left.
    open_terminal(&f, cx);
    assert_eq!(
        call(&mut f, cx, "getLatestSelection"),
        failure("path is outside the project")
    );
    let mut late = connect(&mut f, cx);
    assert_eq!(notes(&mut late), Vec::<Value>::new());
    // Back on the scratch, then to the terminal: it keeps it.
    f.workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_item(&x, true, true, window, cx);
    });
    cx.run_until_parked();
    open_terminal(&f, cx);
    let latest = call(&mut f, cx, "getLatestSelection");
    assert_eq!(latest["filePath"], SCRATCH_X);
    assert_eq!(latest["text"], "out");
    let mut late = connect(&mut f, cx);
    assert_eq!(notes(&mut late)[0]["params"]["filePath"], SCRATCH_X);
}

/// A tab that is neither an editor nor a terminal, such as the settings page.
#[gpui::test]
async fn any_other_tab_ends_the_scratch_selection(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    // Left before the debounce ran out: the new selection is not pushed, and the one sent on
    // connecting is taken back.
    open_other_tab(&f, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), [x_withdrawn(0)]);
    assert_eq!(
        call(&mut f, cx, "getLatestSelection"),
        failure("path is outside the project")
    );
    let mut late = connect(&mut f, cx);
    assert_eq!(notes(&mut late), Vec::<Value>::new());
}

/// A tab that is neither an editor nor a terminal, made the active item.
fn open_other_tab(f: &Fixture, cx: &mut VisualTestContext) {
    f.workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    cx.run_until_parked();
}

/// What takes back the pushed selection of `x.txt`, which started at `character` of line 0.
fn x_withdrawn(character: u32) -> Value {
    let point = json!({"line": 0, "character": character});
    selection_changed(json!({
        "text": "",
        "filePath": SCRATCH_X,
        "fileUrl": "file:///Users/me/Library/Application%20Support/Zenith/scratches/x.txt",
        "selection": {"start": point, "end": point, "isEmpty": true},
    }))
}

fn paths_of(notes: Vec<Value>) -> Vec<Value> {
    notes
        .into_iter()
        .map(|note| note["params"]["filePath"].clone())
        .collect()
}

fn activate(f: &Fixture, editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    f.workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_item(editor, true, true, window, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn leaving_a_pushed_scratch_takes_it_back_once(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    let mut first = connect(&mut f, cx);
    select(&x, cx, Point::new(0, 1)..Point::new(0, 3));
    settle(cx);
    let mut late = connect(&mut f, cx);
    notes(&mut first);
    notes(&mut late);
    open_other_tab(&f, cx);
    assert_eq!(notes(&mut first), [x_withdrawn(1)]);
    assert_eq!(notes(&mut late), [x_withdrawn(1)]);
    open_other_tab(&f, cx);
    settle(cx);
    assert_eq!(notes(&mut first), Vec::<Value>::new());
}

/// A next file that is pushed replaces the scratch; one that is refused does not.
#[gpui::test]
async fn a_next_file_takes_the_scratch_back_only_when_not_pushed(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    open(&f, ".env", cx).await;
    settle(cx);
    assert_eq!(notes(&mut outbox), [x_withdrawn(0)]);
    activate(&f, &x, cx);
    settle(cx);
    notes(&mut outbox);
    open(&f, "b.php", cx).await;
    settle(cx);
    assert_eq!(paths_of(notes(&mut outbox)), ["/dir/b.php"]);
    open_other_tab(&f, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn nothing_is_taken_back_without_a_push_or_for_a_terminal(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut outbox = connect(&mut f, cx);
    let x = open_x(&f, cx).await;
    // Left before the debounce ran out: nothing was pushed.
    open_other_tab(&f, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    activate(&f, &x, cx);
    settle(cx);
    assert_eq!(paths_of(notes(&mut outbox)), [SCRATCH_X]);
    open_terminal(&f, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn only_clients_that_got_the_scratch_are_told_to_drop_it(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    let mut told = connect(&mut f, cx);
    let b = open(&f, "b.php", cx).await;
    select(&b, cx, Point::new(0, 0)..Point::new(0, 3));
    settle(cx);
    activate(&f, &x, cx);
    settle(cx);
    open_terminal(&f, cx);
    // Connecting at the terminal gets the latest selection, which is `b.php`'s.
    let mut other = connect(&mut f, cx);
    assert_eq!(paths_of(notes(&mut other)), ["/dir/b.php"]);
    notes(&mut told);
    open_other_tab(&f, cx);
    assert_eq!(notes(&mut told), [x_withdrawn(0)]);
    assert_eq!(notes(&mut other), Vec::<Value>::new());
}

/// The kept copies of the outboxes must not hold a forgotten connection open.
#[gpui::test]
async fn forgetting_approvals_lets_the_scratch_outboxes_go(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open_x(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let server = cx
        .update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .expect("server is alive");
    server.update(cx, |server, cx| server.forget_approvals(cx));
    cx.run_until_parked();
    assert!(matches!(outbox.try_recv(), Err(mpsc::TryRecvError::Closed)));
}

/// The test still holds the editor, as a Markdown preview would.
#[gpui::test]
async fn a_scratch_closed_at_a_terminal_is_left(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    settle(cx);
    open_terminal(&f, cx);
    // The control: still open behind the terminal.
    assert_eq!(call(&mut f, cx, "getLatestSelection")["text"], "out");
    notes(&mut outbox);
    let pane = f
        .workspace
        .read_with(cx, |workspace, _| workspace.active_pane().clone());
    pane.update_in(cx, |pane, window, cx| {
        pane.close_item_by_id(x.entity_id(), SaveIntent::Skip, window, cx)
    })
    .await
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        call(&mut f, cx, "getLatestSelection"),
        failure("path is outside the project")
    );
    assert_eq!(notes(&mut outbox), [x_withdrawn(0)]);
}

/// The path check takes several steps; the user leaves after the first.
#[gpui::test]
async fn a_scratch_left_during_the_check_is_not_reported(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    cx.run_until_parked();
    let (reply, mut rx) = oneshot::channel();
    f.calls
        .try_send(Call::Tool {
            client: "client".into(),
            conn: 0,
            generation: 0,
            name: "getLatestSelection".into(),
            args: json!({}),
            reply,
        })
        .unwrap();
    cx.executor().tick();
    open_other_tab(&f, cx);
    let found = rx.try_recv().unwrap().unwrap();
    assert_eq!(found, failure("path is outside the project"));
}

/// The control of the one above: a terminal is where Claude Code is asked from.
#[gpui::test]
async fn terminal_tab_keeps_the_scratch_selection(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let x = open_x(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    open_terminal(&f, cx);
    settle(cx);
    let sent: Vec<Value> = notes(&mut outbox)
        .into_iter()
        .map(|note| note["params"]["text"].clone())
        .collect();
    assert_eq!(sent, ["out"]);
    assert_eq!(call(&mut f, cx, "getLatestSelection")["text"], "out");
    let mut late = connect(&mut f, cx);
    assert_eq!(notes(&mut late)[0]["params"]["filePath"], SCRATCH_X);
}

/// `/`, the home folder and a folder above Zenith's data are not scratches folders: nothing
/// outside the project is shared, not even a file of the default one.
#[gpui::test]
async fn too_wide_scratches_folder_shares_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open_x(&f, cx).await;
    // The control: the folder that holds it shares it.
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection")["filePath"],
        SCRATCH_X
    );
    let above_data = paths::data_dir()
        .parent()
        .and_then(|folder| folder.to_str())
        .expect("the data folder has a parent")
        .to_string();
    let home = paths::home_dir().to_str().expect("utf-8 home").to_string();
    for folder in ["/".to_string(), home.clone(), above_data.clone()] {
        set_scratches(&folder, cx);
        assert_eq!(
            call(&mut f, cx, "getCurrentSelection"),
            failure("path is outside the project"),
            "{folder}"
        );
    }
    set_scratches(SCRATCHES, cx);
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    // Without the data folder there is nothing to compare with: nothing is shared.
    fs.remove_dir(
        paths::data_dir(),
        RemoveOptions {
            recursive: true,
            ignore_if_not_exists: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
    // A data folder that is a link elsewhere: the folder above the link is still refused.
    fs.as_fake().insert_tree("/elsewhere/data", json!({})).await;
    insert_link(
        &f,
        paths::data_dir().to_str().expect("utf-8 data folder"),
        "/elsewhere/data",
        cx,
    )
    .await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection")["filePath"],
        SCRATCH_X
    );
    fs.as_fake()
        .insert_file(format!("{above_data}/notes.txt"), b"mine\n".to_vec())
        .await;
    set_scratches(&above_data, cx);
    open_outside(&f, &above_data, "notes.txt", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
    // A file that does lie in the home folder is refused too.
    fs.as_fake()
        .insert_file(format!("{home}/notes.txt"), b"mine\n".to_vec())
        .await;
    set_scratches(&home, cx);
    open_outside(&f, &home, "notes.txt", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
    // A link with a narrow name that resolves to a wide folder.
    insert_link(&f, "/shortcut", &home, cx).await;
    set_scratches("/shortcut", cx);
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
}

#[gpui::test]
async fn outside_link_keeps_its_path_and_needs_a_target(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(&f, json!({ "links": {}, "real.txt": "plain\n" }), cx).await;
    let link = format!("{SCRATCHES}/links/shortcut.txt");
    insert_link(&f, &link, &format!("{SCRATCHES}/real.txt"), cx).await;
    open_outside(&f, SCRATCHES, "links/shortcut.txt", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection")["filePath"],
        link.as_str()
    );
    insert_link(&f, &link, "/nowhere", cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
}

#[gpui::test]
async fn outside_file_in_inactive_tab_is_not_reported(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open_x(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    // The control: while it is active it is reported.
    assert_eq!(notes(&mut outbox)[0]["params"]["filePath"], SCRATCH_X);
    let b = open(&f, "b.php", cx).await;
    select(&b, cx, Point::new(0, 0)..Point::new(0, 3));
    settle(cx);
    let sent: Vec<Value> = notes(&mut outbox)
        .into_iter()
        .map(|note| note["params"]["filePath"].clone())
        .collect();
    assert_eq!(sent, ["/dir/b.php"]);
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection")["filePath"],
        "/dir/b.php"
    );
    assert_eq!(
        call(&mut f, cx, "getLatestSelection")["filePath"],
        "/dir/b.php"
    );
    // A client that connects now is told the active file only.
    let mut late = connect(&mut f, cx);
    let sent: Vec<Value> = notes(&mut late)
        .into_iter()
        .map(|note| note["params"]["filePath"].clone())
        .collect();
    assert_eq!(sent, ["/dir/b.php"]);
}

#[gpui::test]
async fn notify_skips_symlink_escape(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let notes_md = open(&f, "notes.md", cx).await;
    let mut outbox = connect(&mut f, cx);
    select(&notes_md, cx, Point::new(0, 0)..Point::new(0, 3));
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
}

#[gpui::test]
async fn notify_multibuffer_private_excerpt(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let multi = open_multi(&f, &["a.php", ".env"], cx).await;
    let mut outbox = connect(&mut f, cx);
    select_all(&multi, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is private")
    );
}

#[gpui::test]
async fn notify_untitled(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let untitled = open_untitled(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    select_all(&untitled, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("path is outside the project")
    );
}

#[gpui::test]
async fn selection_spanning_two_files(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let multi = open_multi(&f, &["a.php", "b.php"], cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select_all(&multi, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("selection spans more than one file")
    );
}

#[gpui::test]
async fn selection_over_cap(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let big = open(&f, "big.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select_all(&big, cx);
    settle(cx);
    assert_eq!(notes(&mut outbox), Vec::<Value>::new());
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("selection too large")
    );
}

#[gpui::test]
async fn current_selection_no_editor(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("No active editor found")
    );
}

#[gpui::test]
async fn current_selection_ok(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(0, 0)..Point::new(0, 5));
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        json!({
            "success": true,
            "text": "hello",
            "filePath": "/dir/a.php",
            "selection": {
                "start": {"line": 0, "character": 0},
                "end": {"line": 0, "character": 5},
                "isEmpty": false,
            },
        })
    );
}

#[gpui::test]
async fn latest_selection(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    assert_eq!(
        call(&mut f, cx, "getLatestSelection"),
        failure("No selection available")
    );
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(0, 0)..Point::new(0, 5));
    f.workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        call(&mut f, cx, "getCurrentSelection"),
        failure("No active editor found")
    );
    let latest = call(&mut f, cx, "getLatestSelection");
    assert_eq!(latest["success"], true);
    assert_eq!(latest["text"], "hello");
    assert_eq!(latest["filePath"], "/dir/a.php");
}

#[gpui::test]
async fn latest_selection_rechecks_privacy_at_call_time(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(0, 0)..Point::new(0, 5));
    f.workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(call(&mut f, cx, "getLatestSelection")["success"], true);
    // a.php becomes a link to .env after it was last selected.
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_symlink("/dir/a.php", PathBuf::from("/dir/.env"))
        .await;
    cx.run_until_parked();
    assert_eq!(
        call(&mut f, cx, "getLatestSelection"),
        failure("path is private")
    );
}

#[gpui::test]
async fn open_editors(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut b = None;
    for name in ["a.php", "b.php", ".env", "config.txt", "a.php"] {
        let editor = open(&f, name, cx).await;
        if name == "b.php" {
            b = Some(editor);
        }
    }
    b.unwrap().update_in(cx, |editor, window, cx| {
        editor.insert("x", window, cx);
    });
    assert_eq!(
        call(&mut f, cx, "getOpenEditors"),
        json!({"tabs": [
            {
                "uri": "file:///dir/a.php",
                "isActive": true,
                "label": "a.php",
                "languageId": "php",
                "isDirty": false,
            },
            {
                "uri": "file:///dir/b.php",
                "isActive": false,
                "label": "b.php",
                "languageId": "php",
                "isDirty": true,
            },
        ]})
    );
}

#[gpui::test]
async fn open_editors_skips_outside(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open(&f, "b.php", cx).await;
    open_hidden(&f, cx).await;
    open(&f, "notes.md", cx).await;
    let tabs = call(&mut f, cx, "getOpenEditors");
    let uris: Vec<&str> = tabs["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tab| tab["uri"].as_str().unwrap())
        .collect();
    assert_eq!(uris, ["file:///dir/b.php"]);
}

#[gpui::test]
async fn clients_pruned_on_ready(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for _ in 0..3 {
        drop(connect(&mut f, cx));
    }
    let _live = connect(&mut f, cx);
    let count = cx.update(|_, cx| {
        let server = cx.global::<ServerTap>().0[0].upgrade().unwrap();
        server.read(cx).client_count()
    });
    assert_eq!(count, 1);
}
