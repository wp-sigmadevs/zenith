//! openFile (06.6b), and the deadline around both file tools. Each test runs a whole workspace
//! with a fake file system, like `selection_tests`.

use crate::{
    open_file::{AfterSearch, find_span},
    selection_tests::{Fixture, call_args, open, open_multi, setup},
    server::{CallOutcome, ServerTap},
    tools::Stall,
    ws::Call,
};
use editor::Editor;
use futures::channel::oneshot;
use gpui::{Entity, TestAppContext, VisualTestContext};
use language::Point;
use serde_json::{Value, json};
use std::time::Duration;

fn refused(message: &str) -> Value {
    json!({"success": false, "message": message})
}

fn open_file(f: &mut Fixture, cx: &mut VisualTestContext, args: Value) -> Value {
    call_args(f, cx, "openFile", args)
}

fn opened(path: &str) -> Value {
    Value::String(format!("Opened file: {path}"))
}

fn item_count(f: &Fixture, cx: &mut VisualTestContext) -> usize {
    f.workspace
        .read_with(cx, |workspace, cx| workspace.items(cx).count())
}

fn active_editor(f: &Fixture, cx: &mut VisualTestContext) -> Entity<Editor> {
    f.workspace.read_with(cx, |workspace, cx| {
        workspace
            .active_item(cx)
            .unwrap()
            .act_as::<Editor>(cx)
            .unwrap()
    })
}

/// The project path of the active tab.
fn active_path(f: &Fixture, cx: &mut VisualTestContext) -> String {
    f.workspace.read_with(cx, |workspace, cx| {
        let path = workspace.active_item(cx).unwrap().project_path(cx).unwrap();
        path.path.as_unix_str().to_string()
    })
}

/// The newest selection as `(start row, start column, end row, end column)`.
fn selection(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> (u32, u32, u32, u32) {
    editor.update(cx, |editor, cx| {
        let snapshot = editor.display_snapshot(cx);
        let newest = editor.selections.newest::<Point>(&snapshot);
        (
            newest.start.row,
            newest.start.column,
            newest.end.row,
            newest.end.column,
        )
    })
}

async fn insert_file(f: &Fixture, cx: &mut VisualTestContext, path: &str, contents: Vec<u8>) {
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake().insert_file(path, contents).await;
    cx.run_until_parked();
}

#[test]
fn find_span_cases() {
    let text = "hello world\nsecond line\n";
    let cases: [(&str, Option<&str>, bool, Option<std::ops::Range<usize>>); 9] = [
        ("o", None, false, Some(4..5)),
        ("world", Some("line"), false, Some(6..23)),
        ("hello", None, true, Some(0..11)),
        ("world", Some("nope"), false, Some(6..11)),
        ("second", Some("hello"), false, Some(12..18)),
        ("nope", None, false, None),
        ("", None, false, None),
        ("world", Some("sec"), true, Some(6..23)),
        ("hello", Some(""), false, Some(0..5)),
    ];
    for (start, end, eol, expected) in cases {
        assert_eq!(
            find_span(text, start, end, eol),
            expected,
            "{start:?} {end:?}"
        );
    }
    assert_eq!(find_span("a\u{1F600}b\n", "b", None, false), Some(5..6));
}

#[gpui::test]
async fn open_file_selects_start_text(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let args = json!({"filePath": "/dir/a.php", "startText": "o", "makeFrontmost": true});
    assert_eq!(open_file(&mut f, cx, args), opened("/dir/a.php"));
    assert_eq!(active_path(&f, cx), "a.php");
    assert_eq!(selection(&active_editor(&f, cx), cx), (0, 4, 0, 5));
}

#[gpui::test]
async fn open_file_span_and_eol(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let args = json!({"filePath": "/dir/a.php", "startText": "world", "endText": "line"});
    open_file(&mut f, cx, args);
    assert_eq!(selection(&active_editor(&f, cx), cx), (0, 6, 1, 11));
    let args = json!({"filePath": "/dir/a.php", "startText": "hello", "selectToEndOfLine": true});
    open_file(&mut f, cx, args);
    assert_eq!(selection(&active_editor(&f, cx), cx), (0, 0, 0, 11));
}

#[gpui::test]
async fn open_file_missing_start_text(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let args = json!({"filePath": "/dir/a.php", "startText": "nope"});
    assert_eq!(open_file(&mut f, cx, args), opened("/dir/a.php"));
    assert_eq!(selection(&active_editor(&f, cx), cx), (0, 0, 0, 0));
}

/// An edit between the snapshot the search ran on and the moment the selection is applied must
/// not leave a selection built from the old text (wrong text, or a point past the row's end).
#[gpui::test]
async fn open_file_skips_stale_selection(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open(&f, "a.php", cx).await;
    let editor = active_editor(&f, cx);
    let buffer = editor.read_with(cx, |editor, cx| {
        editor.buffer().read(cx).as_singleton().unwrap()
    });
    cx.update(|_, cx| {
        cx.set_global(AfterSearch(std::rc::Rc::new(move |cx| {
            buffer.update(cx, |buffer, cx| {
                buffer.edit([(0..0, "xx\n")], None, cx);
            });
        })));
    });
    let args = json!({"filePath": "/dir/a.php", "startText": "second", "endText": "line"});
    assert_eq!(open_file(&mut f, cx, args), opened("/dir/a.php"));
    // The stale span would select row 1 ("hello world", 1:0-1:11) of the edited text. Only the
    // hook's own insert moved the cursor, to just after the inserted "xx\n".
    assert_eq!(selection(&editor, cx), (1, 0, 1, 0));
}

#[gpui::test]
async fn open_file_not_frontmost(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    open(&f, "b.php", cx).await;
    let args = json!({"filePath": "/dir/a.php", "makeFrontmost": false});
    assert_eq!(
        open_file(&mut f, cx, args),
        json!({"success": true, "filePath": "/dir/a.php", "languageId": "php", "lineCount": 3})
    );
    assert_eq!(active_path(&f, cx), "b.php");
}

#[gpui::test]
async fn open_file_outside(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let before = item_count(&f, cx);
    for raw in ["/etc/hosts", "/other/x.txt", "/dir/notes.md", "a.php"] {
        let reply = open_file(&mut f, cx, json!({ "filePath": raw }));
        assert_eq!(reply, refused("path is outside the project"), "{raw}");
    }
    assert_eq!(item_count(&f, cx), before);
}

#[gpui::test]
async fn open_file_private(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_file(&f, cx, "/dir/wp-config.php", b"<?php\n".to_vec()).await;
    let before = item_count(&f, cx);
    for raw in ["/dir/.env", "/dir/config.txt", "/dir/wp-config.php"] {
        let reply = open_file(&mut f, cx, json!({ "filePath": raw }));
        assert_eq!(reply, refused("path is private"), "{raw}");
    }
    assert_eq!(item_count(&f, cx), before);
}

#[gpui::test]
async fn open_file_excluded_path_is_private(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_tree(
            "/dir/.git",
            json!({ "config": "url = https://tok@example.com\n" }),
        )
        .await;
    cx.run_until_parked();
    let before = item_count(&f, cx);
    let reply = open_file(&mut f, cx, json!({ "filePath": "/dir/.git/config" }));
    assert_eq!(reply, refused("path is private"));
    assert_eq!(item_count(&f, cx), before);
}

#[gpui::test]
async fn open_file_parent_dir(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let reply = open_file(&mut f, cx, json!({"filePath": "/dir/../etc/hosts"}));
    assert_eq!(reply, refused("path must not contain .."));
}

#[gpui::test]
async fn open_file_invalid_args(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let bad = [
        json!({}),
        json!({"filePath": 5}),
        json!({"filePath": "/dir/a.php", "startText": 5}),
        json!({"filePath": "/dir/a.php", "endText": true}),
        json!({"filePath": "/dir/a.php", "preview": "yes"}),
        json!({"filePath": "/dir/a.php", "selectToEndOfLine": 1}),
        json!({"filePath": "/dir/a.php", "makeFrontmost": "no"}),
        json!([1]),
    ];
    let before = item_count(&f, cx);
    for args in bad {
        assert_eq!(
            open_file(&mut f, cx, args.clone()),
            refused("invalid arguments"),
            "{args}"
        );
    }
    assert_eq!(item_count(&f, cx), before);
}

#[gpui::test]
async fn open_file_directory(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let before = item_count(&f, cx);
    let reply = open_file(&mut f, cx, json!({"filePath": "/dir"}));
    assert_eq!(reply, refused("path is not a file"));
    assert_eq!(item_count(&f, cx), before);
}

#[gpui::test]
async fn open_file_too_large(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_file(&f, cx, "/dir/huge.php", vec![b'x'; (16 << 20) + 1]).await;
    let before = item_count(&f, cx);
    let reply = open_file(&mut f, cx, json!({"filePath": "/dir/huge.php"}));
    assert_eq!(reply, refused("file is too large"));
    assert_eq!(item_count(&f, cx), before);
}

#[gpui::test]
async fn open_file_uses_canonical_path(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let reply = open_file(&mut f, cx, json!({"filePath": "/dir/link.php"}));
    assert_eq!(reply, opened("/dir/link.php"));
    assert_eq!(active_path(&f, cx), "a.php");
}

#[gpui::test]
async fn open_file_from_multibuffer(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let multi = open_multi(&f, &["a.php", "b.php"], cx).await;
    assert!(multi.read_with(cx, |editor, cx| {
        editor.buffer().read(cx).as_singleton().is_none()
    }));
    let args = json!({"filePath": "/dir/b.php", "startText": "bee"});
    assert_eq!(open_file(&mut f, cx, args), opened("/dir/b.php"));
    let active = active_editor(&f, cx);
    assert_ne!(active, multi);
    assert!(active.read_with(cx, |editor, cx| {
        editor.buffer().read(cx).as_singleton().is_some()
    }));
    assert_eq!(active_path(&f, cx), "b.php");
    assert_eq!(selection(&active, cx), (0, 0, 0, 3));
}

#[gpui::test]
async fn log_records_relative_path_only(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = cx
        .update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .unwrap();
    open_file(
        &mut f,
        cx,
        json!({"filePath": "/dir/a.php", "startText": "SECRET", "endText": "SECRET2"}),
    );
    open_file(
        &mut f,
        cx,
        json!({"filePath": "/dir/.env", "startText": "SECRET"}),
    );
    let log: Vec<_> = server.read_with(cx, |server, _| server.log().iter().cloned().collect());
    let args: Vec<Option<String>> = log
        .iter()
        .map(|entry| entry.arg.as_ref().map(|arg| arg.to_string()))
        .collect();
    // Newest first.
    assert_eq!(args, [None, Some("a.php".into())]);
    assert_eq!(log[0].outcome, CallOutcome::Error("path is private".into()));
    for entry in &log {
        assert!(!format!("{entry:?}").contains("SECRET"));
    }
}

/// Sends one call by hand, so the test can look at it before the deadline.
fn send_call(f: &mut Fixture, name: &str, args: Value) -> oneshot::Receiver<Value> {
    let (reply, rx) = oneshot::channel();
    f.calls
        .try_send(Call::Tool {
            client: "client".into(),
            conn: 0,
            generation: 0,
            name: name.into(),
            args,
            reply,
        })
        .unwrap();
    rx
}

/// A call whose body never ends is answered "timed out" after 10 s, and the pump goes on.
async fn stalled_call_times_out(cx: &mut TestAppContext, name: &str, args: Value) {
    let (mut f, cx) = setup(cx).await;
    cx.update(|_, cx| cx.set_global(Stall));
    let mut rx = send_call(&mut f, name, args);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(9_999));
    cx.run_until_parked();
    assert_eq!(rx.try_recv(), Ok(None), "still waiting before 10 s");
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(rx.try_recv(), Ok(Some(refused("timed out"))));
    cx.update(|_, cx| cx.remove_global::<Stall>());
    let mut rx = send_call(&mut f, "getWorkspaceFolders", json!({}));
    cx.run_until_parked();
    assert_eq!(rx.try_recv().unwrap().unwrap()["success"], true);
}

#[gpui::test]
async fn open_file_times_out(cx: &mut TestAppContext) {
    stalled_call_times_out(cx, "openFile", json!({"filePath": "/dir/a.php"})).await;
}

#[gpui::test]
async fn get_diagnostics_times_out(cx: &mut TestAppContext) {
    stalled_call_times_out(cx, "getDiagnostics", json!({"uri": "file:///dir/a.php"})).await;
}
