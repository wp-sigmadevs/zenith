//! Plain MCP over HTTP (plan 06.8a): the request head reader, its limits, the pure gate that
//! decides whether a request may reach the JSON-RPC layer, and `serve`, which runs each
//! `Mcp-Session-Id` session through the same loop as a WebSocket connection (`ws::session`).
//! POST only: every request is answered with one JSON body, nothing is streamed.

use crate::{
    rpc::{self, Route},
    token::{ct_eq, new_token},
    ws::{self, Call, Conns},
};
use async_tungstenite::tungstenite::Message;
use futures::{
    AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, FutureExt as _, Sink, Stream,
    StreamExt as _,
    channel::{mpsc, oneshot},
    select_biased,
    stream::FuturesUnordered,
};
use serde_json::Value;
use smol::net::TcpStream;
use std::{
    collections::{HashMap, hash_map::Entry},
    convert::Infallible,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};

/// Largest request line plus headers.
pub const MAX_HEAD: usize = 16 * 1024;
/// Most headers in one request.
pub const MAX_HEADERS: usize = 32;
/// Largest request body (`Content-Length`).
pub const MAX_BODY: usize = 1 << 20;
/// How long a client has to send its whole request.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// The one path served.
pub const PATH: &str = "/mcp";

/// A parsed request line and headers. Header names are lowercased; values are raw bytes.
// No `Debug`: a derived one would print the token and query into any log or panic message.
#[derive(Clone, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    /// The request target exactly as sent, query included.
    pub target: String,
    pub headers: Vec<(String, Vec<u8>)>,
}

impl Head {
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a [u8]> {
        self.headers
            .iter()
            .filter(move |(n, _)| n == name)
            .map(|(_, v)| v.as_slice())
    }

    /// The value of `name` if it was sent exactly once.
    pub fn one<'a>(&'a self, name: &'a str) -> Option<&'a [u8]> {
        let mut values = self.all(name);
        match (values.next(), values.next()) {
            (Some(value), None) => Some(value),
            _ => None,
        }
    }
}

/// Why a request is refused; each maps to one status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    MethodNotAllowed,
    LengthRequired,
    BodyTooLarge,
    UnsupportedMediaType,
    HeadTooLarge,
    NotImplemented,
}

impl Refusal {
    pub fn status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Unauthorized => 401,
            Self::Forbidden => 403,
            Self::NotFound => 404,
            Self::MethodNotAllowed => 405,
            Self::LengthRequired => 411,
            Self::BodyTooLarge => 413,
            Self::UnsupportedMediaType => 415,
            Self::HeadTooLarge => 431,
            Self::NotImplemented => 501,
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::BadRequest => "Bad Request",
            Self::Unauthorized => "Unauthorized",
            Self::Forbidden => "Forbidden",
            Self::NotFound => "Not Found",
            Self::MethodNotAllowed => "Method Not Allowed",
            Self::LengthRequired => "Length Required",
            Self::BodyTooLarge => "Payload Too Large",
            Self::UnsupportedMediaType => "Unsupported Media Type",
            Self::HeadTooLarge => "Request Header Fields Too Large",
            Self::NotImplemented => "Not Implemented",
        }
    }

    /// The whole reply: empty body, never a `WWW-Authenticate` (a client must not start OAuth)
    /// and never an `Access-Control-*` header (a browser page gets no answer to read).
    pub fn response(self) -> Vec<u8> {
        let allow = if self == Self::MethodNotAllowed {
            "Allow: POST, DELETE\r\n"
        } else {
            ""
        };
        format!(
            "HTTP/1.1 {} {}\r\n{allow}Content-Type: application/json\r\nContent-Length: 0\r\n\
             Connection: close\r\nCache-Control: no-store\r\n\r\n",
            self.status(),
            self.reason()
        )
        .into_bytes()
    }
}

/// Bearer scheme in any case, one space, then the token, compared in constant time.
fn bearer_ok(value: &[u8], token: &str) -> bool {
    value.len() > 7
        && value[..6].eq_ignore_ascii_case(b"bearer")
        && value[6] == b' '
        && ct_eq(&value[7..], token.as_bytes())
}

/// Content-Length of a POST: missing 411, repeated or not a number 400, too big 413.
fn body_len(head: &Head) -> Result<usize, Refusal> {
    let mut lengths = head.all("content-length");
    let (Some(value), None) = (lengths.next(), lengths.next()) else {
        return Err(if head.all("content-length").next().is_none() {
            Refusal::LengthRequired
        } else {
            Refusal::BadRequest
        });
    };
    if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
        return Err(Refusal::BadRequest);
    }
    let len = std::str::from_utf8(value)
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(usize::MAX);
    if len > MAX_BODY {
        return Err(Refusal::BodyTooLarge);
    }
    Ok(len)
}

/// The gate, in this order, the same for every method so an unauthenticated caller learns only
/// 403 or 401: Host, Origin, token, path, method, then the POST rules. Returns how many body
/// bytes to read (0 for DELETE).
pub fn check(head: &Head, port: u16, token: &str) -> Result<usize, Refusal> {
    let host_ok = head.one("host").is_some_and(|host| {
        host.eq_ignore_ascii_case(format!("127.0.0.1:{port}").as_bytes())
            || host.eq_ignore_ascii_case(format!("localhost:{port}").as_bytes())
    });
    // Any Origin at all, even empty or `null`, marks a browser.
    if !host_ok || head.all("origin").next().is_some() {
        return Err(Refusal::Forbidden);
    }
    if !head
        .one("authorization")
        .is_some_and(|value| bearer_ok(value, token))
    {
        return Err(Refusal::Unauthorized);
    }
    if head.target != PATH {
        return Err(Refusal::NotFound);
    }
    let delete = match head.method.as_str() {
        "DELETE" => true,
        "POST" => false,
        _ => return Err(Refusal::MethodNotAllowed),
    };
    if head.all("transfer-encoding").next().is_some() {
        return Err(Refusal::NotImplemented);
    }
    if head.all("mcp-session-id").nth(1).is_some() {
        return Err(Refusal::BadRequest);
    }
    if delete {
        // A DELETE has no body; one announced is refused rather than left unread.
        let no_body = head.all("content-length").all(|value| value == b"0");
        return if no_body {
            Ok(0)
        } else {
            Err(Refusal::BadRequest)
        };
    }
    let len = body_len(head)?;
    let json = head.one("content-type").is_some_and(|value| {
        value.len() >= 16 && value[..16].eq_ignore_ascii_case(b"application/json")
    });
    if !json {
        return Err(Refusal::UnsupportedMediaType);
    }
    Ok(len)
}

/// Parses a request head from the front of `buf`: `Ok(None)` while it is incomplete, else the
/// head and how many bytes it took.
pub fn parse(buf: &[u8]) -> Result<Option<(Head, usize)>, Refusal> {
    let mut slots = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut slots);
    let used = match request.parse(buf) {
        Ok(httparse::Status::Complete(used)) => used,
        Ok(httparse::Status::Partial) => return Ok(None),
        Err(httparse::Error::TooManyHeaders) => return Err(Refusal::HeadTooLarge),
        Err(_) => return Err(Refusal::BadRequest),
    };
    let (Some(method), Some(target)) = (request.method, request.path) else {
        return Err(Refusal::BadRequest);
    };
    let headers = request
        .headers
        .iter()
        .map(|h| (h.name.to_ascii_lowercase(), h.value.to_vec()))
        .collect();
    let head = Head {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
    };
    Ok(Some((head, used)))
}

/// Whether `bytes` holds the end of a head: an empty line, with `\r\n` or a bare `\n` endings.
fn blank_line(bytes: &[u8]) -> bool {
    bytes
        .windows(3)
        .any(|w| w == b"\n\r\n" || w[..2] == *b"\n\n" || w[1..] == *b"\n\n")
}

// How often `read_request` parsed a head on this thread: tests count it to show that a client
// trickling bytes does not make the reader quadratic.
#[cfg(test)]
thread_local! {
    pub(crate) static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A request that passed the gate.
// No `Debug`, for the same reason as `Head`.
pub struct Request {
    pub head: Head,
    pub body: Vec<u8>,
}

/// Why no request came out of `read_request`.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// Answer with this and close.
    Refused(Refusal),
    /// Close without a reply: too slow, or the client went away.
    Dropped,
}

/// Reads one request: head (within `MAX_HEAD` and `MAX_HEADERS`), the gate, `100 Continue` for a
/// client that asked and passed, then the body. All of it must finish before `timer` does.
pub async fn read_request<S, T>(
    stream: &mut S,
    port: u16,
    token: &str,
    timer: T,
) -> Result<Request, Failure>
where
    S: AsyncRead + AsyncWrite + Unpin,
    T: Future,
{
    let work = async {
        let mut buf = Vec::new();
        // Parsing is cheap once, quadratic when a client trickles bytes: look again only at the
        // first bytes (so garbage fails early) and when a blank line has just arrived.
        let mut look = false;
        let (head, used) = loop {
            if look {
                #[cfg(test)]
                LOOKS.with(|n| n.set(n.get() + 1));
                match parse(&buf).map_err(Failure::Refused)? {
                    Some((_, used)) if used > MAX_HEAD => {
                        return Err(Failure::Refused(Refusal::HeadTooLarge));
                    }
                    Some(found) => break found,
                    None => {}
                }
            }
            if buf.len() > MAX_HEAD {
                return Err(Failure::Refused(Refusal::HeadTooLarge));
            }
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return Err(Failure::Dropped),
                Ok(n) => {
                    // A blank line may straddle two reads: rescan the last three old bytes.
                    let from = buf.len().saturating_sub(3);
                    buf.extend_from_slice(&chunk[..n]);
                    // httparse skips blank lines before the request line and stays `Partial`
                    // through them, which would keep this loop parsing: refuse them.
                    if matches!(buf.first(), Some(b'\r' | b'\n')) {
                        return Err(Failure::Refused(Refusal::BadRequest));
                    }
                    look = from == 0 || blank_line(&buf[from..]);
                }
            }
        };
        let len = check(&head, port, token).map_err(Failure::Refused)?;
        let mut body = buf.split_off(used);
        body.truncate(len);
        let expects = head
            .one("expect")
            .is_some_and(|value| value.eq_ignore_ascii_case(b"100-continue"));
        if expects && body.len() < len {
            let sent = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await;
            if sent.is_err() || stream.flush().await.is_err() {
                return Err(Failure::Dropped);
            }
        }
        let mut rest = vec![0u8; len - body.len()];
        stream
            .read_exact(&mut rest)
            .await
            .map_err(|_| Failure::Dropped)?;
        body.extend_from_slice(&rest);
        Ok(Request { head, body })
    };
    let timeout = async {
        timer.await;
        Err(Failure::Dropped)
    };
    smol::future::or(work, timeout).await
}

/// How long a response may take to be written.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// After a refusal, how long the client's unread bytes are read and thrown away.
pub const DRAIN_TIMEOUT: Duration = Duration::from_secs(1);
/// After a refusal, most unread bytes thrown away.
pub const DRAIN_CAP: usize = 64 * 1024;
/// Sessions kept at once; opening one more ends the least recently used.
pub const MAX_SESSIONS: usize = 8;
/// Channel buffer toward one session loop. The table's own sender has one more slot, so
/// `INBOX + 1` messages queue; more are answered busy.
pub(crate) const INBOX: usize = 8;
const SESSION_HEADER: &str = "mcp-session-id";

pub(crate) type SessionFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A table behind a plain lock: it is never held across an await, and a panic elsewhere must not
/// stop the server.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Who waits for which answer: one entry per request in flight, keyed by its JSON-RPC id.
#[derive(Default)]
pub(crate) struct Router {
    pending: Mutex<HashMap<String, oneshot::Sender<String>>>,
}

impl Router {
    /// False when a request with this id is already in flight.
    pub(crate) fn register(&self, key: String, tx: oneshot::Sender<String>) -> bool {
        match locked(&self.pending).entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(tx);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    fn forget(&self, key: &str) {
        locked(&self.pending).remove(key);
    }

    /// Hands what the session loop sent to the request it answers. Anything without an id (a
    /// pushed notification) goes to nobody: there is no stream to send it on.
    pub(crate) fn deliver(&self, message: &Message) {
        let Message::Text(text) = message else { return };
        let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
            return;
        };
        if value.get("method").is_some() {
            return;
        }
        let Some(id) = value.get("id").filter(|id| !id.is_null()) else {
            return;
        };
        if let Some(waiting) = locked(&self.pending).remove(&id.to_string()) {
            waiting.send(text.as_str().to_owned()).ok();
        }
    }

    /// Drops every waiting sender: their requests are answered "no such session".
    fn clear(&self) {
        locked(&self.pending).clear();
    }
}

/// The socket `ws::session` sees: inbound messages come from the POSTs, outbound ones go to the
/// router.
struct Duplex {
    inbox: mpsc::Receiver<Message>,
    router: Arc<Router>,
}

impl Stream for Duplex {
    type Item = Result<Message, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.inbox
            .poll_next_unpin(cx)
            .map(|message| message.map(Ok))
    }
}

impl Sink<Message> for Duplex {
    type Error = Infallible;

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(self: Pin<&mut Self>, message: Message) -> Result<(), Self::Error> {
        self.router.deliver(&message);
        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }
}

struct SessionHandle {
    inbox: mpsc::Sender<Message>,
    router: Arc<Router>,
    /// `Shared::tick` when a request last used the session (for least-recently-used eviction).
    used: u64,
}

pub(crate) struct Shared {
    port: u16,
    token: Arc<str>,
    calls: mpsc::Sender<Call>,
    revoked: Arc<AtomicU64>,
    sessions: Mutex<HashMap<String, SessionHandle>>,
    tick: AtomicU64,
    /// Where session numbers come from: the same counter the WebSocket listener uses, so a number
    /// never names two connections (the workspace side keys diffs and waits by it).
    conns: Conns,
}

impl Shared {
    pub(crate) fn new(
        port: u16,
        token: Arc<str>,
        calls: mpsc::Sender<Call>,
        revoked: Arc<AtomicU64>,
        conns: Conns,
    ) -> Arc<Self> {
        Arc::new(Self {
            port,
            token,
            calls,
            revoked,
            sessions: Mutex::default(),
            tick: AtomicU64::new(0),
            conns,
        })
    }

    /// The router of session `id`, which is marked as just used.
    fn touch(&self, id: &str) -> Option<Arc<Router>> {
        let mut sessions = locked(&self.sessions);
        let handle = sessions.get_mut(id)?;
        handle.used = self.tick.fetch_add(1, Ordering::SeqCst);
        Some(handle.router.clone())
    }

    /// Queues `message` for session `id` through the one sender the table holds. A sender cloned
    /// per request would each bring its own guaranteed slot and the bound would never be reached.
    fn send(&self, id: &str, message: Message) -> Sent {
        let mut sessions = locked(&self.sessions);
        let Some(handle) = sessions.get_mut(id) else {
            return Sent::Gone;
        };
        handle.used = self.tick.fetch_add(1, Ordering::SeqCst);
        match handle.inbox.try_send(message) {
            Ok(()) => Sent::Queued,
            Err(e) if e.is_full() => Sent::Full,
            Err(_) => Sent::Gone,
        }
    }

    /// Ends session `id`: no new message reaches it, and its loop stops once it has read the
    /// ones already queued (up to `INBOX + 1`), which are still dispatched. Tool calls it was
    /// waiting on are then cancelled (a diff proposal is closed unapplied).
    fn end(&self, id: &str) -> bool {
        let removed = locked(&self.sessions).remove(id);
        removed.is_some_and(|mut handle| {
            handle.inbox.close_channel();
            true
        })
    }

    /// A new session, with the least recently used one ended first when the table is full.
    pub(crate) fn open(self: &Arc<Self>) -> (String, Arc<Router>, SessionFuture) {
        let id = new_token();
        let (inbox, messages) = mpsc::channel(INBOX);
        let router = Arc::new(Router::default());
        let conn = self.conns.next();
        let evicted = {
            let mut sessions = locked(&self.sessions);
            let oldest = (sessions.len() >= MAX_SESSIONS)
                .then(|| {
                    sessions
                        .iter()
                        .min_by_key(|(_, handle)| handle.used)
                        .map(|(id, _)| id.clone())
                })
                .flatten();
            let evicted = oldest.and_then(|oldest| sessions.remove(&oldest));
            sessions.insert(
                id.clone(),
                SessionHandle {
                    inbox,
                    router: router.clone(),
                    used: self.tick.fetch_add(1, Ordering::SeqCst),
                },
            );
            evicted
        };
        if let Some(mut evicted) = evicted {
            evicted.inbox.close_channel();
            log::info!("ide server: http session limit reached, oldest session ended");
        }
        let duplex = Duplex {
            inbox: messages,
            router: router.clone(),
        };
        let future = run_session(self.clone(), id.clone(), duplex, router.clone(), conn).boxed();
        (id, router, future)
    }
}

/// How a message fared on its way into a session's queue.
pub(crate) enum Sent {
    Queued,
    /// The session has `INBOX` messages waiting.
    Full,
    /// No such session (ended, evicted, or its loop is gone).
    Gone,
}

/// One session loop, then its cleanup: waiting requests are cancelled and the table forgets it.
async fn run_session(
    shared: Arc<Shared>,
    id: String,
    duplex: Duplex,
    router: Arc<Router>,
    conn: u64,
) {
    ws::session(duplex, shared.calls.clone(), shared.revoked.clone(), conn).await;
    router.clear();
    locked(&shared.sessions).remove(&id);
}

fn response(status: u16, body: &[u8], session: Option<&str>) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        503 => "Service Unavailable",
        _ => "",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    // A 204 carries no length, and no body to describe.
    if status != 204 {
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    if let Some(session) = session {
        head.push_str(&format!("Mcp-Session-Id: {session}\r\n"));
    }
    head.push_str("Connection: close\r\nCache-Control: no-store\r\n\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn json(status: u16, value: &Value) -> Vec<u8> {
    response(status, value.to_string().as_bytes(), None)
}

/// Answers one request that passed the gate; returns the whole HTTP response.
pub(crate) async fn handle(
    shared: &Arc<Shared>,
    spawn: &mpsc::UnboundedSender<SessionFuture>,
    request: Request,
) -> Vec<u8> {
    let head = &request.head;
    let session = head
        .all(SESSION_HEADER)
        .next()
        .map(|id| std::str::from_utf8(id).unwrap_or_default());
    if head.method == "DELETE" {
        return match session {
            None => Refusal::BadRequest.response(),
            Some(id) if shared.end(id) => response(204, b"", None),
            Some(_) => Refusal::NotFound.response(),
        };
    }
    let text = std::str::from_utf8(&request.body).unwrap_or_default();
    // Not JSON, not an object, or a batch (an array): answered with the JSON-RPC error for it.
    let Some(message) = serde_json::from_str::<Value>(text)
        .ok()
        .filter(Value::is_object)
    else {
        return match rpc::route(text) {
            Route::Reply(reply) => json(400, &reply),
            _ => Refusal::BadRequest.response(),
        };
    };
    let method = message.get("method").and_then(Value::as_str);
    let id = message.get("id").filter(|id| !id.is_null());
    let bad_id = id.is_some_and(|id| !(id.is_string() || id.is_i64() || id.is_u64()));
    let is_answer = message.get("result").is_some() || message.get("error").is_some();
    if bad_id || (method.is_none() && !is_answer) {
        return json(400, &rpc::invalid(Value::Null, "Invalid Request"));
    }
    // Only a request (a method and an id) is answered with a body.
    let key = method
        .filter(|method| !rpc::is_notification(method))
        .and(id)
        .map(Value::to_string);
    let opens = key.is_some() && method == Some("initialize");
    let (router, session, fresh) = match (session, opens) {
        (None, true) => {
            let (id, router, future) = shared.open();
            if spawn.unbounded_send(future).is_err() {
                return Refusal::NotFound.response();
            }
            log::info!("ide server: http session opened");
            (router, id, true)
        }
        (None, false) => return Refusal::BadRequest.response(),
        (Some(id), _) => match shared.touch(id) {
            Some(router) => (router, id.to_owned(), false),
            None => return Refusal::NotFound.response(),
        },
    };
    let Some(key) = key else {
        return match shared.send(&session, Message::text(text)) {
            Sent::Queued => response(202, b"", None),
            Sent::Full => response(503, b"", None),
            Sent::Gone => Refusal::NotFound.response(),
        };
    };
    let id = id.cloned().unwrap_or(Value::Null);
    let (tx, answer) = oneshot::channel();
    if !router.register(key.clone(), tx) {
        return json(200, &rpc::invalid(id, "Duplicate request id"));
    }
    match shared.send(&session, Message::text(text)) {
        Sent::Queued => {}
        Sent::Full => {
            router.forget(&key);
            return json(200, &rpc::busy(id));
        }
        Sent::Gone => {
            router.forget(&key);
            return Refusal::NotFound.response();
        }
    }
    // Not held while the request waits, for the workspace or for the user: the body can be 1 MiB.
    drop((router, message, request));
    match answer.await {
        Ok(reply) => response(200, reply.as_bytes(), fresh.then_some(session.as_str())),
        // The session ended (revoked, deleted or evicted) before it answered.
        Err(oneshot::Canceled) => Refusal::NotFound.response(),
    }
}

/// Writes `bytes` within `WRITE_TIMEOUT` and ends the sending side. After a refusal the client
/// may still be sending the request we did not read: closing on it would reset the connection and
/// the client could lose the answer, so up to `DRAIN_CAP` bytes are read and dropped first
/// (within `DRAIN_TIMEOUT`).
pub(crate) async fn finish<S, T, F>(stream: &mut S, bytes: &[u8], drain: bool, timer: &F)
where
    S: AsyncRead + AsyncWrite + Unpin,
    T: Future,
    F: Fn(Duration) -> T,
{
    let write = async {
        stream.write_all(bytes).await.is_ok()
            && stream.flush().await.is_ok()
            && stream.close().await.is_ok()
    };
    let timeout = async {
        timer(WRITE_TIMEOUT).await;
        false
    };
    if !smol::future::or(write, timeout).await || !drain {
        return;
    }
    let drained = async {
        let mut seen = 0;
        let mut chunk = [0u8; 4096];
        while seen < DRAIN_CAP {
            match stream.read(&mut chunk).await {
                Ok(n) if n > 0 => seen += n,
                _ => break,
            }
        }
    };
    let timeout = timer(DRAIN_TIMEOUT).map(|_| ());
    smol::future::or(drained, timeout).await;
}

async fn connection<T, F>(
    mut stream: TcpStream,
    shared: Arc<Shared>,
    spawn: mpsc::UnboundedSender<SessionFuture>,
    timer: &F,
) where
    T: Future,
    F: Fn(Duration) -> T,
{
    let read = read_request(
        &mut stream,
        shared.port,
        &shared.token,
        timer(REQUEST_TIMEOUT),
    );
    match read.await {
        Err(Failure::Dropped) => log::info!("ide server: http request not completed"),
        Err(Failure::Refused(refusal)) => {
            // Never the head, the token or the session id: the status says enough.
            log::warn!("ide server: http request refused ({})", refusal.status());
            finish(&mut stream, &refusal.response(), true, timer).await;
        }
        Ok(request) => {
            let bytes = handle(&shared, &spawn, request).await;
            finish(&mut stream, &bytes, false, timer).await;
        }
    }
}

/// Accepts connections until `accepts` ends or the future is dropped, like `ws::serve_revocable`:
/// a failed accept is logged and waits `backoff_timer`, at most `max_connections` connections run
/// at once (the cap of a shared `Conns` counts the WebSocket ones too), and every connection and session future lives inside this one. `request_timer` makes
/// the timers that bound a request, a response write and a drain.
#[allow(clippy::too_many_arguments)]
pub async fn serve<T: Future, B: Future>(
    accepts: impl Stream<Item = std::io::Result<TcpStream>>,
    port: u16,
    token: Arc<str>,
    request_timer: impl Fn(Duration) -> T,
    backoff_timer: impl Fn() -> B,
    max_connections: impl Into<Conns>,
    calls: mpsc::Sender<Call>,
    revoked: Arc<AtomicU64>,
) {
    let conns: Conns = max_connections.into();
    let shared = Shared::new(port, token, calls, revoked, conns.clone());
    // New sessions are started from inside the connection that opens them, but run here.
    let (spawn, mut spawned) = mpsc::unbounded();
    let mut accepts = std::pin::pin!(accepts);
    let mut connections = FuturesUnordered::new();
    let mut sessions = FuturesUnordered::new();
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
            select_biased! {
                () = connections.select_next_some() => continue,
                () = sessions.select_next_some() => continue,
                session = spawned.select_next_some() => {
                    sessions.push(session);
                    continue;
                }
                accepted = next.fuse() => accepted,
            }
        };
        match accepted {
            None => return,
            Some(Ok(stream)) => {
                let Some(slot) = conns.acquire() else {
                    log::warn!("ide server: http connection limit reached, dropped");
                    continue;
                };
                let connection = connection(stream, shared.clone(), spawn.clone(), &request_timer);
                connections.push(async move {
                    // Held until the request is answered, so the place is given back at once.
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
