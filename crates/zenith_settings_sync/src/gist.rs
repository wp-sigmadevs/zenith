//! The gist calls of settings sync (plan UI-56 56.4 step C; threats T4, T7).
//!
//! The only write path is [`GithubClient::update_gist`], and it consumes a [`CheckedGist`], which
//! only [`GithubClient::fetch_gist`], [`GithubClient::adopt_gist`], [`GithubClient::create_gist`]
//! and `update_gist` itself can build, each after the T4 checks. Nothing here deletes a gist, follows a link out of a response, or creates one by
//! itself: a 404 is returned as `NotFound` and the caller decides. Responses are parsed into
//! structs with only the fields used, and a mismatch is reported by a static error, never by
//! echoing what GitHub sent.

use std::collections::HashMap;

use http_client::Method;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::json;

use crate::{
    Envelope, SyncError,
    github::{
        API, GIST_DESCRIPTION, GIST_FILE, GISTS_PER_PAGE, GithubClient, GithubError,
        MAX_LIST_PAGES, Mismatch, gist_url,
    },
    parse_envelope,
};

/// A gist that passed every T4 check for the signed-in login. Not `Clone`, and the fields are
/// private to this module, so a PATCH always follows a check.
#[derive(Debug)]
pub struct CheckedGist {
    id: String,
    login: String,
    envelope: Envelope,
}

impl CheckedGist {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn envelope(&self) -> &Envelope {
        &self.envelope
    }
}

/// One candidate for the choose dialog. `updated_at` is shown as text, so anything but a plain
/// timestamp becomes empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GistSummary {
    pub id: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    NeedsCreate,
    One(String),
    /// Two or more; the user picks.
    Choose(Vec<GistSummary>),
}

#[derive(Deserialize)]
struct Owner {
    login: String,
}

#[derive(Deserialize)]
struct ListEntry {
    id: String,
    description: Option<String>,
    owner: Option<Owner>,
    files: HashMap<String, IgnoredAny>,
    updated_at: Option<String>,
}

#[derive(Deserialize)]
struct GistDoc {
    id: String,
    owner: Option<Owner>,
    /// Present and non-null for a fork; only its presence matters.
    fork_of: Option<IgnoredAny>,
    public: bool,
    #[serde(default)]
    truncated: bool,
    files: HashMap<String, GistFile>,
}

#[derive(Deserialize)]
struct GistFile {
    content: Option<String>,
    #[serde(default)]
    truncated: bool,
    encoding: Option<String>,
}

fn plain_timestamp(text: Option<String>) -> String {
    text.filter(|t| {
        (1..=40).contains(&t.len())
            && t.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z' | b'+' | b'.'))
    })
    .unwrap_or_default()
}

/// The envelope as the text that goes into the gist, after the same checks a reader applies.
fn envelope_json(envelope: &Envelope) -> Result<String, GithubError> {
    let bytes = envelope.to_bytes()?;
    parse_envelope(&bytes)?;
    String::from_utf8(bytes).map_err(|_| GithubError::Malformed)
}

impl GithubClient {
    /// Lists the user's gists (100 per page, at most 10 pages) and keeps those with our
    /// description and file. Only the user's own gists count.
    pub async fn find_gists(&self) -> Result<Found, GithubError> {
        let mut found = Vec::new();
        for page in 1..=MAX_LIST_PAGES {
            let url = format!("{API}/gists?per_page={GISTS_PER_PAGE}&page={page}");
            let body = self
                .transport
                .send(Method::GET, &url, Some(&self.token), None)
                .await?;
            let entries = self
                .transport
                .executor()
                .spawn(async move { serde_json::from_slice::<Vec<ListEntry>>(&body) })
                .await
                .map_err(|_| GithubError::Malformed)?;
            let full = entries.len() >= GISTS_PER_PAGE as usize;
            for entry in entries {
                let ours = entry.description.as_deref() == Some(GIST_DESCRIPTION)
                    && entry.files.contains_key(GIST_FILE)
                    && entry.owner.is_some_and(|o| o.login == self.login);
                if ours {
                    gist_url(&entry.id)?;
                    found.push(GistSummary {
                        id: entry.id,
                        updated_at: plain_timestamp(entry.updated_at),
                    });
                }
            }
            if !full {
                break;
            }
        }
        let mut found = found.into_iter();
        Ok(match (found.next(), found.next()) {
            (None, _) => Found::NeedsCreate,
            (Some(one), None) => Found::One(one.id),
            (Some(a), Some(b)) => Found::Choose([a, b].into_iter().chain(found).collect()),
        })
    }

    /// The normal path: `GET /gists/{id}` and the T4 checks against the stored sync id.
    pub async fn fetch_gist(&self, id: &str, sync_id: &str) -> Result<CheckedGist, GithubError> {
        self.fetch(id, Some(sync_id)).await
    }

    /// Join only: the same checks with no stored sync id, so any envelope of ours is accepted.
    /// Call it when the user picked a gist to join, never for a gist already linked.
    pub async fn adopt_gist(&self, id: &str) -> Result<CheckedGist, GithubError> {
        self.fetch(id, None).await
    }

    /// The T4 checks, in order: owner, not a fork, exactly our one file, not truncated, secret,
    /// utf-8, a valid envelope, and the sync id when one is known.
    async fn fetch(
        &self,
        id: &str,
        expected_sync_id: Option<&str>,
    ) -> Result<CheckedGist, GithubError> {
        let url = gist_url(id)?;
        let body = self
            .transport
            .send(Method::GET, &url, Some(&self.token), None)
            .await?;
        self.checked(body, Some(id), expected_sync_id).await
    }

    /// `POST /gists`: a secret gist with the one file. Call it only after the user confirmed
    /// that no gist was found. The answer goes through the same checks as a fetch.
    pub async fn create_gist(&self, envelope: &Envelope) -> Result<CheckedGist, GithubError> {
        // The envelope is up to a few MiB: the JSON is built on the background executor.
        let owned = envelope.clone();
        let request = self
            .transport
            .executor()
            .spawn(async move { create_request(&owned) })
            .await?;
        let body = self
            .transport
            .send(
                Method::POST,
                &format!("{API}/gists"),
                Some(&self.token),
                Some(request),
            )
            .await?;
        self.checked(body, None, Some(&envelope.sync_id)).await
    }

    /// `PATCH` of the one file. The gists API has no compare-and-swap, so one check authorises
    /// exactly one write: the gist is consumed, a fresh `GET` repeats every T4 check right before
    /// the `PATCH` (refused with `RemoteChanged` if the remote envelope is no longer the one the
    /// caller read), and the result is a new [`CheckedGist`] for the next write. Refused, with no
    /// request, unless the gist was checked for this login and the envelope has its sync id.
    pub async fn update_gist(
        &self,
        gist: CheckedGist,
        envelope: &Envelope,
    ) -> Result<CheckedGist, GithubError> {
        if gist.login != self.login {
            return Err(GithubError::NotOurGist(Mismatch::Owner));
        }
        if gist.envelope.sync_id != envelope.sync_id {
            return Err(GithubError::NotOurGist(Mismatch::SyncId));
        }
        let url = gist_url(&gist.id)?;
        // Built on the background executor before any request, so an invalid envelope sends
        // nothing (not even the fresh GET). It goes into the task and comes back for the returned
        // gist, so it is copied once.
        let owned = envelope.clone();
        let (request, envelope) = self
            .transport
            .executor()
            .spawn(async move {
                let request = patch_request(&owned);
                (request, owned)
            })
            .await;
        let request = request?;
        let fresh = self
            .transport
            .send(Method::GET, &url, Some(&self.token), None)
            .await?;
        let fresh = self
            .checked(fresh, Some(&gist.id), Some(&gist.envelope.sync_id))
            .await?;
        // Another machine wrote since the base the caller merged from: nothing is overwritten.
        if fresh.envelope != gist.envelope {
            return Err(GithubError::RemoteChanged);
        }
        self.transport
            .send(Method::PATCH, &url, Some(&self.token), Some(request))
            .await
            // A 2xx answer too big to read is a lost answer: the write went through, so it is
            // unclear (and confirmed by a GET), not a failure that proves nothing landed.
            .map_err(|error| match error {
                GithubError::TooLarge => GithubError::Network,
                other => other,
            })?;
        Ok(CheckedGist { envelope, ..gist })
    }

    /// Parses a gist body (up to 2 MiB) on the background executor, so the main thread never
    /// does; the checks themselves are [`check`].
    async fn checked(
        &self,
        body: Vec<u8>,
        requested_id: Option<&str>,
        expected_sync_id: Option<&str>,
    ) -> Result<CheckedGist, GithubError> {
        let login = self.login.clone();
        let requested_id = requested_id.map(str::to_owned);
        let expected_sync_id = expected_sync_id.map(str::to_owned);
        self.transport
            .executor()
            .spawn(async move {
                check(
                    &login,
                    &body,
                    requested_id.as_deref(),
                    expected_sync_id.as_deref(),
                )
            })
            .await
    }
}

/// The `POST /gists` body for a new gist holding `envelope`.
fn create_request(envelope: &Envelope) -> Result<Vec<u8>, GithubError> {
    let content = envelope_json(envelope)?;
    let request = json!({
        "description": GIST_DESCRIPTION,
        "public": false,
        "files": { GIST_FILE: { "content": content } },
    });
    serde_json::to_vec(&request).map_err(|_| GithubError::Malformed)
}

/// The `PATCH` body that replaces the one file with `envelope`.
fn patch_request(envelope: &Envelope) -> Result<Vec<u8>, GithubError> {
    let content = envelope_json(envelope)?;
    let request = json!({ "files": { GIST_FILE: { "content": content } } });
    serde_json::to_vec(&request).map_err(|_| GithubError::Malformed)
}

/// The T4 checks on one gist body for `login`.
fn check(
    login: &str,
    body: &[u8],
    requested_id: Option<&str>,
    expected_sync_id: Option<&str>,
) -> Result<CheckedGist, GithubError> {
    let doc: GistDoc = serde_json::from_slice(body).map_err(|_| GithubError::Malformed)?;
    gist_url(&doc.id)?;
    if requested_id.is_some_and(|id| id != doc.id) {
        return Err(GithubError::Malformed);
    }
    if doc.owner.is_none_or(|o| o.login != login) {
        return Err(GithubError::NotOurGist(Mismatch::Owner));
    }
    if doc.fork_of.is_some() {
        return Err(GithubError::NotOurGist(Mismatch::Fork));
    }
    let mut files = doc.files.into_iter();
    let (Some((name, file)), None) = (files.next(), files.next()) else {
        return Err(GithubError::NotOurGist(Mismatch::Files));
    };
    if name != GIST_FILE {
        return Err(GithubError::NotOurGist(Mismatch::Files));
    }
    if doc.truncated || file.truncated {
        return Err(GithubError::Truncated);
    }
    if doc.public {
        return Err(GithubError::NotOurGist(Mismatch::Public));
    }
    if !matches!(file.encoding.as_deref(), None | Some("utf-8")) {
        return Err(GithubError::NotOurGist(Mismatch::Encoding));
    }
    let content = file.content.ok_or(GithubError::Malformed)?;
    let envelope = parse_envelope(content.as_bytes()).map_err(|err| match err {
        SyncError::BadMagic => GithubError::NotOurGist(Mismatch::Magic),
        err => GithubError::Envelope(err),
    })?;
    if expected_sync_id.is_some_and(|id| id != envelope.sync_id) {
        return Err(GithubError::NotOurGist(Mismatch::SyncId));
    }
    Ok(CheckedGist {
        id: doc.id,
        login: login.to_owned(),
        envelope,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    use gpui::TestAppContext;
    use http_client::{AsyncBody, FakeHttpClient, Inner, Request, Response};
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        CIPHER, FORMAT, KDF_ALG, MAGIC, MIN_ITERATIONS,
        github::{GithubToken, Transport},
    };

    const SYNC_ID: &str = "123e4567-e89b-42d3-a456-426614174000";
    const OTHER_SYNC_ID: &str = "123e4567-e89b-42d3-a456-426614174001";
    const SECRET: &str = "gho_SECRET";

    /// (method, uri, body) of each request, in order.
    type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

    fn envelope(sync_id: &str) -> Envelope {
        Envelope {
            magic: MAGIC.to_owned(),
            format: FORMAT,
            kdf: crate::Kdf {
                alg: KDF_ALG.to_owned(),
                iterations: MIN_ITERATIONS,
                salt: B64.encode([7u8; 16]),
            },
            cipher: CIPHER.to_owned(),
            sync_id: sync_id.to_owned(),
            generation: 3,
            nonce: B64.encode([9u8; 12]),
            ciphertext: B64.encode([5u8; 32]),
        }
    }

    fn reply(status: u16, body: impl Into<String>) -> Response<AsyncBody> {
        Response::builder()
            .status(status)
            .body(AsyncBody::from(body.into()))
            .unwrap()
    }

    fn good_doc(id: &str, sync_id: &str) -> Value {
        json!({
            "id": id,
            "owner": { "login": "me" },
            "public": false,
            "truncated": false,
            "files": { GIST_FILE: {
                "filename": GIST_FILE,
                "content": envelope_json(&envelope(sync_id)).unwrap(),
                "truncated": false,
                "encoding": "utf-8",
            } },
        })
    }

    fn entry(id: &str, description: &str, owner: &str, file: &str) -> Value {
        json!({
            "id": id,
            "description": description,
            "owner": { "login": owner },
            "files": { file: {} },
            "updated_at": "2026-12-07T10:00:00Z",
        })
    }

    fn ours(id: &str) -> Value {
        entry(id, GIST_DESCRIPTION, "me", GIST_FILE)
    }

    fn client(
        cx: &TestAppContext,
        answer: impl Fn(&str, &str) -> Response<AsyncBody> + Send + Sync + 'static,
    ) -> (GithubClient, Seen) {
        client_seeing_bodies(cx, move |method, uri, _| answer(method, uri))
    }

    /// Like [`client`], and the answer also sees the request body.
    fn client_seeing_bodies(
        cx: &TestAppContext,
        answer: impl Fn(&str, &str, &str) -> Response<AsyncBody> + Send + Sync + 'static,
    ) -> (GithubClient, Seen) {
        let seen = Seen::default();
        let log = seen.clone();
        let http = FakeHttpClient::create(move |req: Request<AsyncBody>| {
            let body = match &req.body().0 {
                Inner::Bytes(cursor) => String::from_utf8_lossy(cursor.get_ref()).into_owned(),
                _ => String::new(),
            };
            let (method, uri) = (req.method().to_string(), req.uri().to_string());
            let response = answer(&method, &uri, &body);
            if let Ok(mut log) = log.lock() {
                log.push((method, uri, body));
            }
            async move { Ok(response) }
        });
        let client = GithubClient {
            transport: Arc::new(Transport::new(http, cx.executor())),
            token: GithubToken::parse(SECRET).unwrap(),
            login: "me".to_owned(),
            user_id: 1,
        };
        (client, seen)
    }

    fn requests(seen: &Seen) -> Vec<(String, String, String)> {
        seen.lock().unwrap().clone()
    }

    /// A client whose every answer is `doc`.
    fn serving(cx: &TestAppContext, doc: Value) -> (GithubClient, Seen) {
        client(cx, move |_, _| reply(200, doc.to_string()))
    }

    // C1
    #[gpui::test]
    async fn test_find_walks_pages_and_returns_the_single_match(cx: &mut TestAppContext) {
        let full: Vec<Value> = (0..100)
            .map(|i| entry(&format!("x{i}"), "something else", "me", "a.txt"))
            .collect();
        let page_two = vec![ours("abc123")];
        let (client, seen) = client(cx, move |_, uri| {
            if uri.ends_with("page=1") {
                reply(200, json!(full).to_string())
            } else {
                reply(200, json!(page_two).to_string())
            }
        });
        assert_eq!(
            client.find_gists().await,
            Ok(Found::One("abc123".to_owned()))
        );
        let uris: Vec<_> = requests(&seen).into_iter().map(|r| r.1).collect();
        assert_eq!(
            uris,
            [
                "https://api.github.com/gists?per_page=100&page=1",
                "https://api.github.com/gists?per_page=100&page=2",
            ]
        );
    }

    // C2
    #[gpui::test]
    async fn test_find_skips_lookalikes(cx: &mut TestAppContext) {
        let list = json!([
            entry("a1", "other description", "me", GIST_FILE),
            entry("a2", GIST_DESCRIPTION, "me", "other.json"),
            entry("a3", GIST_DESCRIPTION, "someone-else", GIST_FILE),
            { "id": "a4", "description": GIST_DESCRIPTION, "files": { GIST_FILE: {} } },
            { "id": "a5", "description": null, "owner": {"login": "me"}, "files": { GIST_FILE: {} } },
        ]);
        let (client, seen) = client(cx, move |_, _| reply(200, list.to_string()));
        assert_eq!(client.find_gists().await, Ok(Found::NeedsCreate));
        assert_eq!(requests(&seen).len(), 1);
    }

    // C3
    #[gpui::test]
    async fn test_find_offers_a_choice_for_two_matches(cx: &mut TestAppContext) {
        let list = json!([ours("one"), entry("skip", "x", "me", "y"), ours("two")]);
        let (client, _) = client(cx, move |_, _| reply(200, list.to_string()));
        let summary = |id: &str| GistSummary {
            id: id.to_owned(),
            updated_at: "2026-12-07T10:00:00Z".to_owned(),
        };
        assert_eq!(
            client.find_gists().await,
            Ok(Found::Choose(vec![summary("one"), summary("two")]))
        );
    }

    // C3b
    #[test]
    fn test_updated_at_is_plain_text_or_empty() {
        assert_eq!(
            plain_timestamp(Some("2026-12-07T10:00:00Z".to_owned())),
            "2026-12-07T10:00:00Z"
        );
        for bad in ["<b>hi</b>", "gho_SECRET", "", &"1".repeat(41)] {
            assert_eq!(plain_timestamp(Some(bad.to_owned())), "", "{bad:?}");
        }
        assert_eq!(plain_timestamp(None), "");
    }

    // C4
    #[gpui::test]
    async fn test_find_stops_after_ten_pages(cx: &mut TestAppContext) {
        let full = json!(
            (0..100)
                .map(|i| entry(&format!("x{i}"), "nope", "me", "a"))
                .collect::<Vec<_>>()
        )
        .to_string();
        let (client, seen) = client(cx, move |_, _| reply(200, full.clone()));
        assert_eq!(client.find_gists().await, Ok(Found::NeedsCreate));
        let uris: Vec<_> = requests(&seen).into_iter().map(|r| r.1).collect();
        assert_eq!(uris.len(), 10);
        assert!(uris.last().is_some_and(|u| u.ends_with("page=10")));
    }

    // C5
    #[gpui::test]
    async fn test_find_rejects_unexpected_shapes(cx: &mut TestAppContext) {
        let secret_in_body = format!(r#"{{"message":"{SECRET}"}}"#);
        let bad_id = json!([entry("../etc", GIST_DESCRIPTION, "me", GIST_FILE)]).to_string();
        let no_id = json!([{ "description": GIST_DESCRIPTION, "files": {} }]).to_string();
        for body in [secret_in_body, bad_id, no_id, "not json".to_owned()] {
            let (client, _) = client(cx, move |_, _| reply(200, body.clone()));
            let err = client.find_gists().await.unwrap_err();
            assert_eq!(err, GithubError::Malformed);
            assert!(!format!("{err} {err:?}").contains(SECRET));
        }
    }

    // C6
    #[gpui::test]
    async fn test_fetch_returns_a_checked_gist(cx: &mut TestAppContext) {
        let (client, seen) = serving(cx, good_doc("abc123", SYNC_ID));
        let gist = client.fetch_gist("abc123", SYNC_ID).await.unwrap();
        assert_eq!(gist.id(), "abc123");
        assert_eq!(gist.envelope(), &envelope(SYNC_ID));
        // No stored sync id yet: any valid envelope is accepted.
        assert!(client.adopt_gist("abc123").await.is_ok());
        let first = requests(&seen).remove(0);
        assert_eq!(first.0, "GET");
        assert_eq!(first.1, "https://api.github.com/gists/abc123");
    }

    // C7
    #[gpui::test]
    async fn test_fetch_refuses_another_owner_or_other_files(cx: &mut TestAppContext) {
        let mut other_owner = good_doc("abc123", SYNC_ID);
        other_owner["owner"]["login"] = json!("mallory");
        let mut no_owner = good_doc("abc123", SYNC_ID);
        no_owner.as_object_mut().unwrap().remove("owner");
        let mut two_files = good_doc("abc123", SYNC_ID);
        two_files["files"]["notes.txt"] = json!({ "content": "x" });
        let mut renamed = good_doc("abc123", SYNC_ID);
        renamed["files"] = json!({ "other.json": { "content": "x" } });
        let mut none = good_doc("abc123", SYNC_ID);
        none["files"] = json!({});
        for (doc, expected) in [
            (other_owner, Mismatch::Owner),
            (no_owner, Mismatch::Owner),
            (two_files, Mismatch::Files),
            (renamed, Mismatch::Files),
            (none, Mismatch::Files),
        ] {
            let (client, _) = serving(cx, doc.clone());
            assert_eq!(
                client.adopt_gist("abc123").await.unwrap_err(),
                GithubError::NotOurGist(expected),
                "{doc}"
            );
        }
    }

    // C8
    #[gpui::test]
    async fn test_fetch_refuses_truncated_public_and_encoded(cx: &mut TestAppContext) {
        let mut top = good_doc("abc123", SYNC_ID);
        top["truncated"] = json!(true);
        let mut file = good_doc("abc123", SYNC_ID);
        file["files"][GIST_FILE]["truncated"] = json!(true);
        let mut public = good_doc("abc123", SYNC_ID);
        public["public"] = json!(true);
        let mut base64 = good_doc("abc123", SYNC_ID);
        base64["files"][GIST_FILE]["encoding"] = json!("base64");
        let mut no_encoding = good_doc("abc123", SYNC_ID);
        no_encoding["files"][GIST_FILE]
            .as_object_mut()
            .unwrap()
            .remove("encoding");
        let mut no_public = good_doc("abc123", SYNC_ID);
        no_public.as_object_mut().unwrap().remove("public");
        for (doc, expected) in [
            (top, Err(GithubError::Truncated)),
            (file, Err(GithubError::Truncated)),
            (public, Err(GithubError::NotOurGist(Mismatch::Public))),
            (base64, Err(GithubError::NotOurGist(Mismatch::Encoding))),
            (no_encoding, Ok(())),
            (no_public, Err(GithubError::Malformed)),
        ] {
            let (client, _) = serving(cx, doc.clone());
            let result = client.adopt_gist("abc123").await.map(|_| ());
            assert_eq!(result, expected, "{doc}");
        }
    }

    // C9
    #[gpui::test]
    async fn test_fetch_checks_the_envelope_and_sync_id(cx: &mut TestAppContext) {
        let mut bad_magic = good_doc("abc123", SYNC_ID);
        let mut changed = envelope(SYNC_ID);
        changed.magic = "not-ours".to_owned();
        bad_magic["files"][GIST_FILE]["content"] = json!(serde_json::to_string(&changed).unwrap());
        let mut garbage = good_doc("abc123", SYNC_ID);
        garbage["files"][GIST_FILE]["content"] = json!(format!("{SECRET} not json"));
        let mut no_content = good_doc("abc123", SYNC_ID);
        no_content["files"][GIST_FILE]
            .as_object_mut()
            .unwrap()
            .remove("content");

        let (client, _) = serving(cx, bad_magic);
        assert_eq!(
            client.adopt_gist("abc123").await.unwrap_err(),
            GithubError::NotOurGist(Mismatch::Magic)
        );
        let (client, _) = serving(cx, garbage);
        let err = client.adopt_gist("abc123").await.unwrap_err();
        assert!(matches!(
            err,
            GithubError::Envelope(SyncError::Malformed { .. })
        ));
        assert!(!format!("{err} {err:?}").contains(SECRET));
        let (client, _) = serving(cx, no_content);
        assert_eq!(
            client.adopt_gist("abc123").await.unwrap_err(),
            GithubError::Malformed
        );
        let (client, _) = serving(cx, good_doc("abc123", SYNC_ID));
        assert_eq!(
            client
                .fetch_gist("abc123", OTHER_SYNC_ID)
                .await
                .unwrap_err(),
            GithubError::NotOurGist(Mismatch::SyncId)
        );
    }

    // C10
    #[gpui::test]
    async fn test_fetch_checks_run_in_the_documented_order(cx: &mut TestAppContext) {
        // Wrong owner, two files, truncated, public, base64, wrong sync id: the owner wins.
        let mut doc = good_doc("abc123", SYNC_ID);
        doc["owner"]["login"] = json!("mallory");
        doc["files"]["extra"] = json!({ "content": "x" });
        doc["truncated"] = json!(true);
        doc["public"] = json!(true);
        let (client, _) = serving(cx, doc.clone());
        let fetch = |client: GithubClient| async move {
            client.fetch_gist("abc123", OTHER_SYNC_ID).await.map(|_| ())
        };
        assert_eq!(
            fetch(client).await,
            Err(GithubError::NotOurGist(Mismatch::Owner))
        );
        doc["owner"]["login"] = json!("me");
        // A fork that also has a second file is a fork first: owner, then fork, then files.
        doc["fork_of"] = json!({ "id": "other" });
        let (client, _) = serving(cx, doc.clone());
        assert_eq!(
            fetch(client).await,
            Err(GithubError::NotOurGist(Mismatch::Fork))
        );
        doc.as_object_mut().unwrap().remove("fork_of");
        let (client, _) = serving(cx, doc.clone());
        assert_eq!(
            fetch(client).await,
            Err(GithubError::NotOurGist(Mismatch::Files))
        );
        doc["files"].as_object_mut().unwrap().remove("extra");
        let (client, _) = serving(cx, doc.clone());
        assert_eq!(fetch(client).await, Err(GithubError::Truncated));
        doc["truncated"] = json!(false);
        let (client, _) = serving(cx, doc.clone());
        assert_eq!(
            fetch(client).await,
            Err(GithubError::NotOurGist(Mismatch::Public))
        );
        doc["public"] = json!(false);
        let (client, _) = serving(cx, doc);
        assert_eq!(
            fetch(client).await,
            Err(GithubError::NotOurGist(Mismatch::SyncId))
        );
    }

    // C11
    #[gpui::test]
    async fn test_fetch_404_and_401_never_create_or_write(cx: &mut TestAppContext) {
        for (status, expected) in [
            (404, GithubError::NotFound),
            (401, GithubError::Unauthorized),
        ] {
            let (client, seen) = client(cx, move |_, _| reply(status, SECRET));
            let err = client.fetch_gist("abc123", SYNC_ID).await.unwrap_err();
            assert_eq!(err, expected);
            assert!(!format!("{err} {err:?}").contains(SECRET));
            let methods: Vec<_> = requests(&seen).into_iter().map(|r| r.0).collect();
            assert_eq!(methods, ["GET"]);
        }
    }

    // C12
    #[gpui::test]
    async fn test_fetch_validates_the_id_before_any_request(cx: &mut TestAppContext) {
        let (client, seen) = serving(cx, good_doc("abc123", SYNC_ID));
        let long = "a".repeat(65);
        for bad in ["", "a/b", "..", "a?x=1", "a b", long.as_str()] {
            assert_eq!(
                client.adopt_gist(bad).await.unwrap_err(),
                GithubError::Malformed,
                "{bad:?}"
            );
        }
        assert!(requests(&seen).is_empty());
        // A gist answering with another id than asked for is not what we asked about.
        assert_eq!(
            client.adopt_gist("zzz999").await.unwrap_err(),
            GithubError::Malformed
        );
    }

    // C13
    #[gpui::test]
    async fn test_fetch_does_not_follow_a_redirect(cx: &mut TestAppContext) {
        let (client, seen) = client(cx, |_, _| {
            Response::builder()
                .status(302)
                .header("location", "https://evil.example/gists/abc123")
                .body(AsyncBody::empty())
                .unwrap()
        });
        assert_eq!(
            client.adopt_gist("abc123").await.unwrap_err(),
            GithubError::Redirect
        );
        assert_eq!(requests(&seen).len(), 1);
    }

    // C14
    #[gpui::test]
    async fn test_create_posts_a_secret_gist_with_one_file(cx: &mut TestAppContext) {
        let (client, seen) = client(cx, |_, _| {
            reply(201, good_doc("new789", SYNC_ID).to_string())
        });
        let sent = envelope(SYNC_ID);
        let gist = client.create_gist(&sent).await.unwrap();
        assert_eq!(gist.id(), "new789");
        let mut requests = requests(&seen);
        assert_eq!(requests.len(), 1);
        let (method, uri, body) = requests.remove(0);
        assert_eq!(
            (method.as_str(), uri.as_str()),
            ("POST", "https://api.github.com/gists")
        );
        let content = envelope_json(&sent).unwrap();
        let expected = json!({
            "description": "Zenith settings sync (encrypted). Do not edit.",
            "public": false,
            "files": { "zenith-settings-sync.json": { "content": content } },
        });
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), expected);
    }

    // C15
    #[gpui::test]
    async fn test_create_checks_the_answer_like_a_fetch(cx: &mut TestAppContext) {
        let mut public = good_doc("new789", SYNC_ID);
        public["public"] = json!(true);
        let mut foreign = good_doc("new789", SYNC_ID);
        foreign["owner"]["login"] = json!("mallory");
        let other_sync = good_doc("new789", OTHER_SYNC_ID);
        for (doc, expected) in [
            (public, Mismatch::Public),
            (foreign, Mismatch::Owner),
            (other_sync, Mismatch::SyncId),
        ] {
            let (client, _) = serving(cx, doc);
            assert_eq!(
                client.create_gist(&envelope(SYNC_ID)).await.unwrap_err(),
                GithubError::NotOurGist(expected)
            );
        }
    }

    // C16
    #[gpui::test]
    async fn test_update_patches_exactly_the_one_file(cx: &mut TestAppContext) {
        let (client, seen) = client(cx, |method, _| {
            if method == "GET" {
                reply(200, good_doc("abc123", SYNC_ID).to_string())
            } else {
                reply(200, "{}")
            }
        });
        let gist = client.fetch_gist("abc123", SYNC_ID).await.unwrap();
        let mut next = envelope(SYNC_ID);
        next.generation = 4;
        client.update_gist(gist, &next).await.unwrap();
        // The fetch, then the fresh check inside the update, then the write.
        let (method, uri, body) = requests(&seen).remove(2);
        assert_eq!(
            (method.as_str(), uri.as_str()),
            ("PATCH", "https://api.github.com/gists/abc123")
        );
        let content = serde_json::to_string(&envelope_json(&next).unwrap()).unwrap();
        assert_eq!(
            body,
            format!(r#"{{"files":{{"zenith-settings-sync.json":{{"content":{content}}}}}}}"#)
        );
    }

    // C17
    #[gpui::test]
    async fn test_update_refuses_a_foreign_sync_id_or_login(cx: &mut TestAppContext) {
        let (client, seen) = serving(cx, good_doc("abc123", SYNC_ID));
        let gist = client.adopt_gist("abc123").await.unwrap();
        assert_eq!(
            client
                .update_gist(gist, &envelope(OTHER_SYNC_ID))
                .await
                .unwrap_err(),
            GithubError::NotOurGist(Mismatch::SyncId)
        );
        // A gist checked for another login (another client) cannot be written by this one.
        let mut doc = good_doc("abc123", SYNC_ID);
        doc["owner"]["login"] = json!("someone");
        let (other_serving, _) = serving(cx, doc);
        let foreign = GithubClient {
            login: "someone".to_owned(),
            ..other_serving
        }
        .adopt_gist("abc123")
        .await
        .unwrap();
        assert_eq!(
            client
                .update_gist(foreign, &envelope(SYNC_ID))
                .await
                .unwrap_err(),
            GithubError::NotOurGist(Mismatch::Owner)
        );
        assert_eq!(requests(&seen).len(), 1, "only the fetch was sent");
    }

    // C18
    #[gpui::test]
    async fn test_update_errors_are_static_and_invalid_envelopes_are_not_sent(
        cx: &mut TestAppContext,
    ) {
        let (client, seen) = client(cx, |method, _| match method {
            "GET" => reply(200, good_doc("abc123", SYNC_ID).to_string()),
            _ => reply(404, SECRET),
        });
        let gist = client.adopt_gist("abc123").await.unwrap();
        let err = client
            .update_gist(gist, &envelope(SYNC_ID))
            .await
            .unwrap_err();
        assert_eq!(err, GithubError::NotFound);
        assert!(!format!("{err} {err:?}").contains(SECRET));
        let mut broken = envelope(SYNC_ID);
        broken.magic = "nope".to_owned();
        // The update consumed the gist, so check again for the second call.
        let gist = client.adopt_gist("abc123").await.unwrap();
        assert_eq!(
            client.update_gist(gist, &broken).await.unwrap_err(),
            GithubError::Envelope(SyncError::BadMagic)
        );
        let methods: Vec<_> = requests(&seen).into_iter().map(|r| r.0).collect();
        assert_eq!(
            methods,
            ["GET", "GET", "PATCH", "GET"],
            "the broken envelope sent nothing"
        );
    }

    /// Answers GET with `first` once, then with `later`; anything else with 200 `{}`.
    fn changing(cx: &TestAppContext, first: Value, later: Value) -> (GithubClient, Seen) {
        let gets = std::sync::atomic::AtomicUsize::new(0);
        client(cx, move |method, _| match method {
            "GET" if gets.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 => {
                reply(200, first.to_string())
            }
            "GET" => reply(200, later.to_string()),
            _ => reply(200, "{}"),
        })
    }

    fn methods(seen: &Seen) -> Vec<String> {
        requests(seen).into_iter().map(|r| r.0).collect()
    }

    // C20
    #[gpui::test]
    async fn test_each_update_rechecks_the_gist_right_before_its_patch(cx: &mut TestAppContext) {
        // A GET answers with whatever the last PATCH wrote, as GitHub would.
        let written = Mutex::new(None::<String>);
        let (client, seen) = client_seeing_bodies(cx, move |method, _, body| {
            let Ok(mut written) = written.lock() else {
                return reply(500, "");
            };
            if method == "PATCH" {
                let sent: Value = serde_json::from_str(body).unwrap();
                *written = sent["files"][GIST_FILE]["content"]
                    .as_str()
                    .map(str::to_owned);
                return reply(200, "{}");
            }
            let mut doc = good_doc("abc123", SYNC_ID);
            if let Some(content) = written.as_ref() {
                doc["files"][GIST_FILE]["content"] = json!(content);
            }
            reply(200, doc.to_string())
        });
        let gist = client.fetch_gist("abc123", SYNC_ID).await.unwrap();
        let mut one = envelope(SYNC_ID);
        one.generation = 4;
        let gist = client.update_gist(gist, &one).await.unwrap();
        assert_eq!(gist.envelope(), &one);
        let mut two = envelope(SYNC_ID);
        two.generation = 5;
        let gist = client.update_gist(gist, &two).await.unwrap();
        assert_eq!(gist.envelope(), &two);
        assert_eq!(
            methods(&seen),
            ["GET", "GET", "PATCH", "GET", "PATCH"],
            "one check authorises exactly one write"
        );
    }

    // C21
    #[gpui::test]
    async fn test_update_sends_no_patch_when_the_fresh_check_fails(cx: &mut TestAppContext) {
        let mut second_file = good_doc("abc123", SYNC_ID);
        second_file["files"]["notes.txt"] = json!({ "content": "x" });
        let mut public = good_doc("abc123", SYNC_ID);
        public["public"] = json!(true);
        let other_sync = good_doc("abc123", OTHER_SYNC_ID);
        let mut owner = good_doc("abc123", SYNC_ID);
        owner["owner"]["login"] = json!("mallory");
        let mut truncated = good_doc("abc123", SYNC_ID);
        truncated["files"][GIST_FILE]["truncated"] = json!(true);
        let mut forked = good_doc("abc123", SYNC_ID);
        forked["fork_of"] = json!({ "id": "other" });
        for (later, expected) in [
            (second_file, GithubError::NotOurGist(Mismatch::Files)),
            (public, GithubError::NotOurGist(Mismatch::Public)),
            (other_sync, GithubError::NotOurGist(Mismatch::SyncId)),
            (owner, GithubError::NotOurGist(Mismatch::Owner)),
            (truncated, GithubError::Truncated),
            (forked, GithubError::NotOurGist(Mismatch::Fork)),
        ] {
            let (client, seen) = changing(cx, good_doc("abc123", SYNC_ID), later);
            let gist = client.fetch_gist("abc123", SYNC_ID).await.unwrap();
            assert_eq!(
                client
                    .update_gist(gist, &envelope(SYNC_ID))
                    .await
                    .unwrap_err(),
                expected
            );
            assert_eq!(methods(&seen), ["GET", "GET"], "{expected:?}");
        }
    }

    // C25
    #[gpui::test]
    async fn test_update_refuses_when_the_remote_changed_since_the_base(cx: &mut TestAppContext) {
        let base = good_doc("abc123", SYNC_ID); // generation 3
        let mut newer = envelope(SYNC_ID);
        newer.generation = 4;
        let mut later = good_doc("abc123", SYNC_ID);
        later["files"][GIST_FILE]["content"] = json!(envelope_json(&newer).unwrap());
        let (client, seen) = changing(cx, base, later);
        let gist = client.fetch_gist("abc123", SYNC_ID).await.unwrap();
        let mut next = envelope(SYNC_ID);
        next.generation = 5;
        let err = client.update_gist(gist, &next).await.unwrap_err();
        assert_eq!(err, GithubError::RemoteChanged);
        assert_eq!(
            err.to_string(),
            "The settings on GitHub changed since Zenith last read them"
        );
        assert_eq!(methods(&seen), ["GET", "GET"], "no PATCH");
    }

    // C22
    #[gpui::test]
    async fn test_a_fork_is_refused_and_a_null_fork_of_is_not(cx: &mut TestAppContext) {
        let mut forked = good_doc("abc123", SYNC_ID);
        forked["fork_of"] = json!({ "id": "other", "owner": { "login": "me" } });
        let (client, _) = serving(cx, forked);
        assert_eq!(
            client.adopt_gist("abc123").await.unwrap_err(),
            GithubError::NotOurGist(Mismatch::Fork)
        );
        let mut null = good_doc("abc123", SYNC_ID);
        null["fork_of"] = Value::Null;
        let (client, _) = serving(cx, null);
        assert!(client.adopt_gist("abc123").await.is_ok());
        // Absent (every other fixture) is accepted too.
        let (client, _) = serving(cx, good_doc("abc123", SYNC_ID));
        assert!(client.adopt_gist("abc123").await.is_ok());
    }

    // C23
    const WRITING_METHODS: [&str; 4] = ["POST", "PATCH", "PUT", "DELETE"];

    /// The source without an inline `#[cfg(test)] mod tests { .. }`. An out-of-line
    /// `#[cfg(test)] mod tests;` is not a cut: the code after it is production code.
    fn production_part(text: &str) -> &str {
        let mut from = 0;
        while let Some(found) = text[from..].find("#[cfg(test)]") {
            let at = from + found;
            let after = text[at + "#[cfg(test)]".len()..].trim_start();
            if after.starts_with("mod tests {") {
                return &text[..at];
            }
            from = at + 1;
        }
        text
    }

    /// What `name` names that it may not: gist.rs may write with POST and PATCH, device_flow.rs
    /// with POST, nothing else may name a writing method or build one from text.
    fn writing_calls(name: &str, text: &str) -> Vec<String> {
        let allowed: &[&str] = match name {
            "gist.rs" => &["POST", "PATCH"],
            "device_flow.rs" => &["POST"],
            _ => &[],
        };
        let production = production_part(text);
        let mut patterns: Vec<String> = WRITING_METHODS
            .iter()
            .filter(|m| !allowed.contains(m))
            .map(|m| format!("Method::{m}"))
            .collect();
        patterns.extend(
            [
                "Method::from_bytes(",
                "Method::from_str(",
                "Method::try_from(",
                "parse::<Method>",
            ]
            .map(str::to_owned),
        );
        patterns
            .into_iter()
            .filter(|p| production.contains(p.as_str()))
            .collect()
    }

    fn source(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }

    /// Writes go only through gist.rs (behind `CheckedGist`) and the device flow's POSTs.
    #[test]
    fn test_only_gist_and_device_flow_name_a_writing_method() {
        fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    rust_files(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let mut files = Vec::new();
        rust_files(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        assert!(files.len() > 10, "the scan found the sources");
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == "tests.rs" {
                continue; // a pure test file
            }
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                production_part(&text).len() > 200,
                "{name}: the gate must see production code"
            );
            assert_eq!(writing_calls(&name, &text), Vec::<String>::new(), "{name}");
        }
    }

    // C24
    #[test]
    fn test_the_writing_method_gate_sees_through_out_of_line_test_modules() {
        // engine.rs keeps its tests in another file, so its production code follows the
        // `#[cfg(test)] mod tests;` line and must be scanned.
        let engine = source("engine.rs");
        assert!(production_part(&engine).contains("pub fn plan_run("));
        assert_eq!(writing_calls("engine.rs", &engine), Vec::<String>::new());
        let delete = format!("http_client::Method::{}", "DELETE");
        let injected = engine.replacen(
            "mod tests;\n",
            &format!("mod tests;\nfn _w() -> http_client::Method {{ {delete} }}\n"),
            1,
        );
        assert_ne!(injected, engine);
        assert_eq!(
            writing_calls("engine.rs", &injected),
            [format!("Method::{}", "DELETE")]
        );
        // Each file's own allowance, and nothing hides behind an inline test module's name.
        let post = format!("Method::{}", "POST");
        let patch = format!("Method::{}", "PATCH");
        let put = format!("Method::{}", "PUT");
        assert!(writing_calls("device_flow.rs", &post).is_empty());
        assert_eq!(writing_calls("device_flow.rs", &patch), [patch.as_str()]);
        assert!(writing_calls("gist.rs", &format!("{post} {patch}")).is_empty());
        assert_eq!(writing_calls("gist.rs", &put), [put.as_str()]);
        assert_eq!(writing_calls("github.rs", &post), [post.as_str()]);
        for text in [
            "Method::from_bytes(b\"PATCH\")",
            "\"PATCH\".parse::<Method>()",
        ] {
            assert_eq!(writing_calls("keychain.rs", text).len(), 1, "{text}");
        }
        let inline = format!("fn f() {{}}\n#[cfg(test)]\nmod tests {{\n{post}\n}}\n");
        assert!(writing_calls("keychain.rs", &inline).is_empty());
        let after_inline_attr = format!("#[cfg(test)]\nfn helper() {{ {post} }}");
        assert_eq!(
            writing_calls("keychain.rs", &after_inline_attr),
            [post.as_str()]
        );
    }

    // C19
    #[gpui::test]
    async fn test_a_rate_limit_stops_later_gist_calls(cx: &mut TestAppContext) {
        let (client, seen) = client(cx, |_, _| {
            Response::builder()
                .status(429)
                .header("retry-after", "120")
                .body(AsyncBody::empty())
                .unwrap()
        });
        let expected = GithubError::RateLimited {
            retry_after: std::time::Duration::from_secs(120),
        };
        assert_eq!(client.find_gists().await, Err(expected.clone()));
        assert_eq!(client.adopt_gist("abc123").await.unwrap_err(), expected);
        assert_eq!(requests(&seen).len(), 1);
    }
}
