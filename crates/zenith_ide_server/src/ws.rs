//! Loopback WebSocket listener: handshake gate (Host, Origin, token), size limits, and the
//! per-connection JSON-RPC loop. All connections live inside one `serve` future, so dropping it
//! closes the listener and every socket.

use crate::{
    consent::{Consent, MAX_HELD},
    rpc::{self, Route},
    token::ct_eq,
    waits::MAX_WAITS_PER_CONN,
};
use async_tungstenite::tungstenite::{
    Message,
    handshake::server::{ErrorResponse, Request, Response},
    http,
    protocol::WebSocketConfig,
};
use futures::{
    FutureExt as _, Sink, SinkExt as _, Stream, StreamExt as _,
    channel::{mpsc, oneshot},
    select_biased,
    stream::FuturesUnordered,
};
use serde_json::Value;
use smol::net::{TcpListener, TcpStream};
use std::{
    future::Future,
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

/// Largest message or frame accepted from a client.
pub const MAX_MESSAGE: usize = 1 << 20;
/// How long a client has to finish the WebSocket handshake.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Most connections (handshaking or live) served at once; further ones are dropped on accept.
pub const MAX_CONNECTIONS: usize = 64;
/// Pause after a failed accept (descriptor exhaustion and the like) before trying again.
pub const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);
/// Pushed notifications queued per client; a client further behind than this loses notes.
pub const OUTBOX: usize = 8;
/// Calls queued toward the workspace; a full queue makes connections wait (backpressure).
pub const CALL_QUEUE: usize = 16;
/// Tool calls one connection may have waiting at once; more are answered with a busy error.
pub const MAX_IN_FLIGHT: usize = 8;
/// Tool calls that wait for the user. They are counted apart from `MAX_IN_FLIGHT`, so open
/// proposals cannot keep `close_tab` and `closeAllDiffTabs` from running, and have their own
/// per-connection limit (`waits::MAX_WAITS_PER_CONN`).
fn waits_for_user(name: &str) -> bool {
    #[cfg(test)]
    if name == crate::waits::TEST_WAIT {
        return true;
    }
    name == "openDiff"
}

/// The connection numbers of one server run, shared by the WebSocket and the HTTP listeners (a
/// number never names two connections: the workspace side keys diffs and waits by it), and the
/// cap of one listener. A listener gets its own cap from `split`, so a flood on one transport
/// cannot lock the other out.
#[derive(Clone)]
pub struct Conns {
    last: Arc<AtomicU64>,
    open: Arc<AtomicUsize>,
    max: usize,
}

impl Conns {
    pub fn new(max: usize) -> Self {
        Self::after(max, 0)
    }

    /// Like `new`, but the first number is `last + 1`: a run that follows another one never
    /// reuses a number of the earlier run.
    pub fn after(max: usize, last: u64) -> Self {
        Self {
            last: Arc::new(AtomicU64::new(last)),
            open: Arc::new(AtomicUsize::new(0)),
            max,
        }
    }

    /// The same numbers, a cap (of the same size) of its own.
    pub fn split(&self) -> Self {
        Self {
            last: self.last.clone(),
            open: Arc::new(AtomicUsize::new(0)),
            max: self.max,
        }
    }

    /// The newest number handed out (0 before the first).
    pub(crate) fn last(&self) -> u64 {
        self.last.load(Ordering::SeqCst)
    }

    /// A fresh connection number; the first is 1.
    pub(crate) fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// A place for one more connection, or `None` at the cap. The place is given back when the
    /// slot drops.
    pub(crate) fn acquire(&self) -> Option<Slot> {
        self.open
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |open| {
                (open < self.max).then_some(open + 1)
            })
            .ok()
            .map(|_| Slot(self.open.clone()))
    }

    #[cfg(test)]
    pub(crate) fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }
}

impl From<usize> for Conns {
    fn from(max: usize) -> Self {
        Self::new(max)
    }
}

/// One connection's place under the cap.
pub(crate) struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

const TOKEN_HEADER: &str = "x-claude-code-ide-authorization";

/// What a connection asks of the workspace side.
pub enum Call {
    /// The client's first `initialize`: ask the user and answer on `decision`.
    Hello {
        client: Arc<str>,
        decision: oneshot::Sender<Consent>,
    },
    /// The client is ready and allowed: here is the channel to push its notifications into.
    Ready(mpsc::Sender<Arc<str>>),
    /// Run a tool and send its payload back.
    Tool {
        client: Arc<str>,
        /// The connection that asked, unique within one server run.
        conn: u64,
        /// The revocation counter when the user allowed this client (`allowed_at`): a call whose
        /// value is no longer current runs nothing.
        generation: u64,
        name: String,
        args: Value,
        reply: oneshot::Sender<Value>,
    },
    /// A client that had said hello or `initialized` has disconnected.
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Ok,
    Unauthorized,
    Forbidden,
}

/// Host first, then Origin, then the token, so a browser page (wrong Origin) is refused as
/// Forbidden whatever it sends. Exactly one Host and one token header are accepted.
pub fn check(head: &Request, port: u16, token: &str) -> Gate {
    let headers = head.headers();
    let mut hosts = headers.get_all(http::header::HOST).iter();
    let host_ok = matches!((hosts.next(), hosts.next()), (Some(host), None)
    if host.to_str().is_ok_and(|host| {
        host.eq_ignore_ascii_case(&format!("127.0.0.1:{port}"))
            || host.eq_ignore_ascii_case(&format!("localhost:{port}"))
    }));
    if !host_ok || headers.contains_key(http::header::ORIGIN) {
        return Gate::Forbidden;
    }
    let mut tokens = headers.get_all(TOKEN_HEADER).iter();
    match (tokens.next(), tokens.next()) {
        (Some(found), None) if ct_eq(found.as_bytes(), token.as_bytes()) => Gate::Ok,
        _ => Gate::Unauthorized,
    }
}

/// Binds `127.0.0.1` on a random port. Synchronous and DNS-free.
pub fn bind() -> std::io::Result<TcpListener> {
    bind_on(0)
}

/// Binds `127.0.0.1` on `port` (0: any free one).
pub fn bind_on(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::try_from(std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))?)
}

/// Accepts connections until `accepts` ends or the future is dropped. A failed accept never ends
/// it: the listener stays bound (and the lock file stays valid), so the error is logged and the
/// next accept waits `backoff_timer`. At most `max_connections` (or the cap of the shared `Conns`)
/// run at once; more are dropped.
/// `handshake_timer` makes the timer that bounds each handshake. Connections send their requests
/// for workspace data through `calls`.
pub async fn serve<T: Future, B: Future>(
    accepts: impl Stream<Item = std::io::Result<TcpStream>>,
    port: u16,
    token: Arc<str>,
    handshake_timer: impl Fn() -> T,
    backoff_timer: impl Fn() -> B,
    max_connections: impl Into<Conns>,
    calls: mpsc::Sender<Call>,
) {
    serve_revocable(
        accepts,
        port,
        token,
        handshake_timer,
        backoff_timer,
        max_connections,
        calls,
        Arc::default(),
    )
    .await
}

/// `serve` with a revocation counter the workspace side shares with every connection: once it
/// moves past the value a connection saw when the user allowed it, that connection sends no
/// more calls and no `Ready`, and closes (it is asked again when it reconnects).
#[allow(clippy::too_many_arguments)]
pub async fn serve_revocable<T: Future, B: Future>(
    accepts: impl Stream<Item = std::io::Result<TcpStream>>,
    port: u16,
    token: Arc<str>,
    handshake_timer: impl Fn() -> T,
    backoff_timer: impl Fn() -> B,
    max_connections: impl Into<Conns>,
    calls: mpsc::Sender<Call>,
    revoked: Arc<AtomicU64>,
) {
    let conns: Conns = max_connections.into();
    let mut accepts = std::pin::pin!(accepts);
    let mut connections = FuturesUnordered::new();
    let mut backoff = None;
    loop {
        let accepted = {
            let next = async {
                if let Some(wait) = backoff.as_mut() {
                    let _ = wait.await;
                    backoff = None;
                }
                accepts.next().await
            };
            // Connections first, so handshake timeouts are serviced whatever the accept side does.
            select_biased! {
                () = connections.select_next_some() => continue,
                accepted = next.fuse() => accepted,
            }
        };
        match accepted {
            None => return,
            Some(Ok(stream)) => {
                let Some(slot) = conns.acquire() else {
                    log::warn!("ide server: connection limit reached, connection dropped");
                    continue;
                };
                let connection = connection(
                    stream,
                    port,
                    token.clone(),
                    handshake_timer(),
                    calls.clone(),
                    revoked.clone(),
                    conns.next(),
                );
                connections.push(async move {
                    // Held until the connection ends, so the place is given back at once.
                    let _slot = slot;
                    connection.await
                });
            }
            Some(Err(err)) => {
                log::warn!("ide server: accept failed ({:?}), retrying", err.kind());
                backoff = Some(Box::pin(backoff_timer()));
            }
        }
    }
}

/// MCP clients (Claude Code's node `ws`, per the reference server) request this subprotocol; a
/// strict client aborts if it is not selected. Unverified against real Claude Code.
const MCP_SUBPROTOCOL: &str = "mcp";

/// Whether any `Sec-WebSocket-Protocol` header lists `mcp` (comma separated, exact match).
fn offers_mcp(request: &Request) -> bool {
    request
        .headers()
        .get_all(http::header::SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|token| token.trim() == MCP_SUBPROTOCOL)
}

fn refuse(gate: Gate, request: &Request) -> ErrorResponse {
    let host = request.headers().get(http::header::HOST).map(|host| {
        String::from_utf8_lossy(host.as_bytes())
            .chars()
            .take(64)
            .collect::<String>()
    });
    // The token header is never logged.
    log::warn!(
        "ide server: connection refused ({gate:?}), host {host:?}, origin present: {}",
        request.headers().contains_key(http::header::ORIGIN)
    );
    let status = if gate == Gate::Forbidden { 403 } else { 401 };
    let mut response = ErrorResponse::new(None);
    *response.status_mut() = http::StatusCode::from_u16(status).unwrap_or_default();
    response
}

#[allow(clippy::result_large_err)] // the handshake Callback's error type is fixed by tungstenite
async fn connection<T: Future>(
    stream: TcpStream,
    port: u16,
    token: Arc<str>,
    timer: T,
    calls: mpsc::Sender<Call>,
    revoked: Arc<AtomicU64>,
    conn: u64,
) {
    let callback = |request: &Request, mut response: Response| match check(request, port, &token) {
        Gate::Ok => {
            let host = request
                .headers()
                .get(http::header::HOST)
                .and_then(|host| host.to_str().ok())
                .unwrap_or_default();
            let mcp = offers_mcp(request);
            log::info!("ide server: client connected (Host {host}, mcp offered: {mcp})");
            if mcp {
                response.headers_mut().insert(
                    http::header::SEC_WEBSOCKET_PROTOCOL,
                    http::HeaderValue::from_static(MCP_SUBPROTOCOL),
                );
            }
            Ok(response)
        }
        gate => Err(refuse(gate, request)),
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let handshake = async {
        async_tungstenite::accept_hdr_async_with_config(stream, callback, Some(config))
            .await
            .ok()
    };
    let timeout = async {
        timer.await;
        None
    };
    let Some(socket) = smol::future::or(handshake, timeout).await else {
        log::info!("ide server: handshake failed or timed out");
        return;
    };
    log::info!("ide server: handshake ok");
    session(socket, calls, revoked, conn).await;
}

/// The per-connection JSON-RPC loop, from the first message to the last: shared by WebSocket
/// connections and by the HTTP sessions of `http::serve`. `conn` identifies the connection to the
/// workspace side and must be unique within one server run, across both transports.
pub(crate) async fn session<S, E>(
    mut socket: S,
    mut calls: mpsc::Sender<Call>,
    revoked: Arc<AtomicU64>,
    conn: u64,
) where
    S: Stream<Item = Result<Message, E>> + Sink<Message> + Unpin,
{
    // Created once consent allows and the client has said `initialized`; nothing is pushed to a
    // client before that.
    let mut outbox: Option<mpsc::Receiver<Arc<str>>> = None;
    // Tool calls awaiting their payload; the socket keeps being served meanwhile, and dropping
    // them on exit cancels the senders the workspace side holds.
    let mut replies = FuturesUnordered::new();
    // How many of `replies` are calls that wait for the user.
    let mut waiting = 0usize;
    // What the user allows this client: `Pending` from accept, until the pump answers `Hello`.
    let mut consent = Consent::Pending;
    let mut client: Arc<str> = Arc::from("unknown client");
    let mut hello_sent = false;
    let mut said_ready = false;
    // The revocation counter when this client said hello. Once the counter moves, any approval
    // is gone, however late the connection reads it: see `serve_revocable`.
    let mut allowed_at = 0;
    // Why the loop ended, for the log; the default is every exit that is not the client's doing.
    let mut reason = "server side ended it";
    let mut decision: Option<oneshot::Receiver<Consent>> = None;
    // Tool calls that arrived while `Pending`: (id, name, arguments), at most `MAX_HELD`.
    let mut held: Vec<(Value, String, Value)> = Vec::new();
    loop {
        let event = {
            let note = async {
                match outbox.as_mut() {
                    Some(outbox) => outbox.next().await,
                    None => std::future::pending().await,
                }
            };
            let verdict = async {
                match decision.as_mut() {
                    Some(decision) => decision.await,
                    None => std::future::pending().await,
                }
            };
            select_biased! {
                note = note.fuse() => Event::Note(note),
                verdict = verdict.fuse() => Event::Decision(verdict),
                reply = replies.select_next_some() => Event::Reply(reply),
                message = socket.next().fuse() => Event::Message(message),
            }
        };
        // The one enforcement point: whatever woke the loop, an approval the user has revoked
        // since this client was asked ends the connection (it is asked again on reconnecting).
        if consent.allows() && revoked.load(Ordering::SeqCst) != allowed_at {
            break;
        }
        let message = match event {
            // Every sender gone: the server side shut down.
            Event::Note(None) => break,
            Event::Message(None) => {
                reason = "client closed (stream ended)";
                break;
            }
            Event::Reply((id, Ok(payload), wait)) => {
                waiting -= usize::from(wait);
                if socket
                    .send(Message::text(rpc::tool_reply(id, &payload).to_string()))
                    .await
                    .is_err()
                {
                    break;
                }
                continue;
            }
            // The workspace side dropped the call.
            Event::Reply((_, Err(_), _)) => break,
            Event::Note(Some(note)) => {
                if socket.send(Message::text(note.to_string())).await.is_err() {
                    break;
                }
                continue;
            }
            Event::Decision(verdict) => {
                decision = None;
                // A dropped answer is a refusal that the pump does not remember.
                consent = verdict.unwrap_or(Consent::Denied);
                log::info!("ide server: consent decided, allowed: {}", consent.allows());
                let mut out = Vec::new();
                let mut closed = false;
                if consent.allows() {
                    // The answer may have waited unread while the user pressed Forget: it then
                    // approves nothing, and the reconnect is served from the answer recorded
                    // after the Forget.
                    if revoked.load(Ordering::SeqCst) != allowed_at {
                        break;
                    }
                    // Ready first: it may wait for queue room, which the held calls would take.
                    if said_ready && outbox.is_none() {
                        let (tx, rx) = mpsc::channel(OUTBOX);
                        if calls.send(Call::Ready(tx)).await.is_err() {
                            break;
                        }
                        outbox = Some(rx);
                    }
                    // Held calls are bounded by `MAX_HELD`, so they skip the in-flight cap.
                    for (id, name, args) in held.drain(..) {
                        let wait = waits_for_user(&name);
                        match dispatch(&mut calls, &client, conn, allowed_at, id, name, args) {
                            Dispatch::Sent(id, answer) => {
                                waiting += usize::from(wait);
                                replies.push(answered(id, answer, wait));
                            }
                            Dispatch::Busy(id) => out.push(rpc::busy(id)),
                            Dispatch::Closed => {
                                closed = true;
                                break;
                            }
                        }
                    }
                    if closed {
                        break;
                    }
                } else {
                    out.extend(held.drain(..).map(|(id, ..)| rpc::denied(id)));
                }
                for reply in out {
                    if socket.send(Message::text(reply.to_string())).await.is_err() {
                        closed = true;
                        break;
                    }
                }
                if closed {
                    break;
                }
                continue;
            }
            Event::Message(Some(message)) => message,
        };
        match message {
            Ok(Message::Text(text)) => {
                let reply = match rpc::route(text.as_str()) {
                    Route::Reply(reply) => Some(reply),
                    Route::Hello {
                        reply,
                        client: name,
                    } => {
                        // Answered first, so a client never waits for the user to be initialized.
                        if socket.send(Message::text(reply.to_string())).await.is_err() {
                            break;
                        }
                        log::info!("ide server: initialize answered, client name {name}");
                        if !hello_sent {
                            hello_sent = true;
                            client = name;
                            log::info!("ide server: consent requested");
                            let (tx, rx) = oneshot::channel();
                            // The one send that waits for queue room: it happens once per
                            // connection, and the connection has nothing to serve until the pump
                            // knows it (consent is `Pending`), so waiting costs nothing but a ping.
                            // Sampled before the pump can answer: any Forget after this point
                            // revokes whatever answer comes back.
                            allowed_at = revoked.load(Ordering::SeqCst);
                            let hello = Call::Hello {
                                client: client.clone(),
                                decision: tx,
                            };
                            if calls.send(hello).await.is_err() {
                                break;
                            }
                            decision = Some(rx);
                        }
                        None
                    }
                    Route::Silent => None,
                    Route::Ready => {
                        said_ready = true;
                        if consent.allows() && revoked.load(Ordering::SeqCst) != allowed_at {
                            break;
                        }
                        if consent.allows() && outbox.is_none() {
                            let (tx, rx) = mpsc::channel(OUTBOX);
                            if calls.send(Call::Ready(tx)).await.is_err() {
                                break;
                            }
                            outbox = Some(rx);
                        }
                        None
                    }
                    // Never await the shared queue here: a parked connection stops answering pings.
                    Route::Tool { id, name, args } => match consent {
                        Consent::Denied => Some(rpc::denied(id)),
                        Consent::Pending if held.len() >= MAX_HELD => Some(rpc::too_many_held(id)),
                        Consent::Pending => {
                            held.push((id, name, args));
                            None
                        }
                        Consent::AllowedOnce | Consent::AllowedAlways => {
                            if revoked.load(Ordering::SeqCst) != allowed_at {
                                // Revoked since the user allowed it: answer this call as
                                // denied, then close; the client is asked on reconnecting.
                                let denied = rpc::denied(id).to_string();
                                socket.send(Message::text(denied)).await.ok();
                                break;
                            }
                            let wait = waits_for_user(&name);
                            let full = if wait {
                                waiting >= MAX_WAITS_PER_CONN
                            } else {
                                replies.len() - waiting >= MAX_IN_FLIGHT
                            };
                            if full {
                                Some(rpc::busy(id))
                            } else {
                                match dispatch(
                                    &mut calls, &client, conn, allowed_at, id, name, args,
                                ) {
                                    Dispatch::Sent(id, answer) => {
                                        waiting += usize::from(wait);
                                        replies.push(answered(id, answer, wait));
                                        None
                                    }
                                    Dispatch::Busy(id) => Some(rpc::busy(id)),
                                    Dispatch::Closed => break,
                                }
                            }
                        }
                    },
                };
                if let Some(reply) = reply
                    && socket.send(Message::text(reply.to_string())).await.is_err()
                {
                    break;
                }
            }
            // The pong tungstenite queues for a ping goes out on flush.
            Ok(Message::Ping(_)) => {
                if socket.flush().await.is_err() {
                    break;
                }
            }
            Ok(Message::Close(_)) => {
                reason = "client closed";
                break;
            }
            Err(_) => {
                reason = "socket error";
                break;
            }
            Ok(_) => {}
        }
    }
    log::info!(
        "ide server: connection closed ({}{reason})",
        if hello_sent {
            ""
        } else {
            "before initialize: "
        }
    );
    // Cancel waiting calls before a send that can park behind the pump.
    drop(replies);
    // Close the outbox first, so the workspace side sees the client as gone, and drop the
    // decision so a prompt still waiting for this client can be pruned.
    let was_ready = outbox.take().is_some();
    drop(decision);
    if was_ready || hello_sent {
        calls.send(Call::Gone).await.ok();
    }
}

/// Waits for one call's payload and pairs it with the id to answer. One fn, so every call's
/// future has the same type.
fn answered(
    id: Value,
    answer: oneshot::Receiver<Value>,
    wait: bool,
) -> impl Future<Output = (Value, Result<Value, oneshot::Canceled>, bool)> {
    async move { (id, answer.await, wait) }
}

/// How one tool call fared when handed to the workspace side.
enum Dispatch {
    Sent(Value, oneshot::Receiver<Value>),
    Busy(Value),
    Closed,
}

/// Hands a tool call to the workspace side without waiting for queue room.
fn dispatch(
    calls: &mut mpsc::Sender<Call>,
    client: &Arc<str>,
    conn: u64,
    generation: u64,
    id: Value,
    name: String,
    args: Value,
) -> Dispatch {
    let (reply, answer) = oneshot::channel();
    let call = Call::Tool {
        client: client.clone(),
        conn,
        generation,
        name,
        args,
        reply,
    };
    match calls.try_send(call) {
        Ok(()) => Dispatch::Sent(id, answer),
        Err(e) if e.is_full() => Dispatch::Busy(id),
        Err(_) => Dispatch::Closed,
    }
}

enum Event<M> {
    Note(Option<Arc<str>>),
    Decision(Result<Consent, oneshot::Canceled>),
    Reply((Value, Result<Value, oneshot::Canceled>, bool)),
    Message(Option<M>),
}
