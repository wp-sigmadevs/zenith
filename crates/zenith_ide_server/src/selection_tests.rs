//! Selection push, getCurrentSelection, getLatestSelection, getOpenEditors (06.3c). Each test
//! runs a whole workspace with a fake file system; a client is a bare outbox (no sockets).

use crate::{
    server::{CallsTap, LockDirOverride, ServerTap},
    ws::{self, Call},
};
use editor::{Editor, MultiBuffer, actions::SelectAll};
use futures::channel::{mpsc, oneshot};
use gpui::{AppContext as _, BorrowAppContext as _, Entity, TestAppContext, VisualTestContext};
use language::{Capability, Language, LanguageConfig, LanguageMatcher, Point};
use project::Project;
use serde_json::{Value, json};
use settings::SettingsStore;
use std::{ops::Range, path::PathBuf, sync::Arc, time::Duration};
use util::rel_path::rel_path;
use workspace::{AppState, MultiWorkspace, Workspace, item::test::TestItem};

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
