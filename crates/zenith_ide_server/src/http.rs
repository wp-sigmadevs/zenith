//! Plain MCP over HTTP (plan 06.8a-1): the request head reader, its limits, and the pure gate
//! that decides whether a request may reach the JSON-RPC layer. No socket is opened here.

use crate::token::ct_eq;
use futures::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use std::{future::Future, time::Duration};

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
        let (head, used) = loop {
            match parse(&buf).map_err(Failure::Refused)? {
                Some((_, used)) if used > MAX_HEAD => {
                    return Err(Failure::Refused(Refusal::HeadTooLarge));
                }
                Some(found) => break found,
                None if buf.len() > MAX_HEAD => {
                    return Err(Failure::Refused(Refusal::HeadTooLarge));
                }
                None => {}
            }
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return Err(Failure::Dropped),
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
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
