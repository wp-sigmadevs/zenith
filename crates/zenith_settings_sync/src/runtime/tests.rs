use std::time::Duration;

use gpui::{Entity, TestAppContext};

use super::*;
use crate::{
    MAX_STATE_BYTES,
    github::GithubToken,
    keychain::{
        GITHUB_ENTRY, KeychainError, SIGNED_OUT_TEXT, key_entry, load_github_token,
        save_github_token,
    },
    test_support::{
        Answer, D, K, KEY, S, STATE, SYNC_ID, T, U, World, X, configure, session, start, tooltip,
    },
};

const SIGN_IN: &str = "Settings sync needs you: sign in with GitHub";
const DAMAGED: &str = "Settings sync needs you: the sync state file is damaged";
const FINISH: &str = "Settings sync needs you: finish setting up sync";
const PASSPHRASE: &str = "Settings sync needs you: enter your sync passphrase";
const NO_ANSWER: &str = "Settings sync needs you: the Keychain did not answer";
const READY: &str = "Settings sync is on";
const SYNCING: &str = "Syncing settings…";
const SIGN_IN_AGAIN: &str = "Settings sync needs you: sign in to GitHub again";
const NETWORK: &str = "Settings sync failed: could not reach GitHub";
const UNREADABLE: &str = "Settings sync failed: could not read the sync state file";
const KEYCHAIN_FAILED: &str = "Settings sync failed: the Keychain could not complete the request";
const UNEXPECTED: &str = "Settings sync failed: GitHub answered in an unexpected way";
const OTHER: &str = "Settings sync needs you: this Mac syncs with a different GitHub account";
const LIMITED: &str = "Settings sync paused: GitHub rate limit, try again after 12:31";

fn key_entry_name() -> String {
    key_entry(SYNC_ID).unwrap()
}

#[gpui::test]
async fn off_does_nothing(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let first = start(cx, &world, false);
    cx.update(|cx| init_with(world.deps.clone(), cx));
    cx.run_until_parked();
    assert_eq!(session(cx).entity_id(), first.entity_id());
    assert_eq!(world.events(), Vec::<String>::new());
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &first), None);
}

#[gpui::test]
async fn signed_out_needs_sign_in(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T]);
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
}

#[gpui::test]
async fn startup_load_order(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SYNCING));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(world.http.count(), 1);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.login(), Some("octo-cat"));
        assert_eq!(sync.key(), Some(KEY));
        let debug = format!("{sync:?}");
        assert!(!debug.contains("gho_SECRET"), "{debug}");
    });
}

async fn damaged(cx: &mut TestAppContext, text: &str) {
    let world = World::new(cx);
    world.store_state(text);
    world.store_token();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S], "{text}");
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(DAMAGED));
    assert_eq!(
        world.fs.get(&world.state_path()),
        Some(text.as_bytes().to_vec())
    );
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());

    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, S], "{text}");
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(DAMAGED));
    assert_eq!(
        world.fs.get(&world.state_path()),
        Some(text.as_bytes().to_vec())
    );
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

#[gpui::test]
async fn damaged_state_needs_you(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    damaged(cx_a, r#"{"gist_id":"#).await;
    damaged(cx_b, r#"{"gist_id":"aa5a315d61ae9438b18d","token":"x"}"#).await;
}

async fn no_gist_link(cx: &mut TestAppContext, state: Option<&str>) {
    let world = World::new(cx);
    if let Some(state) = state {
        world.store_state(state);
    }
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U], "{state:?}");
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
}

#[gpui::test]
async fn no_gist_link_needs_setup(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    no_gist_link(cx_a, None).await;
    no_gist_link(cx_b, Some(r#"{"gist_id":"aa5a315d61ae9438b18d"}"#)).await;
}

#[gpui::test]
async fn missing_key_needs_passphrase(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_state(STATE);
    world.store_token();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(PASSPHRASE));
}

#[gpui::test]
async fn keychain_timeout_pauses(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_state(STATE);
    world.store_token();
    world.keychain.hang_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(119));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SYNCING));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    let text = tooltip(cx, &sync);
    assert_eq!(text.as_deref(), Some(NO_ANSWER));
    assert!(!text.unwrap_or_default().contains("Signed out"));
    assert_eq!(world.events(), [S, T]);
    assert_eq!(world.http.count(), 0);
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

#[gpui::test]
async fn retry_after_timeout_rereads_once(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.keychain.hang_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(121));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(NO_ANSWER));

    sync.update(cx, |sync, cx| sync.retry(cx));
    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
}

#[gpui::test]
async fn unauthorized_on_connect(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.http.queue(Answer::status(401));
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, T, D]);
    assert_eq!(world.http.count(), 1);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert_eq!(world.keychain.get(GITHUB_ENTRY), None);
    assert_eq!(
        world.keychain.get(&key_entry_name()),
        Some((SYNC_ID.to_string(), KEY.to_vec()))
    );
}

#[gpui::test]
async fn network_error_on_connect(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.http.queue(Answer::Down);
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(NETWORK));
    assert_eq!(world.events(), [S, T, U]);
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());

    cx.executor().advance_clock(Duration::from_secs(600));
    cx.run_until_parked();
    assert_eq!(world.http.count(), 1);
    assert_eq!(world.events(), [S, T, U]);
    let text = tooltip(cx, &sync).unwrap_or_default();
    assert_eq!(text, NETWORK);
    assert!(!text.contains("down") && !text.contains("gho_SECRET"));
}

#[gpui::test]
async fn rate_limit_on_connect(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.http.queue(Answer::Respond {
        status: 429,
        headers: vec![("retry-after", "120")],
        body: "",
    });
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(LIMITED));

    cx.executor().advance_clock(Duration::from_secs(60));
    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.http.count(), 1);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(LIMITED));

    cx.executor().advance_clock(Duration::from_secs(61));
    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.http.count(), 2);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
}

#[gpui::test]
async fn enable_disable_watch(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, false);
    cx.run_until_parked();
    assert_eq!(world.events(), Vec::<String>::new());

    configure(cx, Some(true), None);
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));

    configure(cx, Some(true), Some(5));
    configure(cx, Some(true), Some(10));
    assert_eq!(world.events(), [S, T, U, K]);

    configure(cx, Some(false), Some(10));
    assert_eq!(tooltip(cx, &sync), None);
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.key(), None);
        assert!(!sync.has_client());
    });
    assert_eq!(world.events(), [S, T, U, K]);
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
    assert!(world.keychain.get(&key_entry_name()).is_some());

    world.keychain.hang_next_read();
    configure(cx, Some(true), Some(10));
    assert_eq!(world.events(), [S, T, U, K, S, T]);
    configure(cx, Some(false), Some(10));
    cx.executor().advance_clock(Duration::from_secs(121));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync), None);
    assert_eq!(world.events(), [S, T, U, K, S, T]);
}

#[gpui::test]
async fn sync_id_without_gist_needs_setup(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_state(r#"{"sync_id":"0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0"}"#);
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
}

#[gpui::test]
async fn bad_token_entry_needs_sign_in(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world
        .keychain
        .put(GITHUB_ENTRY, "octo-cat", b"not a token!");
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T]);
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
    assert_eq!(
        world.keychain.get(GITHUB_ENTRY),
        Some(("octo-cat".to_string(), b"not a token!".to_vec()))
    );
}

#[gpui::test]
async fn bad_key_entry_needs_passphrase(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_state(STATE);
    world.store_token();
    world.keychain.put(&key_entry_name(), "other", &KEY);
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(PASSPHRASE));
    assert_eq!(
        world.keychain.get(&key_entry_name()),
        Some(("other".to_string(), KEY.to_vec()))
    );
}

#[gpui::test]
async fn oversized_state_needs_you(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world
        .fs
        .put(&world.state_path(), &vec![b' '; MAX_STATE_BYTES + 1]);
    world.store_token();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S]);
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(DAMAGED));
    assert_eq!(
        world.fs.get(&world.state_path()).map(|bytes| bytes.len()),
        Some(MAX_STATE_BYTES + 1)
    );
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

#[gpui::test]
async fn unreadable_state_fails(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.fs.fail_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S]);
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(UNREADABLE));
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

#[gpui::test]
async fn keychain_failure_fails(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.keychain.fail_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T]);
    assert_eq!(world.http.count(), 0);
    let text = tooltip(cx, &sync).unwrap_or_default();
    assert_eq!(text, KEYCHAIN_FAILED);
    assert!(!text.contains("OSStatus") && !text.contains("gho_SECRET"));
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

#[gpui::test]
async fn unexpected_github_answer_fails(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.http.queue(Answer::Respond {
        status: 500,
        headers: Vec::new(),
        body: "internal trace gho_SECRET stack frame",
    });
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U]);
    assert_eq!(world.http.count(), 1);
    let text = tooltip(cx, &sync).unwrap_or_default();
    assert_eq!(text, UNEXPECTED);
    assert!(!text.contains("trace") && !text.contains("gho_SECRET"));
    assert!(world.keychain.get(GITHUB_ENTRY).is_some());
}

/// STATE, token and key stored, the load finished: `[S, T, U, K]` and `READY`.
async fn ready(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    (world, sync)
}

fn state_bytes(world: &World) -> Option<Vec<u8>> {
    world.fs.get(&world.state_path())
}

fn token_entry(world: &World) -> Option<(String, Vec<u8>)> {
    world.keychain.get(GITHUB_ENTRY)
}

fn key_entry_stored(world: &World) -> Option<(String, Vec<u8>)> {
    world.keychain.get(&key_entry_name())
}

fn fingerprint_of(token: &str) -> TokenFingerprint {
    GithubToken::parse(token).expect("token").fingerprint()
}

fn has_write(world: &World) -> bool {
    world
        .events()
        .iter()
        .any(|event| event.starts_with("write"))
}

#[gpui::test]
async fn login_rule_at_every_door(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world
        .http
        .queue(Answer::user(r#"{"login":"octo_cat","id":1}"#));
    let transport = Arc::new(Transport::new(world.deps.http.clone(), cx.executor()));
    let token = GithubToken::parse("gho_SECRET").expect("token");
    let connected = GithubClient::connect(transport.clone(), token).await;
    assert_eq!(connected.err(), Some(GithubError::Malformed));

    world.keychain.put(GITHUB_ENTRY, "octo_cat", b"gho_SECRET");
    let loaded = cx
        .update(|cx| load_github_token(world.keychain.as_ref(), cx))
        .await;
    assert_eq!(loaded.err(), Some(KeychainError::BadEntry));
    assert_eq!(
        token_entry(&world),
        Some(("octo_cat".to_string(), b"gho_SECRET".to_vec()))
    );

    let client = GithubClient {
        transport,
        token: GithubToken::parse("gho_SECRET").expect("token"),
        login: "a".repeat(40),
        user_id: 1,
    };
    let saved = cx
        .update(|cx| save_github_token(world.keychain.as_ref(), &client, cx))
        .await;
    assert_eq!(saved, Err(KeychainError::BadLogin));
    assert!(!has_write(&world));
}

#[gpui::test]
async fn rename_keeps_the_link(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world
        .http
        .queue(Answer::user(r#"{"login":"octo-kat","id":583231}"#));
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.login(), Some("octo-kat"));
        assert_eq!(sync.linked_login(), Some("octo-kat"));
        assert_eq!(sync.key(), Some(KEY));
    });
    assert_eq!(state_bytes(&world), Some(STATE.as_bytes().to_vec()));
    assert_eq!(
        token_entry(&world),
        Some(("octo-cat".to_string(), b"gho_SECRET".to_vec()))
    );
    assert!(!has_write(&world));
}

async fn other_account(cx: &mut TestAppContext, body: &'static str, login: &str) {
    let world = World::new(cx);
    world.store_everything();
    world.http.queue(Answer::user(body));
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U], "{body}");
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(OTHER), "{body}");
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.key(), None);
        assert_eq!(sync.login(), Some(login));
    });
    assert_eq!(
        token_entry(&world),
        Some(("octo-cat".to_string(), b"gho_SECRET".to_vec()))
    );
    assert_eq!(
        key_entry_stored(&world),
        Some((SYNC_ID.to_string(), KEY.to_vec()))
    );
    assert_eq!(state_bytes(&world), Some(STATE.as_bytes().to_vec()));
}

#[gpui::test]
async fn other_account_stops_before_the_key(cx: &mut TestAppContext) {
    other_account(cx, r#"{"login":"mallory","id":999}"#, "mallory").await;
}

#[gpui::test]
async fn reclaimed_login_is_another_account(cx: &mut TestAppContext) {
    other_account(cx, r#"{"login":"octo-cat","id":999}"#, "octo-cat").await;
}

#[gpui::test]
async fn full_link_needs_an_owner_id(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let text = STATE.replace(r#""user_id":583231,"#, "");
    assert_ne!(text, STATE);
    world.store_state(&text);
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S]);
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(DAMAGED));
    assert_eq!(state_bytes(&world), Some(text.into_bytes()));
}

async fn without_an_id(cx: &mut TestAppContext, body: &'static str) {
    let world = World::new(cx);
    world.store_everything();
    world.http.queue(Answer::user(body));
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U], "{body}");
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(UNEXPECTED), "{body}");
    assert!(token_entry(&world).is_some());
}

#[gpui::test]
async fn github_without_an_id_is_unexpected(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    without_an_id(cx_a, r#"{"login":"octo-cat"}"#).await;
    without_an_id(cx_b, r#"{"login":"octo-cat","id":"583231"}"#).await;
}

#[gpui::test]
async fn rejected_in_session_keeps_the_key(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx).await;
    let fingerprint = sync
        .read_with(cx, |sync, _| sync.session_fingerprint())
        .expect("a session client");
    sync.update(cx, |sync, cx| sync.token_rejected(fingerprint, cx));
    sync.read_with(cx, |sync, _| {
        assert!(!sync.has_client());
        assert_eq!(sync.key(), None);
    });
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, D]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert_eq!(token_entry(&world), None);
    assert_eq!(
        key_entry_stored(&world),
        Some((SYNC_ID.to_string(), KEY.to_vec()))
    );
    assert_eq!(state_bytes(&world), Some(STATE.as_bytes().to_vec()));
    assert_eq!(world.http.count(), 1);
}

#[gpui::test]
async fn stale_rejections_delete_nothing(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx).await;
    sync.update(cx, |sync, cx| {
        sync.token_rejected(fingerprint_of("gho_OTHER"), cx)
    });
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    sync.read_with(cx, |sync, _| assert!(sync.has_client()));

    let fingerprint = sync
        .read_with(cx, |sync, _| sync.session_fingerprint())
        .expect("a session client");
    world.keychain.put(GITHUB_ENTRY, "octo-cat", b"gho_NEWER");
    sync.update(cx, |sync, cx| sync.token_rejected(fingerprint, cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T]);
    assert_eq!(
        token_entry(&world),
        Some(("octo-cat".to_string(), b"gho_NEWER".to_vec()))
    );
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN_AGAIN));

    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, S, T, U, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert_eq!(world.http.count(), 2);
}

#[gpui::test]
async fn sign_out_token_then_key(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx).await;
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    sync.read_with(cx, |sync, _| {
        assert!(!sync.has_client());
        assert_eq!(sync.key(), None);
    });
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, D, S, K, X]);
    assert_eq!(token_entry(&world), None);
    assert_eq!(key_entry_stored(&world), None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.notice(), Some(SIGNED_OUT_TEXT));
    });
    assert_eq!(state_bytes(&world), Some(STATE.as_bytes().to_vec()));
    assert_eq!(world.http.count(), 1);
}

#[gpui::test]
async fn sign_out_stops_at_a_token_failure(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx).await;
    world.keychain.fail_next_read();
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));
    assert!(token_entry(&world).is_some());
    assert!(key_entry_stored(&world).is_some());
    sync.read_with(cx, |sync, _| assert_eq!(sync.notice(), None));

    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, T, D, S, K, X]);
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.notice(), Some(SIGNED_OUT_TEXT));
    });
    assert_eq!(token_entry(&world), None);
    assert_eq!(key_entry_stored(&world), None);
}

#[gpui::test]
async fn sign_out_key_step_times_out(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx).await;
    let fingerprint = sync
        .read_with(cx, |sync, _| sync.session_fingerprint())
        .expect("a session client");
    world.keychain.hang_read_of(&key_entry_name());
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, D, S, K]);

    cx.executor().advance_clock(Duration::from_secs(60));
    sync.update(cx, |sync, cx| sync.retry(cx));
    sync.update(cx, |sync, cx| sync.token_rejected(fingerprint, cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, D, S, K]);

    cx.executor().advance_clock(Duration::from_secs(121));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(NO_ANSWER));
    assert_eq!(world.events(), [S, T, U, K, T, D, S, K]);
    assert_eq!(token_entry(&world), None);
    assert!(key_entry_stored(&world).is_some());

    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, T, D, S, K, T, S, K, X]);
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.notice(), Some(SIGNED_OUT_TEXT));
    });
    assert_eq!(key_entry_stored(&world), None);
}

#[gpui::test]
async fn sign_out_beats_load_and_disable(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.keychain.hang_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T]);

    sync.update(cx, |sync, cx| sync.sign_out(cx));
    configure(cx, Some(false), None);
    cx.executor().advance_clock(Duration::from_secs(121));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, T, D, S, K, X]);
    assert_eq!(world.http.count(), 0);
    assert_eq!(tooltip(cx, &sync), None);
    sync.read_with(cx, |sync, _| {
        assert_eq!(sync.notice(), Some(SIGNED_OUT_TEXT));
    });
    assert_eq!(token_entry(&world), None);
    assert_eq!(key_entry_stored(&world), None);
}

#[gpui::test]
async fn sign_out_with_damaged_state(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_state(r#"{"gist_id":"#);
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(DAMAGED));

    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, D, S]);
    assert_eq!(token_entry(&world), None);
    assert!(key_entry_stored(&world).is_some());
    sync.read_with(cx, |sync, _| assert_eq!(sync.notice(), None));
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(DAMAGED));
}

enum Fault {
    Fails,
    Hangs,
}

/// Sync is off; the token read of a sign-out fails (or never answers). Returns the status text a
/// user must still see: the sign-out did not happen.
async fn failed_sign_out_while_off(
    cx: &mut TestAppContext,
    fault: Fault,
) -> (World, Entity<SettingsSync>, &'static str) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, false);
    cx.run_until_parked();
    assert_eq!(world.events(), Vec::<String>::new());
    let text = match fault {
        Fault::Fails => {
            world.keychain.fail_next_read();
            KEYCHAIN_FAILED
        }
        Fault::Hangs => {
            world.keychain.hang_next_read();
            NO_ANSWER
        }
    };
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(121));
    cx.run_until_parked();
    (world, sync, text)
}

#[gpui::test]
async fn failed_sign_out_while_off_stays_visible(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    for (cx, fault) in [(cx_a, Fault::Fails), (cx_b, Fault::Hangs)] {
        let (world, sync, text) = failed_sign_out_while_off(cx, fault).await;
        assert_eq!(world.events(), [T]);
        assert_eq!(tooltip(cx, &sync).as_deref(), Some(text));
        sync.read_with(cx, |sync, _| assert_eq!(sync.notice(), None));
        assert!(token_entry(&world).is_some());
        assert!(key_entry_stored(&world).is_some());
    }
}

#[gpui::test]
async fn enable_after_failed_sign_out_does_not_reload(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    for (cx, fault) in [(cx_a, Fault::Fails), (cx_b, Fault::Hangs)] {
        let (world, sync, text) = failed_sign_out_while_off(cx, fault).await;
        configure(cx, Some(true), None);
        cx.run_until_parked();
        assert_eq!(world.events(), [T]);
        assert_eq!(world.http.count(), 0);
        assert_eq!(tooltip(cx, &sync).as_deref(), Some(text));
        assert!(token_entry(&world).is_some());
        sync.read_with(cx, |sync, _| assert!(!sync.has_client()));
    }
}

#[gpui::test]
async fn retry_finishes_a_failed_sign_out_while_off(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    for (cx, fault) in [(cx_a, Fault::Fails), (cx_b, Fault::Hangs)] {
        let (world, sync, _) = failed_sign_out_while_off(cx, fault).await;
        sync.update(cx, |sync, cx| sync.retry(cx));
        cx.run_until_parked();
        assert_eq!(world.events(), [T, T, D, S, K, X]);
        assert_eq!(tooltip(cx, &sync), None);
        sync.read_with(cx, |sync, _| {
            assert_eq!(sync.notice(), Some(SIGNED_OUT_TEXT));
        });
        assert_eq!(token_entry(&world), None);
        assert_eq!(key_entry_stored(&world), None);

        // The sign-out is done: enabling sync loads again, and finds no token.
        configure(cx, Some(true), None);
        cx.run_until_parked();
        assert_eq!(world.events(), [T, T, D, S, K, X, S, T]);
        assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
    }
}

#[gpui::test]
async fn failed_sign_out_stays_visible_across_disable_and_enable(cx: &mut TestAppContext) {
    let (world, sync) = ready(cx).await;
    let events = world.events();
    world.keychain.fail_next_read();
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));

    configure(cx, Some(false), None);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));
    configure(cx, Some(true), None);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));
    assert_eq!(world.http.count(), 1);
    assert_eq!(world.events().len(), events.len() + 1);
    assert!(token_entry(&world).is_some());
}
