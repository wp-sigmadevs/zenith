//! `http::serve` over real loopback sockets with a test pump (the pattern of `ws_calls_tests`),
//! and `http::finish` against a scripted stream.

use crate::{
    consent::{Consent, MAX_HELD},
    http::{self, DRAIN_CAP, Head, INBOX, MAX_BODY, MAX_HEAD, MAX_SESSIONS, Request, Router},
    rpc,
    ws::{self, Call, Conns},
};
use async_tungstenite::tungstenite::Message;
use futures::{
    AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, StreamExt as _,
    channel::{mpsc, oneshot},
};
use serde_json::{Value, json};
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};

const T: &str = "0123456789abcdef0123456789abcdef";

#[allow(clippy::disallowed_methods)] // real sockets need real time
async fn sleep(duration: Duration) {
    smol::Timer::after(duration).await;
}

/// What the test pump saw and holds.
#[derive(Default)]
struct Probe {
    /// Keep every `Hello` for the test to answer, instead of allowing the client at once.
    manual: bool,
    decisions: Mutex<Vec<oneshot::Sender<Consent>>>,
    /// The revocation counter the server under test shares with its sessions.
    revoked: Arc<AtomicU64>,
    /// The connection number of every tool call, in arrival order.
    conns: Mutex<Vec<u64>>,
    hellos: AtomicUsize,
    gone: AtomicUsize,
    tools: Mutex<Vec<String>>,
    /// The reply senders of held calls, with the `tag` argument each carried.
    held: Mutex<Vec<(u64, oneshot::Sender<Value>)>>,
    /// The notification channel of the last client that said `initialized`.
    outbox: Mutex<Option<mpsc::Sender<Arc<str>>>>,
}

/// Allows every client at once and answers tool calls with `{"echo": tag}` at once, except those
/// named in `hold`, whose replies are kept for the test to give.
async fn pump(mut calls: mpsc::Receiver<Call>, probe: Arc<Probe>, hold: &'static [&'static str]) {
    while let Some(call) = calls.next().await {
        match call {
            Call::Hello { decision, .. } => {
                probe.hellos.fetch_add(1, Ordering::SeqCst);
                if probe.manual {
                    probe.decisions.lock().unwrap().push(decision);
                } else {
                    decision.send(Consent::AllowedOnce).ok();
                }
            }
            Call::Ready(tx) => *probe.outbox.lock().unwrap() = Some(tx),
            Call::Gone => {
                probe.gone.fetch_add(1, Ordering::SeqCst);
            }
            Call::Tool {
                conn,
                name,
                args,
                reply,
                ..
            } => {
                let tag = args["tag"].as_u64().unwrap_or(0);
                probe.conns.lock().unwrap().push(conn);
                probe.tools.lock().unwrap().push(name.clone());
                if hold.contains(&name.as_str()) {
                    probe.held.lock().unwrap().push((tag, reply));
                } else {
                    reply.send(json!({"echo": tag})).ok();
                }
            }
        }
    }
}

/// Runs `body` against a live HTTP server (timers a tenth of their real length), panicking
/// "hung" after 10 s.
fn with_server<F: Future<Output = ()>>(
    max_connections: usize,
    hold: &'static [&'static str],
    body: impl FnOnce(u16, Arc<Probe>) -> F,
) {
    with_probe(Probe::default(), max_connections, hold, body)
}

/// `with_server` where the test answers every `Hello` itself.
fn with_manual_consent<F: Future<Output = ()>>(
    hold: &'static [&'static str],
    body: impl FnOnce(u16, Arc<Probe>) -> F,
) {
    let probe = Probe {
        manual: true,
        ..Probe::default()
    };
    with_probe(probe, ws::MAX_CONNECTIONS, hold, body)
}

fn with_probe<F: Future<Output = ()>>(
    probe: Probe,
    max_connections: usize,
    hold: &'static [&'static str],
    body: impl FnOnce(u16, Arc<Probe>) -> F,
) {
    smol::block_on(async {
        let (calls_tx, calls_rx) = mpsc::channel(ws::CALL_QUEUE);
        let listener = ws::bind().unwrap();
        let port = listener.local_addr().unwrap().port();
        let probe = Arc::new(probe);
        let serve = http::serve(
            listener.incoming(),
            port,
            Arc::from(T),
            |duration| sleep(duration / 10),
            || sleep(Duration::from_millis(10)),
            max_connections,
            calls_tx,
            probe.revoked.clone(),
        );
        let serve = async {
            serve.await;
            panic!("server exited");
        };
        let deadline = async {
            sleep(Duration::from_secs(10)).await;
            panic!("hung");
        };
        smol::future::or(
            smol::future::or(
                smol::future::or(serve, body(port, probe.clone())),
                pump(calls_rx, probe, hold),
            ),
            deadline,
        )
        .await;
    });
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

fn parse_reply(bytes: &[u8]) -> Reply {
    let mut slots = [httparse::EMPTY_HEADER; 32];
    let mut response = httparse::Response::new(&mut slots);
    let httparse::Status::Complete(used) = response.parse(bytes).unwrap() else {
        panic!("incomplete response: {} bytes", bytes.len());
    };
    Reply {
        status: response.code.unwrap(),
        headers: response
            .headers
            .iter()
            .map(|h| {
                (
                    h.name.to_owned(),
                    String::from_utf8_lossy(h.value).into_owned(),
                )
            })
            .collect(),
        body: bytes[used..].to_vec(),
    }
}

async fn connect(port: u16) -> smol::net::TcpStream {
    smol::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap()
}

/// Sends `raw` and reads until the server closes.
async fn exchange(port: u16, raw: &[u8]) -> Vec<u8> {
    let mut stream = connect(port).await;
    // A server that dropped the connection may reset it: that is an empty answer.
    stream.write_all(raw).await.ok();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).await.ok();
    out
}

fn good_headers(port: u16) -> Vec<String> {
    vec![
        format!("Host: 127.0.0.1:{port}"),
        format!("Authorization: Bearer {T}"),
        "Content-Type: application/json".into(),
    ]
}

fn raw(method: &str, mut headers: Vec<String>, body: &str) -> Vec<u8> {
    if method == "POST" {
        headers.push(format!("Content-Length: {}", body.len()));
    }
    let mut text = format!("{method} /mcp HTTP/1.1\r\n");
    for header in headers {
        text.push_str(&header);
        text.push_str("\r\n");
    }
    text.push_str("\r\n");
    text.push_str(body);
    text.into_bytes()
}

async fn post_text(port: u16, session: Option<&str>, body: &str) -> Reply {
    let mut headers = good_headers(port);
    headers.extend(session.map(|id| format!("Mcp-Session-Id: {id}")));
    parse_reply(&exchange(port, &raw("POST", headers, body)).await)
}

async fn post(port: u16, session: Option<&str>, message: Value) -> Reply {
    post_text(port, session, &message.to_string()).await
}

async fn delete(port: u16, session: Option<&str>) -> Reply {
    let mut headers = good_headers(port);
    headers.extend(session.map(|id| format!("Mcp-Session-Id: {id}")));
    parse_reply(&exchange(port, &raw("DELETE", headers, "")).await)
}

fn hello(id: u64) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"initialize","params":{"clientInfo":{"name":"t"}}})
}

fn call(id: u64, name: &str, tag: u64) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":{"tag":tag}}})
}

fn initialized() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/initialized"})
}

/// Opens a session and returns its id.
async fn open(port: u16, id: u64) -> String {
    let reply = post(port, None, hello(id)).await;
    assert_eq!(reply.status, 200);
    reply.header("mcp-session-id").unwrap().to_owned()
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("never happened: {what}");
}

fn text_of(reply: &Value) -> Value {
    serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn http_round_trip_initialize_list_call() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        let init = post(port, None, hello(1)).await;
        assert_eq!(init.status, 200);
        let sid = init.header("mcp-session-id").unwrap().to_owned();
        assert_eq!(sid.len(), 32);
        assert!(
            sid.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        let body = init.json();
        assert_eq!(body["id"], 1);
        assert_eq!(body["result"]["protocolVersion"], rpc::PROTOCOL_VERSION);
        // Header contract of every answer.
        assert_eq!(init.header("content-type"), Some("application/json"));
        assert_eq!(init.header("cache-control"), Some("no-store"));
        assert_eq!(init.header("connection"), Some("close"));
        assert_eq!(
            init.header("content-length")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
            init.body.len()
        );
        assert!(init.headers.iter().all(|(n, _)| {
            !n.to_ascii_lowercase().starts_with("access-control")
                && !n.eq_ignore_ascii_case("www-authenticate")
        }));

        let note = post(port, Some(&sid), initialized()).await;
        assert_eq!((note.status, note.body.len()), (202, 0));
        assert!(note.header("mcp-session-id").is_none());

        let list = post(
            port,
            Some(&sid),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        )
        .await;
        assert_eq!(list.status, 200);
        assert_eq!(list.json()["result"]["tools"].as_array().unwrap().len(), 6);
        assert!(list.header("mcp-session-id").is_none());

        let tool = post(port, Some(&sid), call(3, "getOpenEditors", 7)).await;
        assert_eq!(tool.status, 200);
        let tool = tool.json();
        assert_eq!(tool["id"], 3);
        assert_eq!(text_of(&tool), json!({"echo": 7}));
        assert_eq!(*probe.tools.lock().unwrap(), ["getOpenEditors"]);

        let unknown = post(
            port,
            Some(&sid),
            json!({"jsonrpc":"2.0","id":4,"method":"nope"}),
        )
        .await;
        assert_eq!(unknown.json()["error"]["code"], -32601);
        assert_eq!(probe.hellos.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn http_session_ids_are_required_and_known() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, _probe| async move {
        let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
        // No session header on anything but initialize: 400. A made-up id: 404.
        assert_eq!(post(port, None, list.clone()).await.status, 400);
        assert_eq!(post(port, None, initialized()).await.status, 400);
        let made_up = "f".repeat(32);
        assert_eq!(post(port, Some(&made_up), list.clone()).await.status, 404);
        assert_eq!(post(port, Some(&made_up), initialized()).await.status, 404);
        // Two session headers are the gate's 400.
        let mut headers = good_headers(port);
        headers.push(format!("Mcp-Session-Id: {made_up}"));
        headers.push(format!("Mcp-Session-Id: {made_up}"));
        let both = parse_reply(&exchange(port, &raw("POST", headers, &list.to_string())).await);
        assert_eq!(both.status, 400);
    });
}

#[test]
fn http_delete_ends_the_session() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        let sid = open(port, 1).await;
        let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
        assert_eq!(post(port, Some(&sid), list.clone()).await.status, 200);
        let ended = delete(port, Some(&sid)).await;
        assert_eq!(ended.status, 204);
        assert!(ended.header("content-length").is_none());
        assert!(ended.body.is_empty());
        assert_eq!(post(port, Some(&sid), list).await.status, 404);
        assert_eq!(delete(port, Some(&sid)).await.status, 404);
        assert_eq!(delete(port, None).await.status, 400);
        // The loop saw the end and told the workspace side, once.
        until("Gone", || probe.gone.load(Ordering::SeqCst) == 1).await;
        sleep(Duration::from_millis(50)).await;
        assert_eq!(probe.gone.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn http_malformed_posts_are_refused_without_echo() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        let sid = open(port, 1).await;
        let secret = "SECRET-PAYLOAD";
        // Not JSON, a scalar, and a batch (even a valid one): 400 with the JSON-RPC error.
        let junk = post_text(port, Some(&sid), &format!("{{{secret}")).await;
        assert_eq!(junk.status, 400);
        assert_eq!(junk.json()["error"]["code"], -32700);
        assert!(!String::from_utf8_lossy(&junk.body).contains(secret));
        let scalar = post_text(port, Some(&sid), &format!("\"{secret}\"")).await;
        assert_eq!(
            (scalar.status, scalar.json()["error"]["code"].as_i64()),
            (400, Some(-32600))
        );
        assert!(!String::from_utf8_lossy(&scalar.body).contains(secret));
        let batch = post_text(
            port,
            Some(&sid),
            r#"[{"jsonrpc":"2.0","id":9,"method":"ping"},{"jsonrpc":"2.0","id":10,"method":"ping"}]"#,
        )
        .await;
        assert_eq!(
            (batch.status, batch.json()["error"]["code"].as_i64()),
            (400, Some(-32600))
        );
        // An id that is not a string or an integer, and an object that says nothing.
        for bad in [
            json!({"jsonrpc":"2.0","id":{"a":1},"method":"ping"}),
            json!({"jsonrpc":"2.0","id":1.5,"method":"ping"}),
            json!({"jsonrpc":"2.0","id":true,"method":"ping"}),
            json!({"jsonrpc":"2.0","id":1}),
        ] {
            let reply = post(port, Some(&sid), bad.clone()).await;
            assert_eq!(
                (reply.status, reply.json()["error"]["code"].as_i64()),
                (400, Some(-32600)),
                "{bad}"
            );
        }
        assert!(probe.tools.lock().unwrap().is_empty());
        // The session survived all of it.
        let ping = post(
            port,
            Some(&sid),
            json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
        )
        .await;
        assert_eq!(ping.status, 200);
    });
}

#[test]
fn http_ninth_session_evicts_the_least_recently_used() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        let mut sids = Vec::new();
        for id in 0..MAX_SESSIONS as u64 {
            sids.push(open(port, id).await);
        }
        let list = json!({"jsonrpc":"2.0","id":99,"method":"tools/list"});
        // The first session is used again, so the second is now the oldest.
        assert_eq!(post(port, Some(&sids[0]), list.clone()).await.status, 200);
        let ninth = open(port, 50).await;
        assert_eq!(post(port, Some(&sids[1]), list.clone()).await.status, 404);
        for sid in [&sids[0], &sids[2], &sids[7], &ninth] {
            assert_eq!(post(port, Some(sid), list.clone()).await.status, 200);
        }
        // The evicted session's loop ended and the workspace side was told.
        until("Gone", || probe.gone.load(Ordering::SeqCst) == 1).await;
    });
}

#[test]
fn http_refused_requests_do_no_session_work() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        let body = hello(1).to_string();
        let with = |edit: &dyn Fn(&mut Vec<String>)| {
            let mut headers = good_headers(port);
            edit(&mut headers);
            raw("POST", headers, &body)
        };
        let wrong_token = with(&|h| h[1] = format!("Authorization: Bearer {}x", &T[1..]));
        let origin = with(&|h| h.push("Origin: null".into()));
        let host = with(&|h| h[0] = "Host: evil.example".into());
        let no_auth = with(&|h| {
            h.remove(1);
        });
        for (bytes, status) in [
            (wrong_token, 401),
            (origin, 403),
            (host, 403),
            (no_auth, 401),
        ] {
            let reply = parse_reply(&exchange(port, &bytes).await);
            assert_eq!(reply.status, status);
            assert!(reply.header("mcp-session-id").is_none());
            assert!(reply.header("www-authenticate").is_none());
            assert!(reply.body.is_empty());
        }
        sleep(Duration::from_millis(50)).await;
        assert_eq!(probe.hellos.load(Ordering::SeqCst), 0);
        // One good request makes exactly one session, so nothing before it did.
        open(port, 1).await;
        until("hello", || probe.hellos.load(Ordering::SeqCst) == 1).await;
        sleep(Duration::from_millis(50)).await;
        assert_eq!(probe.hellos.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn http_concurrent_requests_on_one_session_reach_their_own_posts() {
    with_server(
        ws::MAX_CONNECTIONS,
        &["getOpenEditors"],
        |port, probe| async move {
            let sid = open(port, 1).await;
            let release = async {
                until("both calls held", || probe.held.lock().unwrap().len() == 2).await;
                // Answer the later request first.
                for want in [11, 10] {
                    let (tag, reply) = {
                        let mut held = probe.held.lock().unwrap();
                        let at = held.iter().position(|(tag, _)| *tag == want).unwrap();
                        held.remove(at)
                    };
                    reply.send(json!({"echo": tag})).unwrap();
                    sleep(Duration::from_millis(30)).await;
                }
            };
            let (a, b, ()) = futures::join!(
                post(port, Some(&sid), call(10, "getOpenEditors", 10)),
                post(port, Some(&sid), call(11, "getOpenEditors", 11)),
                release
            );
            for (reply, id) in [(a.json(), 10), (b.json(), 11)] {
                assert_eq!(reply["id"], id);
                assert_eq!(text_of(&reply), json!({"echo": id}));
            }
        },
    );
}

#[test]
fn http_duplicate_inflight_id_is_refused_and_the_first_still_answers() {
    with_server(
        ws::MAX_CONNECTIONS,
        &["getOpenEditors"],
        |port, probe| async move {
            let sid = open(port, 1).await;
            let second = async {
                until("held", || probe.held.lock().unwrap().len() == 1).await;
                let dup = post(port, Some(&sid), call(5, "getOpenEditors", 2)).await;
                assert_eq!(dup.status, 200);
                assert_eq!(dup.json()["error"]["code"], -32600);
                let (_, reply) = probe.held.lock().unwrap().remove(0);
                reply.send(json!({"echo": 1})).unwrap();
            };
            let (first, ()) =
                futures::join!(post(port, Some(&sid), call(5, "getOpenEditors", 1)), second);
            assert_eq!(text_of(&first.json()), json!({"echo": 1}));
        },
    );
}

#[test]
fn http_notifications_pushed_by_the_workspace_reach_no_request() {
    with_server(
        ws::MAX_CONNECTIONS,
        &["getOpenEditors"],
        |port, probe| async move {
            let sid = open(port, 1).await;
            assert_eq!(post(port, Some(&sid), initialized()).await.status, 202);
            until("outbox", || probe.outbox.lock().unwrap().is_some()).await;
            let waiting = post(port, Some(&sid), call(2, "getOpenEditors", 4));
            let push = async {
                until("held", || probe.held.lock().unwrap().len() == 1).await;
                // Kept in the probe: a loop whose every notification sender is gone ends.
                let mut outbox = probe.outbox.lock().unwrap().clone().unwrap();
                outbox
                    .try_send(rpc::notification("selection_changed", json!({"x": 1})))
                    .unwrap();
                // Long enough for the session loop to have forwarded it.
                sleep(Duration::from_millis(100)).await;
                let (_, reply) = probe.held.lock().unwrap().remove(0);
                reply.send(json!({"echo": 4})).unwrap();
            };
            let (reply, ()) = futures::join!(waiting, push);
            let reply = reply.json();
            assert_eq!(reply["id"], 2);
            assert_eq!(text_of(&reply), json!({"echo": 4}));
        },
    );
}

#[test]
fn http_connection_cap_is_honoured() {
    with_server(2, &[], |port, _probe| async move {
        // Two idle connections fill the cap; the third is dropped on accept.
        let first = connect(port).await;
        let second = connect(port).await;
        sleep(Duration::from_millis(50)).await;
        // A complete, valid request on a third connection gets no answer at all.
        let request = raw("POST", good_headers(port), &hello(1).to_string());
        assert!(exchange(port, &request).await.is_empty());
        // A slot frees up as soon as a client leaves (not when the request timer, 500 ms here,
        // would close it): a request is served again within 400 ms.
        drop(first);
        let mut served = None;
        for _ in 0..40 {
            let reply = exchange(
                port,
                &raw("POST", good_headers(port), &hello(1).to_string()),
            )
            .await;
            if !reply.is_empty() {
                served = Some(parse_reply(&reply));
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(served.unwrap().status, 200);
        drop(second);
    });
}

#[test]
fn http_slow_client_is_closed_without_a_reply() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, _probe| async move {
        let mut stream = connect(port).await;
        stream
            .write_all(b"POST /mcp HTTP/1.1\r\nHost: 127")
            .await
            .unwrap();
        let mut out = Vec::new();
        // The request timer (a tenth of 5 s) closes it.
        stream.read_to_end(&mut out).await.ok();
        assert!(out.is_empty());
    });
}

#[test]
fn http_refusal_with_unread_bytes_still_reaches_the_client() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, _probe| async move {
        // A refused request whose body the server never reads: the answer must survive the close
        // (a close with unread data resets the connection and the client loses the reply).
        let body = "x".repeat(50_000);
        let text = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer wrong\r\n\
                 Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut stream = connect(port).await;
        stream.write_all(text.as_bytes()).await.unwrap();
        stream.write_all(body.as_bytes()).await.unwrap();
        sleep(Duration::from_millis(100)).await;
        let mut out = Vec::new();
        stream.read_to_end(&mut out).await.unwrap();
        assert_eq!(parse_reply(&out).status, 401);
    });
}

/// A scripted stream for `finish`: it records the order of what was done to it.
struct Script {
    input: usize,
    consumed: usize,
    events: Vec<&'static str>,
    /// Writes never complete.
    stuck_write: bool,
    /// Reads never end once the input is used.
    hang: bool,
    written: Vec<u8>,
}

impl Script {
    fn new(input: usize) -> Self {
        Self {
            input,
            consumed: 0,
            events: Vec::new(),
            stuck_write: false,
            hang: false,
            written: Vec::new(),
        }
    }
}

impl AsyncRead for Script {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.events.last() != Some(&"read") {
            self.events.push("read");
        }
        let n = buf.len().min(self.input - self.consumed);
        if n == 0 && self.hang {
            return Poll::Pending;
        }
        buf[..n].fill(b'x');
        self.consumed += n;
        Poll::Ready(Ok(n))
    }
}

impl AsyncWrite for Script {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.stuck_write {
            return Poll::Pending;
        }
        self.events.push("write");
        self.written.extend_from_slice(buf);
        Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_close(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.events.push("close");
        Poll::Ready(Ok(()))
    }
}

/// Timers that have already fired.
fn fired(_: Duration) -> impl Future<Output = ()> {
    async {}
}

#[test]
fn http_finish_closes_the_write_side_then_drains_a_bounded_amount() {
    let mut stream = Script::new(DRAIN_CAP * 4);
    smol::block_on(http::finish(&mut stream, b"answer", true, &fired));
    assert_eq!(stream.written, b"answer");
    // Written, then shut down, then read: the client sees the end of the answer before we wait
    // for the rest of its request.
    assert_eq!(stream.events, ["write", "close", "read"]);
    // What was read stops at the cap.
    assert_eq!(stream.consumed, DRAIN_CAP);
    // A client that sent less is read to its end.
    let mut stream = Script::new(1000);
    smol::block_on(http::finish(&mut stream, b"answer", true, &fired));
    assert_eq!(stream.consumed, 1000);
}

#[test]
fn http_finish_drain_is_bounded_in_time_and_skipped_on_success() {
    // A client that keeps the connection open and sends nothing: the drain ends with its timer.
    let mut stream = Script::new(10);
    stream.hang = true;
    smol::block_on(http::finish(&mut stream, b"answer", true, &fired));
    assert_eq!(stream.consumed, 10);
    // A reply to a good request is not followed by a drain.
    let mut stream = Script::new(10);
    smol::block_on(http::finish(&mut stream, b"answer", false, &fired));
    assert_eq!(stream.events, ["write", "close"]);
    assert_eq!(stream.consumed, 0);
}

#[test]
fn http_finish_gives_up_on_a_stuck_write() {
    let mut stream = Script::new(10);
    stream.stuck_write = true;
    smol::block_on(http::finish(&mut stream, b"answer", true, &fired));
    assert!(stream.events.is_empty());
}

#[test]
fn http_initialized_with_an_id_is_still_a_notification() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, _probe| async move {
        let sid = open(port, 1).await;
        // The loop never answers these, so a request that waited for an answer would hold its
        // connection forever: more of them than there are connections must all get 202.
        for i in 0..66u64 {
            let method = if i % 2 == 0 {
                "notifications/initialized"
            } else {
                "ide_connected"
            };
            let note = json!({"jsonrpc":"2.0","id":100 + i,"method":method});
            let reply = post(port, Some(&sid), note).await;
            assert_eq!((reply.status, reply.body.len()), (202, 0), "{method}");
        }
        let ping = json!({"jsonrpc":"2.0","id":3,"method":"ping"});
        assert_eq!(post(port, Some(&sid), ping).await.status, 200);
    });
}

fn request_for(session: &str, body: Value) -> Request {
    Request {
        head: Head {
            method: "POST".into(),
            target: "/mcp".into(),
            headers: vec![("mcp-session-id".into(), session.as_bytes().to_vec())],
        },
        body: body.to_string().into_bytes(),
    }
}

#[test]
fn http_session_inbox_is_bounded() {
    smol::block_on(async {
        let (calls, _unread) = mpsc::channel(ws::CALL_QUEUE);
        let shared = http::Shared::new(1, Arc::from(T), calls, Arc::default(), ws::Conns::new(8));
        let (spawn, _spawned) = mpsc::unbounded();
        // The session loop is never polled, as if it were stuck: nothing leaves its inbox.
        let (sid, _router, _stuck_loop) = shared.open();
        let note = json!({"jsonrpc":"2.0","method":"notifications/cancelled"});
        let mut statuses = Vec::new();
        for _ in 0..INBOX * 3 {
            let reply = http::handle(&shared, &spawn, request_for(&sid, note.clone())).await;
            statuses.push(parse_reply(&reply).status);
        }
        let accepted = statuses.iter().take_while(|status| **status == 202).count();
        assert_eq!(accepted, INBOX + 1, "accepted before the first 503");
        assert!(statuses[accepted..].iter().all(|status| *status == 503));
        // A request gets the busy error, and leaves nothing waiting behind.
        let ping = json!({"jsonrpc":"2.0","id":7,"method":"ping"});
        let reply = http::handle(&shared, &spawn, request_for(&sid, ping.clone())).await;
        let reply = parse_reply(&reply);
        assert_eq!(reply.status, 200);
        assert_eq!(reply.json(), rpc::busy(json!(7)));
        let again = http::handle(&shared, &spawn, request_for(&sid, ping)).await;
        assert_eq!(parse_reply(&again).json(), rpc::busy(json!(7)));
    });
}

#[test]
fn http_outbound_messages_with_a_method_reach_no_request() {
    let router = Router::default();
    let (tx, mut waiting) = oneshot::channel();
    assert!(router.register("1".into(), tx));
    // A message that has an id and a method is a request to the client, not an answer.
    let request = json!({"jsonrpc":"2.0","id":1,"method":"roots/list"});
    router.deliver(&Message::text(request.to_string()));
    assert_eq!(waiting.try_recv(), Ok(None));
    let answer = json!({"jsonrpc":"2.0","id":1,"result":{}});
    router.deliver(&Message::text(answer.to_string()));
    assert!(matches!(waiting.try_recv(), Ok(Some(_))));
}

/// The user's answer to the one waiting `Hello`.
fn decide(probe: &Probe, consent: Consent) {
    probe
        .decisions
        .lock()
        .unwrap()
        .pop()
        .expect("a client waits for an answer")
        .send(consent)
        .unwrap();
}

#[test]
fn http_consent_pending_holds() {
    with_manual_consent(&[], |port, probe| async move {
        let sid = open(port, 1).await;
        assert_eq!(post(port, Some(&sid), initialized()).await.status, 202);
        until("hello", || probe.hellos.load(Ordering::SeqCst) == 1).await;
        let waiting = post(port, Some(&sid), call(2, "getOpenEditors", 5));
        let user = async {
            // The call is held, not run, for as long as nobody has answered.
            sleep(Duration::from_millis(200)).await;
            assert!(probe.tools.lock().unwrap().is_empty());
            decide(&probe, Consent::AllowedOnce);
        };
        let (reply, ()) = futures::join!(waiting, user);
        let reply = reply.json();
        assert_eq!(reply["id"], 2);
        assert_eq!(text_of(&reply), json!({"echo": 5}));
        assert_eq!(*probe.tools.lock().unwrap(), ["getOpenEditors"]);
    });
}

#[test]
fn http_deny() {
    with_manual_consent(&[], |port, probe| async move {
        let sid = open(port, 1).await;
        until("hello", || probe.hellos.load(Ordering::SeqCst) == 1).await;
        let waiting = post(port, Some(&sid), call(2, "getOpenEditors", 5));
        let user = async {
            sleep(Duration::from_millis(100)).await;
            decide(&probe, Consent::Denied);
        };
        let (reply, ()) = futures::join!(waiting, user);
        assert_eq!((reply.status, reply.json()), (200, rpc::denied(json!(2))));
        // Later calls are refused at once, and never reach the workspace side.
        let again = post(port, Some(&sid), call(3, "getOpenEditors", 6)).await;
        assert_eq!(again.json(), rpc::denied(json!(3)));
        assert!(probe.tools.lock().unwrap().is_empty());
    });
}

#[test]
fn http_forget_revokes() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        let sid = open(port, 1).await;
        assert_eq!(post(port, Some(&sid), initialized()).await.status, 202);
        let first = post(port, Some(&sid), call(2, "getOpenEditors", 1)).await;
        assert_eq!(text_of(&first.json()), json!({"echo": 1}));
        // The user presses Forget.
        probe.revoked.fetch_add(1, Ordering::SeqCst);
        // The next call is answered with nothing: the session ended, and nothing was run.
        let late = post(port, Some(&sid), call(3, "getOpenEditors", 2)).await;
        assert_eq!(late.status, 404);
        assert_eq!(*probe.tools.lock().unwrap(), ["getOpenEditors"]);
        assert_eq!(post(port, Some(&sid), initialized()).await.status, 404);
        until("Gone", || probe.gone.load(Ordering::SeqCst) == 1).await;
        // The client starts over and is asked again.
        let fresh = open(port, 4).await;
        assert_ne!(fresh, sid);
        until("second hello", || probe.hellos.load(Ordering::SeqCst) == 2).await;
        let again = post(port, Some(&fresh), call(5, "getOpenEditors", 3)).await;
        assert_eq!(text_of(&again.json()), json!({"echo": 3}));
    });
}

#[test]
fn http_too_many_held() {
    with_manual_consent(&[], |port, probe| async move {
        let sid = open(port, 1).await;
        until("hello", || probe.hellos.load(Ordering::SeqCst) == 1).await;
        let held = futures::future::join_all((0..MAX_HELD as u64).map(|i| {
            let sid = sid.clone();
            async move {
                // Staggered: a burst larger than a session's inbox is answered busy.
                sleep(Duration::from_millis(10 * i)).await;
                post(port, Some(&sid), call(10 + i, "getOpenEditors", i)).await
            }
        }));
        let user = async {
            // Long enough for every held call to have reached the session.
            sleep(Duration::from_millis(600)).await;
            let over = post(port, Some(&sid), call(99, "getOpenEditors", 99)).await;
            assert_eq!(
                (over.status, over.json()),
                (200, rpc::too_many_held(json!(99)))
            );
            decide(&probe, Consent::Denied);
        };
        let (answers, ()) = futures::join!(held, user);
        // The sixteen that were held are answered by the decision, each its own.
        for (i, reply) in answers.iter().enumerate() {
            assert_eq!(reply.json(), rpc::denied(json!(10 + i)), "{i}");
        }
        assert!(probe.tools.lock().unwrap().is_empty());
    });
}

#[test]
fn http_ping_while_tool_waits() {
    with_server(
        ws::MAX_CONNECTIONS,
        &["getOpenEditors"],
        |port, probe| async move {
            let sid = open(port, 1).await;
            assert_eq!(post(port, Some(&sid), initialized()).await.status, 202);
            let waiting = post(port, Some(&sid), call(2, "getOpenEditors", 8));
            let other = async {
                until("held", || probe.held.lock().unwrap().len() == 1).await;
                // The session answers other requests while a tool call waits.
                let ping = post(
                    port,
                    Some(&sid),
                    json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
                )
                .await;
                assert_eq!(ping.status, 200);
                assert_eq!(ping.json(), json!({"jsonrpc":"2.0","id":3,"result":{}}));
                let (_, reply) = probe.held.lock().unwrap().remove(0);
                reply.send(json!({"echo": 8})).unwrap();
            };
            let (reply, ()) = futures::join!(waiting, other);
            assert_eq!(text_of(&reply.json()), json!({"echo": 8}));
        },
    );
}

#[test]
fn http_oversize_then_ok() {
    with_server(ws::MAX_CONNECTIONS, &[], |port, probe| async move {
        // A body over the limit is refused before it is read.
        let mut headers = good_headers(port);
        headers.push(format!("Content-Length: {}", MAX_BODY + 1));
        let mut text = String::from("POST /mcp HTTP/1.1\r\n");
        text.push_str(&headers.join("\r\n"));
        text.push_str("\r\n\r\n");
        let big = parse_reply(&exchange(port, text.as_bytes()).await);
        assert_eq!((big.status, big.body.len()), (413, 0));
        // So is a head over the limit.
        let mut head = raw("POST", good_headers(port), "{}");
        let pad = format!("X-Pad: {}\r\n", "a".repeat(MAX_HEAD));
        head.splice(head.len() - 4 - 2.., pad.bytes());
        let long = parse_reply(&exchange(port, &head).await);
        assert_eq!(long.status, 431);
        // Neither left anything behind: the next request is served.
        assert_eq!(probe.hellos.load(Ordering::SeqCst), 0);
        let sid = open(port, 1).await;
        let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
        assert_eq!(post(port, Some(&sid), list).await.status, 200);
    });
}

#[test]
fn http_concurrent_sessions_same_id() {
    with_server(
        ws::MAX_CONNECTIONS,
        &["getOpenEditors"],
        |port, probe| async move {
            let (a, b) = (open(port, 1).await, open(port, 1).await);
            assert_ne!(a, b);
            // Both clients use request id 7: each session has its own table of waiting requests.
            let release = async {
                until("both held", || probe.held.lock().unwrap().len() == 2).await;
                for want in [2, 1] {
                    let (tag, reply) = {
                        let mut held = probe.held.lock().unwrap();
                        let at = held.iter().position(|(tag, _)| *tag == want).unwrap();
                        held.remove(at)
                    };
                    reply.send(json!({"echo": tag})).unwrap();
                    sleep(Duration::from_millis(30)).await;
                }
            };
            let (first, second, ()) = futures::join!(
                post(port, Some(&a), call(7, "getOpenEditors", 1)),
                post(port, Some(&b), call(7, "getOpenEditors", 2)),
                release
            );
            for (reply, tag) in [(first, 1), (second, 2)] {
                assert_eq!(reply.status, 200);
                let reply = reply.json();
                assert_eq!(reply["id"], 7);
                assert_eq!(text_of(&reply), json!({"echo": tag}));
            }
        },
    );
}

/// Runs `body(ws_port, http_port, probe)` against a WebSocket and an HTTP listener that share the
/// numbers of `conns` and have a cap each, as one server run does.
fn with_both<F: Future<Output = ()>>(conns: Conns, body: impl FnOnce(u16, u16, Arc<Probe>) -> F) {
    smol::block_on(async {
        let (calls_tx, calls_rx) = mpsc::channel(ws::CALL_QUEUE);
        let (ws_listener, http_listener) = (ws::bind().unwrap(), ws::bind().unwrap());
        let ws_port = ws_listener.local_addr().unwrap().port();
        let http_port = http_listener.local_addr().unwrap().port();
        let probe = Arc::new(Probe::default());
        let ws_serve = ws::serve_revocable(
            ws_listener.incoming(),
            ws_port,
            Arc::from(T),
            || sleep(ws::HANDSHAKE_TIMEOUT),
            || sleep(Duration::from_millis(10)),
            conns.split(),
            calls_tx.clone(),
            probe.revoked.clone(),
        );
        let http_serve = http::serve(
            http_listener.incoming(),
            http_port,
            Arc::from(T),
            |duration| sleep(duration / 10),
            || sleep(Duration::from_millis(10)),
            conns.split(),
            calls_tx,
            probe.revoked.clone(),
        );
        let servers = async {
            futures::join!(ws_serve, http_serve);
            panic!("server exited");
        };
        let deadline = async {
            sleep(Duration::from_secs(10)).await;
            panic!("hung");
        };
        smol::future::or(
            smol::future::or(
                smol::future::or(servers, body(ws_port, http_port, probe.clone())),
                pump(calls_rx, probe, &[]),
            ),
            deadline,
        )
        .await;
    });
}

/// A WebSocket client that has said hello and `initialized`, then makes one tool call.
async fn ws_call(port: u16) {
    use async_tungstenite::{
        client_async,
        tungstenite::{client::IntoClientRequest as _, http},
    };
    let stream = smol::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let mut request = format!("ws://127.0.0.1:{port}/")
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        http::HeaderName::from_static("x-claude-code-ide-authorization"),
        T.parse().unwrap(),
    );
    let (mut socket, _) = client_async(request, stream).await.unwrap();
    for message in [hello(1), initialized(), call(2, "getOpenEditors", 1)] {
        socket
            .send(Message::text(message.to_string()))
            .await
            .unwrap();
    }
    // The answers to `initialize` and to the call.
    for _ in 0..2 {
        let Some(Ok(Message::Text(_))) = socket.next().await else {
            panic!("no answer");
        };
    }
}

#[test]
fn connection_numbers_never_repeat_across_transports() {
    with_both(
        Conns::new(ws::MAX_CONNECTIONS),
        |ws_port, http_port, probe| async move {
            ws_call(ws_port).await;
            let sid = open(http_port, 1).await;
            assert_eq!(post(http_port, Some(&sid), initialized()).await.status, 202);
            let tool = post(http_port, Some(&sid), call(2, "getOpenEditors", 1)).await;
            assert_eq!(tool.status, 200);
            ws_call(ws_port).await;
            // One counter hands out the numbers, whichever listener asks.
            assert_eq!(*probe.conns.lock().unwrap(), [1, 2, 3]);
        },
    );
}

#[test]
fn connection_caps_are_per_transport() {
    with_both(Conns::new(2), |ws_port, http_port, _probe| async move {
        // Two idle WebSocket connections fill the WebSocket cap, and HTTP is served all the same:
        // a flood on one transport cannot lock the other out.
        let first = connect(ws_port).await;
        let second = connect(ws_port).await;
        sleep(Duration::from_millis(50)).await;
        let request = raw("POST", good_headers(http_port), &hello(1).to_string());
        assert_eq!(
            parse_reply(&exchange(http_port, &request).await).status,
            200
        );
        // A third WebSocket connection is still dropped.
        let third = exchange(ws_port, b"GET / HTTP/1.1\r\n\r\n").await;
        assert!(third.is_empty());
        // And the HTTP cap is its own.
        let (a, b) = (connect(http_port).await, connect(http_port).await);
        sleep(Duration::from_millis(50)).await;
        assert!(exchange(http_port, &request).await.is_empty());
        drop((first, second, a, b));
    });
}

#[test]
fn conns_hands_out_places_and_numbers() {
    let conns = Conns::after(2, 41);
    assert_eq!((conns.next(), conns.next(), conns.last()), (42, 43, 43));
    let (a, b) = (conns.acquire().unwrap(), conns.acquire().unwrap());
    assert!(conns.acquire().is_none());
    assert_eq!(conns.open(), 2);
    drop(a);
    let c = conns.acquire().unwrap();
    drop((b, c));
    assert_eq!(conns.open(), 0);
}
