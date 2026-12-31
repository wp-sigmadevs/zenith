//! "Send to Claude Code" (06.10a). Each test runs a whole workspace with a fake file system; a
//! client is a bare outbox (no sockets). The wire format is not checked against the real CLI: the
//! tests pin the notification body and who receives it.

use crate::{
    SendToClaudeCode,
    consent::Consent,
    mention::{
        EMPTY_SELECTION, EmptySelection, LINE_BASE, MENTION_DELETED, mention_editor,
        mention_params, utf8_path,
    },
    selection_tests::{
        Fixture, Outbox, SCRATCHES, connect, insert_scratches, notes, open, open_hidden,
        open_multi, open_outside, open_terminal, open_untitled, select, select_all, settle, setup,
    },
    server::{
        IdeServer, MENTION_AI_OFF, MENTION_NO_CLIENT, MENTION_NO_EDITOR, MENTION_OFF,
        MENTION_PENDING, MENTION_SENT, MENTION_SENT_FILE, MENTION_UNSAVED, ServerTap,
        mention_autohide,
    },
    ws::{self, Call},
};
use editor::{Editor, MultiBuffer};
use fs::RemoveOptions;
use futures::channel::{mpsc, oneshot};
use gpui::{AppContext as _, BorrowAppContext as _, Entity, Task, VisualTestContext};
use language::{Capability, Point};
use serde_json::{Value, json};
use settings::SettingsStore;
use std::{path::Path, time::Duration};
use workspace::{item::test::TestItem, notifications::NotificationId};

fn server(cx: &mut VisualTestContext) -> Entity<IdeServer> {
    cx.update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .expect("server is alive")
}

/// Runs `SendToClaudeCode`'s core for `editor`; the text shown to the user, if any.
fn send(editor: Option<&Entity<Editor>>, cx: &mut VisualTestContext) -> Option<String> {
    send_after(editor, cx, |_| {})
}

/// `send`, but `between` runs after the send started and before anything ran: the path check
/// has not finished yet.
fn send_after(
    editor: Option<&Entity<Editor>>,
    cx: &mut VisualTestContext,
    between: impl FnOnce(&mut VisualTestContext),
) -> Option<String> {
    let weak = editor.map(|editor| editor.downgrade());
    let task = server(cx).update(cx, |server, cx| server.send_mention(weak, cx));
    between(cx);
    let (tx, mut rx) = oneshot::channel();
    cx.update(|_, cx| {
        cx.spawn(async move |_| {
            tx.send(task.await).ok();
        })
        .detach()
    });
    cx.run_until_parked();
    rx.try_recv()
        .expect("the send ended")
        .expect("the send ended")
}

/// Only the `at_mentioned` notes; a selection push may arrive in between.
fn mentions(outbox: &mut Outbox) -> Vec<Value> {
    notes(outbox)
        .into_iter()
        .filter(|note| note["method"] == "at_mentioned")
        .collect()
}

fn lines(count: usize) -> Vec<u8> {
    (0..count)
        .map(|n| format!("line {n} padding\n"))
        .collect::<String>()
        .into_bytes()
}

/// `a.php` with 20 lines: the fixture's own is two.
async fn long_a(f: &Fixture, cx: &mut VisualTestContext) {
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake().insert_file("/dir/a.php", lines(20)).await;
    cx.run_until_parked();
}

fn set_enabled(cx: &mut VisualTestContext, enabled: bool) {
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .ide_server
                    .get_or_insert_default()
                    .enabled = Some(enabled);
            });
        });
    });
    cx.run_until_parked();
}

fn hello(f: &mut Fixture, cx: &mut VisualTestContext, name: &str) -> oneshot::Receiver<Consent> {
    let (decision, rx) = oneshot::channel();
    f.calls
        .try_send(Call::Hello {
            client: name.into(),
            decision,
        })
        .unwrap();
    cx.run_until_parked();
    rx
}

fn decide(cx: &mut VisualTestContext, consent: Consent) {
    let server = server(cx);
    let id = server
        .read_with(cx, |server, _| server.pending_front_id())
        .expect("a client waits");
    server.update(cx, |server, cx| server.decide(id, consent, cx));
    cx.run_until_parked();
}

fn ready(f: &mut Fixture, cx: &mut VisualTestContext) -> Outbox {
    let (tx, rx) = mpsc::channel(ws::OUTBOX);
    f.calls.try_send(Call::Ready(tx)).unwrap();
    cx.run_until_parked();
    rx
}

fn at_mentioned(params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "at_mentioned", "params": params})
}

#[test]
fn unverified_constants_are_pinned() {
    // The wire probe decides these; flipping one is a one-line change plus these two literals.
    assert_eq!(LINE_BASE, 0);
    assert_eq!(EMPTY_SELECTION, EmptySelection::WholeFile);
}

#[test]
fn params_alternatives_are_built_through_the_pure_fn() {
    assert_eq!(
        mention_params("/dir/a.php", (4, 2), (4, 2), 0, EmptySelection::CurrentLine),
        json!({"filePath": "/dir/a.php", "lineStart": 4, "lineEnd": 4})
    );
    assert_eq!(
        mention_params("/dir/a.php", (4, 2), (4, 2), 1, EmptySelection::CurrentLine),
        json!({"filePath": "/dir/a.php", "lineStart": 5, "lineEnd": 5})
    );
    assert_eq!(
        mention_params("/dir/a.php", (4, 2), (4, 2), 0, EmptySelection::WholeFile),
        json!({"filePath": "/dir/a.php"})
    );
    assert_eq!(
        mention_params("/dir/a.php", (8, 0), (13, 5), 1, EmptySelection::WholeFile),
        json!({"filePath": "/dir/a.php", "lineStart": 9, "lineEnd": 14})
    );
    assert_eq!(
        mention_params("/dir/a.php", (8, 0), (14, 0), 1, EmptySelection::WholeFile),
        json!({"filePath": "/dir/a.php", "lineStart": 9, "lineEnd": 14})
    );
}

#[gpui::test]
async fn mention_lines_nine_to_fourteen(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(8, 0)..Point::new(13, 5));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 8, "lineEnd": 13})
        )]
    );
}

#[gpui::test]
async fn mention_single_line(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(3, 2)..Point::new(3, 7));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 3, "lineEnd": 3})
        )]
    );
}

#[gpui::test]
async fn mention_end_in_column_zero_leaves_that_row_out(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(8, 0)..Point::new(14, 0));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 8, "lineEnd": 13})
        )]
    );
}

#[gpui::test]
async fn mention_cursor_only_is_the_whole_file(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(4, 2)..Point::new(4, 2));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT_FILE));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(json!({"filePath": "/dir/a.php"}))]
    );
}

#[gpui::test]
async fn mention_newest_selection_only(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select_two_then_add(&a, cx);
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 5, "lineEnd": 5})
        )]
    );
}

/// Rows 1 and 9 first, then row 5: the newest by creation, not by position.
fn select_two_then_add(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    editor.update_in(cx, |editor, window, cx| {
        editor.change_selections(Default::default(), window, cx, |s| {
            s.select_ranges([
                Point::new(1, 0)..Point::new(1, 3),
                Point::new(9, 0)..Point::new(9, 3),
            ])
        });
        editor.change_selections(Default::default(), window, cx, |s| {
            s.insert_range(Point::new(5, 0)..Point::new(5, 3))
        });
    });
}

#[gpui::test]
async fn mention_refuses_what_the_guard_refuses(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    crate::selection_tests::insert_git_config(&f, cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let env = open(&f, ".env", cx).await;
    select(&env, cx, Point::new(0, 0)..Point::new(0, 6));
    assert_eq!(send(Some(&env), cx).as_deref(), Some("path is private"));
    let git = open(&f, ".git/config", cx).await;
    select(&git, cx, Point::new(0, 0)..Point::new(0, 6));
    assert_eq!(send(Some(&git), cx).as_deref(), Some("path is private"));
    let x = open_hidden(&f, cx).await;
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    assert_eq!(
        send(Some(&x), cx).as_deref(),
        Some("path is outside the project")
    );
    let link = open(&f, "notes.md", cx).await;
    select(&link, cx, Point::new(0, 0)..Point::new(0, 3));
    assert_eq!(
        send(Some(&link), cx).as_deref(),
        Some("path is outside the project")
    );
    let untitled = open_untitled(&f, cx).await;
    select_all(&untitled, cx);
    assert_eq!(
        send(Some(&untitled), cx).as_deref(),
        Some("Save the file first.")
    );
    let multi = open_multi(&f, &["a.php", "b.php"], cx).await;
    select_all(&multi, cx);
    assert_eq!(
        send(Some(&multi), cx).as_deref(),
        Some("selection spans more than one file")
    );
    let private_excerpt = open_multi(&f, &["a.php", ".env"], cx).await;
    select_all(&private_excerpt, cx);
    assert_eq!(
        send(Some(&private_excerpt), cx).as_deref(),
        Some("path is private")
    );
    settle(cx);
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_sends_a_scratch(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(&f, json!({ ".env": "SECRET=2\n" }), cx).await;
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_file(format!("{SCRATCHES}/x.txt"), lines(20))
        .await;
    cx.run_until_parked();
    let x = open_outside(&f, SCRATCHES, "x.txt", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&x, cx, Point::new(2, 0)..Point::new(4, 3));
    assert_eq!(send(Some(&x), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(json!({
            "filePath": format!("{SCRATCHES}/x.txt"),
            "lineStart": 2,
            "lineEnd": 4,
        }))]
    );
    let env = open_outside(&f, SCRATCHES, ".env", cx).await;
    select(&env, cx, Point::new(0, 0)..Point::new(0, 6));
    assert_eq!(send(Some(&env), cx).as_deref(), Some("path is private"));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_of_an_outside_editor_ends_at_another_editor(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(&f, json!({ "x.txt": "outside\n" }), cx).await;
    let b = open(&f, "b.php", cx).await;
    let x = open_outside(&f, SCRATCHES, "x.txt", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&x, cx, Point::new(0, 0)..Point::new(0, 3));
    f.workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_item(&b, true, true, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        send(Some(&x), cx).as_deref(),
        Some("path is outside the project")
    );
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
    // A terminal does not bring back a scratch that was left.
    open_terminal(&f, cx);
    assert_eq!(
        send(Some(&x), cx).as_deref(),
        Some("path is outside the project")
    );
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
    // Back on the scratch, then to the terminal: it sends.
    f.workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_item(&x, true, true, window, cx);
    });
    cx.run_until_parked();
    open_terminal(&f, cx);
    assert_eq!(send(Some(&x), cx).as_deref(), Some(MENTION_SENT));
}

/// The path check takes several steps; the user leaves after the first.
#[gpui::test]
async fn mention_of_a_scratch_left_during_the_check(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    insert_scratches(&f, json!({ "x.txt": "outside\n" }), cx).await;
    let x = open_outside(&f, SCRATCHES, "x.txt", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let workspace = f.workspace.clone();
    let found = send_after(Some(&x), cx, |cx| {
        cx.executor().tick();
        workspace.update_in(cx, |workspace, window, cx| {
            let item = cx.new(TestItem::new);
            workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
        });
    });
    assert_eq!(found.as_deref(), Some("path is outside the project"));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_has_no_size_cap(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    // 2 MiB in short lines: one line that long makes the editor itself crawl.
    let two_mib = format!("{}\n", "x".repeat(1023)).repeat(2048);
    fs.as_fake()
        .insert_file("/dir/big2.php", two_mib.into_bytes())
        .await;
    cx.run_until_parked();
    let big = open(&f, "big2.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select_all(&big, cx);
    assert_eq!(send(Some(&big), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/big2.php", "lineStart": 0, "lineEnd": 2047})
        )]
    );
}

#[gpui::test]
async fn mention_unsaved_still_sends_and_never_saves(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    a.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));
    select(&a, cx, Point::new(2, 0)..Point::new(3, 4));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_UNSAVED));
    assert_eq!(
        MENTION_UNSAVED,
        "Sent, but there are unsaved changes: Claude Code reads the file on disk."
    );
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 2, "lineEnd": 3})
        )]
    );
    let still_dirty = a.read_with(cx, |editor, cx| editor.buffer().read(cx).is_dirty(cx));
    assert!(still_dirty, "nothing was saved");
}

/// A real socket: says `initialize`, then `initialized` (the two steps a real client takes), and
/// forwards every text message it is sent. The returned task owns the socket.
fn socket_client(
    port: u16,
    token: String,
    name: &'static str,
    cx: &mut VisualTestContext,
) -> (Task<()>, mpsc::UnboundedReceiver<Value>) {
    use async_tungstenite::{
        client_async,
        tungstenite::{Message, client::IntoClientRequest as _, http},
    };
    use futures::StreamExt as _;
    let (tx, rx) = mpsc::unbounded();
    let task = cx.background_executor.spawn(async move {
        let stream = smol::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let mut request = format!("ws://127.0.0.1:{port}/")
            .into_client_request()
            .unwrap();
        request.headers_mut().insert(
            http::HeaderName::from_static("x-claude-code-ide-authorization"),
            token.parse().unwrap(),
        );
        let (mut socket, _) = client_async(request, stream).await.unwrap();
        let hello = json!({"jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"clientInfo":{"name":name}}});
        socket.send(Message::text(hello.to_string())).await.unwrap();
        let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        socket.send(Message::text(ready.to_string())).await.unwrap();
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Text(text) = message {
                tx.unbounded_send(serde_json::from_str(text.as_str()).unwrap())
                    .ok();
            }
        }
    });
    (task, rx)
}

/// Lets the real sockets and the app make progress until `done` holds; fails after about 30 s.
/// Real time is needed: the sockets live outside the test scheduler, and the generous cap keeps a
/// loaded CI runner from failing it.
fn wait_until(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    for _ in 0..6000 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("nothing happened within 30 s");
}

fn at_mentions(socket: &mut mpsc::UnboundedReceiver<Value>) -> Vec<Value> {
    let mut found = Vec::new();
    while let Ok(note) = socket.try_recv() {
        if note["method"] == "at_mentioned" {
            found.push(note);
        }
    }
    found
}

#[gpui::test]
async fn mention_denied_and_allowed_clients(cx: &mut gpui::TestAppContext) {
    use crate::status::StatusKind;
    cx.executor().allow_parking();
    let (f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    let (port, token) = server(cx).read_with(cx, |server, _| {
        let StatusKind::Listening { port } = server.status_kind() else {
            panic!("not listening");
        };
        (port, server.token().unwrap().to_string())
    });
    // Two real connections, each asked in turn: the first is denied, the second allowed.
    let (_denied_task, mut denied) = socket_client(port, token.clone(), "denied", cx);
    wait_until(cx, |cx| {
        server(cx).read_with(cx, |server, _| server.pending_len()) == 1
    });
    decide(cx, Consent::Denied);
    let (_allowed_task, mut allowed) = socket_client(port, token, "allowed", cx);
    wait_until(cx, |cx| {
        server(cx).read_with(cx, |server, _| server.pending_len()) == 1
    });
    decide(cx, Consent::AllowedOnce);
    // The send reaches the allowed connection once it said `initialized`.
    wait_until(cx, |cx| send(Some(&a), cx).as_deref() == Some(MENTION_SENT));
    let want = at_mentioned(json!({"filePath": "/dir/a.php", "lineStart": 1, "lineEnd": 2}));
    let mut got = Vec::new();
    wait_until(cx, |_| {
        got.extend(at_mentions(&mut allowed));
        !got.is_empty()
    });
    // Give a wrongly served connection the same time to receive its copy.
    for _ in 0..40 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    got.extend(at_mentions(&mut allowed));
    assert_eq!(got, [want]);
    assert_eq!(at_mentions(&mut denied), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_checked_again_after_the_path_check(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    // The user forgets approvals while the send waits for the path check.
    let shown = send_after(Some(&a), cx, |cx| {
        server(cx).update(cx, |server, cx| server.forget_approvals(cx));
    });
    assert_eq!(shown.as_deref(), Some(MENTION_NO_CLIENT));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_pending_client_gets_the_approve_hint(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let _waiting = hello(&mut f, cx, "claude-code");
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_PENDING));
    assert_eq!(
        MENTION_PENDING,
        "Approve Claude Code first: run 'zenith ide server: approve connection' from the command palette, or click 'Agents: approve' in the status bar."
    );
}

#[gpui::test]
async fn mention_no_client_says_so(cx: &mut gpui::TestAppContext) {
    let (f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_NO_CLIENT));
    assert_eq!(
        MENTION_NO_CLIENT,
        "Claude Code is not connected to this window. Run claude in a Zenith terminal, then type /ide."
    );
}

#[gpui::test]
async fn mention_after_forget_goes_nowhere(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let _answer = hello(&mut f, cx, "claude-code");
    decide(cx, Consent::AllowedOnce);
    let mut outbox = ready(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    server(cx).update(cx, |server, cx| server.forget_approvals(cx));
    cx.run_until_parked();
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_NO_CLIENT));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_is_immediate_and_single(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    // No clock advance: the selection push is still waiting out its debounce.
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(mentions(&mut outbox).len(), 1, "sent at once");
    settle(cx);
    assert_eq!(mentions(&mut outbox).len(), 0, "and only once");
}

#[gpui::test]
async fn mention_reaches_every_approved_client(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut first = connect(&mut f, cx);
    let mut second = connect(&mut f, cx);
    notes(&mut first);
    notes(&mut second);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    let want = at_mentioned(json!({"filePath": "/dir/a.php", "lineStart": 1, "lineEnd": 2}));
    assert_eq!(mentions(&mut first), std::slice::from_ref(&want));
    assert_eq!(mentions(&mut second), [want]);
}

#[gpui::test]
async fn mention_server_off(cx: &mut gpui::TestAppContext) {
    let (f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    set_enabled(cx, false);
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_OFF));
    assert_eq!(
        MENTION_OFF,
        "The IDE server is off (zenith.ide_server.enabled)."
    );
}

#[gpui::test]
async fn mention_without_an_editor(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let _outbox = connect(&mut f, cx);
    assert_eq!(send(None, cx).as_deref(), Some(MENTION_NO_EDITOR));
}

#[gpui::test]
async fn action_sends_from_the_active_editor_and_toasts_when_it_cannot(
    cx: &mut gpui::TestAppContext,
) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(8, 0)..Point::new(13, 5));
    let toasts = |f: &Fixture, cx: &mut VisualTestContext| {
        f.workspace
            .read_with(cx, |workspace, _| workspace.notification_ids())
    };
    // Nobody is connected: a toast, nothing else.
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    // The notice that stays has its own id (changed from the shared id by the stale-timer fix).
    assert_eq!(
        toasts(&f, cx),
        [NotificationId::composite::<SendToClaudeCode>("stays")]
    );
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    f.workspace.update(cx, |workspace, cx| {
        workspace.dismiss_notification(&NotificationId::composite::<SendToClaudeCode>("stays"), cx)
    });
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 8, "lineEnd": 13})
        )]
    );
    // A success is told too (changed from "no toast" by the success feedback).
    assert_eq!(
        toasts(&f, cx),
        [NotificationId::unique::<SendToClaudeCode>()]
    );
}

#[gpui::test]
async fn mention_unsaved_looks_at_the_picked_buffer_only(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let multi = open_multi(&f, &["a.php", "b.php"], cx).await;
    // b.php has edits that are not on disk; the selection is in a.php, which is clean.
    let b = f
        .project
        .update(cx, |project, cx| {
            project.open_local_buffer("/dir/b.php", cx)
        })
        .await
        .unwrap();
    b.update(cx, |buffer, cx| buffer.edit([(0..0, "x")], None, cx));
    select(&multi, cx, Point::new(0, 0)..Point::new(0, 3));
    assert_eq!(send(Some(&multi), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 0, "lineEnd": 0})
        )]
    );
}

#[gpui::test]
async fn mention_of_a_deleted_file_says_so(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.remove_file(Path::new("/dir/a.php"), RemoveOptions::default())
        .await
        .unwrap();
    cx.run_until_parked();
    // Unsaved edits on top: the file is gone, which is the news, not "unsaved".
    a.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));
    select(&a, cx, Point::new(0, 0)..Point::new(0, 3));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_DELETED));
    assert_eq!(MENTION_DELETED, "File no longer exists on disk.");
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_of_an_editor_without_excerpts_is_no_editor(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let project = f.project.clone();
    let empty = f.workspace.update_in(cx, |workspace, window, cx| {
        let multi = cx.new(|_| MultiBuffer::new(Capability::ReadWrite));
        let editor = cx.new(|cx| Editor::for_multibuffer(multi, Some(project), window, cx));
        workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
        editor
    });
    assert_eq!(send(Some(&empty), cx).as_deref(), Some(MENTION_NO_EDITOR));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_is_refused() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};
    assert_eq!(utf8_path(Path::new("/dir/a.php")), Ok("/dir/a.php"));
    assert_eq!(
        utf8_path(Path::new(OsStr::from_bytes(b"/dir/\xff.php"))),
        Err("path is not valid UTF-8".to_string())
    );
}

/// Makes a tab that is not an editor the active item (Claude Code runs in such a tab).
fn activate_a_non_editor(f: &Fixture, cx: &mut VisualTestContext) {
    f.workspace.update_in(cx, |workspace, window, cx| {
        let item = cx.new(TestItem::new);
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
    });
    cx.run_until_parked();
}

fn picked_editor(
    f: &Fixture,
    last: Option<&Entity<Editor>>,
    cx: &mut VisualTestContext,
) -> Option<gpui::EntityId> {
    let last = last.map(|editor| editor.downgrade());
    f.workspace.read_with(cx, |workspace, cx| {
        mention_editor(workspace, last, cx).map(|editor| editor.entity_id())
    })
}

#[gpui::test]
async fn mention_falls_back_to_the_last_editor(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let b = open(&f, "b.php", cx).await;
    // An editor that exists but is in no tab of this workspace.
    let project = f.project.clone();
    let stray = f.workspace.update_in(cx, |_, window, cx| {
        let buffer = project.update(cx, |project, cx| {
            project.create_local_buffer("x", None, false, cx)
        });
        cx.new(|cx| Editor::for_buffer(buffer, Some(project), window, cx))
    });
    // The active item is an editor: it wins over the last one.
    assert_eq!(picked_editor(&f, Some(&a), cx), Some(b.entity_id()));
    activate_a_non_editor(&f, cx);
    assert_eq!(picked_editor(&f, Some(&a), cx), Some(a.entity_id()));
    assert_eq!(picked_editor(&f, None, cx), None);
    assert_eq!(picked_editor(&f, Some(&stray), cx), None);
    // Through the action: Claude Code in a terminal-like tab, the selection from before.
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    // a.php is the active editor again, and its selection is the last one that changed.
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(0, 0)..Point::new(0, 5));
    activate_a_non_editor(&f, cx);
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 0, "lineEnd": 0})
        )]
    );
}

fn set_disable_ai(cx: &mut VisualTestContext, off: bool) {
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.project.disable_ai = Some(off.into());
            });
        });
    });
}

#[gpui::test]
async fn mention_does_nothing_when_ai_is_off(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    set_disable_ai(cx, true);
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_AI_OFF));
    assert_eq!(MENTION_AI_OFF, "AI features are turned off.");
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
    // Through the action: the same, and one toast.
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
    let ids = f
        .workspace
        .read_with(cx, |workspace, _| workspace.notification_ids());
    assert_eq!(ids, [NotificationId::unique::<SendToClaudeCode>()]);
    // Back on: it sends again.
    set_disable_ai(cx, false);
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_SENT));
    assert_eq!(mentions(&mut outbox).len(), 1);
}

#[test]
fn a_success_says_so_in_plain_words() {
    assert_eq!(MENTION_SENT, "Sent selection to Claude Code.");
    assert_eq!(MENTION_SENT_FILE, "Sent file reference to Claude Code.");
}

#[test]
fn the_pending_notice_names_the_palette_command() {
    assert!(MENTION_PENDING.contains("zenith ide server: approve connection"));
}

#[test]
fn only_the_notices_that_say_what_to_do_stay_on_screen() {
    for text in [MENTION_NO_CLIENT, MENTION_PENDING, MENTION_OFF] {
        assert!(!mention_autohide(text), "{text} stays");
    }
    for text in [
        MENTION_SENT,
        MENTION_SENT_FILE,
        MENTION_UNSAVED,
        MENTION_AI_OFF,
        MENTION_NO_EDITOR,
        MENTION_DELETED,
    ] {
        assert!(mention_autohide(text), "{text} goes away");
    }
}

#[gpui::test]
async fn a_long_notice_outlives_the_default_autohide(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(8, 0)..Point::new(13, 5));
    let ids = |f: &Fixture, cx: &mut VisualTestContext| {
        f.workspace
            .read_with(cx, |workspace, _| workspace.notification_ids())
    };
    let id = NotificationId::composite::<SendToClaudeCode>("stays");
    // Nobody is connected: the long notice is still there after the default 5 s.
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(ids(&f, cx), [id], "the long notice stays");
    // A success is short: it goes by itself.
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(ids(&f, cx), [], "the short notice goes");
}

#[gpui::test]
async fn a_stale_autohide_timer_does_not_cut_a_later_long_notice_short(
    cx: &mut gpui::TestAppContext,
) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    select(&a, cx, Point::new(8, 0)..Point::new(13, 5));
    let count = |f: &Fixture, cx: &mut VisualTestContext| {
        f.workspace
            .read_with(cx, |workspace, _| workspace.notification_ids().len())
    };
    // A short toast starts its 5 s timer.
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    assert_eq!(count(&f, cx), 1, "the success is shown");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    // The client goes away; the long notice replaces the success.
    server(cx).update(cx, |server, cx| server.forget_approvals(cx));
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    // The success timer fires now (t = 5 s); the long notice must survive it.
    cx.executor().advance_clock(Duration::from_secs(4));
    cx.run_until_parked();
    assert_eq!(count(&f, cx), 1, "the long notice is still up");
}

#[gpui::test]
async fn mention_of_a_file_deleted_after_the_guard_passes_says_so(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.remove_file(Path::new("/dir/a.php"), RemoveOptions::default())
        .await
        .unwrap();
    cx.run_until_parked();
    // The file is back on disk (the guard finds it) but the buffer has not heard yet.
    fs.as_fake().pause_events();
    fs.as_fake()
        .insert_file("/dir/a.php", b"hello".to_vec())
        .await;
    select(&a, cx, Point::new(0, 0)..Point::new(0, 3));
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_DELETED));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}

#[gpui::test]
async fn mention_after_the_server_stops_during_the_path_check(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    let shown = send_after(Some(&a), cx, |cx| set_enabled(cx, false));
    assert_eq!(shown.as_deref(), Some(MENTION_OFF));
    assert_eq!(mentions(&mut outbox), Vec::<Value>::new());
}
