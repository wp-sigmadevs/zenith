//! GitHub's OAuth device flow (plan UI-56 56.4 step B; threats T1, T7).
//!
//! [`request_code`] asks for a user code; the caller shows it and opens [`VERIFICATION_URI`]
//! (a constant, never what the server sent); [`poll_for_token`] waits for the user and returns
//! the token. Both go through the shared [`Transport`], so the URL allowlist, the redirect ban,
//! the body cap and the rate gate apply. Errors carry no response text. Cancelling is dropping
//! the future: the timer and the request go with it.

use std::time::{Duration, Instant};

use gpui::FutureExt as _;
use http_client::Method;
use serde::{Deserialize, de::IgnoredAny};
use zeroize::Zeroizing;

use crate::github::{CLIENT_ID, GithubError, GithubToken, SCOPE, Transport};

/// The only address the sign-in dialog may open; GitHub's reply must name exactly this.
pub const VERIFICATION_URI: &str = "https://github.com/login/device";
const CODE_URL: &str = "https://github.com/login/device/code";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const MIN_INTERVAL: Duration = Duration::from_secs(5);
const SLOW_DOWN_STEP: Duration = Duration::from_secs(5);
const MAX_LIFETIME_SECS: u64 = 900;
/// A huge interval wraps the macOS timer into "fire now", so no server value may exceed the flow's lifetime.
const MAX_INTERVAL: Duration = Duration::from_secs(MAX_LIFETIME_SECS);
const MAX_USER_CODE_CHARS: usize = 16;
const MAX_DEVICE_CODE_CHARS: usize = 128;

/// What the user must type at [`VERIFICATION_URI`], and what polling needs. `Debug` leaves the
/// device code out; its memory is zeroed on drop.
pub struct DeviceCode {
    user_code: String,
    device_code: Zeroizing<String>,
    interval: Duration,
    expires_at: Instant,
}

impl DeviceCode {
    pub fn user_code(&self) -> &str {
        &self.user_code
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// On the executor's clock (`BackgroundExecutor::now`), not `Instant::now`.
    pub fn expires_at(&self) -> Instant {
        self.expires_at
    }
}

impl std::fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceCode")
            .field("user_code", &self.user_code)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct CodeReply {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: Option<u64>,
}

/// `POST /login/device/code`.
pub async fn request_code(transport: &Transport) -> Result<DeviceCode, GithubError> {
    let body = serde_json::to_vec(&serde_json::json!({ "client_id": CLIENT_ID, "scope": SCOPE }))
        .map_err(|_| GithubError::Malformed)?;
    let reply = Zeroizing::new(
        transport
            .send(Method::POST, CODE_URL, None, Some(body))
            .await?,
    );
    // GitHub answers a disabled app with 200 and `{"error": …}` and none of the other fields.
    if let Ok(ErrorOnly { error: Some(error) }) = serde_json::from_slice(&reply) {
        return Err(map_error(&error));
    }
    let reply: CodeReply = serde_json::from_slice(&reply).map_err(|_| GithubError::Malformed)?;
    if reply.verification_uri != VERIFICATION_URI {
        return Err(GithubError::BadVerificationUri);
    }
    let user_code_ok = (1..=MAX_USER_CODE_CHARS).contains(&reply.user_code.len())
        && reply
            .user_code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let device_code = Zeroizing::new(reply.device_code);
    let device_code_ok = (1..=MAX_DEVICE_CODE_CHARS).contains(&device_code.len())
        && device_code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !user_code_ok || !device_code_ok {
        return Err(GithubError::Malformed);
    }
    let lifetime = Duration::from_secs(reply.expires_in.min(MAX_LIFETIME_SECS));
    Ok(DeviceCode {
        user_code: reply.user_code,
        device_code,
        interval: Duration::from_secs(reply.interval.unwrap_or(0))
            .clamp(MIN_INTERVAL, MAX_INTERVAL),
        expires_at: transport.executor().now() + lifetime,
    })
}

#[derive(Deserialize)]
struct ErrorOnly {
    error: Option<String>,
}

/// Anything GitHub says that we have no name for is `Malformed`: never echoed.
fn map_error(error: &str) -> GithubError {
    match error {
        "expired_token" => GithubError::Expired,
        "access_denied" => GithubError::Denied,
        "device_flow_disabled" => GithubError::DeviceFlowDisabled,
        _ => GithubError::Malformed,
    }
}

/// Presence of `refresh_token`, `expires_in` or `refresh_token_expires_in` is all that matters;
/// the refresh token itself is never kept.
#[derive(Deserialize)]
struct TokenReply {
    error: Option<String>,
    interval: Option<u64>,
    access_token: Option<String>,
    token_type: Option<String>,
    scope: Option<String>,
    refresh_token: Option<IgnoredAny>,
    expires_in: Option<IgnoredAny>,
    refresh_token_expires_in: Option<IgnoredAny>,
}

enum Step {
    Token(GithubToken),
    Pending,
    SlowDown(Duration),
}

/// Polls every `interval` (growing on `slow_down`) until the user answers, and gives up at the
/// code's `expires_at` even if a request is in flight. A transport error ends it: no retry.
pub async fn poll_for_token(
    transport: &Transport,
    code: &DeviceCode,
) -> Result<GithubToken, GithubError> {
    let executor = transport.executor();
    let remaining = code.expires_at.saturating_duration_since(executor.now());
    let polling = async {
        let mut interval = code.interval;
        loop {
            executor.timer(interval).await;
            match poll_once(transport, code).await? {
                Step::Token(token) => return Ok(token),
                Step::Pending => {}
                Step::SlowDown(asked) => {
                    interval = interval
                        .saturating_add(SLOW_DOWN_STEP)
                        .max(asked)
                        .min(MAX_INTERVAL);
                }
            }
        }
    };
    polling
        .with_timeout(remaining, executor)
        .await
        .map_err(|_| GithubError::Expired)?
}

async fn poll_once(transport: &Transport, code: &DeviceCode) -> Result<Step, GithubError> {
    let body = serde_json::to_vec(&serde_json::json!({
        "client_id": CLIENT_ID,
        "device_code": code.device_code.as_str(),
        "grant_type": GRANT_TYPE,
    }))
    .map_err(|_| GithubError::Malformed)?;
    // The body may hold the token: zeroed when this function ends.
    let reply = Zeroizing::new(
        transport
            .send(Method::POST, TOKEN_URL, None, Some(body))
            .await?,
    );
    let reply: TokenReply = serde_json::from_slice(&reply).map_err(|_| GithubError::Malformed)?;
    let access_token = reply.access_token.map(Zeroizing::new);
    if let Some(error) = reply.error {
        return match error.as_str() {
            "authorization_pending" => Ok(Step::Pending),
            "slow_down" => Ok(Step::SlowDown(Duration::from_secs(
                reply.interval.unwrap_or(0),
            ))),
            other => Err(map_error(other)),
        };
    }
    let Some(access_token) = access_token else {
        return Err(GithubError::Malformed);
    };
    if !reply
        .token_type
        .as_deref()
        .is_some_and(|t| t.eq_ignore_ascii_case("bearer"))
    {
        return Err(GithubError::Malformed);
    }
    if reply.refresh_token.is_some()
        || reply.expires_in.is_some()
        || reply.refresh_token_expires_in.is_some()
    {
        return Err(GithubError::ExpiringToken);
    }
    let has_scope = reply
        .scope
        .as_deref()
        .is_some_and(|s| s.split([',', ' ']).any(|granted| granted == SCOPE));
    if !has_scope {
        return Err(GithubError::MissingScope);
    }
    GithubToken::parse(&access_token).map(Step::Token)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use futures::AsyncReadExt as _;
    use gpui::TestAppContext;
    use http_client::{
        AsyncBody, FakeHttpClient, RedirectPolicy, Response,
        http::header::{ACCEPT, AUTHORIZATION},
    };

    use super::*;

    const SECRET: &str = "gho_SECRET";

    struct Seen {
        uri: String,
        method: Method,
        body: serde_json::Value,
        at: Instant,
        authorization: bool,
        accept: String,
        no_follow: bool,
    }

    type Log = Arc<Mutex<Vec<Seen>>>;

    fn count(log: &Log) -> usize {
        log.lock().unwrap().len()
    }

    /// A transport whose fake server answers request number `i` with `answer(i, &seen)`.
    fn rig(
        cx: &TestAppContext,
        answer: impl Fn(usize, &Seen) -> (u16, String) + Send + Sync + 'static,
    ) -> (Arc<Transport>, Log) {
        let log = Log::default();
        let answer = Arc::new(answer);
        let executor = cx.executor();
        let handler_log = log.clone();
        let handler_executor = executor.clone();
        let http = FakeHttpClient::create(move |mut req| {
            let log = handler_log.clone();
            let answer = answer.clone();
            let executor = handler_executor.clone();
            async move {
                let mut raw = Vec::new();
                req.body_mut().read_to_end(&mut raw).await?;
                let seen = Seen {
                    uri: req.uri().to_string(),
                    method: req.method().clone(),
                    body: serde_json::from_slice(&raw).unwrap_or(serde_json::Value::Null),
                    at: executor.now(),
                    authorization: req.headers().get(AUTHORIZATION).is_some(),
                    accept: req
                        .headers()
                        .get(ACCEPT)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default()
                        .to_owned(),
                    no_follow: req.extensions().get::<RedirectPolicy>()
                        == Some(&RedirectPolicy::NoFollow),
                };
                let index = {
                    let mut log = log.lock().unwrap();
                    log.push(seen);
                    log.len() - 1
                };
                let (status, body) = {
                    let log = log.lock().unwrap();
                    answer(index, &log[index])
                };
                Ok(Response::builder()
                    .status(status)
                    .body(AsyncBody::from(body))
                    .unwrap())
            }
        });
        (Arc::new(Transport::new(http, executor)), log)
    }

    fn code_json(overrides: serde_json::Value) -> String {
        let mut base = serde_json::json!({
            "device_code": "dev_CODE-1",
            "user_code": "ABCD-1234",
            "verification_uri": VERIFICATION_URI,
            "expires_in": 900,
            "interval": 5,
        });
        for (key, value) in overrides.as_object().unwrap() {
            if value.is_null() {
                base.as_object_mut().unwrap().remove(key);
            } else {
                base[key] = value.clone();
            }
        }
        base.to_string()
    }

    fn ok_code(cx: &TestAppContext) -> (Arc<Transport>, Log) {
        rig(cx, |_, _| (200, code_json(serde_json::json!({}))))
    }

    async fn code_with(
        cx: &TestAppContext,
        overrides: serde_json::Value,
    ) -> Result<DeviceCode, GithubError> {
        let (transport, _) = rig(cx, move |_, _| (200, code_json(overrides.clone())));
        request_code(&transport).await
    }

    fn pending() -> (u16, String) {
        (200, r#"{"error":"authorization_pending"}"#.into())
    }

    fn granted(extra: &str) -> (u16, String) {
        (
            200,
            format!(r#"{{"access_token":"{SECRET}","token_type":"bearer","scope":"gist"{extra}}}"#),
        )
    }

    async fn fresh_code(transport: &Transport) -> DeviceCode {
        request_code(transport).await.unwrap()
    }

    /// Runs `request_code` against the rig's first answer, then polling against `answer`.
    async fn poll_with(
        cx: &TestAppContext,
        answer: impl Fn(usize, &Seen) -> (u16, String) + Send + Sync + 'static,
    ) -> (Result<GithubToken, GithubError>, Log) {
        let (transport, log) = rig(cx, move |i, seen| {
            if i == 0 {
                (200, code_json(serde_json::json!({})))
            } else {
                answer(i - 1, seen)
            }
        });
        let code = fresh_code(&transport).await;
        (poll_for_token(&transport, &code).await, log)
    }

    #[gpui::test]
    async fn test_code_request_shape_and_reply(cx: &mut TestAppContext) {
        let (transport, log) = ok_code(cx);
        let start = cx.executor().now();
        let code = request_code(&transport).await.unwrap();
        {
            let log = log.lock().unwrap();
            let seen = &log[0];
            assert_eq!(seen.uri, "https://github.com/login/device/code");
            assert_eq!(seen.method, Method::POST);
            assert_eq!(
                seen.body,
                serde_json::json!({"client_id": "Ov23liy6tK7LSSDj64CV", "scope": "gist"})
            );
            assert_eq!(seen.accept, "application/json");
            assert!(!seen.authorization);
            assert!(seen.no_follow);
        }
        assert_eq!(code.user_code(), "ABCD-1234");
        assert_eq!(code.interval(), Duration::from_secs(5));
        assert_eq!(code.expires_at(), start + Duration::from_secs(900));
        assert!(!format!("{code:?}").contains("dev_CODE-1"));
    }

    #[gpui::test]
    async fn test_verification_uri_must_be_exact(cx: &mut TestAppContext) {
        for uri in [
            "http://github.com/login/device",
            "https://github.com/login/device/",
            "https://github.com/login/device?x=1",
            "https://github.com/login/device#x",
            "https://github.com/login/devices",
            "https://github.com.evil.com/login/device",
            "https://evil.com/login/device",
            "https://GitHub.com/login/device",
            " https://github.com/login/device",
            "",
        ] {
            let err = code_with(cx, serde_json::json!({ "verification_uri": uri }))
                .await
                .unwrap_err();
            assert_eq!(err, GithubError::BadVerificationUri, "{uri:?}");
        }
    }

    #[gpui::test]
    async fn test_user_code_rules(cx: &mut TestAppContext) {
        for good in ["A", "ABCD-1234", "abcd1234ABCD-123"] {
            assert!(
                code_with(cx, serde_json::json!({ "user_code": good }))
                    .await
                    .is_ok(),
                "{good}"
            );
        }
        for bad in [
            "",
            "ABCD-1234ABCD-123",
            "AB CD",
            "AB\nCD",
            "AB_CD",
            "ÅBCD",
            "<b>",
        ] {
            let result = code_with(cx, serde_json::json!({ "user_code": bad })).await;
            assert_eq!(result.err(), Some(GithubError::Malformed), "{bad:?}");
        }
    }

    #[gpui::test]
    async fn test_device_code_rules(cx: &mut TestAppContext) {
        for good in ["a".to_owned(), "a_b-C9".to_owned(), "x".repeat(128)] {
            let result = code_with(cx, serde_json::json!({ "device_code": good })).await;
            assert!(result.is_ok());
        }
        for bad in [
            String::new(),
            "x".repeat(129),
            "a b".into(),
            "a.b".into(),
            "a\"b".into(),
            "é".into(),
        ] {
            let result = code_with(cx, serde_json::json!({ "device_code": bad })).await;
            assert_eq!(result.err(), Some(GithubError::Malformed), "{bad:?}");
        }
    }

    #[gpui::test]
    async fn test_interval_is_at_least_five_and_defaults_to_five(cx: &mut TestAppContext) {
        for (given, want) in [
            (serde_json::json!(null), 5),
            (serde_json::json!(0), 5),
            (serde_json::json!(1), 5),
            (serde_json::json!(5), 5),
            (serde_json::json!(8), 8),
        ] {
            let code = code_with(cx, serde_json::json!({ "interval": given }))
                .await
                .unwrap();
            assert_eq!(code.interval(), Duration::from_secs(want), "{given}");
        }
    }

    #[gpui::test]
    async fn test_lifetime_is_capped_at_fifteen_minutes(cx: &mut TestAppContext) {
        for (given, want) in [(60u64, 60u64), (900, 900), (901, 900), (u64::MAX, 900)] {
            let (transport, _) = rig(cx, move |_, _| {
                (200, code_json(serde_json::json!({ "expires_in": given })))
            });
            let start = cx.executor().now();
            let code = request_code(&transport).await.unwrap();
            assert_eq!(
                code.expires_at(),
                start + Duration::from_secs(want),
                "{given}"
            );
        }
    }

    #[gpui::test]
    async fn test_code_reply_problems_leak_no_text(cx: &mut TestAppContext) {
        let hostile = format!(r#"{{"device_code":"{SECRET}","user_code":5}}"#);
        for body in [
            hostile.as_str(),
            "<html>gho_SECRET</html>",
            r#"{"error":"gho_SECRET","error_description":"gho_SECRET"}"#,
            r#"{"user_code":"A"}"#,
            "",
        ] {
            let body = body.to_owned();
            let (transport, _) = rig(cx, move |_, _| (200, body.clone()));
            let err = request_code(&transport).await.unwrap_err();
            assert_eq!(err, GithubError::Malformed);
            assert!(!format!("{err} {err:?}").contains(SECRET));
        }
        let (transport, _) = rig(cx, |_, _| (500, SECRET.into()));
        assert_eq!(
            request_code(&transport).await.unwrap_err(),
            GithubError::Status(500)
        );
    }

    #[gpui::test]
    async fn test_code_request_maps_a_disabled_app(cx: &mut TestAppContext) {
        let (transport, _) = rig(cx, |_, _| {
            (
                200,
                r#"{"error":"device_flow_disabled","error_description":"gho_SECRET"}"#.into(),
            )
        });
        let err = request_code(&transport).await.unwrap_err();
        assert_eq!(err, GithubError::DeviceFlowDisabled);
        assert!(!format!("{err} {err:?}").contains(SECRET));
    }

    #[gpui::test]
    async fn test_poll_request_shape_and_first_wait(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |i, _| {
            if i == 0 {
                (200, code_json(serde_json::json!({})))
            } else {
                granted("")
            }
        });
        let code = fresh_code(&transport).await;
        let started = cx.executor().now();
        let t = transport.clone();
        let task = cx
            .executor()
            .spawn(async move { poll_for_token(&t, &code).await });
        cx.executor().advance_clock(Duration::from_secs(4));
        cx.run_until_parked();
        assert_eq!(count(&log), 1, "nothing is polled before the interval");
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(count(&log), 2);
        {
            let log = log.lock().unwrap();
            let seen = &log[1];
            assert_eq!(seen.at, started + Duration::from_secs(5));
            assert_eq!(seen.uri, "https://github.com/login/oauth/access_token");
            assert_eq!(seen.method, Method::POST);
            assert_eq!(
                seen.body,
                serde_json::json!({
                    "client_id": "Ov23liy6tK7LSSDj64CV",
                    "device_code": "dev_CODE-1",
                    "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
                })
            );
            assert_eq!(seen.accept, "application/json");
            assert!(!seen.authorization);
            assert!(seen.no_follow);
        }
        assert!(task.await.is_ok());
    }

    #[gpui::test]
    async fn test_pending_keeps_polling_then_returns_a_usable_token(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |i, req| {
            if req.uri.ends_with("/user") {
                return (200, r#"{"login":"octo"}"#.into());
            }
            match i {
                0 => (200, code_json(serde_json::json!({}))),
                1..=3 => pending(),
                _ => granted(r#","unrelated":1"#),
            }
        });
        let code = fresh_code(&transport).await;
        let token = poll_for_token(&transport, &code).await.unwrap();
        assert_eq!(count(&log), 5);
        assert_eq!(format!("{token:?}"), "***");
        // The token is the one GitHub sent: it authorises the next call.
        let seen_auth = Arc::new(Mutex::new(String::new()));
        let sink = seen_auth.clone();
        let http = FakeHttpClient::create(move |req| {
            *sink.lock().unwrap() = req
                .headers()
                .get(AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            async {
                Ok(Response::builder()
                    .status(200)
                    .body(AsyncBody::empty())
                    .unwrap())
            }
        });
        Transport::new(http, cx.executor())
            .send(
                Method::GET,
                "https://api.github.com/user",
                Some(&token),
                None,
            )
            .await
            .unwrap();
        assert_eq!(*seen_auth.lock().unwrap(), "Bearer gho_SECRET");
    }

    #[gpui::test]
    async fn test_slow_down_adds_five_seconds_or_takes_githubs_interval(cx: &mut TestAppContext) {
        let (result, log) = poll_with(cx, |i, _| match i {
            0 => (200, r#"{"error":"slow_down"}"#.into()),
            1 => (200, r#"{"error":"slow_down","interval":3}"#.into()),
            2 => (200, r#"{"error":"slow_down","interval":30}"#.into()),
            3 => pending(),
            _ => granted(""),
        })
        .await;
        assert!(result.is_ok());
        let times: Vec<Instant> = log.lock().unwrap().iter().map(|s| s.at).collect();
        let gaps: Vec<u64> = times.windows(2).map(|w| (w[1] - w[0]).as_secs()).collect();
        // code -> poll 1 after 5; then the interval becomes 10, 15, 30, and stays 30.
        assert_eq!(gaps, [5, 10, 15, 30, 30]);
    }

    #[gpui::test]
    async fn test_huge_intervals_are_clamped(cx: &mut TestAppContext) {
        for given in [u64::MAX, 9_223_372_037] {
            let code = code_with(cx, serde_json::json!({ "interval": given }))
                .await
                .unwrap();
            assert_eq!(code.interval(), MAX_INTERVAL, "{given}");
        }
        let (result, log) = poll_with(cx, |_, _| {
            (
                200,
                r#"{"error":"slow_down","interval":18446744073709551615}"#.into(),
            )
        })
        .await;
        assert_eq!(result.unwrap_err(), GithubError::Expired);
        assert_eq!(
            count(&log),
            2,
            "one code request, one poll, then the deadline"
        );
    }

    #[gpui::test]
    async fn test_terminal_errors_map_and_stop_polling(cx: &mut TestAppContext) {
        for (error, want) in [
            ("expired_token", GithubError::Expired),
            ("access_denied", GithubError::Denied),
            ("device_flow_disabled", GithubError::DeviceFlowDisabled),
            ("incorrect_device_code", GithubError::Malformed),
            ("gho_SECRET", GithubError::Malformed),
            ("", GithubError::Malformed),
        ] {
            let body = format!(r#"{{"error":"{error}","error_description":"gho_SECRET"}}"#);
            let (result, log) = poll_with(cx, move |_, _| (200, body.clone())).await;
            let err = result.unwrap_err();
            assert_eq!(err, want, "{error}");
            assert!(!format!("{err} {err:?}").contains(SECRET));
            cx.executor().advance_clock(Duration::from_secs(60));
            cx.run_until_parked();
            assert_eq!(count(&log), 2, "{error}: one code request, one poll");
        }
    }

    #[gpui::test]
    async fn test_success_needs_a_bearer_token_with_gist_scope(cx: &mut TestAppContext) {
        let ok = |scope: &str| {
            format!(r#"{{"access_token":"{SECRET}","token_type":"bearer","scope":"{scope}"}}"#)
        };
        for (body, want) in [
            (ok("gist"), Ok(())),
            (ok("read:user,gist"), Ok(())),
            (ok("gist read:user"), Ok(())),
            (ok(""), Err(GithubError::MissingScope)),
            (ok("gists"), Err(GithubError::MissingScope)),
            (ok("repo,read:user"), Err(GithubError::MissingScope)),
            (
                format!(r#"{{"access_token":"{SECRET}","token_type":"bearer"}}"#),
                Err(GithubError::MissingScope),
            ),
            (
                format!(r#"{{"access_token":"{SECRET}","scope":"gist"}}"#),
                Err(GithubError::Malformed),
            ),
            (
                format!(r#"{{"access_token":"{SECRET}","token_type":"mac","scope":"gist"}}"#),
                Err(GithubError::Malformed),
            ),
            (
                r#"{"access_token":"a b\r\nX: 1","token_type":"bearer","scope":"gist"}"#.into(),
                Err(GithubError::Malformed),
            ),
            (
                r#"{"access_token":"","token_type":"bearer","scope":"gist"}"#.into(),
                Err(GithubError::Malformed),
            ),
            (
                r#"{"token_type":"bearer","scope":"gist"}"#.into(),
                Err(GithubError::Malformed),
            ),
            ("{}".into(), Err(GithubError::Malformed)),
            (
                "<html>gho_SECRET</html>".into(),
                Err(GithubError::Malformed),
            ),
        ] {
            let shown = body.clone();
            let (result, _) = poll_with(cx, move |_, _| (200, body.clone())).await;
            let got = result.map(|_| ());
            assert_eq!(got, want, "{shown}");
            if let Err(err) = got {
                assert!(!format!("{err} {err:?}").contains(SECRET), "{shown}");
            }
        }
    }

    #[gpui::test]
    async fn test_expiring_tokens_are_refused(cx: &mut TestAppContext) {
        for extra in [
            r#","refresh_token":"ghr_R","refresh_token_expires_in":15897600"#,
            r#","expires_in":28800"#,
            r#","refresh_token":"ghr_R""#,
            r#","refresh_token_expires_in":1"#,
        ] {
            let (result, _) = poll_with(cx, move |_, _| granted(extra)).await;
            let err = result.err();
            assert_eq!(err, Some(GithubError::ExpiringToken), "{extra}");
        }
    }

    #[gpui::test]
    async fn test_the_code_deadline_is_hard(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |i, _| {
            if i == 0 {
                (200, code_json(serde_json::json!({ "expires_in": 32 })))
            } else {
                pending()
            }
        });
        let code = fresh_code(&transport).await;
        let deadline = code.expires_at();
        let result = poll_for_token(&transport, &code).await;
        assert_eq!(result.err(), Some(GithubError::Expired));
        // Polls at 5, 10 ... 30 s: none at or after the deadline, none later.
        assert_eq!(count(&log), 1 + 6);
        assert!(log.lock().unwrap().iter().all(|s| s.at < deadline));
        cx.executor().advance_clock(Duration::from_secs(600));
        cx.run_until_parked();
        assert_eq!(count(&log), 7);
    }

    #[gpui::test]
    async fn test_the_deadline_cuts_a_wait_longer_than_the_time_left(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |i, _| {
            if i == 0 {
                (200, code_json(serde_json::json!({ "expires_in": 3 })))
            } else {
                granted("")
            }
        });
        let code = fresh_code(&transport).await;
        assert_eq!(
            poll_for_token(&transport, &code).await.err(),
            Some(GithubError::Expired)
        );
        assert_eq!(count(&log), 1);
    }

    #[gpui::test]
    async fn test_the_deadline_cuts_a_request_in_flight(cx: &mut TestAppContext) {
        let executor = cx.executor();
        let handler_executor = executor.clone();
        let calls = Arc::new(Mutex::new(0usize));
        let counter = calls.clone();
        let http = FakeHttpClient::create(move |_| {
            let executor = handler_executor.clone();
            let n = {
                let mut calls = counter.lock().unwrap();
                *calls += 1;
                *calls
            };
            async move {
                let body = if n == 1 {
                    code_json(serde_json::json!({ "expires_in": 12 }))
                } else {
                    // The poll at 10 s is answered after 25 s: past the deadline.
                    executor.timer(Duration::from_secs(25)).await;
                    granted("").1
                };
                Ok(Response::builder()
                    .status(200)
                    .body(AsyncBody::from(body))
                    .unwrap())
            }
        });
        let transport = Transport::new(http, executor);
        let code = fresh_code(&transport).await;
        assert_eq!(
            poll_for_token(&transport, &code).await.err(),
            Some(GithubError::Expired)
        );
    }

    #[gpui::test]
    async fn test_a_network_error_ends_polling(cx: &mut TestAppContext) {
        let executor = cx.executor();
        let calls = Arc::new(Mutex::new(0usize));
        let counter = calls.clone();
        let http = FakeHttpClient::create(move |_| {
            let n = {
                let mut calls = counter.lock().unwrap();
                *calls += 1;
                *calls
            };
            async move {
                match n {
                    1 => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from(code_json(serde_json::json!({}))))
                        .unwrap()),
                    2 => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from(pending().1))
                        .unwrap()),
                    _ => Err(std::io::Error::other(SECRET).into()),
                }
            }
        });
        let transport = Transport::new(http, executor);
        let code = fresh_code(&transport).await;
        let err = poll_for_token(&transport, &code).await.unwrap_err();
        assert_eq!(err, GithubError::Network);
        assert!(!format!("{err} {err:?}").contains(SECRET));
        cx.executor().advance_clock(Duration::from_secs(120));
        cx.run_until_parked();
        assert_eq!(*calls.lock().unwrap(), 3);
    }

    #[gpui::test]
    async fn test_dropping_the_task_stops_polling(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |i, _| {
            if i == 0 {
                (200, code_json(serde_json::json!({})))
            } else {
                pending()
            }
        });
        let code = fresh_code(&transport).await;
        let t = transport.clone();
        let task = cx
            .executor()
            .spawn(async move { poll_for_token(&t, &code).await });
        cx.executor().advance_clock(Duration::from_secs(5));
        cx.run_until_parked();
        assert_eq!(count(&log), 2);
        drop(task);
        cx.executor().advance_clock(Duration::from_secs(300));
        cx.run_until_parked();
        assert_eq!(count(&log), 2);
    }

    #[gpui::test]
    async fn test_the_rate_gate_is_shared_with_the_device_flow(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |i, _| match i {
            0 => (200, code_json(serde_json::json!({}))),
            1 => (429, String::new()),
            _ => (200, code_json(serde_json::json!({}))),
        });
        let code = fresh_code(&transport).await;
        // Default wait is 60 s, so the poll at 5 s hits the 429 and the flow stops.
        assert!(matches!(
            poll_for_token(&transport, &code).await,
            Err(GithubError::RateLimited { .. })
        ));
        assert!(matches!(
            request_code(&transport).await,
            Err(GithubError::RateLimited { .. })
        ));
        assert_eq!(count(&log), 2);
    }

    #[gpui::test]
    async fn test_a_redirect_is_refused_and_not_followed(cx: &mut TestAppContext) {
        let (transport, log) = rig(cx, |_, _| (302, String::new()));
        assert_eq!(
            request_code(&transport).await.err(),
            Some(GithubError::Redirect)
        );
        assert_eq!(count(&log), 1);
    }
}
