use std::time::Duration;

use gpui::TestAppContext;

use super::*;
use crate::{
    MAX_STATE_BYTES,
    keychain::{GITHUB_ENTRY, key_entry},
    test_support::{
        Answer, D, K, KEY, S, STATE, SYNC_ID, T, U, World, configure, session, start, tooltip,
    },
};

const SIGN_IN: &str = "Settings sync needs you: sign in with GitHub";
const DAMAGED: &str = "Settings sync needs you: the sync state file is damaged";
const FINISH: &str = "Settings sync needs you: finish setting up sync";
const PASSPHRASE: &str = "Settings sync needs you: enter your sync passphrase";
const NO_ANSWER: &str = "Settings sync needs you: the Keychain did not answer";
const READY: &str = "Settings sync is on";
const SYNCING: &str = "Syncing settings…";
const SIGN_IN_AGAIN: &str = "Sign in to GitHub again";
const NETWORK: &str = "Settings sync failed: could not reach GitHub";
const UNREADABLE: &str = "Settings sync failed: could not read the sync state file";
const KEYCHAIN_FAILED: &str = "Settings sync failed: the Keychain could not complete the request";
const UNEXPECTED: &str = "Settings sync failed: GitHub answered in an unexpected way";
const LIMITED: &str = "GitHub rate limit, try again after 12:31";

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
