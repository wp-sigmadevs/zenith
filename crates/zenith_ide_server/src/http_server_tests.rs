//! The HTTP listener inside the per-window server (06.8a-3): the `mcp_http` setting, the run's
//! token and its file, and the restarts. Real sockets for what a client sees.

use crate::{
    server::{
        CallsTap, IdeServer, LockDirOverride, ServeEndsImmediately, ServerTap, TokenDirOverride,
    },
    status::{IdeStatus, StatusKind, status_description, status_text},
    ws::{self, Call},
};
use futures::{
    AsyncReadExt as _, AsyncWriteExt as _,
    channel::{mpsc, oneshot},
};
use gpui::{AppContext as _, BorrowAppContext as _, Entity, TestAppContext};
use project::Project;
use settings::SettingsStore;
use std::{
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};
use workspace::{AppState, MultiWorkspace};

struct Env {
    ide_dir: PathBuf,
    token_dir: PathBuf,
    server: Entity<IdeServer>,
    _window: Entity<MultiWorkspace>,
    _root: tempfile::TempDir,
}

/// A window whose server is off until `configure` says otherwise.
async fn env(cx: &mut TestAppContext) -> Env {
    // Real sockets wake the accept tasks from the reactor thread.
    cx.executor().allow_parking();
    let root = tempfile::tempdir().unwrap();
    let ide_dir = root.path().join("ide");
    let token_dir = root.path().join("ide_server");
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        cx.set_global(LockDirOverride(ide_dir.clone()));
        cx.set_global(TokenDirOverride(token_dir.clone()));
        cx.set_global(ServerTap(Vec::new()));
        cx.set_global(CallsTap(Vec::new()));
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree("/dir", serde_json::json!({ "a.txt": "" }))
        .await;
    configure(cx, true, true, false, 0);
    let project = Project::test(app_state.fs.clone(), [Path::new("/dir")], cx).await;
    let (window, _) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    cx.run_until_parked();
    let server = cx
        .update(|cx| cx.global::<ServerTap>().0[0].upgrade())
        .expect("the window made a server");
    Env {
        ide_dir,
        token_dir,
        server,
        _window: window,
        _root: root,
    }
}

fn configure(cx: &mut TestAppContext, enabled: bool, lockfile: bool, mcp_http: bool, port: u16) {
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                let server = content
                    .zenith
                    .get_or_insert_default()
                    .ide_server
                    .get_or_insert_default();
                server.enabled = Some(enabled);
                server.claude_code_lockfile = Some(lockfile);
                server.mcp_http = Some(mcp_http);
                server.port = Some(port);
            });
        });
    });
    cx.run_until_parked();
}

fn kind(env: &Env, cx: &mut TestAppContext) -> StatusKind {
    env.server.read_with(cx, |server, _| server.status_kind())
}

fn listening_port(env: &Env, cx: &mut TestAppContext) -> u16 {
    match kind(env, cx) {
        StatusKind::Listening { port } => port,
        other => panic!("not listening: {other:?}"),
    }
}

fn token_file(env: &Env) -> PathBuf {
    env.token_dir.join("mcp_token")
}

fn locks(env: &Env) -> usize {
    std::fs::read_dir(&env.ide_dir).map_or(0, |entries| {
        entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "lock"))
            .count()
    })
}

/// POSTs `body` with `bearer` and `session` (if any) and gives the status line's code and the
/// session the answer names, while the app keeps running.
fn post_json(
    port: u16,
    bearer: Option<&str>,
    session: Option<&str>,
    body: &str,
    cx: &mut TestAppContext,
) -> (u16, Option<String>) {
    let auth = bearer.map_or(String::new(), |token| {
        format!("Authorization: Bearer {token}\r\n")
    });
    let session = session.map_or(String::new(), |id| format!("Mcp-Session-Id: {id}\r\n"));
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}{session}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let (tx, mut rx) = oneshot::channel();
    let client = cx.background_executor.spawn(async move {
        let mut stream = smol::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).await.ok();
        tx.send(out).ok();
    });
    for _ in 0..1000 {
        cx.run_until_parked();
        if let Ok(Some(out)) = rx.try_recv() {
            drop(client);
            let text = String::from_utf8_lossy(&out).to_string();
            let code = text.split(' ').nth(1).unwrap().parse().unwrap();
            let session = text
                .lines()
                .find_map(|line| line.strip_prefix("Mcp-Session-Id: "))
                .map(str::to_owned);
            return (code, session);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no answer within 5 s");
}

const INITIALIZE: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"t"}}}"#;
const PING: &str = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;

/// POSTs an `initialize`: the status code, and whether a session came with the answer.
fn initialize(port: u16, bearer: Option<&str>, cx: &mut TestAppContext) -> (u16, bool) {
    let (code, session) = post_json(port, bearer, None, INITIALIZE, cx);
    (code, session.is_some())
}

fn read_token(env: &Env) -> String {
    std::fs::read_to_string(token_file(env)).unwrap()
}

#[gpui::test]
async fn http_follows_setting(cx: &mut TestAppContext) {
    let env = env(cx).await;
    // Off by default: the WebSocket listener only, and no token file.
    let ws_port = listening_port(&env, cx);
    assert!(!token_file(&env).exists());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, ws_port)).is_ok());

    configure(cx, true, true, true, 0);
    // The status names the port to type into a client's config: the HTTP one.
    let http_port = listening_port(&env, cx);
    assert_ne!(http_port, ws_port);
    // The lock file's listener runs beside it, on its own port.
    let ws_now = env.server.read_with(cx, |server, _| server.ws_port());
    assert!(ws_now.is_some_and(|port| port != http_port));
    let token = read_token(&env);
    assert_eq!(token.len(), 32);
    assert!(
        token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    // Not the WebSocket token, and 0600 in a 0700 folder.
    let ws_token = env
        .server
        .read_with(cx, |server, _| server.token().map(str::to_owned))
        .unwrap();
    assert_ne!(token, ws_token);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            (mode(&token_file(&env)), mode(&env.token_dir)),
            (0o600, 0o700)
        );
    }
    // Only the HTTP token opens it.
    assert_eq!(initialize(http_port, None, cx).0, 401);
    assert_eq!(initialize(http_port, Some(&ws_token), cx).0, 401);
    assert_eq!(initialize(http_port, Some(&token), cx), (200, true));

    configure(cx, true, true, false, 0);
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, http_port)).is_err());
    assert_eq!(locks(&env), 1);
    assert!(matches!(kind(&env, cx), StatusKind::Listening { .. }));
}

#[gpui::test]
async fn http_only_writes_no_lock_file(cx: &mut TestAppContext) {
    let env = env(cx).await;
    assert_eq!(locks(&env), 1);
    configure(cx, true, false, true, 0);
    assert_eq!(locks(&env), 0);
    assert_eq!(
        env.server
            .read_with(cx, |server, _| server.token().map(str::to_owned)),
        None
    );
    let port = listening_port(&env, cx);
    let token = read_token(&env);
    assert_eq!(initialize(port, Some(&token), cx), (200, true));
    // Nothing wanted at all: off.
    configure(cx, true, false, false, 0);
    assert_eq!(kind(&env, cx), StatusKind::Off);
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
}

#[gpui::test]
async fn http_port_in_use(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    // The WebSocket listener runs on; the HTTP one says why it does not.
    configure(cx, true, true, true, port);
    let shown = kind(&env, cx);
    assert_eq!(
        shown,
        StatusKind::HttpError(format!("port {port} in use").into())
    );
    assert_eq!(
        status_text(&shown).map(|(text, _)| text.to_string()),
        Some(format!("IDE: MCP off, port {port} in use"))
    );
    assert!(
        env.server
            .read_with(cx, |server, _| server.token().is_some())
    );
    assert_eq!(locks(&env), 1);
    // HTTP alone has nothing left to run, and still shows why.
    configure(cx, true, false, true, port);
    assert_eq!(kind(&env, cx), shown);
    assert!(
        env.server
            .read_with(cx, |server, _| server.ws_port().is_none())
    );
    // Nothing runs, so the next settings change tries again: with the port free it starts.
    drop(taken);
    configure(cx, true, false, true, port);
    assert_eq!(listening_port(&env, cx), port);
}

#[gpui::test]
async fn token_file_refuses_symlink(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let victim = env.ide_dir.join("victim");
    std::fs::create_dir_all(&env.token_dir).unwrap();
    std::fs::write(&victim, "keep").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&victim, token_file(&env)).unwrap();
    configure(cx, true, true, true, 0);
    assert_eq!(
        kind(&env, cx),
        StatusKind::HttpError("could not write token".into())
    );
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    // The other transport is not affected.
    assert!(
        env.server
            .read_with(cx, |server, _| server.token().is_some())
    );
}

#[gpui::test]
async fn token_file_removed_on_quit(cx: &mut TestAppContext) {
    let env = env(cx).await;
    configure(cx, true, true, true, 0);
    assert!(token_file(&env).exists());
    cx.update(|cx| cx.shutdown());
    assert!(!token_file(&env).exists());
}

#[gpui::test]
async fn token_file_that_changed_is_left_on_quit(cx: &mut TestAppContext) {
    let env = env(cx).await;
    configure(cx, true, true, true, 0);
    std::fs::write(token_file(&env), "someone else's").unwrap();
    cx.update(|cx| cx.shutdown());
    assert_eq!(read_token(&env), "someone else's");
}

#[gpui::test]
async fn restart_never_reuses_a_connection_number(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let conns = |cx: &mut TestAppContext| env.server.read_with(cx, |s, _| s.conns().unwrap());
    let before = conns(cx);
    let last = (before.next(), before.next()).1;
    // Turning HTTP on restarts the transports as one new run.
    configure(cx, true, true, true, 0);
    let after = conns(cx);
    assert!(
        after.next() > last,
        "numbers go on where the old run stopped"
    );
    // Settings that change nothing for the transports do not restart them (a restart makes a
    // new WebSocket token).
    let token = |cx: &mut TestAppContext| {
        env.server
            .read_with(cx, |s, _| s.token().map(str::to_owned))
    };
    let kept = token(cx);
    configure(cx, true, true, true, 0);
    assert_eq!(token(cx), kept);
    // Neither does a port that only the HTTP listener would use, while it is off.
    configure(cx, true, true, false, 0);
    let off = token(cx);
    assert_ne!(off, kept);
    configure(cx, true, true, false, 4321);
    assert_eq!(token(cx), off);
    // With HTTP on, a new port restarts.
    configure(cx, true, true, true, 0);
    let on = token(cx);
    configure(cx, true, true, true, 4322);
    assert_ne!(token(cx), on);
}

fn free_port() -> u16 {
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    probe.local_addr().unwrap().port()
}

fn http_port(env: &Env, cx: &mut TestAppContext) -> Option<u16> {
    env.server.read_with(cx, |server, _| server.http_port())
}

#[gpui::test]
async fn restart_on_the_same_fixed_port_keeps_http(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let port = free_port();
    configure(cx, true, true, true, port);
    assert_eq!(listening_port(&env, cx), port);
    // The old run is still letting go of the port when the new one starts: the new one takes the
    // old listener over instead of binding again.
    configure(cx, true, false, true, port);
    assert_eq!(listening_port(&env, cx), port);
    let token = read_token(&env);
    assert_eq!(initialize(port, Some(&token), cx), (200, true));
    configure(cx, true, true, true, port);
    assert_eq!(listening_port(&env, cx), port);
    assert_eq!(initialize(port, Some(&token), cx), (200, true));
}

#[gpui::test]
async fn a_changed_key_restarts_after_a_failed_start(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let busy = taken.local_addr().unwrap().port();
    let before = env
        .server
        .read_with(cx, |s, _| s.token().map(str::to_owned));
    // Neither transport can start: the lock folder is a file, and the HTTP port is taken.
    let not_a_dir = tempfile::NamedTempFile::new().unwrap();
    cx.update(|cx| cx.set_global(LockDirOverride(not_a_dir.path().to_path_buf())));
    configure(cx, true, true, true, busy);
    assert!(matches!(kind(&env, cx), StatusKind::Error(_)));
    // Back to what ran before: it must start again, not be taken for running.
    cx.update(|cx| cx.set_global(LockDirOverride(env.ide_dir.clone())));
    configure(cx, true, true, false, 0);
    assert!(matches!(kind(&env, cx), StatusKind::Listening { .. }));
    let after = env
        .server
        .read_with(cx, |s, _| s.token().map(str::to_owned));
    assert!(after.is_some() && after != before);
    drop(taken);
}

#[gpui::test]
async fn a_lock_file_failure_does_not_stop_http(cx: &mut TestAppContext) {
    let env = env(cx).await;
    configure(cx, true, false, true, 0);
    let port = http_port(&env, cx).unwrap();
    let not_a_dir = tempfile::NamedTempFile::new().unwrap();
    cx.update(|cx| cx.set_global(LockDirOverride(not_a_dir.path().to_path_buf())));
    configure(cx, true, true, true, port);
    // The error is shown, and HTTP answers all the same.
    assert!(matches!(kind(&env, cx), StatusKind::Error(_)));
    // The item says that HTTP runs, which the error alone would hide.
    let item = cx.update(|cx| cx.new(|cx| IdeStatus::new(&env.server, cx)));
    let (shown, connected, http) = item.read_with(cx, |item, _| {
        (item.kind.clone(), item.connected, item.http_port)
    });
    assert_eq!(
        status_description(&shown, connected, http),
        Some(format!("MCP over HTTP is listening on port {port}").into())
    );
    assert_eq!(http_port(&env, cx), Some(port));
    let token = read_token(&env);
    assert_eq!(initialize(port, Some(&token), cx), (200, true));
    // Fixed, but a change that is none for the transports does not try the lock file again.
    cx.update(|cx| cx.set_global(LockDirOverride(env.ide_dir.clone())));
    configure(cx, true, true, true, port);
    // (The status shows the client that waits for approval now.)
    assert!(env.server.read_with(cx, |s, _| s.token().is_none()));
    // Asking for the lock file anew does.
    configure(cx, true, false, true, port);
    configure(cx, true, true, true, port);
    assert_eq!(listening_port(&env, cx), port);
    assert!(env.server.read_with(cx, |s, _| s.token().is_some()));
}

#[gpui::test]
async fn a_lock_file_that_failed_alone_is_tried_again_after_the_fix(cx: &mut TestAppContext) {
    let env = env(cx).await;
    // Default settings (lock file on, HTTP off), and the lock folder cannot be written.
    configure(cx, true, false, false, 0);
    let not_a_dir = tempfile::NamedTempFile::new().unwrap();
    cx.update(|cx| cx.set_global(LockDirOverride(not_a_dir.path().to_path_buf())));
    configure(cx, true, true, false, 0);
    assert!(matches!(kind(&env, cx), StatusKind::Error(_)));
    // Nothing runs, so any later settings change tries again.
    cx.update(|cx| cx.set_global(LockDirOverride(env.ide_dir.clone())));
    configure(cx, true, true, false, 0);
    assert!(matches!(kind(&env, cx), StatusKind::Listening { .. }));
    assert_eq!(locks(&env), 1);
}

#[gpui::test]
async fn an_unrelated_change_keeps_a_run_whose_lock_file_fails(cx: &mut TestAppContext) {
    let env = env(cx).await;
    configure(cx, true, false, true, 0);
    let port = http_port(&env, cx).unwrap();
    let token = read_token(&env);
    let not_a_dir = tempfile::NamedTempFile::new().unwrap();
    cx.update(|cx| cx.set_global(LockDirOverride(not_a_dir.path().to_path_buf())));
    configure(cx, true, true, true, port);
    assert!(matches!(kind(&env, cx), StatusKind::Error(_)));
    let (code, session) = post_json(port, Some(&token), None, INITIALIZE, cx);
    let session = session.unwrap();
    assert_eq!(code, 200);
    // The lock file keeps failing, and settings that mean nothing here keep changing: the run, its
    // port and its sessions stay.
    for _ in 0..2 {
        configure(cx, true, true, true, port);
    }
    assert_eq!(http_port(&env, cx), Some(port));
    assert_eq!(
        post_json(port, Some(&token), Some(&session), PING, cx).0,
        200
    );
}

#[gpui::test]
async fn idle_websocket_sockets_do_not_lock_out_http(cx: &mut TestAppContext) {
    let env = env(cx).await;
    configure(cx, true, true, true, 0);
    let port = http_port(&env, cx).unwrap();
    let ws_port = env.server.read_with(cx, |s, _| s.ws_port()).unwrap();
    let token = read_token(&env);
    // Fill the WebSocket listener to its cap, and past it.
    let idle: Vec<TcpStream> = (0..ws::MAX_CONNECTIONS + 4)
        .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, ws_port)).unwrap())
        .collect();
    for _ in 0..40 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(initialize(port, Some(&token), cx), (200, true));
    drop(idle);
}

#[gpui::test]
async fn the_token_file_is_written_again_when_it_goes_missing(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let port = free_port();
    configure(cx, true, true, true, port);
    let token = read_token(&env);
    std::fs::remove_file(token_file(&env)).unwrap();
    // The restart keeps the socket, so it keeps the token: its file is made again.
    configure(cx, true, false, true, port);
    assert_eq!(read_token(&env), token);
    assert_eq!(initialize(port, Some(&token), cx), (200, true));
}

#[gpui::test]
async fn a_new_port_gets_a_new_token(cx: &mut TestAppContext) {
    let env = env(cx).await;
    // The first probe stays bound until the second port is picked, so they cannot be the same.
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let first_port = probe.local_addr().unwrap().port();
    let second_port = free_port();
    drop(probe);
    configure(cx, true, true, true, first_port);
    let first = read_token(&env);
    configure(cx, true, true, true, second_port);
    let second = read_token(&env);
    assert_ne!(first, second);
    assert_eq!(initialize(second_port, Some(&first), cx).0, 401);
    assert_eq!(initialize(second_port, Some(&second), cx), (200, true));
}

#[gpui::test]
async fn the_token_goes_when_the_serve_ends(cx: &mut TestAppContext) {
    let env = env(cx).await;
    cx.update(|cx| cx.set_global(ServeEndsImmediately));
    configure(cx, true, true, true, 0);
    assert_eq!(kind(&env, cx), StatusKind::Off);
    assert!(!token_file(&env).exists());
}

#[gpui::test]
async fn the_http_token_does_not_outlive_its_listener(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let port = free_port();
    configure(cx, true, false, true, port);
    let first = read_token(&env);
    assert_eq!(initialize(port, Some(&first), cx), (200, true));
    // Another change that keeps the same HTTP socket keeps the token too.
    configure(cx, true, true, true, port);
    assert_eq!(read_token(&env), first);
    // The last listener stops: the file goes, and the token with it.
    configure(cx, true, true, false, 0);
    assert!(!token_file(&env).exists());
    configure(cx, true, true, true, 0);
    let second = read_token(&env);
    assert_ne!(second, first);
    let port = http_port(&env, cx).unwrap();
    assert_eq!(initialize(port, Some(&first), cx).0, 401);
    assert_eq!(initialize(port, Some(&second), cx), (200, true));
    // The same when the whole server is switched off.
    configure(cx, false, true, true, 0);
    assert!(!token_file(&env).exists());
}

#[gpui::test]
async fn status_item_counts_agents_while_http_is_off(cx: &mut TestAppContext) {
    let env = env(cx).await;
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    configure(cx, true, true, true, port);
    // An agent is connected over the lock file's listener.
    let mut calls = cx.update(|cx| cx.global::<CallsTap>().0.last().unwrap().clone());
    let (outbox, _notes) = mpsc::channel(ws::OUTBOX);
    calls.try_send(Call::Ready(outbox)).unwrap();
    cx.run_until_parked();
    let item = cx.update(|cx| cx.new(|cx| IdeStatus::new(&env.server, cx)));
    let (kind, connected) = item.read_with(cx, |item, _| (item.kind.clone(), item.connected));
    assert_eq!(
        kind,
        StatusKind::HttpError(format!("port {port} in use").into())
    );
    assert_eq!(connected, 1);
    assert_eq!(
        status_description(&kind, connected, None),
        Some("1 connected".into())
    );
    drop(taken);
}
