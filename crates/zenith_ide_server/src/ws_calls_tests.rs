//! What a connection hands the pump with each tool call (06.7a/b): the generation it was allowed
//! under, and separate in-flight counts for calls that wait for the user. Real sockets, a test pump.

use crate::{
    consent::Consent,
    rpc,
    waits::{MAX_WAITS_PER_CONN, TEST_WAIT},
    ws::{self, Call},
};
use async_tungstenite::{
    client_async,
    tungstenite::{Message, client::IntoClientRequest as _, http},
};
use futures::{
    StreamExt as _,
    channel::{mpsc, oneshot},
};
use serde_json::{Value, json};
use std::{
    future::Future,
    sync::{Arc, Mutex, atomic::AtomicU64},
    time::Duration,
};

const T: &str = "0123456789abcdef0123456789abcdef";
const AUTH: &str = "x-claude-code-ide-authorization";

type Sock = async_tungstenite::WebSocketStream<smol::net::TcpStream>;

#[allow(clippy::disallowed_methods)] // real sockets need real time
async fn sleep(duration: Duration) {
    smol::Timer::after(duration).await;
}

/// What the test pump saw and holds.
#[derive(Default)]
struct Probe {
    /// (tool name, generation) in arrival order.
    tools: Mutex<Vec<(String, u64)>>,
    /// The answer to `Hello`, kept for the test to give.
    decision: Mutex<Option<oneshot::Sender<Consent>>>,
    /// Replies of calls the pump does not answer.
    held: Mutex<Vec<oneshot::Sender<Value>>>,
}

impl Probe {
    fn tools(&self) -> Vec<(String, u64)> {
        self.tools.lock().unwrap().clone()
    }
}

/// Answers every tool call at once, except those named in `hold`, which are kept.
async fn pump(mut calls: mpsc::Receiver<Call>, probe: Arc<Probe>, hold: &'static [&'static str]) {
    while let Some(call) = calls.next().await {
        match call {
            Call::Hello { decision, .. } => *probe.decision.lock().unwrap() = Some(decision),
            Call::Ready(_) | Call::Gone => {}
            Call::Tool {
                name,
                generation,
                reply,
                ..
            } => {
                probe.tools.lock().unwrap().push((name.clone(), generation));
                if hold.contains(&name.as_str()) {
                    probe.held.lock().unwrap().push(reply);
                } else {
                    reply.send(json!({"tabs": []})).ok();
                }
            }
        }
    }
}

/// Runs `body` against a live server whose revocation counter starts at `revoked`, panicking
/// "hung" after 5 s.
fn with_server<F: Future<Output = ()>>(
    revoked: u64,
    hold: &'static [&'static str],
    body: impl FnOnce(u16, Arc<Probe>) -> F,
) {
    smol::block_on(async {
        let (calls_tx, calls_rx) = mpsc::channel(ws::CALL_QUEUE);
        let listener = ws::bind().unwrap();
        let port = listener.local_addr().unwrap().port();
        let probe = Arc::new(Probe::default());
        let serve = ws::serve_revocable(
            listener.incoming(),
            port,
            Arc::from(T),
            || sleep(ws::HANDSHAKE_TIMEOUT),
            || sleep(Duration::from_millis(10)),
            ws::MAX_CONNECTIONS,
            calls_tx,
            Arc::new(AtomicU64::new(revoked)),
        );
        let serve = async {
            serve.await;
            panic!("server exited");
        };
        let deadline = async {
            sleep(Duration::from_secs(5)).await;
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

async fn connect(port: u16) -> Sock {
    let stream = smol::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let mut request = format!("ws://127.0.0.1:{port}/")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert(http::HeaderName::from_static(AUTH), T.parse().unwrap());
    client_async(request, stream).await.unwrap().0
}

async fn send(socket: &mut Sock, message: Value) {
    socket
        .send(Message::text(message.to_string()))
        .await
        .unwrap();
}

async fn recv(socket: &mut Sock) -> Value {
    let Some(Ok(Message::Text(text))) = socket.next().await else {
        panic!("no frame");
    };
    serde_json::from_str(text.as_str()).unwrap()
}

fn hello(id: u64) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"initialize","params":{"clientInfo":{"name":"t"}}})
}

fn call(id: u64, name: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":{}}})
}

/// Waits until the pump holds the connection's `Hello`, then allows it.
async fn allow(probe: &Probe) {
    let decision = loop {
        if let Some(decision) = probe.decision.lock().unwrap().take() {
            break decision;
        }
        sleep(Duration::from_millis(10)).await;
    };
    decision.send(Consent::AllowedOnce).unwrap();
}

async fn until(probe: &Probe, tools: usize) {
    while probe.tools().len() < tools {
        sleep(Duration::from_millis(10)).await;
    }
}

#[test]
fn call_generation_is_the_one_the_user_allowed_at() {
    // The counter was already at 5 when the client said hello: both the call that waited for the
    // answer (held) and the one sent after it (live) carry 5, not 0.
    with_server(5, &[], |port, probe| async move {
        let mut socket = connect(port).await;
        send(&mut socket, call(1, "getOpenEditors")).await;
        send(&mut socket, hello(2)).await;
        assert_eq!(recv(&mut socket).await["id"], 2);
        allow(&probe).await;
        assert_eq!(recv(&mut socket).await["id"], 1);
        send(&mut socket, call(3, "getOpenEditors")).await;
        assert_eq!(recv(&mut socket).await["id"], 3);
        assert_eq!(
            probe.tools(),
            [
                ("getOpenEditors".to_owned(), 5),
                ("getOpenEditors".to_owned(), 5)
            ]
        );
    });
}

#[test]
fn waits_have_their_own_in_flight_count_and_cap() {
    with_server(
        0,
        &[TEST_WAIT, "getOpenEditors"],
        |port, probe| async move {
            let mut socket = connect(port).await;
            send(&mut socket, hello(1)).await;
            assert_eq!(recv(&mut socket).await["id"], 1);
            allow(&probe).await;
            // Waits and ordinary calls fill their own counts: 4 + 8 are all in flight at once.
            for id in 0..MAX_WAITS_PER_CONN as u64 {
                send(&mut socket, call(10 + id, TEST_WAIT)).await;
            }
            for id in 0..ws::MAX_IN_FLIGHT as u64 {
                send(&mut socket, call(100 + id, "getOpenEditors")).await;
            }
            until(&probe, MAX_WAITS_PER_CONN + ws::MAX_IN_FLIGHT).await;
            // One more of either kind is refused as busy, without reaching the pump.
            send(&mut socket, call(20, TEST_WAIT)).await;
            send(&mut socket, call(200, "getOpenEditors")).await;
            let busy = rpc::busy(json!(20));
            assert_eq!(recv(&mut socket).await, busy);
            assert_eq!(recv(&mut socket).await, rpc::busy(json!(200)));
            assert_eq!(probe.tools().len(), MAX_WAITS_PER_CONN + ws::MAX_IN_FLIGHT);
            // An answered wait frees its count.
            let first = probe.held.lock().unwrap().remove(0);
            first.send(json!({"success": true})).unwrap();
            assert_eq!(recv(&mut socket).await["id"], 10);
            send(&mut socket, call(21, TEST_WAIT)).await;
            until(&probe, MAX_WAITS_PER_CONN + ws::MAX_IN_FLIGHT + 1).await;
            assert_eq!(
                probe.tools().len(),
                MAX_WAITS_PER_CONN + ws::MAX_IN_FLIGHT + 1
            );
            // Four waits are open again: one more is busy.
            send(&mut socket, call(22, TEST_WAIT)).await;
            assert_eq!(recv(&mut socket).await, rpc::busy(json!(22)));
            // An answered ordinary call frees no wait slot (first ordinary reply: after the 3
            // waits still held).
            let ordinary = probe.held.lock().unwrap().remove(MAX_WAITS_PER_CONN - 1);
            ordinary.send(json!({"tabs": []})).unwrap();
            assert_eq!(recv(&mut socket).await["id"], 100);
            send(&mut socket, call(23, TEST_WAIT)).await;
            assert_eq!(recv(&mut socket).await, rpc::busy(json!(23)));
        },
    );
}
