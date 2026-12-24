use crate::http::{
    Failure, LOOKS, MAX_BODY, MAX_HEAD, MAX_HEADERS, Refusal, check, parse, read_request,
};
use futures::{AsyncRead, AsyncWrite, io::Cursor};
use std::{
    future::{Future, pending},
    pin::Pin,
    task::{Context, Poll},
};

const PORT: u16 = 51000;
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// A scripted client: reads come from `input`, then end (or hang when `hang`); writes are kept.
struct Fake {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
    hang: bool,
    /// Most bytes one read returns.
    step: usize,
}

impl Fake {
    fn new(input: &[u8]) -> Self {
        Self {
            input: Cursor::new(input.to_vec()),
            output: Vec::new(),
            hang: false,
            step: usize::MAX,
        }
    }
}

impl AsyncRead for Fake {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<std::io::Result<usize>> {
        let take = buf.len().min(self.step);
        match Pin::new(&mut self.input).poll_read(cx, &mut buf[..take]) {
            Poll::Ready(Ok(0)) if self.hang && !buf.is_empty() => Poll::Pending,
            other => other,
        }
    }
}

impl AsyncWrite for Fake {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.output.extend_from_slice(buf);
        Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

fn good_headers() -> Vec<String> {
    vec![
        format!("Host: 127.0.0.1:{PORT}"),
        format!("Authorization: Bearer {TOKEN}"),
        "Content-Type: application/json".into(),
        "Content-Length: 2".into(),
    ]
}

fn raw(method: &str, target: &str, headers: &[String]) -> Vec<u8> {
    let mut text = format!("{method} {target} HTTP/1.1\r\n");
    for header in headers {
        text.push_str(header);
        text.push_str("\r\n");
    }
    text.push_str("\r\n");
    text.into_bytes()
}

/// The gate's verdict on a request built from the good headers, edited by `edit`.
fn gate(method: &str, target: &str, edit: impl FnOnce(&mut Vec<String>)) -> Result<usize, Refusal> {
    let mut headers = good_headers();
    edit(&mut headers);
    let (head, _) = parse(&raw(method, target, &headers)).unwrap().unwrap();
    check(&head, PORT, TOKEN)
}

fn post(edit: impl FnOnce(&mut Vec<String>)) -> Result<usize, Refusal> {
    gate("POST", "/mcp", edit)
}

fn without(headers: &mut Vec<String>, name: &str) {
    headers.retain(|h| !h.to_ascii_lowercase().starts_with(&format!("{name}:")));
}

#[test]
fn http_gate_accepts_good_requests() {
    assert_eq!(post(|_| {}), Ok(2));
    assert_eq!(
        gate("DELETE", "/mcp", |h| without(h, "content-length")),
        Ok(0)
    );
    // Host and scheme are case-insensitive; localhost is as good as the address.
    assert_eq!(
        post(|h| {
            without(h, "host");
            h.push(format!("Host: LOCALHOST:{PORT}"));
        }),
        Ok(2)
    );
    assert_eq!(
        post(|h| {
            without(h, "authorization");
            h.push(format!("authorization: bearer {TOKEN}"));
        }),
        Ok(2)
    );
    assert_eq!(
        post(|h| {
            without(h, "content-type");
            h.push("Content-Type: Application/JSON; charset=utf-8".into());
        }),
        Ok(2)
    );
}

#[test]
fn http_gate_host_is_exact_and_single() {
    // Wrong port, wrong name, missing, and duplicated Host are all 403.
    for host in [
        vec![format!("Host: 127.0.0.1:{}", PORT + 1)],
        vec![format!("Host: evil.example:{PORT}")],
        vec!["Host: 127.0.0.1".to_string()],
        vec![],
        vec![format!("Host: 127.0.0.1:{PORT}"); 2],
        vec![
            format!("Host: 127.0.0.1:{PORT}"),
            format!("Host: localhost:{PORT}"),
        ],
    ] {
        let verdict = post(|h| {
            without(h, "host");
            h.extend(host.clone());
        });
        assert_eq!(verdict, Err(Refusal::Forbidden), "{host:?}");
    }
}

#[test]
fn http_gate_any_origin_is_forbidden_even_with_the_right_token() {
    for origin in ["Origin: null", "Origin:", "Origin: http://127.0.0.1:51000"] {
        assert_eq!(
            post(|h| h.push(origin.into())),
            Err(Refusal::Forbidden),
            "{origin}"
        );
    }
    assert_eq!(
        gate("GET", "/mcp", |h| h.push("Origin: null".into())),
        Err(Refusal::Forbidden)
    );
}

#[test]
fn http_gate_token_is_exact_and_single() {
    let wrong = "0123456789abcdef0123456789abcdee";
    for auth in [
        vec![format!("Authorization: Bearer {wrong}")],
        vec![format!("Authorization: Bearer {}", &TOKEN[1..])],
        vec![format!("Authorization: Bearer  {TOKEN}")],
        vec![format!("Authorization: Basic {TOKEN}")],
        vec![format!("Authorization: {TOKEN}")],
        vec!["Authorization: Bearer ".into()],
        // Only the Claude Code header, or the right token twice: not accepted.
        vec![format!("X-Claude-Code-Ide-Authorization: {TOKEN}")],
        vec![format!("Authorization: Bearer {TOKEN}"); 2],
        vec![],
    ] {
        let verdict = post(|h| {
            without(h, "authorization");
            h.extend(auth.clone());
        });
        assert_eq!(verdict, Err(Refusal::Unauthorized), "{auth:?}");
    }
}

#[test]
fn http_gate_order() {
    // Host before token: a wrong Host with a wrong token is 403, not 401.
    let verdict = post(|h| {
        without(h, "host");
        h.push("Host: evil".into());
        without(h, "authorization");
    });
    assert_eq!(verdict, Err(Refusal::Forbidden));
    // Token before path and method: nobody unauthenticated learns that /mcp exists.
    let unauthenticated = |h: &mut Vec<String>| without(h, "authorization");
    assert_eq!(
        gate("POST", "/other", unauthenticated),
        Err(Refusal::Unauthorized)
    );
    assert_eq!(
        gate("GET", "/mcp", unauthenticated),
        Err(Refusal::Unauthorized)
    );
    // Path before method.
    assert_eq!(gate("GET", "/other", |_| {}), Err(Refusal::NotFound));
    // Method before the POST rules: a GET without a body length is 405, not 411.
    assert_eq!(
        gate("GET", "/mcp", |h| without(h, "content-length")),
        Err(Refusal::MethodNotAllowed)
    );
}

#[test]
fn http_path_is_exact() {
    for target in [
        "/mcp?x=1",
        "/mcp?",
        "/mcp/",
        "/MCP",
        "/",
        "/mcp/x",
        "*",
        "http://127.0.0.1:51000/mcp",
    ] {
        assert_eq!(
            gate("POST", target, |_| {}),
            Err(Refusal::NotFound),
            "{target}"
        );
    }
}

#[test]
fn http_get_405() {
    let verdict = gate("GET", "/mcp", |_| {});
    assert_eq!(verdict, Err(Refusal::MethodNotAllowed));
    let reply = String::from_utf8(Refusal::MethodNotAllowed.response()).unwrap();
    assert!(reply.starts_with("HTTP/1.1 405 "), "{reply}");
    assert!(reply.contains("Allow: POST, DELETE\r\n"), "{reply}");
    for method in ["OPTIONS", "PUT", "PATCH", "HEAD", "get"] {
        assert_eq!(
            gate(method, "/mcp", |_| {}),
            Err(Refusal::MethodNotAllowed),
            "{method}"
        );
    }
}

#[test]
fn http_post_rules() {
    assert_eq!(
        post(|h| without(h, "content-length")),
        Err(Refusal::LengthRequired)
    );
    for length in [
        "Content-Length: x",
        "Content-Length: -1",
        "Content-Length: +2",
        "Content-Length: ",
    ] {
        assert_eq!(
            post(|h| {
                without(h, "content-length");
                h.push(length.into());
            }),
            Err(Refusal::BadRequest),
            "{length}"
        );
    }
    assert_eq!(
        post(|h| h.push("Content-Length: 2".into())),
        Err(Refusal::BadRequest)
    );
    assert_eq!(
        post(|h| h.push("Transfer-Encoding: chunked".into())),
        Err(Refusal::NotImplemented)
    );
    assert_eq!(
        post(|h| {
            without(h, "content-type");
            h.push("Content-Type: text/plain".into());
        }),
        Err(Refusal::UnsupportedMediaType)
    );
    assert_eq!(
        post(|h| without(h, "content-type")),
        Err(Refusal::UnsupportedMediaType)
    );
    assert_eq!(
        post(|h| h.extend(["Mcp-Session-Id: a".into(), "Mcp-Session-Id: b".into()])),
        Err(Refusal::BadRequest)
    );
    assert_eq!(post(|h| h.push("Mcp-Session-Id: a".into())), Ok(2));
}

#[test]
fn http_body_limit() {
    let with_length = |length: String| {
        post(|h| {
            without(h, "content-length");
            h.push(format!("Content-Length: {length}"));
        })
    };
    assert_eq!(with_length(MAX_BODY.to_string()), Ok(MAX_BODY));
    assert_eq!(
        with_length((MAX_BODY + 1).to_string()),
        Err(Refusal::BodyTooLarge)
    );
    assert_eq!(
        with_length("99999999999999999999999999".into()),
        Err(Refusal::BodyTooLarge)
    );
}

#[test]
fn http_responses_never_carry_cors_or_a_challenge() {
    for refusal in [
        Refusal::BadRequest,
        Refusal::Unauthorized,
        Refusal::Forbidden,
        Refusal::NotFound,
        Refusal::MethodNotAllowed,
        Refusal::LengthRequired,
        Refusal::BodyTooLarge,
        Refusal::UnsupportedMediaType,
        Refusal::HeadTooLarge,
        Refusal::NotImplemented,
    ] {
        let reply = String::from_utf8(refusal.response())
            .unwrap()
            .to_ascii_lowercase();
        assert!(
            reply.starts_with(&format!("http/1.1 {} ", refusal.status())),
            "{reply}"
        );
        assert!(!reply.contains("access-control"), "{reply}");
        assert!(!reply.contains("www-authenticate"), "{reply}");
        assert!(reply.contains("connection: close"), "{reply}");
        assert!(reply.contains("content-length: 0"), "{reply}");
    }
}

fn read(input: &[u8]) -> (Result<Vec<u8>, Failure>, Vec<u8>) {
    let mut stream = Fake::new(input);
    let result = smol::block_on(read_request(&mut stream, PORT, TOKEN, pending::<()>()))
        .map(|request| request.body);
    (result, stream.output)
}

fn with_body(headers: &[String], body: &[u8]) -> Vec<u8> {
    let mut bytes = raw("POST", "/mcp", headers);
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn http_read_request_returns_head_and_body() {
    let (result, _) = read(&with_body(&good_headers(), b"{}"));
    assert_eq!(result, Ok(b"{}".to_vec()));
    // Bytes after the declared body are ignored.
    let (result, _) = read(&with_body(&good_headers(), b"{}GET / HTTP/1.1\r\n\r\n"));
    assert_eq!(result, Ok(b"{}".to_vec()));
}

#[test]
fn http_read_request_gate_failures_surface_as_refusals() {
    let mut headers = good_headers();
    headers.push("Origin: null".into());
    let (result, _) = read(&with_body(&headers, b"{}"));
    assert_eq!(result, Err(Failure::Refused(Refusal::Forbidden)));
}

#[test]
fn http_head_limits() {
    // 33 headers (Host + 32 more): too many.
    let mut headers = good_headers();
    headers.extend((0..MAX_HEADERS).map(|i| format!("X-{i}: y")));
    let (result, _) = read(&with_body(&headers, b"{}"));
    assert_eq!(result, Err(Failure::Refused(Refusal::HeadTooLarge)));
    // Exactly 32 headers still passes.
    let mut headers = good_headers();
    headers.extend((0..MAX_HEADERS - headers.len()).map(|i| format!("X-{i}: y")));
    assert_eq!(headers.len(), MAX_HEADERS);
    let (result, _) = read(&with_body(&headers, b"{}"));
    assert_eq!(result, Ok(b"{}".to_vec()));
    // A head over 16 KiB, however many headers it takes, is refused before it ends.
    let mut headers = good_headers();
    headers.push(format!("X-Big: {}", "a".repeat(MAX_HEAD)));
    let (result, _) = read(&with_body(&headers, b"{}"));
    assert_eq!(result, Err(Failure::Refused(Refusal::HeadTooLarge)));
    // ... and one that never ends.
    let (result, _) = read(&vec![b'a'; MAX_HEAD * 2]);
    assert_eq!(result, Err(Failure::Refused(Refusal::HeadTooLarge)));
    // A head just under the limit passes.
    let mut headers = good_headers();
    headers.push(format!("X-Big: {}", "a".repeat(MAX_HEAD - 200)));
    let bytes = with_body(&headers, b"{}");
    assert!(bytes.len() < MAX_HEAD);
    let (result, _) = read(&bytes);
    assert_eq!(result, Ok(b"{}".to_vec()));
}

#[test]
fn http_garbage_is_400_and_a_vanished_client_is_dropped() {
    let (result, _) = read(b"\x16\x03\x01 not http at all\r\n\r\n");
    assert_eq!(result, Err(Failure::Refused(Refusal::BadRequest)));
    let (result, _) = read(b"POST /mcp HTTP/1.1\r\nHost: 127");
    assert_eq!(result, Err(Failure::Dropped));
    // Body shorter than its Content-Length, then EOF.
    let (result, _) = read(&with_body(&good_headers(), b"{"));
    assert_eq!(result, Err(Failure::Dropped));
}

#[test]
fn http_oversize_body_is_refused_unread() {
    let mut headers = good_headers();
    without(&mut headers, "content-length");
    headers.push(format!("Content-Length: {}", MAX_BODY + 1));
    // Only the head is sent; a reader that waited for the body would hang or drop instead.
    let (result, output) = read(&raw("POST", "/mcp", &headers));
    assert_eq!(result, Err(Failure::Refused(Refusal::BodyTooLarge)));
    assert!(output.is_empty());
}

#[test]
fn http_slow_head_times_out() {
    // The timer is already fired and the client never finishes its head: closed, no reply.
    let mut stream = Fake::new(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1");
    stream.hang = true;
    let result = smol::block_on(read_request(&mut stream, PORT, TOKEN, async {}));
    assert_eq!(result.err(), Some(Failure::Dropped));
    assert!(stream.output.is_empty());
    // Same for a body that stalls after a good head.
    let mut stream = Fake::new(&with_body(&good_headers(), b"{"));
    stream.hang = true;
    let result = smol::block_on(read_request(&mut stream, PORT, TOKEN, async {}));
    assert_eq!(result.err(), Some(Failure::Dropped));
    // A timer that never fires leaves a complete request alone.
    let mut stream = Fake::new(&with_body(&good_headers(), b"{}"));
    stream.hang = true;
    let timer: Pin<Box<dyn Future<Output = ()>>> = Box::pin(pending());
    assert!(smol::block_on(read_request(&mut stream, PORT, TOKEN, timer)).is_ok());
}

#[test]
fn http_continue_is_sent_only_after_the_gate_passes() {
    let mut headers = good_headers();
    headers.push("Expect: 100-continue".into());
    // Head only: the body is still to come, so the client is told to send it.
    let mut stream = Fake::new(&raw("POST", "/mcp", &headers));
    let result = smol::block_on(read_request(&mut stream, PORT, TOKEN, pending::<()>()));
    assert_eq!(result.err(), Some(Failure::Dropped));
    assert_eq!(stream.output, b"HTTP/1.1 100 Continue\r\n\r\n");
    // A client the gate refuses is never told to continue.
    headers.push("Origin: null".into());
    let (result, output) = read(&raw("POST", "/mcp", &headers));
    assert_eq!(result, Err(Failure::Refused(Refusal::Forbidden)));
    assert!(output.is_empty());
}

#[test]
fn http_delete_gets_the_post_head_rules_and_no_body() {
    assert_eq!(
        gate("DELETE", "/mcp", |h| without(h, "content-length")),
        Ok(0)
    );
    assert_eq!(
        gate("DELETE", "/mcp", |h| h
            .push("Transfer-Encoding: chunked".into())),
        Err(Refusal::NotImplemented)
    );
    assert_eq!(
        gate("DELETE", "/mcp", |h| {
            // No Content-Length, so only the duplicate id can refuse it.
            without(h, "content-length");
            h.extend(["Mcp-Session-Id: a".into(), "Mcp-Session-Id: b".into()]);
        }),
        Err(Refusal::BadRequest)
    );
    // good_headers carries `Content-Length: 2`; a DELETE has no body.
    for length in [
        "Content-Length: 40",
        "Content-Length: 2",
        "Content-Length: x",
    ] {
        assert_eq!(
            gate("DELETE", "/mcp", |h| {
                without(h, "content-length");
                h.push(length.into());
            }),
            Err(Refusal::BadRequest),
            "{length}"
        );
    }
    assert_eq!(
        gate("DELETE", "/mcp", |h| {
            without(h, "content-length");
            h.push("Content-Length: 0".into());
        }),
        Ok(0)
    );
    assert_eq!(
        gate("DELETE", "/mcp", |h| without(h, "content-length")),
        Ok(0)
    );
    // The method comes first: a GET with these headers is still 405.
    assert_eq!(
        gate("GET", "/mcp", |h| h
            .push("Transfer-Encoding: chunked".into())),
        Err(Refusal::MethodNotAllowed)
    );
}

#[test]
fn http_malformed_heads_fail_closed() {
    let host = format!("Host: 127.0.0.1:{PORT}");
    let rest = format!("Authorization: Bearer {TOKEN}\r\nContent-Length: 2\r\n\r\n");
    // obs-fold: a continuation line must not splice a Host together.
    let folded = format!("POST /mcp HTTP/1.1\r\nHost: x\r\n {}\r\n{rest}", &host[6..]);
    assert_eq!(parse(folded.as_bytes()).err(), Some(Refusal::BadRequest));
    // Whitespace before the colon must not hide an Origin from the gate.
    let spaced = format!("POST /mcp HTTP/1.1\r\n{host}\r\nOrigin : x\r\n{rest}");
    assert_eq!(parse(spaced.as_bytes()).err(), Some(Refusal::BadRequest));
}

#[test]
fn http_odd_targets_are_404() {
    for target in ["/mcp#x", "//mcp", "/%6Dcp", "/mcp/"] {
        let (parsed, _) = parse(&raw("POST", target, &good_headers()))
            .unwrap_or_else(|refusal| panic!("{target}: {refusal:?}"))
            .expect("complete head");
        assert_eq!(
            check(&parsed, PORT, TOKEN),
            Err(Refusal::NotFound),
            "{target}"
        );
    }
}

#[test]
fn http_odd_tokens_and_lengths_are_refused() {
    for auth in [
        format!("Authorization: Bearer\t{TOKEN}"),
        format!("Authorization: Bearer  {TOKEN}"),
    ] {
        let verdict = post(|h| {
            without(h, "authorization");
            h.push(auth.clone());
        });
        assert_eq!(verdict, Err(Refusal::Unauthorized), "{auth:?}");
    }
    for length in ["+2", "2, 2", "-1", "0x2", "2 2"] {
        let verdict = post(|h| {
            without(h, "content-length");
            h.push(format!("Content-Length: {length}"));
        });
        assert_eq!(verdict, Err(Refusal::BadRequest), "{length}");
    }
}

#[test]
fn http_head_of_exactly_the_limit() {
    let head_of = |size: usize| {
        let mut headers = good_headers();
        let base = raw("POST", "/mcp", &headers).len();
        // `X-Pad: ` and the CRLF after it.
        let pad = size - base - "X-Pad: ".len() - 2;
        headers.push(format!("X-Pad: {}", "a".repeat(pad)));
        let bytes = with_body(&headers, b"{}");
        assert_eq!(bytes.len(), size + 2);
        bytes
    };
    let (result, _) = read(&head_of(MAX_HEAD));
    assert_eq!(result, Ok(b"{}".to_vec()));
    let (result, _) = read(&head_of(MAX_HEAD + 1));
    assert_eq!(result, Err(Failure::Refused(Refusal::HeadTooLarge)));
}

/// `read_request` on `input` delivered `step` bytes per read.
fn read_in_steps(input: &[u8], step: usize) -> Result<Vec<u8>, Failure> {
    let mut stream = Fake::new(input);
    stream.step = step;
    smol::block_on(read_request(&mut stream, PORT, TOKEN, pending::<()>()))
        .map(|request| request.body)
}

#[test]
fn http_trickled_head_is_not_parsed_per_byte() {
    // A 8 KB head one byte per read: the head is looked at a handful of times (the first bytes and
    // the blank line), not once per byte.
    let mut headers = good_headers();
    headers.push(format!("X-Big: {}", "a".repeat(8000)));
    let bytes = with_body(&headers, b"{}");
    LOOKS.with(|n| n.set(0));
    assert_eq!(read_in_steps(&bytes, 1), Ok(b"{}".to_vec()));
    let looks = LOOKS.with(|n| n.get());
    assert!(
        (1..=12).contains(&looks),
        "{looks} parses for {} bytes",
        bytes.len()
    );
}

#[test]
fn http_trickling_changes_no_verdict_for_complete_heads_and_size_limits() {
    // An incomplete head that is garbage after its first bytes is not in this list: it is 400 at
    // once when it arrives whole and only 431 or a timeout when it trickles.
    let mut many = good_headers();
    many.extend((0..MAX_HEADERS).map(|i| format!("X-{i}: y")));
    let mut big = good_headers();
    big.push(format!("X-Big: {}", "a".repeat(MAX_HEAD)));
    let mut origin = good_headers();
    origin.push("Origin: null".into());
    let bare_lf = b"POST /mcp HTTP/1.1\nHost: 127.0.0.1:51000\nAuthorization: Bearer 0123456789abcdef0123456789abcdef\nContent-Type: application/json\nContent-Length: 2\n\n{}".to_vec();
    let inputs = [
        with_body(&good_headers(), b"{}"),
        with_body(&many, b"{}"),
        with_body(&big, b"{}"),
        with_body(&origin, b"{}"),
        bare_lf,
        b"\x16\x03\x01 not http at all\r\n\r\n".to_vec(),
        b"POST /mcp HTTP/1.1\r\nHost: 127".to_vec(),
        vec![b'a'; MAX_HEAD * 2],
    ];
    for input in inputs {
        let whole = read_in_steps(&input, usize::MAX);
        for step in [1, 3, 7] {
            assert_eq!(read_in_steps(&input, step), whole, "step {step}");
        }
    }
    assert_eq!(
        read_in_steps(&with_body(&many, b"{}"), 1),
        Err(Failure::Refused(Refusal::HeadTooLarge))
    );
}

#[test]
fn http_leading_blank_lines_are_refused_not_reparsed() {
    // httparse skips blank lines before the request line and stays `Partial`; they must not make
    // the reader parse once per byte either.
    for blank in ["\n", "\r\n"] {
        let input = blank.repeat(MAX_HEAD);
        LOOKS.with(|n| n.set(0));
        assert_eq!(
            read_in_steps(input.as_bytes(), 1),
            Err(Failure::Refused(Refusal::BadRequest))
        );
        assert!(LOOKS.with(|n| n.get()) <= 12);
        assert_eq!(
            read_in_steps(input.as_bytes(), usize::MAX),
            Err(Failure::Refused(Refusal::BadRequest))
        );
    }
}
