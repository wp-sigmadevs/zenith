//! Loopback WebSocket listener: handshake gate (Host, Origin, token), size limits, and the
//! per-connection JSON-RPC loop. All connections live inside one `serve` future, so dropping it
//! closes the listener and every socket.

use crate::{rpc, token::ct_eq};
use async_tungstenite::tungstenite::{
    Message,
    handshake::server::{ErrorResponse, Request, Response},
    http,
    protocol::WebSocketConfig,
};
use futures::{
    FutureExt as _, SinkExt as _, Stream, StreamExt as _, select_biased, stream::FuturesUnordered,
};
use smol::net::{TcpListener, TcpStream};
use std::{future::Future, net::Ipv4Addr, sync::Arc, time::Duration};

/// Largest message or frame accepted from a client.
pub const MAX_MESSAGE: usize = 1 << 20;
/// How long a client has to finish the WebSocket handshake.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Most connections (handshaking or live) served at once; further ones are dropped on accept.
pub const MAX_CONNECTIONS: usize = 64;
/// Pause after a failed accept (descriptor exhaustion and the like) before trying again.
pub const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);
const TOKEN_HEADER: &str = "x-claude-code-ide-authorization";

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
    TcpListener::try_from(std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?)
}

/// Accepts connections until `accepts` ends or the future is dropped. A failed accept never ends
/// it: the listener stays bound (and the lock file stays valid), so the error is logged and the
/// next accept waits `backoff_timer`. At most `max_connections` run at once; more are dropped.
/// `handshake_timer` makes the timer that bounds each handshake.
pub async fn serve<T: Future, B: Future>(
    accepts: impl Stream<Item = std::io::Result<TcpStream>>,
    port: u16,
    token: Arc<str>,
    handshake_timer: impl Fn() -> T,
    backoff_timer: impl Fn() -> B,
    max_connections: usize,
) {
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
            Some(Ok(stream)) if connections.len() < max_connections => {
                connections.push(connection(stream, port, token.clone(), handshake_timer()));
            }
            Some(Ok(_)) => log::warn!("ide server: connection limit reached, connection dropped"),
            Some(Err(err)) => {
                log::warn!("ide server: accept failed ({:?}), retrying", err.kind());
                backoff = Some(Box::pin(backoff_timer()));
            }
        }
    }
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
async fn connection<T: Future>(stream: TcpStream, port: u16, token: Arc<str>, timer: T) {
    let callback = |request: &Request, response: Response| match check(request, port, &token) {
        Gate::Ok => {
            let host = request
                .headers()
                .get(http::header::HOST)
                .and_then(|host| host.to_str().ok())
                .unwrap_or_default();
            log::info!("ide server: client connected (Host {host})");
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
    let Some(mut socket) = smol::future::or(handshake, timeout).await else {
        return;
    };
    while let Some(message) = socket.next().await {
        match message {
            Ok(Message::Text(text)) => {
                if let Some(reply) = rpc::handle(text.as_str())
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
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => {}
        }
    }
}
