//! "Send to Claude Code" (06.10a). Each test runs a whole workspace with a fake file system; a
//! client is a bare outbox (no sockets). The wire format is not checked against the real CLI: the
//! tests pin the notification body and who receives it.

use crate::{
    SendToClaudeCode,
    consent::Consent,
    mention::{EMPTY_SELECTION, EmptySelection, LINE_BASE, mention_params},
    selection_tests::{
        Fixture, Outbox, connect, notes, open, open_hidden, open_multi, open_untitled, select,
        select_all, settle, setup,
    },
    server::{
        IdeServer, MENTION_NO_CLIENT, MENTION_NO_EDITOR, MENTION_OFF, MENTION_PENDING,
        MENTION_UNSAVED, ServerTap,
    },
    ws::{self, Call},
};
use editor::Editor;
use futures::channel::{mpsc, oneshot};
use gpui::{BorrowAppContext as _, Entity, VisualTestContext};
use language::Point;
use serde_json::{Value, json};
use settings::SettingsStore;
use workspace::notifications::NotificationId;

fn server(cx: &mut VisualTestContext) -> Entity<IdeServer> {
    cx.update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .expect("server is alive")
}

/// Runs `SendToClaudeCode`'s core for `editor`; the text shown to the user, if any.
fn send(editor: Option<&Entity<Editor>>, cx: &mut VisualTestContext) -> Option<String> {
    let weak = editor.map(|editor| editor.downgrade());
    let task = server(cx).update(cx, |server, cx| server.send_mention(weak, cx));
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(send(Some(&big), cx), None);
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
        "Unsaved changes: Claude Code reads the file on disk."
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

#[gpui::test]
async fn mention_denied_and_allowed_clients(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    long_a(&f, cx).await;
    let a = open(&f, "a.php", cx).await;
    let mut denied = hello(&mut f, cx, "a");
    decide(cx, Consent::Denied);
    assert_eq!(denied.try_recv(), Ok(Some(Consent::Denied)));
    let mut allowed = hello(&mut f, cx, "b");
    decide(cx, Consent::AllowedOnce);
    assert_eq!(allowed.try_recv(), Ok(Some(Consent::AllowedOnce)));
    // Only an approved client's connection says `initialized`.
    let mut b_box = ready(&mut f, cx);
    let (_a_tx, mut a_box): (mpsc::Sender<std::sync::Arc<str>>, Outbox) = mpsc::channel(ws::OUTBOX);
    notes(&mut b_box);
    select(&a, cx, Point::new(1, 0)..Point::new(2, 3));
    assert_eq!(send(Some(&a), cx), None);
    assert_eq!(mentions(&mut a_box), Vec::<Value>::new());
    assert_eq!(mentions(&mut b_box).len(), 1);
}

#[gpui::test]
async fn mention_pending_client_gets_the_approve_hint(cx: &mut gpui::TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    let _waiting = hello(&mut f, cx, "claude-code");
    assert_eq!(send(Some(&a), cx).as_deref(), Some(MENTION_PENDING));
    assert_eq!(
        MENTION_PENDING,
        "Approve Claude Code first: click 'IDE: approve' in the status bar."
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(send(Some(&a), cx), None);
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
    assert_eq!(
        toasts(&f, cx),
        [NotificationId::unique::<SendToClaudeCode>()]
    );
    let mut outbox = connect(&mut f, cx);
    notes(&mut outbox);
    f.workspace.update(cx, |workspace, cx| {
        workspace.dismiss_notification(&NotificationId::unique::<SendToClaudeCode>(), cx)
    });
    cx.dispatch_action(SendToClaudeCode);
    cx.run_until_parked();
    assert_eq!(
        mentions(&mut outbox),
        [at_mentioned(
            json!({"filePath": "/dir/a.php", "lineStart": 8, "lineEnd": 13})
        )]
    );
    assert_eq!(toasts(&f, cx), []);
}
