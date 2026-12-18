//! The GitHub transport for settings sync (plan UI-56 56.4 step A; threats T1, T4, T7).
//!
//! Every request goes through [`Transport::send`]: an allowlisted https URL, redirects off, a
//! capped body, one timeout, no retry, and a rate gate that refuses to send while GitHub asked
//! us to wait. Errors carry no response body, parser text or transport text, only static
//! messages, so nothing a server says can reach a log, a toast or a panic.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures::AsyncReadExt as _;
use gpui::{BackgroundExecutor, FutureExt as _};
use http_client::{
    AsyncBody, HttpClient, HttpRequestExt as _, Method, RedirectPolicy, Request, Response, Url,
    http::{
        HeaderMap, HeaderValue,
        header::{ACCEPT, AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER, USER_AGENT},
    },
};
use ring::digest;
use serde::Deserialize;
use zeroize::Zeroizing;

use crate::{SyncError, state::is_gist_id};

/// Public OAuth App id of "Zenith Settings Sync"; device flow needs no client secret.
pub const CLIENT_ID: &str = "Ov23liy6tK7LSSDj64CV";
pub const SCOPE: &str = "gist";
pub const GIST_FILE: &str = "zenith-settings-sync.json";
pub const GIST_DESCRIPTION: &str = "Zenith settings sync (encrypted). Do not edit.";
/// An OAuth app cannot revoke a token without its client secret, so sign-out links here.
pub const REVOKE_URL: &str = "https://github.com/settings/applications";
/// The page of a gist, for `gist_page`; no `/revisions`, no query.
pub const GIST_PAGE: &str = "https://gist.github.com/";
pub const MAX_BODY_BYTES: u64 = 2 * 1024 * 1024;
pub const API: &str = "https://api.github.com";
/// Checked against docs.github.com/en/rest/about-the-rest-api/api-versions on 2026-12-07.
pub const API_VERSION: &str = "2026-03-10";
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const GISTS_PER_PAGE: u32 = 100;
pub const MAX_LIST_PAGES: u32 = 10;
pub const DEFAULT_RATE_WAIT: Duration = Duration::from_secs(60);
pub const MAX_RATE_WAIT: Duration = Duration::from_secs(3600);

const API_HOST: &str = "api.github.com";
const WEB_HOST: &str = "github.com";
/// GitHub rejects a request without a User-Agent; sent per request so the answer never depends
/// on how the shared client was built.
const USER_AGENT_VALUE: &str = "zenith-settings-sync";
const MAX_TOKEN_CHARS: usize = 255;
/// GitHub's own limit for a username.
const MAX_LOGIN_CHARS: usize = 39;
const MAX_GIST_ID_CHARS: usize = 64;

/// Which T4 check refused a gist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mismatch {
    Owner,
    /// A fork of another gist; Zenith only writes to the gist it created.
    Fork,
    Files,
    Public,
    Encoding,
    Magic,
    SyncId,
}

/// Every message is a fixed string (plus a status number or a [`SyncError`], which is ours).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GithubError {
    #[error("Could not reach GitHub")]
    Network,
    #[error("GitHub rejected the sign-in")]
    Unauthorized,
    #[error("GitHub rate limit reached")]
    RateLimited { retry_after: Duration },
    #[error("GitHub could not find that item")]
    NotFound,
    #[error("That gist is not the one Zenith created")]
    NotOurGist(Mismatch),
    #[error("The settings on GitHub changed since Zenith last read them")]
    RemoteChanged,
    #[error("GitHub returned a cut-off gist")]
    Truncated,
    #[error("GitHub's answer is too large")]
    TooLarge,
    #[error("GitHub redirected the request, which Zenith refuses")]
    Redirect,
    #[error("Zenith refused to contact that address")]
    HostNotAllowed,
    #[error("GitHub answered with status {0}")]
    Status(u16),
    #[error("GitHub's answer was not in the expected form")]
    Malformed,
    #[error("{0}")]
    Envelope(#[from] SyncError),
    #[error("GitHub sent an unexpected sign-in address")]
    BadVerificationUri,
    #[error("The sign-in code expired")]
    Expired,
    #[error("Sign-in was cancelled on GitHub")]
    Denied,
    #[error("Device sign-in is not enabled for this GitHub app")]
    DeviceFlowDisabled,
    #[error("GitHub did not grant gist access")]
    MissingScope,
    #[error("GitHub issued an expiring token, which Zenith does not support")]
    ExpiringToken,
}

/// A GitHub OAuth access token. No `Clone`, `Display` or `Serialize`; `Debug` prints `***`; the
/// `String` it owns is zeroed when it drops (copies made by the HTTP stack are outside our
/// control).
pub struct GithubToken(Zeroizing<String>);

impl GithubToken {
    /// `[A-Za-z0-9_]{1,255}`: what `gho_…` tokens use, and nothing that could split a header.
    pub fn parse(text: &str) -> Result<Self, GithubError> {
        let ok = (1..=MAX_TOKEN_CHARS).contains(&text.len())
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if ok {
            Ok(Self(Zeroizing::new(text.to_owned())))
        } else {
            Err(GithubError::Malformed)
        }
    }

    /// For the Keychain only; the text never goes through `Debug` or `Display`.
    pub(crate) fn secret_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Names this token without holding it, so a late "rejected" or "delete" can tell whether the
    /// Keychain still stores the token that was meant.
    pub fn fingerprint(&self) -> TokenFingerprint {
        TokenFingerprint::of(self.0.as_bytes())
    }

    fn authorization(&self) -> Result<HeaderValue, GithubError> {
        let text = Zeroizing::new(format!("Bearer {}", self.0.as_str()));
        let mut value = HeaderValue::from_str(&text).map_err(|_| GithubError::Malformed)?;
        value.set_sensitive(true);
        Ok(value)
    }
}

impl std::fmt::Debug for GithubToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

/// SHA-256 of a token's bytes. `Debug` prints `***`; the digest is not the token, but it is still
/// not worth showing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TokenFingerprint([u8; 32]);

impl TokenFingerprint {
    pub fn of(secret: &[u8]) -> Self {
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(digest::digest(&digest::SHA256, secret).as_ref());
        Self(bytes)
    }
}

impl std::fmt::Debug for TokenFingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

/// The URLs Zenith may contact: https, no userinfo, no port, `api.github.com`, or `github.com`
/// with exactly one of the two device-flow paths. The parsed form is what gets sent.
fn check_url(url: &str) -> Result<Url, GithubError> {
    let url = Url::parse(url).map_err(|_| GithubError::HostNotAllowed)?;
    let host_ok = match url.host_str() {
        Some(API_HOST) => true,
        Some(WEB_HOST) => {
            url.query().is_none()
                && matches!(
                    url.path(),
                    "/login/device/code" | "/login/oauth/access_token"
                )
        }
        _ => false,
    };
    let shape_ok = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none();
    if host_ok && shape_ok {
        Ok(url)
    } else {
        Err(GithubError::HostNotAllowed)
    }
}

/// `{API}/gists/{id}` for an id that is ASCII alphanumeric, 1 to 64 characters; anything else
/// (a `/`, `..`, a query) could steer the request to another endpoint.
pub fn gist_url(id: &str) -> Result<String, GithubError> {
    let ok = (1..=MAX_GIST_ID_CHARS).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if ok {
        Ok(format!("{API}/gists/{id}"))
    } else {
        Err(GithubError::Malformed)
    }
}

/// The web page of gist `id`, only for a gist id as the sync state holds it (`is_gist_id`: 1 to 64
/// lowercase hex characters). Anything else (a `/`, `..`, a `?`, a `#`, a space) gives `None`, so
/// a hostile value cannot steer the link elsewhere.
pub fn gist_page(id: &str) -> Option<String> {
    is_gist_id(id).then(|| format!("{GIST_PAGE}{id}"))
}

/// The one GitHub login rule: 1 to 39 letters, digits or `-`. `connect`, the Keychain and the
/// state file all use it.
pub(crate) fn valid_login(login: &str) -> bool {
    (1..=MAX_LOGIN_CHARS).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn header_u64(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

/// How long GitHub asked us to wait: `retry-after`, else `x-ratelimit-reset` when
/// `x-ratelimit-remaining` is 0, else a minute; at least 1 s and at most an hour.
fn rate_wait(headers: &HeaderMap, now: SystemTime) -> Duration {
    let wait = if let Some(secs) = header_u64(headers, RETRY_AFTER.as_str()) {
        Duration::from_secs(secs)
    } else if let (Some(0), Some(reset)) = (
        header_u64(headers, "x-ratelimit-remaining"),
        header_u64(headers, "x-ratelimit-reset"),
    ) {
        let now_secs = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        Duration::from_secs(reset).saturating_sub(now_secs)
    } else {
        DEFAULT_RATE_WAIT
    };
    wait.clamp(Duration::from_secs(1), MAX_RATE_WAIT)
}

/// Memory only: after a 403/429 nothing is sent until `not_before`. Monotonic (the executor's
/// clock), so a wall-clock jump cannot open or shut it.
#[derive(Default)]
struct RateGate(Mutex<Option<Instant>>);

impl RateGate {
    fn check(&self, now: Instant) -> Result<(), GithubError> {
        let not_before = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match not_before {
            Some(until) if now < until => Err(GithubError::RateLimited {
                retry_after: until.saturating_duration_since(now),
            }),
            _ => Ok(()),
        }
    }

    /// Keeps the later of the old and the new deadline: a short answer never shortens a wait.
    fn trip(&self, now: Instant, wait: Duration) {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = (*slot).max(now.checked_add(wait));
    }
}

/// Shared by the device flow (no token) and the gist calls (token). One per process: build it
/// once and hand the same `Arc` to every call, so the rate gate outlives any single session.
pub struct Transport {
    http: Arc<dyn HttpClient>,
    executor: BackgroundExecutor,
    gate: RateGate,
}

impl Transport {
    pub fn new(http: Arc<dyn HttpClient>, executor: BackgroundExecutor) -> Self {
        Self {
            http,
            executor,
            gate: RateGate::default(),
        }
    }

    /// Timers and the clock for the device flow; tests drive the same clock.
    pub(crate) fn executor(&self) -> &BackgroundExecutor {
        &self.executor
    }

    /// One request, no retry. The token and the API version header go to `api.github.com`
    /// only; a token passed for a `github.com` URL is ignored.
    pub(crate) async fn send(
        &self,
        method: Method,
        url: &str,
        token: Option<&GithubToken>,
        body: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, GithubError> {
        let url = check_url(url)?;
        self.gate.check(self.executor.now())?;
        let request = build_request(method, &url, token, body)?;
        let response = self.http.send(request);
        let exchange = async {
            let response = response.await.map_err(|_| GithubError::Network)?;
            self.read(response).await
        };
        exchange
            .with_timeout(REQUEST_TIMEOUT, &self.executor)
            .await
            .map_err(|_| GithubError::Network)?
    }

    async fn read(&self, response: Response<AsyncBody>) -> Result<Vec<u8>, GithubError> {
        let status = response.status().as_u16();
        match status {
            // A redirect body is never read: it is the server's text, not ours to parse.
            300..=399 => return Err(GithubError::Redirect),
            401 => return Err(GithubError::Unauthorized),
            404 => return Err(GithubError::NotFound),
            403 | 429 => {
                let wait = rate_wait(response.headers(), SystemTime::now());
                self.gate.trip(self.executor.now(), wait);
                return Err(GithubError::RateLimited { retry_after: wait });
            }
            200..=299 => {}
            other => return Err(GithubError::Status(other)),
        }
        if header_u64(response.headers(), CONTENT_LENGTH.as_str())
            .is_some_and(|n| n > MAX_BODY_BYTES)
        {
            return Err(GithubError::TooLarge);
        }
        let mut body = Vec::new();
        response
            .into_body()
            .take(MAX_BODY_BYTES + 1)
            .read_to_end(&mut body)
            .await
            .map_err(|_| GithubError::Network)?;
        if body.len() as u64 > MAX_BODY_BYTES {
            return Err(GithubError::TooLarge);
        }
        Ok(body)
    }
}

fn build_request(
    method: Method,
    url: &Url,
    token: Option<&GithubToken>,
    body: Option<Vec<u8>>,
) -> Result<Request<AsyncBody>, GithubError> {
    let mut builder = Request::builder()
        .method(method)
        .uri(url.as_str())
        // Explicit on every request: the shared client's default may follow redirects.
        .follow_redirects(RedirectPolicy::NoFollow)
        .header(USER_AGENT, USER_AGENT_VALUE);
    if url.host_str() == Some(API_HOST) {
        builder = builder
            .header(ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION);
        if let Some(token) = token {
            builder = builder.header(AUTHORIZATION, token.authorization()?);
        }
    } else {
        builder = builder.header(ACCEPT, "application/json");
    }
    if body.is_some() {
        builder = builder.header(CONTENT_TYPE, "application/json");
    }
    builder
        .body(AsyncBody::from(body))
        .map_err(|_| GithubError::Malformed)
}

/// A signed-in GitHub session: the token and the login it belongs to.
pub struct GithubClient {
    pub(crate) transport: Arc<Transport>,
    pub(crate) token: GithubToken,
    pub(crate) login: String,
    /// The numeric GitHub user id: it names the account, the login can change.
    pub(crate) user_id: u64,
}

#[derive(Deserialize)]
struct User {
    login: String,
    id: u64,
}

impl GithubClient {
    /// `GET /user`: proves the token works and fixes the login and the numeric user id that own
    /// every later check.
    /// The transport is shared, so its rate gate survives a failed connect.
    pub async fn connect(
        transport: Arc<Transport>,
        token: GithubToken,
    ) -> Result<Self, GithubError> {
        let body = transport
            .send(Method::GET, &format!("{API}/user"), Some(&token), None)
            .await?;
        let User { login, id } =
            serde_json::from_slice(&body).map_err(|_| GithubError::Malformed)?;
        if !valid_login(&login) {
            return Err(GithubError::Malformed);
        }
        Ok(Self {
            transport,
            token,
            login,
            user_id: id,
        })
    }

    pub fn login(&self) -> &str {
        &self.login
    }

    pub fn user_id(&self) -> u64 {
        self.user_id
    }

    /// A second handle on the same session (no request), for a setup step that runs as a task:
    /// dropping that task must not take the session's own client with it. The token copy is
    /// zeroed on drop like the original.
    pub(crate) fn duplicate(&self) -> Self {
        Self {
            transport: self.transport.clone(),
            token: GithubToken(self.token.0.clone()),
            login: self.login.clone(),
            user_id: self.user_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        pin::Pin,
        sync::atomic::{AtomicU64, AtomicUsize, Ordering},
        task::{Context, Poll},
    };

    use futures::AsyncRead;
    use gpui::TestAppContext;
    use http_client::{FakeHttpClient, http::HeaderName};

    use super::*;

    const SECRET: &str = "gho_SECRET";

    /// Serves zeros and counts them, so a test can prove how much of a body was read.
    struct Zeros(Arc<AtomicU64>);

    impl AsyncRead for Zeros {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut [u8],
        ) -> Poll<std::io::Result<usize>> {
            buf.fill(0);
            self.0.fetch_add(buf.len() as u64, Ordering::SeqCst);
            Poll::Ready(Ok(buf.len()))
        }
    }

    /// A body that never produces a byte and never finishes.
    struct Stall;

    impl AsyncRead for Stall {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut [u8],
        ) -> Poll<std::io::Result<usize>> {
            Poll::Pending
        }
    }

    fn token() -> GithubToken {
        GithubToken::parse(SECRET).unwrap()
    }

    fn respond(status: u16, headers: &[(&str, &str)], body: AsyncBody) -> Response<AsyncBody> {
        let mut builder = Response::builder().status(status);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(body).unwrap()
    }

    async fn get(transport: &Transport, url: &str) -> Result<Vec<u8>, GithubError> {
        transport.send(Method::GET, url, Some(&token()), None).await
    }

    fn transport(
        cx: &TestAppContext,
        answer: impl Fn(&Request<AsyncBody>) -> Response<AsyncBody> + Send + Sync + 'static,
    ) -> (Transport, Arc<AtomicUsize>) {
        let seen = Arc::new(AtomicUsize::new(0));
        let counter = seen.clone();
        let http = FakeHttpClient::create(move |req| {
            counter.fetch_add(1, Ordering::SeqCst);
            let response = answer(&req);
            async move { Ok(response) }
        });
        (Transport::new(http, cx.executor()), seen)
    }

    fn status_only(status: u16) -> impl Fn(&Request<AsyncBody>) -> Response<AsyncBody> {
        move |_| respond(status, &[], AsyncBody::empty())
    }

    #[test]
    fn test_token_debug_is_redacted() {
        assert_eq!(format!("{:?}", token()), "***");
        assert_eq!(format!("{:?}", Some(token())), "Some(***)");
    }

    #[test]
    fn test_token_parse_rules() {
        assert!(GithubToken::parse("gho_SECRET9").is_ok());
        assert!(GithubToken::parse(&"a".repeat(255)).is_ok());
        for bad in [
            "",
            "a b",
            "a\r\nX: 1",
            "gho-SECRET",
            "gho_É",
            &"a".repeat(256),
        ] {
            assert_eq!(
                GithubToken::parse(bad).err(),
                Some(GithubError::Malformed),
                "{bad:?}"
            );
        }
    }

    #[gpui::test]
    async fn test_api_request_headers(cx: &mut TestAppContext) {
        let (transport, _) = transport(cx, |req| {
            let auth = req.headers().get(AUTHORIZATION).unwrap();
            assert_eq!(auth.to_str().unwrap(), "Bearer gho_SECRET");
            assert!(auth.is_sensitive());
            let version = req.headers().get("x-github-api-version").unwrap();
            assert_eq!(version.to_str().unwrap(), API_VERSION);
            assert_eq!(req.headers().get(USER_AGENT).unwrap(), USER_AGENT_VALUE);
            respond(200, &[], AsyncBody::from("ok"))
        });
        assert_eq!(
            get(&transport, "https://api.github.com/user").await,
            Ok(b"ok".to_vec())
        );
    }

    #[gpui::test]
    async fn test_token_never_sent_to_github_com(cx: &mut TestAppContext) {
        let (transport, seen) = transport(cx, |req| {
            assert!(req.headers().get(AUTHORIZATION).is_none());
            assert!(req.headers().get("x-github-api-version").is_none());
            assert_eq!(req.headers().get(USER_AGENT).unwrap(), USER_AGENT_VALUE);
            respond(200, &[], AsyncBody::empty())
        });
        get(&transport, "https://github.com/login/device/code")
            .await
            .unwrap();
        assert_eq!(seen.load(Ordering::SeqCst), 1);
    }

    #[gpui::test]
    async fn test_url_allowlist(cx: &mut TestAppContext) {
        let (transport, seen) = transport(cx, status_only(200));
        for url in [
            "http://api.github.com/user",
            "https://user@api.github.com/user",
            "https://user:pw@api.github.com/user",
            "https://:pw@api.github.com/user",
            "https://api.github.com:8443/user",
            "https://api.github.com.evil.com/user",
            "https://evil.com/api.github.com",
            "https://github.com/login/device",
            "https://github.com/login/device/code/x",
            "https://github.com/login/device/code?a=1",
            "https://github.com/user",
            "https://gist.github.com/x",
            "file:///etc/passwd",
            "not a url",
        ] {
            assert_eq!(
                get(&transport, url).await,
                Err(GithubError::HostNotAllowed),
                "{url}"
            );
        }
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        for url in [
            "https://api.github.com/user",
            "https://github.com/login/device/code",
            "https://github.com/login/oauth/access_token",
        ] {
            get(&transport, url).await.unwrap();
        }
    }

    #[test]
    fn test_gist_id_check() {
        assert_eq!(
            gist_url("aa5a315d61ae9438b18d").unwrap(),
            "https://api.github.com/gists/aa5a315d61ae9438b18d"
        );
        assert!(gist_url(&"a".repeat(64)).is_ok());
        for bad in ["", "a/b", "..", "a?b=1", "a b", "é", &"a".repeat(65)] {
            assert_eq!(gist_url(bad), Err(GithubError::Malformed), "{bad:?}");
        }
    }

    #[gpui::test]
    async fn test_redirects_are_explicitly_off(cx: &mut TestAppContext) {
        let (transport, _) = transport(cx, |req| {
            assert_eq!(
                req.extensions().get::<RedirectPolicy>(),
                Some(&RedirectPolicy::NoFollow)
            );
            respond(200, &[], AsyncBody::empty())
        });
        get(&transport, "https://api.github.com/user")
            .await
            .unwrap();
        transport
            .send(
                Method::POST,
                "https://github.com/login/device/code",
                None,
                Some(b"{}".to_vec()),
            )
            .await
            .unwrap();
    }

    #[gpui::test]
    async fn test_redirect_is_refused_without_reading_the_body(cx: &mut TestAppContext) {
        let read = Arc::new(AtomicU64::new(0));
        let counted = read.clone();
        let (transport, seen) = transport(cx, move |_| {
            respond(
                302,
                &[("location", "https://evil.com/")],
                AsyncBody::from_reader(Zeros(counted.clone())),
            )
        });
        assert_eq!(
            get(&transport, "https://api.github.com/gists/abc").await,
            Err(GithubError::Redirect)
        );
        assert_eq!(read.load(Ordering::SeqCst), 0);
        assert_eq!(seen.load(Ordering::SeqCst), 1);
    }

    #[gpui::test]
    async fn test_body_is_capped_while_reading(cx: &mut TestAppContext) {
        let read = Arc::new(AtomicU64::new(0));
        let counted = read.clone();
        let (transport, _) = transport(cx, move |_| {
            respond(200, &[], AsyncBody::from_reader(Zeros(counted.clone())))
        });
        assert_eq!(
            get(&transport, "https://api.github.com/user").await,
            Err(GithubError::TooLarge)
        );
        assert_eq!(read.load(Ordering::SeqCst), MAX_BODY_BYTES + 1);
    }

    #[gpui::test]
    async fn test_body_at_the_cap_is_accepted(cx: &mut TestAppContext) {
        let (transport, _) = transport(cx, |_| {
            respond(
                200,
                &[],
                AsyncBody::from(vec![b'x'; MAX_BODY_BYTES as usize]),
            )
        });
        assert_eq!(
            get(&transport, "https://api.github.com/user")
                .await
                .unwrap()
                .len() as u64,
            MAX_BODY_BYTES
        );
    }

    #[gpui::test]
    async fn test_content_length_over_cap_is_refused_unread(cx: &mut TestAppContext) {
        let read = Arc::new(AtomicU64::new(0));
        let counted = read.clone();
        let length = (MAX_BODY_BYTES + 1).to_string();
        let (transport, _) = transport(cx, move |_| {
            respond(
                200,
                &[("content-length", &length)],
                AsyncBody::from_reader(Zeros(counted.clone())),
            )
        });
        assert_eq!(
            get(&transport, "https://api.github.com/user").await,
            Err(GithubError::TooLarge)
        );
        assert_eq!(read.load(Ordering::SeqCst), 0);
    }

    #[gpui::test]
    async fn test_send_error_has_no_transport_text(cx: &mut TestAppContext) {
        let http = FakeHttpClient::create(|_| async { Err(std::io::Error::other(SECRET).into()) });
        let transport = Transport::new(http, cx.executor());
        let err = get(&transport, "https://api.github.com/user")
            .await
            .unwrap_err();
        assert_eq!(err, GithubError::Network);
        assert!(!format!("{err} {err:?}").contains(SECRET));
    }

    #[gpui::test]
    async fn test_status_mapping_and_no_body_in_errors(cx: &mut TestAppContext) {
        for (status, want) in [
            (401, GithubError::Unauthorized),
            (404, GithubError::NotFound),
            (422, GithubError::Status(422)),
            (500, GithubError::Status(500)),
            (199, GithubError::Status(199)),
        ] {
            let (transport, _) = transport(cx, move |_| {
                respond(status, &[], AsyncBody::from(r#"{"message":"gho_SECRET"}"#))
            });
            let err = get(&transport, "https://api.github.com/user")
                .await
                .unwrap_err();
            assert_eq!(err, want);
            assert!(!format!("{err} {err:?}").contains(SECRET), "{status}");
        }
    }

    #[gpui::test]
    async fn test_no_retry(cx: &mut TestAppContext) {
        for status in [500, 401, 404] {
            let (transport, seen) = transport(cx, status_only(status));
            get(&transport, "https://api.github.com/user")
                .await
                .unwrap_err();
            assert_eq!(seen.load(Ordering::SeqCst), 1, "{status}");
        }
    }

    #[gpui::test]
    async fn test_rate_limit_blocks_the_next_request(cx: &mut TestAppContext) {
        for status in [403, 429] {
            let (transport, seen) = transport(cx, move |_| {
                respond(status, &[("retry-after", "120")], AsyncBody::empty())
            });
            let first = get(&transport, "https://api.github.com/user").await;
            assert_eq!(
                first,
                Err(GithubError::RateLimited {
                    retry_after: Duration::from_secs(120)
                })
            );
            let Err(GithubError::RateLimited { retry_after }) =
                get(&transport, "https://api.github.com/user").await
            else {
                panic!("second call must be gated");
            };
            assert!(
                retry_after > Duration::from_secs(100) && retry_after <= Duration::from_secs(120)
            );
            assert_eq!(seen.load(Ordering::SeqCst), 1, "{status}");
        }
    }

    #[test]
    fn test_rate_wait_sources() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000_000);
        let map = |pairs: &[(&str, &str)]| {
            let mut headers = HeaderMap::new();
            for (name, value) in pairs {
                headers.insert(
                    HeaderName::from_bytes(name.as_bytes()).unwrap(),
                    HeaderValue::from_str(value).unwrap(),
                );
            }
            headers
        };
        let secs = Duration::from_secs;
        assert_eq!(
            rate_wait(
                &map(&[
                    ("retry-after", "30"),
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", "1000500")
                ]),
                now
            ),
            secs(30)
        );
        assert_eq!(
            rate_wait(
                &map(&[
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", "1000500")
                ]),
                now
            ),
            secs(500)
        );
        // Not exhausted, or no reset: the default.
        assert_eq!(
            rate_wait(
                &map(&[
                    ("x-ratelimit-remaining", "7"),
                    ("x-ratelimit-reset", "1000500")
                ]),
                now
            ),
            secs(60)
        );
        assert_eq!(
            rate_wait(&map(&[("x-ratelimit-remaining", "0")]), now),
            secs(60)
        );
        assert_eq!(rate_wait(&map(&[]), now), secs(60));
        assert_eq!(rate_wait(&map(&[("retry-after", "soon")]), now), secs(60));
        // Capped, and never zero or overflowing.
        assert_eq!(
            rate_wait(&map(&[("retry-after", "999999")]), now),
            secs(3600)
        );
        assert_eq!(
            rate_wait(&map(&[("retry-after", "18446744073709551615")]), now),
            secs(3600)
        );
        assert_eq!(
            rate_wait(
                &map(&[
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", "999000")
                ]),
                now
            ),
            secs(1)
        );
        assert_eq!(
            rate_wait(
                &map(&[
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", "18446744073709551615")
                ]),
                now
            ),
            secs(3600)
        );
    }

    #[test]
    fn test_rate_gate_opens_at_not_before() {
        let gate = RateGate::default();
        let now = Instant::now();
        assert_eq!(gate.check(now), Ok(()));
        gate.trip(now, Duration::from_secs(60));
        assert_eq!(
            gate.check(now + Duration::from_secs(59)),
            Err(GithubError::RateLimited {
                retry_after: Duration::from_secs(1)
            })
        );
        assert_eq!(gate.check(now + Duration::from_secs(60)), Ok(()));
    }

    /// The fake clock jumps to the next timer, so the length of the timeout is pinned by an
    /// answer that arrives just before it and one that arrives just after.
    #[gpui::test]
    async fn test_request_times_out_after_30_seconds(cx: &mut TestAppContext) {
        for (delay, want) in [(29, true), (31, false)] {
            let executor = cx.executor();
            let http = FakeHttpClient::create(move |_| {
                let executor = executor.clone();
                async move {
                    executor.timer(Duration::from_secs(delay)).await;
                    Ok(respond(200, &[], AsyncBody::empty()))
                }
            });
            let transport = Transport::new(http, cx.executor());
            let result = get(&transport, "https://api.github.com/user").await;
            let expected = if want {
                Ok(Vec::new())
            } else {
                Err(GithubError::Network)
            };
            assert_eq!(result, expected, "answer after {delay} s");
        }
    }

    #[gpui::test]
    async fn test_connect_reads_the_login(cx: &mut TestAppContext) {
        let http = FakeHttpClient::create(|req| {
            assert_eq!(req.method(), Method::GET);
            assert_eq!(req.uri().to_string(), "https://api.github.com/user");
            assert!(req.headers().get(AUTHORIZATION).is_some());
            async {
                Ok(respond(
                    200,
                    &[],
                    AsyncBody::from(r#"{"login":"octo-cat1","id":1}"#),
                ))
            }
        });
        let client = GithubClient::connect(Arc::new(Transport::new(http, cx.executor())), token())
            .await
            .unwrap();
        assert_eq!(client.login(), "octo-cat1");
    }

    #[gpui::test]
    async fn test_connect_rejects_bad_logins(cx: &mut TestAppContext) {
        let too_long = format!(r#"{{"login":"{}","id":1}}"#, "a".repeat(65));
        let forty = format!(r#"{{"login":"{}","id":1}}"#, "a".repeat(40));
        for body in [
            r#"{"login":"","id":1}"#,
            r#"{"login":"a b","id":1}"#,
            r#"{"login":"a/b","id":1}"#,
            r#"{"login":"gho_SECRET\n","id":1}"#,
            r#"{"id":1}"#,
            "<html>gho_SECRET</html>",
            too_long.as_str(),
            forty.as_str(),
            r#"{"login":"octo_cat","id":1}"#,
        ] {
            let body = body.to_owned();
            let http = FakeHttpClient::create(move |_| {
                let body = body.clone();
                async move { Ok(respond(200, &[], AsyncBody::from(body))) }
            });
            let transport = Arc::new(Transport::new(http, cx.executor()));
            let err = GithubClient::connect(transport, token())
                .await
                .err()
                .unwrap();
            assert_eq!(err, GithubError::Malformed);
            assert!(!format!("{err} {err:?}").contains(SECRET));
        }
    }

    #[gpui::test]
    async fn test_connect_maps_unauthorized(cx: &mut TestAppContext) {
        let http = FakeHttpClient::create(|_| async { Ok(respond(401, &[], AsyncBody::empty())) });
        let transport = Arc::new(Transport::new(http, cx.executor()));
        assert_eq!(
            GithubClient::connect(transport, token()).await.err(),
            Some(GithubError::Unauthorized)
        );
    }

    /// The gate lives in the shared transport, so a failed connect does not reset it.
    #[gpui::test]
    async fn test_rate_gate_survives_a_failed_connect(cx: &mut TestAppContext) {
        let (transport, seen) = transport(cx, |_| {
            respond(429, &[("retry-after", "120")], AsyncBody::empty())
        });
        let transport = Arc::new(transport);
        for _ in 0..2 {
            let err = GithubClient::connect(transport.clone(), token())
                .await
                .err();
            assert!(
                matches!(err, Some(GithubError::RateLimited { .. })),
                "{err:?}"
            );
        }
        assert_eq!(seen.load(Ordering::SeqCst), 1);
    }

    /// The gate counts on the executor's clock: it shuts for 120 s and then opens.
    #[gpui::test]
    async fn test_rate_gate_follows_the_executor_clock(cx: &mut TestAppContext) {
        let (transport, seen) = transport(cx, |_| {
            respond(429, &[("retry-after", "120")], AsyncBody::empty())
        });
        get(&transport, "https://api.github.com/user")
            .await
            .unwrap_err();
        cx.executor().advance_clock(Duration::from_secs(119));
        get(&transport, "https://api.github.com/user")
            .await
            .unwrap_err();
        assert_eq!(seen.load(Ordering::SeqCst), 1);
        cx.executor().advance_clock(Duration::from_secs(1));
        get(&transport, "https://api.github.com/user")
            .await
            .unwrap_err();
        assert_eq!(seen.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn test_rate_gate_keeps_the_later_deadline() {
        let gate = RateGate::default();
        let now = Instant::now();
        gate.trip(now, Duration::from_secs(120));
        gate.trip(now, Duration::from_secs(10));
        assert_eq!(
            gate.check(now + Duration::from_secs(100)),
            Err(GithubError::RateLimited {
                retry_after: Duration::from_secs(20)
            })
        );
        gate.trip(now, Duration::from_secs(300));
        assert!(gate.check(now + Duration::from_secs(299)).is_err());
    }

    /// The 30 s limit covers reading the body, not just waiting for the headers.
    #[gpui::test]
    async fn test_timeout_covers_a_stalled_body(cx: &mut TestAppContext) {
        let (transport, _) = transport(cx, |_| respond(200, &[], AsyncBody::from_reader(Stall)));
        assert_eq!(
            get(&transport, "https://api.github.com/user").await,
            Err(GithubError::Network)
        );
    }
}

#[cfg(test)]
mod gist_page_tests {
    use super::gist_page;

    #[test]
    fn gist_page_is_made_only_for_a_real_gist_id() {
        assert_eq!(
            gist_page("aa5a315d61ae9438b18d").as_deref(),
            Some("https://gist.github.com/aa5a315d61ae9438b18d")
        );
        let longest = "a".repeat(64);
        assert_eq!(
            gist_page(&longest),
            Some(format!("https://gist.github.com/{longest}"))
        );
        for id in [
            "",
            "../x",
            "aa5a/..",
            "aa5a/revisions",
            "aa5a?x=1",
            "aa5a#frag",
            "aa5a b",
            "aa5a\n",
            "AA5A315D",
            "aa5g",
            "aa5a.evil.example",
            "\u{FF41}\u{FF41}",
            &"a".repeat(65),
        ] {
            assert_eq!(gist_page(id), None, "{id:?}");
        }
    }
}
