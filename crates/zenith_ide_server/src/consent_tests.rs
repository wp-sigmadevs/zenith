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

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} is not shown"));
    cx.simulate_click(bounds.center(), Modifiers::none());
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
    let focus = shown.read_with(cx, |modal, _| modal.allow_once_focus.clone());
    cx.update(|window, _| assert!(focus.is_focused(window), "Allow once is focused"));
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
        cx.update(|window, _| assert!(once.is_focused(window), "{name}: Allow once first"));
        for (want, label) in [(&always, "Always"), (&deny, "Deny"), (&once, "Allow once")] {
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
            "params":{"name":"getWorkspaceFolders","arguments":{}}});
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
}
