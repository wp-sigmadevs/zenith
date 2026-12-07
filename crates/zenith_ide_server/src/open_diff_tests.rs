//! `openDiff`, `close_tab` and `closeAllDiffTabs` (06.7b), without a view: a fake [`DiffUi`] records
//! what it was asked to show and the test plays the user. Calls go straight to the pump, as in
//! `waits_tests`; the tools are not listed yet (06.7c).

use crate::{
    open_diff::{Choice, DiffUi, LinkCount, Proposal, ShowGates, Shown, nlink_of},
    rpc,
    server::{CallOutcome, CallsTap, IdeServer, LockDirOverride, ServerTap},
    tools::Stall,
    waits::MAX_WAITS_PER_CONN,
    ws::Call,
};
use futures::channel::{mpsc, oneshot};
use gpui::{App, BorrowAppContext as _, Entity, Global, TestAppContext, VisualTestContext};
use project::Project;
use serde_json::{Value, json};
use settings::SettingsStore;
use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc, time::Duration};
use workspace::{AppState, MultiWorkspace};

const OPEN: &str = "openDiff";
const TAB: &str = "tab one";

/// What the fake view was asked to show, and the user's side of it.
#[derive(Default)]
struct Fake {
    shown: Vec<Seen>,
    answers: Vec<Option<oneshot::Sender<Choice>>>,
    closed: Rc<Cell<usize>>,
}

struct Seen {
    client: String,
    name: String,
    tab_name: String,
    old: Option<String>,
    new: String,
}

impl Global for Fake {}

struct Fx {
    calls: mpsc::Sender<Call>,
    fs: Arc<fs::FakeFs>,
    links: Rc<Cell<u64>>,
    _root: tempfile::TempDir,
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

async fn setup_with(cx: &mut TestAppContext, view: bool) -> (Fx, &mut VisualTestContext) {
    let root = tempfile::tempdir().unwrap();
    let ide_dir = root.path().join("ide");
    let links = Rc::new(Cell::new(1));
    let app_state = cx.update(|cx| {
        cx.set_global(db::AppDatabase::test_new());
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        workspace::init(app_state.clone(), cx);
        editor::init(cx);
        crate::init(cx);
        cx.set_global(LockDirOverride(ide_dir));
        cx.set_global(CallsTap(Vec::new()));
        cx.set_global(ServerTap(Vec::new()));
        cx.set_global(LinkCount(links.clone()));
        if view {
            cx.set_global(Fake::default());
            cx.set_global(DiffUi(Rc::new(fake_view)));
        }
        app_state
    });
    let fs = app_state.fs.as_fake();
    fs.insert_tree(
        "/dir",
        json!({
            "a.php": "old\n",
            "b.php": "bee\n",
            ".env": "SECRET=1",
            ".git": { "config": "[remote]" },
            "bin.dat": "x",
        }),
    )
    .await;
    fs.insert_file("/dir/bin.dat", vec![0xff, 0xfe, 0x00]).await;
    fs.insert_tree("/etc", json!({ "hosts": "" })).await;
    fs.insert_symlink("/dir/notes.md", PathBuf::from("/etc/hosts"))
        .await;
    fs.insert_symlink("/dir/dangling.md", PathBuf::from("/nope"))
        .await;
    let project = Project::test(app_state.fs.clone(), ["/dir".as_ref()], cx).await;
    let (_multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    set_enabled(cx, true);
    let calls = cx.update(|_, cx| cx.global::<CallsTap>().0[0].clone());
    let fx = Fx {
        calls,
        fs,
        links,
        _root: root,
    };
    (fx, cx)
}

async fn setup(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    setup_with(cx, true).await
}

fn fake_view(proposal: &Proposal, cx: &mut App) -> Result<Shown, &'static str> {
    let (answer, choice) = oneshot::channel();
    let fake = cx.global_mut::<Fake>();
    fake.shown.push(Seen {
        client: proposal.client.to_string(),
        name: proposal.name.clone(),
        tab_name: proposal.tab_name.clone(),
        old: proposal.old.clone(),
        new: proposal.new.clone(),
    });
    fake.answers.push(Some(answer));
    let closed = fake.closed.clone();
    Ok(Shown {
        choice,
        close: Box::new(move |_| closed.set(closed.get() + 1)),
    })
}

fn server(cx: &mut VisualTestContext) -> Entity<IdeServer> {
    cx.update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .unwrap()
}

fn call(
    f: &mut Fx,
    cx: &mut VisualTestContext,
    conn: u64,
    generation: u64,
    name: &str,
    args: Value,
) -> oneshot::Receiver<Value> {
    let (reply, rx) = oneshot::channel();
    f.calls
        .try_send(Call::Tool {
            client: "client".into(),
            conn,
            generation,
            name: name.into(),
            args,
            reply,
        })
        .unwrap();
    cx.run_until_parked();
    rx
}

fn args(path: &str, contents: &str, tab: &str) -> Value {
    json!({
        "old_file_path": path,
        "new_file_path": path,
        "new_file_contents": contents,
        "tab_name": tab,
    })
}

/// `openDiff` from connection 1.
fn open(
    f: &mut Fx,
    cx: &mut VisualTestContext,
    path: &str,
    contents: &str,
) -> oneshot::Receiver<Value> {
    call(f, cx, 1, 0, OPEN, args(path, contents, TAB))
}

fn open_as(
    f: &mut Fx,
    cx: &mut VisualTestContext,
    conn: u64,
    path: &str,
    tab: &str,
) -> oneshot::Receiver<Value> {
    call(f, cx, conn, 0, OPEN, args(path, "new\n", tab))
}

fn texts(reply: &Value) -> Vec<&str> {
    reply["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["text"].as_str().unwrap())
        .collect()
}

fn refused(reply: Option<Value>, message: &str) {
    let reply = reply.expect("answered");
    assert_eq!(reply["isError"], true, "{reply}");
    assert_eq!(texts(&reply), [message]);
}

fn rejected(reply: Option<Value>, tab: &str) {
    let reply = reply.expect("answered");
    assert_eq!(reply["isError"], false, "{reply}");
    assert_eq!(texts(&reply), ["DIFF_REJECTED", tab]);
}

fn shown(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<Fake>().shown.len())
}

fn closed(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<Fake>().closed.get())
}

fn open_diffs(cx: &mut VisualTestContext) -> usize {
    server(cx).read_with(cx, |server, _| server.diffs_open())
}

/// The user answers the `n`th shown diff.
fn user(cx: &mut VisualTestContext, n: usize, choice: Choice) {
    cx.update(|_, cx| {
        let answer = cx.global_mut::<Fake>().answers[n].take().unwrap();
        answer.send(choice).unwrap();
    });
    cx.run_until_parked();
}

fn log(cx: &mut VisualTestContext) -> Vec<(String, Option<String>, CallOutcome)> {
    server(cx).read_with(cx, |server, _| {
        server
            .log()
            .iter()
            .map(|entry| {
                (
                    entry.tool.to_string(),
                    entry.arg.as_ref().map(|arg| arg.to_string()),
                    entry.outcome.clone(),
                )
            })
            .collect()
    })
}

fn last_error(cx: &mut VisualTestContext) -> String {
    match log(cx).remove(0).2 {
        CallOutcome::Error(reason) => reason.to_string(),
        CallOutcome::Ok(_) => "ok".into(),
    }
}

fn forget(cx: &mut VisualTestContext) {
    let server = server(cx);
    server.update(cx, |server, cx| server.forget_approvals(cx));
    cx.run_until_parked();
}

async fn disk(f: &Fx, path: &str) -> Option<String> {
    use fs::Fs as _;
    f.fs.load(std::path::Path::new(path)).await.ok()
}

#[gpui::test]
async fn open_diff_accept(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut reply = open(&mut f, cx, "/dir/a.php", "NEW TEXT\n");
    assert_eq!(reply.try_recv(), Ok(None), "waits for the user");
    {
        let seen = cx.update(|_, cx| {
            let seen = &cx.global::<Fake>().shown[0];
            (
                seen.client.clone(),
                seen.name.clone(),
                seen.tab_name.clone(),
                seen.old.clone(),
                seen.new.clone(),
            )
        });
        assert_eq!(
            seen,
            (
                "client".to_owned(),
                "a.php".to_owned(),
                TAB.to_owned(),
                Some("old\n".to_owned()),
                "NEW TEXT\n".to_owned()
            )
        );
    }
    assert_eq!(open_diffs(cx), 1);
    // No deadline while the user decides.
    cx.executor().advance_clock(Duration::from_secs(3600));
    cx.run_until_parked();
    assert_eq!(reply.try_recv(), Ok(None));
    user(cx, 0, Choice::Accept);
    let reply = reply.try_recv().unwrap().unwrap();
    assert_eq!(reply["isError"], false);
    assert_eq!(texts(&reply), ["FILE_SAVED", "NEW TEXT\n"]);
    assert_eq!(closed(cx), 1, "the view closes");
    assert_eq!(open_diffs(cx), 0);
    // Zenith writes nothing: the client does.
    assert_eq!(disk(&f, "/dir/a.php").await.as_deref(), Some("old\n"));
    // The log has the relative path, never the contents or the tab name.
    let rows = log(cx);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, OPEN);
    assert_eq!(rows[0].1.as_deref(), Some("a.php"));
    assert!(matches!(rows[0].2, CallOutcome::Ok(_)));
    let all = server(cx).read_with(cx, |server, _| format!("{:?}", server.log()));
    assert!(!all.contains("NEW TEXT") && !all.contains(TAB), "{all}");
}

#[gpui::test]
async fn open_diff_reject(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut first = open(&mut f, cx, "/dir/a.php", "x\n");
    user(cx, 0, Choice::Reject);
    rejected(first.try_recv().unwrap(), TAB);
    assert_eq!(closed(cx), 1);
    assert_eq!(open_diffs(cx), 0);
    assert!(
        matches!(log(cx)[0].2, CallOutcome::Ok(_)),
        "a no is not an error"
    );
    // Closing the tab (its sender dropped) is a Reject too.
    let mut second = open(&mut f, cx, "/dir/a.php", "x\n");
    cx.update(|_, cx| drop(cx.global_mut::<Fake>().answers[1].take()));
    cx.run_until_parked();
    rejected(second.try_recv().unwrap(), TAB);
    assert_eq!(disk(&f, "/dir/a.php").await.as_deref(), Some("old\n"));
}

#[gpui::test]
async fn open_diff_refuses_private_git_outside_parent_dir_symlink_escape(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for (path, message) in [
        ("/dir/.env", "path is private"),
        ("/dir/.git/config", "path is private"),
        ("/dir/sub/.env", "path is private"),
        ("/etc/hosts", "path is outside the project"),
        ("/dir/../etc/hosts", "path must not contain .."),
        ("/dir/notes.md", "path is outside the project"),
        ("/dir/dangling.md", "path is outside the project"),
        ("a.php", "path is outside the project"),
    ] {
        let mut reply = open(&mut f, cx, path, "x\n");
        refused(reply.try_recv().unwrap(), message);
        assert_eq!(last_error(cx), message, "{path}");
    }
    assert_eq!(shown(cx), 0, "nothing was shown");
    assert_eq!(open_diffs(cx), 0);
}

#[gpui::test]
async fn open_diff_argument_and_size_limits(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for bad in [
        json!({}),
        json!({"old_file_path": "/dir/a.php", "new_file_path": "/dir/a.php", "new_file_contents": "x"}),
        json!({"old_file_path": 1, "new_file_path": "/dir/a.php", "new_file_contents": "x", "tab_name": "t"}),
        json!({"old_file_path": "/dir/a.php", "new_file_path": "/dir/a.php", "new_file_contents": null, "tab_name": "t"}),
        json!([]),
    ] {
        let mut reply = call(&mut f, cx, 1, 0, OPEN, bad);
        refused(reply.try_recv().unwrap(), "invalid arguments");
    }
    // A rename is refused.
    let mut rename = call(
        &mut f,
        cx,
        1,
        0,
        OPEN,
        json!({"old_file_path": "/dir/a.php", "new_file_path": "/dir/b.php",
               "new_file_contents": "x", "tab_name": "t"}),
    );
    refused(
        rename.try_recv().unwrap(),
        "old_file_path and new_file_path differ",
    );
    // 1 MiB is the most.
    let mut at_limit = open(&mut f, cx, "/dir/a.php", &"x".repeat(1 << 20));
    assert_eq!(at_limit.try_recv(), Ok(None));
    let mut huge = open(&mut f, cx, "/dir/b.php", &"x".repeat((1 << 20) + 1));
    refused(huge.try_recv().unwrap(), "contents too large");
    assert_eq!(shown(cx), 1);
}

#[gpui::test]
async fn open_diff_refuses_large_old_non_text_and_hardlink(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    f.fs.insert_file("/dir/big.txt", vec![b'a'; (16 << 20) + 1])
        .await;
    let mut big = open(&mut f, cx, "/dir/big.txt", "x\n");
    refused(big.try_recv().unwrap(), "file is too large");
    let mut binary = open(&mut f, cx, "/dir/bin.dat", "x\n");
    refused(binary.try_recv().unwrap(), "file is not text");
    f.links.set(2);
    let mut linked = open(&mut f, cx, "/dir/a.php", "x\n");
    refused(linked.try_recv().unwrap(), "file has more than one link");
    assert_eq!(shown(cx), 0);
    // A new file has no links to count.
    let mut fresh = open(&mut f, cx, "/dir/fresh.php", "x\n");
    assert_eq!(fresh.try_recv(), Ok(None));
}

#[test]
fn link_count_is_read_from_the_real_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(nlink_of(&file), Some(1));
    std::fs::hard_link(&file, dir.path().join("b")).unwrap();
    assert_eq!(nlink_of(&file), Some(2));
    assert_eq!(nlink_of(&dir.path().join("missing")), None);
}

#[gpui::test]
async fn open_diff_disk_changed(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    // The user saved their own edit meanwhile.
    let mut edited = open(&mut f, cx, "/dir/a.php", "x\n");
    f.fs.insert_file("/dir/a.php", b"user edit\n".to_vec())
        .await;
    user(cx, 0, Choice::Accept);
    rejected(edited.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file changed on disk");
    assert_eq!(closed(cx), 1);
    // Touched only: same text, other modification time.
    let mut touched = open(&mut f, cx, "/dir/b.php", "x\n");
    f.fs.touch_path("/dir/b.php").await;
    user(cx, 1, Choice::Accept);
    rejected(touched.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file changed on disk");
    // Unchanged: applies.
    let mut same = open(&mut f, cx, "/dir/b.php", "x\n");
    user(cx, 2, Choice::Accept);
    assert_eq!(
        texts(&same.try_recv().unwrap().unwrap()),
        ["FILE_SAVED", "x\n"]
    );
}

#[gpui::test]
async fn open_diff_same_metadata_other_text(cx: &mut TestAppContext) {
    use fs::Fs as _;
    let (mut f, cx) = setup(cx).await;
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    // Same inode, length and modification time; only the text differs.
    let meta =
        f.fs.metadata(std::path::Path::new("/dir/a.php"))
            .await
            .unwrap()
            .unwrap();
    // `write` first makes the parent directory, which takes one tick of the fake clock.
    f.fs.set_next_mtime(meta.mtime.timestamp_for_user() - Duration::from_nanos(100));
    f.fs.write(std::path::Path::new("/dir/a.php"), b"NEW\n")
        .await
        .unwrap();
    let after =
        f.fs.metadata(std::path::Path::new("/dir/a.php"))
            .await
            .unwrap()
            .unwrap();
    assert_eq!(
        (after.inode, after.len, after.mtime),
        (meta.inode, meta.len, meta.mtime),
        "premise"
    );
    user(cx, 0, Choice::Accept);
    rejected(reply.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file changed on disk");
}

/// A file moved away and a link put in its place that leads to it: inode, length, modification
/// time and text all still match, only the path differs.
#[gpui::test]
async fn open_diff_renamed_and_linked_back(cx: &mut TestAppContext) {
    use fs::Fs as _;
    let (mut f, cx) = setup(cx).await;
    f.fs.remove_file(std::path::Path::new("/dir/b.php"), Default::default())
        .await
        .unwrap();
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    let meta =
        f.fs.metadata(std::path::Path::new("/dir/a.php"))
            .await
            .unwrap()
            .unwrap();
    let before = (meta.inode, meta.len, meta.mtime);
    f.fs.rename(
        std::path::Path::new("/dir/a.php"),
        std::path::Path::new("/dir/b.php"),
        Default::default(),
    )
    .await
    .unwrap();
    // The file kept its inode, length and time under the new name; only the path differs.
    let moved =
        f.fs.metadata(std::path::Path::new("/dir/b.php"))
            .await
            .unwrap()
            .unwrap();
    assert_eq!((moved.inode, moved.len, moved.mtime), before, "premise");
    f.fs.insert_symlink("/dir/a.php", PathBuf::from("/dir/b.php"))
        .await;
    user(cx, 0, Choice::Accept);
    rejected(reply.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file changed on disk");
}

/// A new file whose parent turns into a link after the view was shown.
#[gpui::test]
async fn open_diff_new_file_parent_becomes_a_link(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    f.fs.insert_tree("/other", json!({})).await;
    f.fs.insert_tree("/dir/sub", json!({})).await;
    // To outside the project, and to another directory inside it.
    for (target, n) in [("/other", 0), ("/dir/sub", 1)] {
        let mut reply = open(&mut f, cx, "/dir/x/z.php", "x\n");
        f.fs.insert_symlink("/dir/x", PathBuf::from(target)).await;
        user(cx, n, Choice::Accept);
        rejected(reply.try_recv().unwrap(), TAB);
        assert_eq!(last_error(cx), "file changed on disk", "{target}");
        use fs::Fs as _;
        f.fs.remove_file(std::path::Path::new("/dir/x"), Default::default())
            .await
            .unwrap();
    }
}

/// A call queued for a client that has already left shows nothing.
#[gpui::test]
async fn open_diff_of_a_departed_client_shows_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let (reply, rx) = oneshot::channel();
    f.calls
        .try_send(Call::Tool {
            client: "client".into(),
            conn: 1,
            generation: 0,
            name: OPEN.into(),
            args: args("/dir/a.php", "x\n", TAB),
            reply,
        })
        .unwrap();
    drop(rx);
    cx.run_until_parked();
    assert_eq!(shown(cx), 0, "no view was started");
    assert_eq!(open_diffs(cx), 0);
    assert_eq!(last_error(cx), "cancelled");
}

#[gpui::test]
async fn open_diff_hardlink_made_after_show(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    f.links.set(2);
    user(cx, 0, Choice::Accept);
    rejected(reply.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file has more than one link");
}

#[gpui::test]
async fn open_diff_symlink_swapped(cx: &mut TestAppContext) {
    use fs::Fs as _;
    let (mut f, cx) = setup(cx).await;
    // To a file outside the project, and to another one inside it.
    for (target, n) in [("/etc/hosts", 0), ("/dir/b.php", 1)] {
        let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
        f.fs.remove_file(std::path::Path::new("/dir/a.php"), Default::default())
            .await
            .unwrap();
        f.fs.insert_symlink("/dir/a.php", PathBuf::from(target))
            .await;
        user(cx, n, Choice::Accept);
        rejected(reply.try_recv().unwrap(), TAB);
        assert_eq!(last_error(cx), "file changed on disk", "{target}");
        f.fs.remove_file(std::path::Path::new("/dir/a.php"), Default::default())
            .await
            .unwrap();
        f.fs.insert_file("/dir/a.php", b"old\n".to_vec()).await;
    }
}

#[gpui::test]
async fn open_diff_new_file(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut reply = open(&mut f, cx, "/dir/deep/er/new.php", "<?php\n");
    assert_eq!(reply.try_recv(), Ok(None));
    let seen = cx.update(|_, cx| {
        let seen = &cx.global::<Fake>().shown[0];
        (seen.name.clone(), seen.old.clone())
    });
    assert_eq!(
        seen,
        ("deep/er/new.php".to_owned(), None),
        "against nothing"
    );
    user(cx, 0, Choice::Accept);
    assert_eq!(
        texts(&reply.try_recv().unwrap().unwrap()),
        ["FILE_SAVED", "<?php\n"]
    );
    assert_eq!(
        disk(&f, "/dir/deep/er/new.php").await,
        None,
        "Zenith creates nothing"
    );
}

#[gpui::test]
async fn open_diff_new_file_appeared(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut reply = open(&mut f, cx, "/dir/new.php", "x\n");
    f.fs.insert_file("/dir/new.php", b"theirs\n".to_vec()).await;
    user(cx, 0, Choice::Accept);
    rejected(reply.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file changed on disk");
    // A link appeared there.
    let mut linked = open(&mut f, cx, "/dir/other.php", "x\n");
    f.fs.insert_symlink("/dir/other.php", PathBuf::from("/etc/hosts"))
        .await;
    user(cx, 1, Choice::Accept);
    rejected(linked.try_recv().unwrap(), TAB);
    assert_eq!(last_error(cx), "file changed on disk");
}

#[gpui::test]
async fn open_diff_same_tab_twice(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut first = open_as(&mut f, cx, 1, "/dir/a.php", "t");
    assert_eq!(first.try_recv(), Ok(None));
    let mut other = open_as(&mut f, cx, 1, "/dir/b.php", "other tab");
    let mut second = open_as(&mut f, cx, 1, "/dir/a.php", "t");
    rejected(first.try_recv().unwrap(), "t");
    assert_eq!(second.try_recv(), Ok(None));
    assert_eq!(other.try_recv(), Ok(None), "another name is another diff");
    assert_eq!(shown(cx), 3);
    assert_eq!(closed(cx), 1, "the first one's view closed");
    assert_eq!(open_diffs(cx), 2);
    user(cx, 1, Choice::Accept);
    assert_eq!(texts(&other.try_recv().unwrap().unwrap())[0], "FILE_SAVED");
    user(cx, 2, Choice::Accept);
    assert_eq!(texts(&second.try_recv().unwrap().unwrap())[0], "FILE_SAVED");
}

#[gpui::test]
async fn open_diff_two_clients_independent(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut one = open_as(&mut f, cx, 1, "/dir/a.php", "t");
    let mut two = open_as(&mut f, cx, 2, "/dir/a.php", "t");
    assert_eq!((one.try_recv(), two.try_recv()), (Ok(None), Ok(None)));
    assert_eq!(
        open_diffs(cx),
        2,
        "the same name on two connections is two diffs"
    );
    // Connection 2 closes "t": only its own.
    let mut closing = call(&mut f, cx, 2, 0, "close_tab", json!({"tab_name": "t"}));
    assert_eq!(closing.try_recv(), Ok(Some(json!("TAB_CLOSED"))));
    rejected(two.try_recv().unwrap(), "t");
    assert_eq!(one.try_recv(), Ok(None));
    assert_eq!(open_diffs(cx), 1);
    // A connection that has no such diff learns nothing and changes nothing.
    let mut none = call(&mut f, cx, 3, 0, "closeAllDiffTabs", json!({}));
    assert_eq!(none.try_recv(), Ok(Some(json!("CLOSED_0_DIFF_TABS"))));
    assert_eq!(open_diffs(cx), 1);
    // The answer of one does not touch the other.
    let mut again = open_as(&mut f, cx, 2, "/dir/b.php", "t");
    user(cx, 0, Choice::Reject);
    rejected(one.try_recv().unwrap(), "t");
    assert_eq!(again.try_recv(), Ok(None));
}

#[gpui::test]
async fn close_tab_cases(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut reply = open_as(&mut f, cx, 1, "/dir/a.php", "t");
    // Wrong name, other connection, bad arguments: nothing closes.
    let mut miss = call(&mut f, cx, 1, 0, "close_tab", json!({"tab_name": "nope"}));
    assert_eq!(miss.try_recv(), Ok(Some(json!("TAB_CLOSED"))));
    let mut foreign = call(&mut f, cx, 2, 0, "close_tab", json!({"tab_name": "t"}));
    assert_eq!(foreign.try_recv(), Ok(Some(json!("TAB_CLOSED"))));
    for bad in [json!({}), json!({"tab_name": 3}), json!(null)] {
        let mut invalid = call(&mut f, cx, 1, 0, "close_tab", bad);
        refused(invalid.try_recv().unwrap(), "invalid arguments");
    }
    assert_eq!(reply.try_recv(), Ok(None));
    assert_eq!(open_diffs(cx), 1);
    // The owner closes it: the open call is answered as rejected, the view closes.
    let mut mine = call(&mut f, cx, 1, 0, "close_tab", json!({"tab_name": "t"}));
    assert_eq!(mine.try_recv(), Ok(Some(json!("TAB_CLOSED"))));
    rejected(reply.try_recv().unwrap(), "t");
    assert_eq!(closed(cx), 1);
    assert_eq!(open_diffs(cx), 0);
    assert_eq!(disk(&f, "/dir/a.php").await.as_deref(), Some("old\n"));
}

#[gpui::test]
async fn close_all_diff_tabs(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut mine: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|tab| open_as(&mut f, cx, 1, "/dir/a.php", tab))
        .collect();
    let mut theirs = open_as(&mut f, cx, 2, "/dir/b.php", "a");
    let mut all = call(&mut f, cx, 1, 0, "closeAllDiffTabs", json!({}));
    assert_eq!(all.try_recv(), Ok(Some(json!("CLOSED_3_DIFF_TABS"))));
    for (reply, tab) in mine.iter_mut().zip(["a", "b", "c"]) {
        rejected(reply.try_recv().unwrap(), tab);
    }
    assert_eq!(
        theirs.try_recv(),
        Ok(None),
        "another connection's diff stays"
    );
    assert_eq!(closed(cx), 3);
    assert_eq!(open_diffs(cx), 1);
    let mut none = call(&mut f, cx, 1, 0, "closeAllDiffTabs", json!({}));
    assert_eq!(none.try_recv(), Ok(Some(json!("CLOSED_0_DIFF_TABS"))));
}

#[gpui::test]
async fn open_diff_limits(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    // One connection may hold MAX_WAITS_PER_CONN.
    let tabs: Vec<String> = (0..MAX_WAITS_PER_CONN).map(|n| format!("t{n}")).collect();
    let mut kept: Vec<_> = tabs
        .iter()
        .map(|tab| open_as(&mut f, cx, 1, "/dir/a.php", tab))
        .collect();
    let mut over = open_as(&mut f, cx, 1, "/dir/a.php", "one too many");
    refused(over.try_recv().unwrap(), "too many diffs open");
    assert_eq!(open_diffs(cx), MAX_WAITS_PER_CONN);
    assert!(kept.iter_mut().all(|reply| reply.try_recv() == Ok(None)));
    // The server holds 16 in all: the 17th is refused with an MCP error.
    for conn in 2..=4 {
        for n in 0..MAX_WAITS_PER_CONN {
            let mut reply = open_as(&mut f, cx, conn, "/dir/a.php", &format!("t{n}"));
            assert_eq!(reply.try_recv(), Ok(None));
            kept.push(reply);
        }
    }
    assert_eq!(open_diffs(cx), 16);
    let mut seventeenth = open_as(&mut f, cx, 5, "/dir/a.php", "t");
    refused(seventeenth.try_recv().unwrap(), "too many diffs open");
    assert_eq!(shown(cx), 16);
}

#[gpui::test]
async fn open_diff_revoked_during_show_shows_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    cx.update(|_, cx| cx.set_global(ShowGates::default()));
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    assert_eq!(reply.try_recv(), Ok(None), "held at the gate");
    forget(cx);
    cx.update(|_, cx| cx.global_mut::<ShowGates>().0.remove(0).send(()).unwrap());
    cx.run_until_parked();
    refused(reply.try_recv().unwrap(), "Denied by the user");
    assert_eq!(shown(cx), 0, "no view for a revoked client");
    assert_eq!(open_diffs(cx), 0);
}

#[gpui::test]
async fn open_diff_forget_disable_disconnect_end_the_diff(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    // Forget: the view closes and the call is denied.
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    forget(cx);
    assert_eq!(closed(cx), 1);
    assert_eq!(reply.try_recv().unwrap().unwrap()["success"], false);
    assert_eq!(open_diffs(cx), 0);
    // The client leaves.
    let reply = call(&mut f, cx, 1, 1, OPEN, args("/dir/a.php", "x\n", TAB));
    assert_eq!(open_diffs(cx), 1);
    drop(reply);
    cx.run_until_parked();
    assert_eq!(closed(cx), 2);
    assert_eq!(open_diffs(cx), 0);
    // The server is turned off.
    let mut third = call(&mut f, cx, 1, 1, OPEN, args("/dir/a.php", "x\n", TAB));
    assert_eq!(open_diffs(cx), 1);
    set_enabled(cx, false);
    assert_eq!(closed(cx), 3);
    assert_eq!(open_diffs(cx), 0);
    assert!(third.try_recv().is_err(), "cancelled");
}

#[gpui::test]
async fn forget_closes_views_while_the_pump_is_busy(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let _first = open(&mut f, cx, "/dir/a.php", "x\n");
    assert_eq!(shown(cx), 1);
    // The pump is held in the show phase of a second call.
    cx.update(|_, cx| cx.set_global(ShowGates::default()));
    let _busy = open_as(&mut f, cx, 1, "/dir/b.php", "other");
    forget(cx);
    assert_eq!(
        closed(cx),
        1,
        "closed at once, not when the pump comes back"
    );
    assert_eq!(open_diffs(cx), 0);
}

#[gpui::test]
async fn open_diff_app_quit_closes_views(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let _reply = open(&mut f, cx, "/dir/a.php", "x\n");
    assert_eq!(open_diffs(cx), 1);
    let closed = cx.update(|_, cx| cx.global::<Fake>().closed.clone());
    // The quit handlers run and the windows go: only the view's counter is left to read.
    cx.cx.update(|cx| cx.shutdown());
    assert_eq!(closed.get(), 1);
}

#[gpui::test]
async fn open_diff_accept_and_forget_in_one_turn_applies_nothing(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    let server = server(cx);
    cx.update(|_, cx| {
        let answer = cx.global_mut::<Fake>().answers[0].take().unwrap();
        answer.send(Choice::Accept).unwrap();
        server.update(cx, |server, cx| server.forget_approvals(cx));
    });
    cx.run_until_parked();
    let reply = reply.try_recv().unwrap().unwrap();
    assert!(reply.get("content").is_none(), "no FILE_SAVED: {reply}");
    assert_eq!(reply["message"], "Denied by the user");
}

#[gpui::test]
async fn open_diff_show_phase_times_out(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    cx.update(|_, cx| cx.set_global(Stall));
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    assert_eq!(reply.try_recv(), Ok(None));
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    refused(reply.try_recv().unwrap(), "timed out");
    assert_eq!(shown(cx), 0);
}

#[gpui::test]
async fn open_diff_without_a_view_is_refused(cx: &mut TestAppContext) {
    let (mut f, cx) = setup_with(cx, false).await;
    let mut reply = open(&mut f, cx, "/dir/a.php", "x\n");
    refused(reply.try_recv().unwrap(), "diff view is not available");
    assert_eq!(open_diffs(cx), 0);
}

#[test]
fn mcp_result_shapes() {
    let result = rpc::mcp_result(&["a", "b"], false);
    assert_eq!(
        rpc::tool_reply(json!(7), &result),
        json!({"jsonrpc":"2.0","id":7,"result":{
            "content":[{"type":"text","text":"a"},{"type":"text","text":"b"}],"isError":false}})
    );
    // What the log wants stays on this side.
    let mut logged = rpc::mcp_result(&["DIFF_REJECTED", "t"], false);
    logged["zenithError"] = json!("file changed on disk");
    assert_eq!(
        rpc::tool_reply(json!(7), &logged)["result"],
        json!({"content":[{"type":"text","text":"DIFF_REJECTED"},{"type":"text","text":"t"}],"isError":false})
    );
    assert_eq!(
        rpc::tool_reply(json!(8), &rpc::mcp_result(&["bad"], true))["result"]["isError"],
        true
    );
}
