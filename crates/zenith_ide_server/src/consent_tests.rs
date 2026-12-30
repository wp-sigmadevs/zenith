//! The consent modal and the stored "always" answers (06.5c).

use crate::{
    ApproveConnection, ForgetConnectionApprovals,
    consent::{self, Consent, MAX_PENDING, NAMESPACE},
    consent_modal::ConsentModal,
    server::{CallsTap, IdeServer, LockDirOverride, ServerTap},
    status::StatusKind,
    ws::{self, Call},
};
use db::kvp::KeyValueStore;
use futures::channel::{
    mpsc::{self, TryRecvError},
    oneshot,
};
use gpui::{
    BorrowAppContext as _, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    Modifiers, TestAppContext, VisualTestContext, Window, div, point, px,
};
use project::Project;
use serde_json::json;
use settings::SettingsStore;
use std::{cell::Cell, rc::Rc, time::Duration};
use theme::ThemeRegistry;
use ui::prelude::*;
use workspace::{DismissDecision, ModalView, MultiWorkspace, Workspace};

struct Fx {
    workspace: Entity<Workspace>,
    calls: mpsc::Sender<Call>,
    _root: tempfile::TempDir,
}

/// Binds the real keymap files, as the app does: Tab and Esc come from them.
fn bind_keymaps(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        for json in [
            include_str!("../../../assets/keymaps/default-macos.json"),
            include_str!("../../../assets/keymaps/zenith.json"),
        ] {
            let bindings = match settings::KeymapFile::load(json, cx) {
                settings::KeymapFileLoadResult::Success { key_bindings }
                | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                    key_bindings
                }
                settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                    panic!("{error:#}")
                }
            };
            cx.bind_keys(bindings);
        }
    });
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

async fn setup<'a>(cx: &'a mut TestAppContext, roots: &[&str]) -> (Fx, &'a mut VisualTestContext) {
    let root = tempfile::tempdir().unwrap();
    let ide_dir = root.path().join("ide");
    let app_state = cx.update(|cx| {
        // A database of its own: the shared fallback would carry answers between tests.
        cx.set_global(db::AppDatabase::test_new());
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        workspace::init(app_state.clone(), cx);
        editor::init(cx);
        crate::init(cx);
        cx.set_global(LockDirOverride(ide_dir));
        cx.set_global(CallsTap(Vec::new()));
        cx.set_global(ServerTap(Vec::new()));
        app_state
    });
    let fs = app_state.fs.as_fake();
    fs.insert_tree("/dir", json!({ "a.php": "x\n" })).await;
    fs.insert_tree("/dir2", json!({ "b.php": "y\n" })).await;
    let paths: Vec<&std::path::Path> = roots.iter().map(std::path::Path::new).collect();
    let project = Project::test(app_state.fs.clone(), paths, cx).await;
    let (multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
    bind_keymaps(cx);
    set_enabled(cx, true);
    let calls = cx.update(|_, cx| cx.global::<CallsTap>().0[0].clone());
    (
        Fx {
            workspace,
            calls,
            _root: root,
        },
        cx,
    )
}

fn server(cx: &mut VisualTestContext) -> Entity<IdeServer> {
    cx.update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .expect("server is alive")
}

fn hello(f: &mut Fx, cx: &mut VisualTestContext, name: &str) -> oneshot::Receiver<Consent> {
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

fn modal(f: &Fx, cx: &mut VisualTestContext) -> Option<Entity<ConsentModal>> {
    f.workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<ConsentModal>(cx)
    })
}

/// Clicks `id` once the modal's input guard (see `INPUT_GUARD`) has passed.
fn click(cx: &mut VisualTestContext, id: &'static str) {
    cx.executor().advance_clock(Duration::from_millis(600));
    click_now(cx, id);
}

/// Clicks `id` without moving the clock.
fn click_now(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} is not shown"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
    // The app's next frame: callbacks set for it run now.
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

fn pending_len(cx: &mut VisualTestContext) -> usize {
    server(cx).read_with(cx, |server, _| server.pending_len())
}

fn stored(key: &str, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        KeyValueStore::global(cx)
            .scoped(NAMESPACE)
            .read(key)
            .unwrap()
    })
}

fn title(f: &Fx, cx: &mut VisualTestContext) -> String {
    let modal = modal(f, cx).expect("the modal is open");
    modal
        .read_with(cx, |modal, _| modal.title())
        .expect("a client is shown")
        .to_string()
}

#[test]
fn consent_key_format() {
    assert_eq!(
        consent::key(&["/p".to_string()], "claude-code"),
        "/p\u{0}claude-code"
    );
    assert_eq!(
        consent::key(&["/a".to_string(), "/b".to_string()], "x"),
        "/a\u{0}/b\u{0}x"
    );
    assert_eq!(consent::key(&[], "x"), "\u{0}x");
}

#[gpui::test]
async fn always_allow_is_remembered(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut first = hello(&mut f, cx, "claude-code");
    assert!(modal(&f, cx).is_some(), "asked");
    click(cx, "zenith-ide-allow-always");
    assert_eq!(first.try_recv(), Ok(Some(Consent::AllowedAlways)));
    assert!(modal(&f, cx).is_none(), "closed by the answer");
    assert_eq!(stored("/dir\u{0}claude-code", cx).as_deref(), Some("allow"));
    set_enabled(cx, false);
    set_enabled(cx, true);
    f.calls = cx.update(|_, cx| cx.global::<CallsTap>().0.last().unwrap().clone());
    let mut again = hello(&mut f, cx, "claude-code");
    assert_eq!(again.try_recv(), Ok(Some(Consent::AllowedAlways)));
    assert!(modal(&f, cx).is_none(), "not asked again");
    assert_eq!(pending_len(cx), 0);
}

#[gpui::test]
async fn allow_once_is_not_stored(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut rx = hello(&mut f, cx, "claude-code");
    click(cx, "zenith-ide-allow-once");
    assert_eq!(rx.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(stored("/dir\u{0}claude-code", cx), None);
}

#[gpui::test]
async fn no_roots_is_not_stored(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &[]).await;
    let mut rx = hello(&mut f, cx, "claude-code");
    click(cx, "zenith-ide-allow-always");
    assert_eq!(rx.try_recv(), Ok(Some(Consent::AllowedAlways)));
    assert_eq!(stored(&consent::key(&[], "claude-code"), cx), None);
}

#[gpui::test]
async fn esc_denies(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut rx = hello(&mut f, cx, "claude-code");
    assert!(modal(&f, cx).is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(rx.try_recv(), Ok(Some(Consent::Denied)));
    assert!(modal(&f, cx).is_none());
}

#[gpui::test]
async fn deny_button_denies(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut rx = hello(&mut f, cx, "claude-code");
    click(cx, "zenith-ide-deny");
    assert_eq!(rx.try_recv(), Ok(Some(Consent::Denied)));
    assert!(modal(&f, cx).is_none());
}

#[gpui::test]
async fn modal_survives_hide(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut rx = hello(&mut f, cx, "claude-code");
    let hidden = f
        .workspace
        .update_in(cx, |workspace, window, cx| workspace.hide_modal(window, cx));
    assert!(!hidden, "hide_modal is refused");
    cx.simulate_click(point(px(2.), px(2.)), Modifiers::none());
    cx.run_until_parked();
    assert!(modal(&f, cx).is_some(), "still there after a click outside");
    assert_eq!(rx.try_recv(), Ok(None));
    assert_eq!(pending_len(cx), 1);
    assert!(matches!(
        server(cx).read_with(cx, |server, _| server.status_kind()),
        StatusKind::Pending(_)
    ));
}

#[gpui::test]
async fn queue_shows_next(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut a = hello(&mut f, cx, "a");
    let mut b = hello(&mut f, cx, "b");
    assert_eq!(title(&f, cx), "a wants to connect");
    let shown = modal(&f, cx).unwrap();
    click(cx, "zenith-ide-allow-once");
    assert_eq!(a.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(b.try_recv(), Ok(None));
    assert_eq!(title(&f, cx), "b wants to connect");
    assert_eq!(modal(&f, cx).unwrap(), shown, "the same modal moved on");
    let focus = shown.read_with(cx, |modal, _| modal.deny_focus.clone());
    cx.update(|window, _| assert!(focus.is_focused(window), "Deny is focused"));
}

#[gpui::test]
async fn modal_closes_when_client_leaves(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let rx = hello(&mut f, cx, "claude-code");
    assert!(modal(&f, cx).is_some());
    drop(rx);
    f.calls.try_send(Call::Gone).unwrap();
    cx.run_until_parked();
    assert!(modal(&f, cx).is_none());
    assert_eq!(pending_len(cx), 0);
}

/// The longest capability line wraps inside the dialog instead of running past its edge.
#[gpui::test]
async fn consent_capability_line_wraps(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let _rx = hello(&mut f, cx, "claude-code");
    let dialog = cx.debug_bounds("zenith-alert-dialog").unwrap();
    let long = cx.debug_bounds("zenith-ide-can-selection-text").unwrap();
    let short = cx.debug_bounds("zenith-ide-can-folders-text").unwrap();
    assert!(long.right() <= dialog.right(), "{long:?} in {dialog:?}");
    assert!(long.size.height > short.size.height, "{long:?} {short:?}");
}

#[gpui::test]
async fn consent_modal_renders_light_and_dark(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let _rx = hello(&mut f, cx, "claude-code");
    let shown = modal(&f, cx).unwrap();
    let (once, always, deny) = shown.read_with(cx, |modal, _| {
        (
            modal.allow_once_focus.clone(),
            modal.always_focus.clone(),
            modal.deny_focus.clone(),
        )
    });
    for name in ["One Light", "Zenith Dark"] {
        cx.update(|window, cx| {
            let theme = ThemeRegistry::global(cx).get(name).expect("theme bundled");
            theme::GlobalTheme::update_theme(cx, theme);
            window.refresh();
        });
        cx.run_until_parked();
        for id in [
            "zenith-alert-dialog",
            "zenith-ide-allow-once",
            "zenith-ide-allow-always",
            "zenith-ide-deny",
        ] {
            assert!(cx.debug_bounds(id).is_some(), "{name}: {id}");
        }
        let (a, b, c) = (
            cx.debug_bounds("zenith-ide-allow-once").unwrap(),
            cx.debug_bounds("zenith-ide-allow-always").unwrap(),
            cx.debug_bounds("zenith-ide-deny").unwrap(),
        );
        assert!(
            a.right() <= b.left() && b.right() <= c.left(),
            "{name}: order"
        );
        cx.update(|window, _| assert!(deny.is_focused(window), "{name}: Deny first"));
        for (want, label) in [
            (&once, "Allow until quit"),
            (&always, "Always"),
            (&deny, "Deny"),
        ] {
            cx.simulate_keystrokes("tab");
            cx.run_until_parked();
            cx.update(|window, _| assert!(want.is_focused(window), "{name}: Tab to {label}"));
        }
    }
}

/// A modal that can refuse to close.
struct Pinned {
    focus: FocusHandle,
    pinned: Rc<Cell<bool>>,
}

impl Focusable for Pinned {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}
impl EventEmitter<DismissEvent> for Pinned {}
impl Render for Pinned {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(100.)).h(px(50.))
    }
}
impl ModalView for Pinned {
    fn on_before_dismiss(&mut self, _: &mut Window, _: &mut Context<Self>) -> DismissDecision {
        DismissDecision::Dismiss(!self.pinned.get())
    }
}

#[gpui::test]
async fn approve_action_reopens(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let pinned = Rc::new(Cell::new(true));
    f.workspace.update_in(cx, |workspace, window, cx| {
        let pinned = pinned.clone();
        workspace.toggle_modal(window, cx, move |_, cx| Pinned {
            focus: cx.focus_handle(),
            pinned,
        });
    });
    let _rx = hello(&mut f, cx, "claude-code");
    assert!(modal(&f, cx).is_none(), "the pinned modal blocks ours");
    assert_eq!(pending_len(cx), 1);
    pinned.set(false);
    f.workspace
        .update_in(cx, |workspace, window, cx| workspace.hide_modal(window, cx));
    cx.dispatch_action(ApproveConnection);
    cx.run_until_parked();
    assert!(modal(&f, cx).is_some(), "ApproveConnection opens it");
}

#[gpui::test]
async fn forget_approvals_revokes(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let key = consent::key(&["/dir".to_string()], "x");
    let store = cx.update(|_, cx| KeyValueStore::global(cx));
    store
        .scoped(NAMESPACE)
        .write(key.clone(), "allow".into())
        .await
        .unwrap();
    let mut known = hello(&mut f, cx, "x");
    assert_eq!(known.try_recv(), Ok(Some(Consent::AllowedAlways)));
    assert!(modal(&f, cx).is_none());
    // A live connection: its outbox is how selection_changed reaches it.
    let (tx, mut outbox) = mpsc::channel(ws::OUTBOX);
    f.calls.try_send(Call::Ready(tx)).unwrap();
    cx.run_until_parked();
    assert_eq!(
        outbox.try_recv(),
        Err(TryRecvError::Empty),
        "open and quiet"
    );
    cx.dispatch_action(ForgetConnectionApprovals);
    cx.run_until_parked();
    assert_eq!(stored(&key, cx), None);
    assert_eq!(
        outbox.try_recv(),
        Err(TryRecvError::Closed),
        "the live connection's outbox is closed, so its socket closes"
    );
    // The session answer is gone too: the same client is asked again.
    let mut again = hello(&mut f, cx, "x");
    assert_eq!(again.try_recv(), Ok(None));
    assert_eq!(pending_len(cx), 1);
    assert!(modal(&f, cx).is_some());
}

#[gpui::test]
async fn pending_cap_denies(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut waiting = Vec::new();
    for n in 0..MAX_PENDING {
        waiting.push(hello(&mut f, cx, &format!("c{n}")));
    }
    assert_eq!(pending_len(cx), MAX_PENDING);
    let mut ninth = hello(&mut f, cx, "one-too-many");
    assert_eq!(ninth.try_recv(), Ok(Some(Consent::Denied)));
    assert_eq!(pending_len(cx), MAX_PENDING);
    assert_eq!(MAX_PENDING, 8);
    // Not remembered: once there is room the same name is asked.
    click(cx, "zenith-ide-allow-once");
    let mut retry = hello(&mut f, cx, "one-too-many");
    assert_eq!(retry.try_recv(), Ok(None));
    assert_eq!(waiting[0].try_recv(), Ok(Some(Consent::AllowedOnce)));
}

#[gpui::test]
async fn consent_end_to_end(cx: &mut TestAppContext) {
    denied_end_to_end(cx, "getWorkspaceFolders", json!({})).await;
}

#[gpui::test]
async fn get_diagnostics_waits_for_consent(cx: &mut TestAppContext) {
    denied_end_to_end(cx, "getDiagnostics", json!({"uri": "file:///dir/a.php"})).await;
}

#[gpui::test]
async fn open_file_waits_for_consent(cx: &mut TestAppContext) {
    denied_end_to_end(cx, "openFile", json!({"filePath": "/dir/a.php"})).await;
}

/// A real socket calls `tool`; nothing is answered or logged until the user denies.
async fn denied_end_to_end(
    cx: &mut TestAppContext,
    tool: &'static str,
    arguments: serde_json::Value,
) {
    use async_tungstenite::{
        client_async,
        tungstenite::{Message, client::IntoClientRequest as _, http},
    };
    use futures::StreamExt as _;
    cx.executor().allow_parking();
    let (_f, cx) = setup(cx, &["/dir"]).await;
    let server = server(cx);
    let (port, token) = server.read_with(cx, |server, _| {
        let StatusKind::Listening { port } = server.status_kind() else {
            panic!("not listening");
        };
        (port, server.token().unwrap().to_string())
    });
    let client = cx.background_executor.spawn(async move {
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
            "params":{"clientInfo":{"name":"claude-code"}}});
        socket.send(Message::text(hello.to_string())).await.unwrap();
        let Some(Ok(Message::Text(first))) = socket.next().await else {
            panic!("no initialize reply");
        };
        let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":tool,"arguments":arguments}});
        socket.send(Message::text(call.to_string())).await.unwrap();
        let Some(Ok(Message::Text(second))) = socket.next().await else {
            panic!("no answer to the held call");
        };
        (first.to_string(), second.to_string())
    });
    // The real socket wakes tasks from other threads; give it a moment between looks.
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.debug_bounds("zenith-ide-deny").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    click(cx, "zenith-ide-deny");
    let (first, second): (String, String) = client.await;
    let first: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first["id"], 1);
    assert_eq!(first["result"]["serverInfo"]["name"], "zenith");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&second).unwrap(),
        json!({"jsonrpc":"2.0","id":2,"error":{"code":-32001,"message":"Denied by the user"}})
    );
    assert!(server.read_with(cx, |server, _| server.log().is_empty()));
}

/// Polls `rx` while the real socket and the app make progress; fails after about 5 s.
fn wait_for<T>(cx: &mut VisualTestContext, rx: &mut oneshot::Receiver<T>) -> T {
    for _ in 0..1000 {
        cx.run_until_parked();
        if let Ok(Some(value)) = rx.try_recv() {
            return value;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("nothing happened within 5 s");
}

#[gpui::test]
async fn forget_revokes_connection_without_initialized(cx: &mut TestAppContext) {
    use async_tungstenite::{
        client_async,
        tungstenite::{Message, client::IntoClientRequest as _, http},
    };
    use futures::StreamExt as _;
    cx.executor().allow_parking();
    let (_f, cx) = setup(cx, &["/dir"]).await;
    let server = server(cx);
    let (port, token) = server.read_with(cx, |server, _| {
        let StatusKind::Listening { port } = server.status_kind() else {
            panic!("not listening");
        };
        (port, server.token().unwrap().to_string())
    });
    let (allowed_tx, mut allowed_rx) = oneshot::channel::<()>();
    let (go_tx, go_rx) = oneshot::channel::<()>();
    let (out_tx, mut out_rx) = oneshot::channel::<&'static str>();
    let call = |id: u32| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"getWorkspaceFolders","arguments":{}}})
        .to_string()
    };
    let _client = cx.background_executor.spawn(async move {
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
            "params":{"clientInfo":{"name":"claude-code"}}});
        socket.send(Message::text(hello.to_string())).await.unwrap();
        socket.next().await.unwrap().unwrap();
        // No `initialized`: this connection never gets an outbox. The first call is held until
        // the user allows; its answer proves the connection is allowed.
        socket.send(Message::text(call(2))).await.unwrap();
        socket.next().await.unwrap().unwrap();
        allowed_tx.send(()).ok();
        go_rx.await.ok();
        socket.send(Message::text(call(3))).await.unwrap();
        let outcome = match socket.next().await {
            Some(Ok(Message::Text(reply))) if reply.contains("\"error\"") => "denied",
            Some(Ok(Message::Text(_))) => "served",
            _ => "closed",
        };
        out_tx.send(outcome).ok();
    });
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.debug_bounds("zenith-ide-allow-once").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    click(cx, "zenith-ide-allow-once");
    wait_for(cx, &mut allowed_rx);
    cx.dispatch_action(ForgetConnectionApprovals);
    cx.run_until_parked();
    go_tx.send(()).unwrap();
    let outcome = wait_for(cx, &mut out_rx);
    assert_ne!(outcome, "served", "a revoked connection is still served");
}

/// The connection reads the user's answer only after it stops being parked on a send: an
/// answer given and then revoked before it is read must not count as an approval.
#[gpui::test]
async fn forget_revokes_parked_connection(cx: &mut TestAppContext) {
    use async_tungstenite::{
        client_async,
        tungstenite::{Message, client::IntoClientRequest as _, http},
    };
    use futures::StreamExt as _;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    cx.executor().allow_parking();
    let (_f, cx) = setup(cx, &["/dir"]).await;
    let server = server(cx);
    let (port, token) = server.read_with(cx, |server, _| {
        let StatusKind::Listening { port } = server.status_kind() else {
            panic!("not listening");
        };
        (port, server.token().unwrap().to_string())
    });
    let (go_tx, go_rx) = oneshot::channel::<()>();
    let (out_tx, mut out_rx) = oneshot::channel::<&'static str>();
    let sent = Arc::new(AtomicUsize::new(0));
    let progress = sent.clone();
    let _client = cx.background_executor.spawn(async move {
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
            "params":{"clientInfo":{"name":"claude-code"}}});
        socket.send(Message::text(hello.to_string())).await.unwrap();
        socket.next().await.unwrap().unwrap();
        // Held until the user answers.
        let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"getWorkspaceFolders","arguments":{}}});
        socket.send(Message::text(call.to_string())).await.unwrap();
        let (mut sink, mut replies) = socket.split();
        // Each small `tools/list` request earns a large reply; nothing reads them, so the
        // connection ends up parked on a send.
        let flood = async move {
            let list = json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}).to_string();
            for _ in 0..20_000 {
                if sink.send(Message::text(list.clone())).await.is_err() {
                    break;
                }
                progress.fetch_add(1, Ordering::SeqCst);
            }
        };
        let drain = async move {
            go_rx.await.ok();
            let outcome = loop {
                match replies.next().await {
                    Some(Ok(Message::Text(reply))) => {
                        let reply: serde_json::Value =
                            serde_json::from_str(reply.as_str()).unwrap();
                        if reply["id"] == 2 {
                            break if reply.get("error").is_some() {
                                "denied"
                            } else {
                                "served"
                            };
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break "closed",
                }
            };
            out_tx.send(outcome).ok();
        };
        futures::join!(flood, drain);
    });
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.debug_bounds("zenith-ide-allow-once").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // The flood has stalled: the connection no longer reads and is parked on a send.
    let (mut last, mut quiet) = (usize::MAX, 0);
    for _ in 0..1000 {
        cx.run_until_parked();
        let now = sent.load(Ordering::SeqCst);
        quiet = if now == last && now > 0 { quiet + 1 } else { 0 };
        last = now;
        if quiet >= 60 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        quiet >= 60,
        "the connection never parked ({last} frames sent)"
    );
    click(cx, "zenith-ide-allow-once");
    cx.dispatch_action(ForgetConnectionApprovals);
    cx.run_until_parked();
    go_tx.send(()).unwrap();
    let outcome = wait_for(cx, &mut out_rx);
    assert_ne!(
        outcome, "served",
        "an approval revoked while unread still served"
    );
}

/// An answer and a Forget land in one foreground turn, so the connection cannot read the answer
/// between them. It wakes on the answer with consent still pending, so only the check made when
/// the answer is read stops the held call: nothing may reach the workspace or the log.
#[gpui::test]
async fn forget_between_answer_and_read_serves_nothing(cx: &mut TestAppContext) {
    use async_tungstenite::{
        client_async,
        tungstenite::{Message, client::IntoClientRequest as _, http},
    };
    use futures::StreamExt as _;
    cx.executor().allow_parking();
    let (_f, cx) = setup(cx, &["/dir"]).await;
    let server = server(cx);
    let (port, token) = server.read_with(cx, |server, _| {
        let StatusKind::Listening { port } = server.status_kind() else {
            panic!("not listening");
        };
        (port, server.token().unwrap().to_string())
    });
    let (held_tx, mut held_rx) = oneshot::channel::<()>();
    let (out_tx, mut out_rx) = oneshot::channel::<&'static str>();
    let _client = cx.background_executor.spawn(async move {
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
            "params":{"clientInfo":{"name":"claude-code"}}});
        socket.send(Message::text(hello.to_string())).await.unwrap();
        socket.next().await.unwrap().unwrap();
        // Held until the user answers.
        let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"getWorkspaceFolders","arguments":{}}});
        socket.send(Message::text(call.to_string())).await.unwrap();
        // `tools/list` is answered at once and in order: its reply proves the call was read.
        let list = json!({"jsonrpc":"2.0","id":3,"method":"tools/list"});
        socket.send(Message::text(list.to_string())).await.unwrap();
        let mut held_tx = Some(held_tx);
        let mut outcome = "closed";
        while let Some(Ok(Message::Text(reply))) = socket.next().await {
            let reply: serde_json::Value = serde_json::from_str(reply.as_str()).unwrap();
            if reply["id"] == 3 {
                held_tx.take().map(|tx| tx.send(()).ok());
            } else if reply["id"] == 2 {
                outcome = if reply.get("error").is_some() {
                    "denied"
                } else {
                    "served"
                };
                break;
            }
        }
        out_tx.send(outcome).ok();
    });
    wait_for(cx, &mut held_rx);
    assert_eq!(pending_len(cx), 1, "the held call's client was not asked");
    server.update(cx, |server, cx| {
        let id = server.pending_front_id().unwrap();
        server.decide(id, Consent::AllowedOnce, cx);
        server.forget_approvals(cx);
    });
    let outcome = wait_for(cx, &mut out_rx);
    cx.run_until_parked();
    assert_eq!(
        outcome, "closed",
        "a revoked answer still reached the client"
    );
    assert!(
        server.read_with(cx, |server, _| server.log().is_empty()),
        "a held call ran after the Forget"
    );
}

#[gpui::test]
async fn forget_then_hello_is_not_auto_allowed(cx: &mut TestAppContext) {
    let (_f, cx) = setup(cx, &["/dir"]).await;
    let key = consent::key(&["/dir".to_string()], "x");
    let store = cx.update(|_, cx| KeyValueStore::global(cx));
    store
        .scoped(NAMESPACE)
        .write(key.clone(), "allow".into())
        .await
        .unwrap();
    // No parking in between: the delete has not committed when the client says hello.
    let server = server(cx);
    server.update(cx, |server, cx| server.forget_approvals(cx));
    let (decision, mut answer) = oneshot::channel();
    server.update(cx, |server, cx| server.on_hello("x".into(), decision, cx));
    assert_eq!(answer.try_recv(), Ok(None), "asked, not auto-allowed");
    assert_eq!(pending_len(cx), 1);
    cx.run_until_parked();
    assert_eq!(stored(&key, cx), None);
}

#[gpui::test]
async fn allow_ignored_right_after_show(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut answer = hello(&mut f, cx, "x");
    // Tab to an Allow button, then Enter: still inside the guard window, so nothing is granted.
    cx.simulate_keystrokes("tab enter");
    cx.run_until_parked();
    assert_eq!(answer.try_recv(), Ok(None), "Tab, Enter right after show");
    click_now(cx, "zenith-ide-allow-once");
    assert_eq!(answer.try_recv(), Ok(None), "a click right after show");
    assert_eq!(pending_len(cx), 1);
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(answer.try_recv(), Ok(Some(Consent::AllowedOnce)));
}

/// A key press meant for the editor must never grant access: focus starts on Deny.
#[gpui::test]
async fn stray_enter_denies_never_allows(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut answer = hello(&mut f, cx, "x");
    let shown = modal(&f, cx).unwrap();
    let deny = shown.read_with(cx, |modal, _| modal.deny_focus.clone());
    cx.update(|window, _| assert!(deny.is_focused(window), "focus starts on Deny"));
    // Past the guard window, with no Tab: Enter activates the focused Deny.
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(answer.try_recv(), Ok(Some(Consent::Denied)));
}

#[gpui::test]
async fn button_labels_are_exact_and_in_screen_order(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let _rx = hello(&mut f, cx, "x");
    let ids = [
        "zenith-ide-allow-once",
        "zenith-ide-allow-always",
        "zenith-ide-deny",
    ];
    let mut shown: Vec<_> = ids
        .iter()
        .map(|id| (cx.debug_bounds(id).unwrap().left(), *id))
        .collect();
    shown.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let labels: Vec<&str> = shown
        .iter()
        .map(|(_, id)| match *id {
            "zenith-ide-allow-once" => "Allow until quit",
            "zenith-ide-allow-always" => "Always allow for this project",
            _ => "Deny",
        })
        .collect();
    assert_eq!(
        labels,
        ["Allow until quit", "Always allow for this project", "Deny"]
    );
}

#[gpui::test]
async fn double_click_does_not_approve_next_client(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut first = hello(&mut f, cx, "first");
    let mut second = hello(&mut f, cx, "second");
    cx.executor().advance_clock(Duration::from_millis(600));
    click_now(cx, "zenith-ide-allow-once");
    click_now(cx, "zenith-ide-allow-once");
    assert_eq!(first.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(second.try_recv(), Ok(None), "the second click is too early");
    assert_eq!(title(&f, cx), "second wants to connect");
    assert_eq!(pending_len(cx), 1);
}

#[gpui::test]
async fn deny_works_immediately(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let mut first = hello(&mut f, cx, "first");
    let mut second = hello(&mut f, cx, "second");
    click_now(cx, "zenith-ide-deny");
    assert_eq!(first.try_recv(), Ok(Some(Consent::Denied)));
    // The next client is shown now: Esc denies it at once too.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(second.try_recv(), Ok(Some(Consent::Denied)));
}

#[gpui::test]
async fn swap_refocuses_dialog_for_announcement(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let _first = hello(&mut f, cx, "first");
    let _second = hello(&mut f, cx, "second");
    let shown = modal(&f, cx).unwrap();
    let (root, once) = shown.read_with(cx, |modal, cx| {
        (modal.focus_handle(cx), modal.deny_focus.clone())
    });
    let roots = Rc::new(Cell::new(0));
    let _watch = shown.update_in(cx, |_, window, cx| {
        let roots = roots.clone();
        cx.on_focus(&root, window, move |_, _, _| roots.set(roots.get() + 1))
    });
    click(cx, "zenith-ide-allow-once");
    assert_eq!(title(&f, cx), "second wants to connect");
    assert_eq!(roots.get(), 1, "the dialog itself is focused on the swap");
    cx.update(|window, _| assert!(once.is_focused(window), "and focus ends on Deny"));
}

#[gpui::test]
async fn shift_tab_from_deny_goes_to_always(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx, &["/dir"]).await;
    let _rx = hello(&mut f, cx, "x");
    let shown = modal(&f, cx).unwrap();
    let (always, deny) = shown.read_with(cx, |modal, _| {
        (modal.always_focus.clone(), modal.deny_focus.clone())
    });
    cx.update(|window, _| assert!(deny.is_focused(window)));
    cx.simulate_keystrokes("shift-tab");
    cx.run_until_parked();
    cx.update(|window, _| assert!(always.is_focused(window), "Shift+Tab goes to Always allow"));
}

/// What an HTTP client got back.
struct HttpAnswer {
    status: u16,
    session: Option<String>,
    body: serde_json::Value,
}

/// Starts a POST to the HTTP listener; the answer is read while the app keeps running.
fn http_post(
    port: u16,
    token: &str,
    session: Option<&str>,
    message: serde_json::Value,
) -> oneshot::Receiver<Vec<u8>> {
    use futures::{AsyncReadExt as _, AsyncWriteExt as _};
    let body = message.to_string();
    let session = session.map_or(String::new(), |id| format!("Mcp-Session-Id: {id}\r\n"));
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n\
         {session}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let (tx, rx) = oneshot::channel();
    // Not tied to the test's executor: the real socket must keep going while it parks.
    std::thread::spawn(move || {
        smol::block_on(async move {
            let mut stream = smol::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut out = Vec::new();
            stream.read_to_end(&mut out).await.ok();
            tx.send(out).ok();
        })
    });
    rx
}

fn http_answer(cx: &mut VisualTestContext, rx: &mut oneshot::Receiver<Vec<u8>>) -> HttpAnswer {
    let out = wait_for(cx, rx);
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&out[..split]).to_string();
    let session = head
        .lines()
        .find_map(|line| line.strip_prefix("Mcp-Session-Id: "))
        .map(str::to_owned);
    HttpAnswer {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        session,
        body: serde_json::from_slice(&out[split..]).unwrap_or(serde_json::Value::Null),
    }
}

/// Polls until `id` is shown, while the real socket and the app make progress.
fn wait_for_shown(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.debug_bounds(id).is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("{id} never showed");
}

/// A window whose server also listens over HTTP; returns its port and token.
async fn http_setup(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext, u16, String) {
    use crate::server::TokenDirOverride;
    let (f, cx) = setup(cx, &["/dir"]).await;
    // Read when the token is made, which is when HTTP is switched on below.
    let dir = f._root.path().join("ide_server");
    cx.update(|_, cx| cx.set_global(TokenDirOverride(dir.clone())));
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .ide_server
                    .get_or_insert_default()
                    .mcp_http = Some(true);
            });
        });
    });
    cx.run_until_parked();
    let StatusKind::Listening { port } = server(cx).read_with(cx, |s, _| s.status_kind()) else {
        panic!("not listening");
    };
    let token = std::fs::read_to_string(dir.join("mcp_token")).unwrap();
    (f, cx, port, token)
}

fn initialize_message(id: u32) -> serde_json::Value {
    json!({"jsonrpc":"2.0","id":id,"method":"initialize",
        "params":{"clientInfo":{"name":"codex"}}})
}

fn tool_message(id: u32) -> serde_json::Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
        "params":{"name":"getWorkspaceFolders","arguments":{}}})
}

#[gpui::test]
async fn http_consent_end_to_end(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (_f, cx, port, token) = http_setup(cx).await;
    let server = server(cx);
    let mut rx = http_post(port, &token, None, initialize_message(1));
    let init = http_answer(cx, &mut rx);
    assert_eq!(init.status, 200);
    let sid = init.session.unwrap();
    let mut rx = http_post(
        port,
        &token,
        Some(&sid),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    assert_eq!(http_answer(cx, &mut rx).status, 202);
    // The call waits for the user; nothing runs or is logged meanwhile.
    let mut call = http_post(port, &token, Some(&sid), tool_message(2));
    wait_for_shown(cx, "zenith-ide-deny");
    assert!(server.read_with(cx, |server, _| server.log().is_empty()));
    assert_eq!(
        server.read_with(cx, |server, _| server.status_kind()),
        StatusKind::Pending("codex".into())
    );
    click(cx, "zenith-ide-allow-once");
    let answer = http_answer(cx, &mut call);
    assert_eq!((answer.status, &answer.body["id"]), (200, &json!(2)));
    assert!(answer.body.get("error").is_none(), "{}", answer.body);
    // An approved HTTP client counts as an agent that is connected.
    assert_eq!(
        server.read_with(cx, |server, _| server.status_kind()),
        StatusKind::Connected(1)
    );
    assert_eq!(server.read_with(cx, |server, _| server.log().len()), 1);
}

#[gpui::test]
async fn http_deny_end_to_end(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (_f, cx, port, token) = http_setup(cx).await;
    let server = server(cx);
    let mut rx = http_post(port, &token, None, initialize_message(1));
    let sid = http_answer(cx, &mut rx).session.unwrap();
    let mut call = http_post(port, &token, Some(&sid), tool_message(2));
    wait_for_shown(cx, "zenith-ide-deny");
    click(cx, "zenith-ide-deny");
    let answer = http_answer(cx, &mut call);
    assert_eq!(
        answer.body,
        json!({"jsonrpc":"2.0","id":2,"error":{"code":-32001,"message":"Denied by the user"}})
    );
    assert!(server.read_with(cx, |server, _| server.log().is_empty()));
}

#[gpui::test]
async fn http_forget_end_to_end(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (_f, cx, port, token) = http_setup(cx).await;
    let server = server(cx);
    let mut rx = http_post(port, &token, None, initialize_message(1));
    let sid = http_answer(cx, &mut rx).session.unwrap();
    let mut rx = http_post(
        port,
        &token,
        Some(&sid),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    assert_eq!(http_answer(cx, &mut rx).status, 202);
    let mut call = http_post(port, &token, Some(&sid), tool_message(2));
    wait_for_shown(cx, "zenith-ide-deny");
    click(cx, "zenith-ide-allow-once");
    assert_eq!(http_answer(cx, &mut call).status, 200);
    assert_eq!(
        server.read_with(cx, |server, _| server.status_kind()),
        StatusKind::Connected(1)
    );
    // Forget: the session is gone, so the next call finds none and the client starts over.
    cx.dispatch_action(ForgetConnectionApprovals);
    cx.run_until_parked();
    let mut late = http_post(port, &token, Some(&sid), tool_message(3));
    assert_eq!(http_answer(cx, &mut late).status, 404);
    assert!(matches!(
        server.read_with(cx, |server, _| server.status_kind()),
        StatusKind::Listening { .. }
    ));
    let mut again = http_post(port, &token, None, initialize_message(4));
    let second = http_answer(cx, &mut again).session.unwrap();
    assert_ne!(second, sid);
    let mut call = http_post(port, &token, Some(&second), tool_message(5));
    // Asked again.
    wait_for_shown(cx, "zenith-ide-deny");
    click(cx, "zenith-ide-deny");
    assert_eq!(http_answer(cx, &mut call).body["error"]["code"], -32001);
}
