use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use gpui::{Entity, TestAppContext};
use zeroize::Zeroizing;

use super::*;
use crate::{
    derive_key,
    github::{GIST_DESCRIPTION, GIST_FILE},
    keychain::{GITHUB_ENTRY, key_entry},
    open, parse_payload,
    test_support::{
        Answer, G, GIST_ID, K, KEY, S, STATE, SYNC_ID, T, U, World, X, configure, sealed_with,
        start, tooltip,
    },
};

const CODE: &str = r#"{"device_code":"dev_CODE_1","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#;
const SHORT_CODE: &str = r#"{"device_code":"dev_CODE_1","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":30,"interval":5}"#;
const PENDING: &str = r#"{"error":"authorization_pending"}"#;
const TOKEN_OK: &str = r#"{"access_token":"gho_SECRET","token_type":"bearer","scope":"gist"}"#;
const DENIED: &str = r#"{"error":"access_denied"}"#;
const DEVICE_CODE: &str = "dev_CODE_1";
const WRITE_TOKEN: &str = "write zenith-settings-sync:github";
const DELETE_TOKEN: &str = "delete zenith-settings-sync:github";

const SIGN_IN: &str = "Settings sync needs you: sign in with GitHub";
const FINISH: &str = "Settings sync needs you: finish setting up sync";
const READY: &str = "Settings sync is on";
const KEYCHAIN_FAILED: &str = "Settings sync failed: the Keychain could not complete the request";
const NETWORK: &str = "Settings sync failed: could not reach GitHub";
const UNEXPECTED: &str = "Settings sync failed: GitHub answered in an unexpected way";
const OTHER: &str = "Settings sync needs you: this Mac syncs with a different GitHub account";

fn queue(world: &World, bodies: &[&'static str]) {
    for body in bodies {
        world.http.queue(Answer::user(body));
    }
}

/// Sync on, nothing stored, the load finished: the status asks for a sign-in.
fn signed_out(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
    (world, sync)
}

fn sign_in(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
}

fn wait(cx: &mut TestAppContext, secs: u64) {
    cx.executor().advance_clock(Duration::from_secs(secs));
    cx.run_until_parked();
}

/// How many times the session told its observers (the UI) that it changed.
fn observe_count(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) -> Arc<AtomicUsize> {
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    cx.update(|cx| {
        cx.observe(sync, move |_, _| {
            counter.fetch_add(1, Ordering::SeqCst);
        })
        .detach();
    });
    seen
}

fn setup_of(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Setup {
    sync.read_with(cx, |sync, _| sync.setup().clone())
}

fn has_write(world: &World) -> bool {
    world
        .events()
        .iter()
        .any(|event| event.starts_with("write"))
}

fn token_entry(world: &World) -> Option<(String, Vec<u8>)> {
    world.keychain.get(GITHUB_ENTRY)
}

fn secret_entry() -> Option<(String, Vec<u8>)> {
    Some(("octo-cat".to_owned(), b"gho_SECRET".to_vec()))
}

/// The events after the token write.
fn after_write(world: &World) -> Vec<String> {
    let events = world.events();
    let at = events
        .iter()
        .position(|event| event == WRITE_TOKEN)
        .expect("the token was written");
    events[at + 1..].to_vec()
}

#[gpui::test]
async fn sign_in_shows_the_code_then_stores_the_token(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    assert!(matches!(
        setup_of(cx, &sync),
        Setup::Code { user_code, .. } if user_code == "WDJB-MJHT"
    ));
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));

    wait(cx, 10);
    assert_eq!(token_entry(&world), secret_entry());
    let events = world.events();
    assert_eq!(&events[events.len() - 4..], [U, T, WRITE_TOKEN, S]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(events.iter().all(|event| !event.contains("/gists")));
}

#[gpui::test]
async fn cancel_stops_polling_and_saves_nothing(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, PENDING, PENDING, PENDING]);
    sign_in(cx, &sync);
    wait(cx, 12);
    let before = world.http.count();
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    wait(cx, 900);
    assert_eq!(world.http.count(), before);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
    assert!(!has_write(&world));
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

#[gpui::test]
async fn denied_or_expired_sign_in_says_which(
    cx_denied: &mut TestAppContext,
    cx_expired: &mut TestAppContext,
) {
    denied(cx_denied);
    expired(cx_expired);
}

fn denied(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, DENIED]);
    sign_in(cx, &sync);
    wait(cx, 5);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::SignInFailed(SignInFailure::Denied)
    );
    assert!(!has_write(&world));
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
}

fn expired(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[SHORT_CODE]);
    queue(&world, &[PENDING; 6]);
    sign_in(cx, &sync);
    wait(cx, 29);
    assert!(matches!(setup_of(cx, &sync), Setup::Code { .. }));
    wait(cx, 1);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::SignInFailed(SignInFailure::Expired)
    );
    let polled = world.http.count();
    wait(cx, 900);
    assert_eq!(world.http.count(), polled);
    assert!(!has_write(&world));
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
}

/// STATE and its key stored, no token; the load finished.
fn linked_signed_out(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.store_state(STATE);
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
    (world, sync)
}

#[gpui::test]
async fn sign_in_to_the_linked_account_loads_the_key(cx: &mut TestAppContext) {
    let (world, sync) = linked_signed_out(cx);
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    wait(cx, 10);
    assert_eq!(after_write(&world), [S, K]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(KEY));
    assert!(world.events().iter().all(|event| !event.contains("/gists")));
}

#[gpui::test]
async fn sign_in_to_another_account_stops_before_the_key(cx: &mut TestAppContext) {
    let (world, sync) = linked_signed_out(cx);
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    world
        .http
        .queue(Answer::user(r#"{"login":"someone","id":999}"#));
    sign_in(cx, &sync);
    wait(cx, 10);
    assert_eq!(
        token_entry(&world),
        Some(("someone".to_owned(), b"gho_SECRET".to_vec()))
    );
    assert_eq!(after_write(&world), [S]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(OTHER));
    assert_eq!(
        world.fs.get(&world.state_path()),
        Some(STATE.as_bytes().to_vec())
    );
}

#[gpui::test]
async fn sign_in_replaces_an_entry_it_did_not_write(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    world.keychain.put(GITHUB_ENTRY, "evil", b"gho_PLANTED");
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    wait(cx, 10);
    let events = world.events();
    let delete = events.iter().position(|event| event == DELETE_TOKEN);
    let write = events.iter().position(|event| event == WRITE_TOKEN);
    assert!(delete.is_some() && delete < write, "{events:?}");
    assert_eq!(token_entry(&world), secret_entry());
}

#[gpui::test]
async fn sign_in_only_when_on_and_idle(cx: &mut TestAppContext) {
    // (a) Off.
    let world = World::new(cx);
    let sync = start(cx, &world, false);
    sign_in(cx, &sync);
    wait(cx, 900);
    assert_eq!(world.http.count(), 0);
    assert_eq!(setup_of(cx, &sync), Setup::None);

    // (b) A second sign-in while the first shows its code: no second request, the code stays.
    configure(cx, Some(true), None);
    cx.run_until_parked();
    let before = world.events().len();
    queue(&world, &[CODE, PENDING, PENDING]);
    sign_in(cx, &sync);
    assert!(matches!(setup_of(cx, &sync), Setup::Code { .. }));
    sign_in(cx, &sync);
    let codes = world.events()[before..]
        .iter()
        .filter(|event| event.contains("/login/device/code"))
        .count();
    assert_eq!(codes, 1);
    assert!(matches!(setup_of(cx, &sync), Setup::Code { .. }));

    // (c) Disabled while waiting: no request after it, and the step is closed.
    configure(cx, Some(false), None);
    let count = world.http.count();
    wait(cx, 900);
    assert_eq!(world.http.count(), count);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync), None);
}

#[gpui::test]
async fn sign_in_debug_shows_no_secret(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    let clean = |cx: &TestAppContext| {
        let (whole, step) = sync.read_with(cx, |sync, _| {
            (format!("{sync:?}"), format!("{:?}", sync.setup()))
        });
        for text in [&whole, &step] {
            assert!(!text.contains(DEVICE_CODE), "{text}");
            assert!(!text.contains("gho_SECRET"), "{text}");
        }
        step
    };
    sign_in(cx, &sync);
    assert!(clean(cx).contains("WDJB-MJHT"));
    wait(cx, 10);
    clean(cx);
}

#[gpui::test]
async fn sign_in_waits_for_a_failed_sign_out_to_finish(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    world.keychain.fail_next_read();
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    wait(cx, 900);
    assert_eq!(world.http.count(), 0);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(!has_write(&world));
}

#[gpui::test]
async fn cancel_closes_a_finished_step(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, DENIED]);
    sign_in(cx, &sync);
    wait(cx, 5);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::SignInFailed(SignInFailure::Denied)
    );
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN));
}

#[gpui::test]
async fn cancel_leaves_another_operation_alone(cx: &mut TestAppContext) {
    let (world, sync) = linked_signed_out(cx);
    queue(&world, &[CODE, DENIED]);
    sign_in(cx, &sync);
    wait(cx, 5);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::SignInFailed(SignInFailure::Denied)
    );
    world.store_token();
    sync.update(cx, |sync, cx| sync.retry(cx));
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()));
    // The finished step closes; the load that is running keeps its task.
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
}

#[gpui::test]
async fn sign_in_clears_the_sign_out_notice(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(sync.read_with(cx, |sync, _| sync.notice()).is_some());
    queue(&world, &[CODE, PENDING]);
    sign_in(cx, &sync);
    assert_eq!(sync.read_with(cx, |sync, _| sync.notice()), None);
}

#[gpui::test]
async fn sign_in_tells_the_ui_what_it_closed(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(sync.read_with(cx, |sync, _| sync.notice()).is_some());

    // The sign-out notice goes at once, before any code has come.
    queue(&world, &[CODE, DENIED]);
    let seen = observe_count(cx, &sync);
    sync.update(cx, |sync, cx| sync.sign_in(cx));
    assert!(seen.load(Ordering::SeqCst) > 0);
    cx.run_until_parked();
    wait(cx, 5);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::SignInFailed(SignInFailure::Denied)
    );

    // So does a finished step.
    queue(&world, &[CODE, PENDING]);
    let before = seen.load(Ordering::SeqCst);
    sync.update(cx, |sync, cx| sync.sign_in(cx));
    assert!(seen.load(Ordering::SeqCst) > before);
}

#[gpui::test]
async fn sign_out_during_sign_in_closes_it_and_saves_nothing(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, PENDING, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    assert!(matches!(setup_of(cx, &sync), Setup::Code { .. }));
    let seen = observe_count(cx, &sync);
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    // The UI hears about the closed step at once, not when the sign-out ends.
    assert!(seen.load(Ordering::SeqCst) > 0);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    cx.run_until_parked();
    let count = world.http.count();
    wait(cx, 900);
    assert_eq!(world.http.count(), count);
    assert!(!has_write(&world));
    assert_eq!(token_entry(&world), None);
}

#[gpui::test]
async fn a_network_error_shows_the_status_and_saves_nothing(
    cx_code: &mut TestAppContext,
    cx_poll: &mut TestAppContext,
) {
    for (cx, answers) in [
        (cx_code, vec![Answer::Down]),
        (cx_poll, vec![Answer::user(CODE), Answer::Down]),
    ] {
        let (world, sync) = signed_out(cx);
        for answer in answers {
            world.http.queue(answer);
        }
        sign_in(cx, &sync);
        wait(cx, 5);
        assert_eq!(tooltip(cx, &sync).as_deref(), Some(NETWORK));
        assert_eq!(setup_of(cx, &sync), Setup::None);
        assert!(!has_write(&world));
        assert_eq!(token_entry(&world), None);
    }
}

#[gpui::test]
async fn an_unauthorized_token_is_never_saved(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    queue(&world, &[CODE, TOKEN_OK]);
    world.http.queue(Answer::status(401));
    sign_in(cx, &sync);
    wait(cx, 5);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(UNEXPECTED));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(token_entry(&world), None);
    assert!(
        world
            .events()
            .iter()
            .all(|event| !event.starts_with("write") && !event.starts_with("delete"))
    );
}

/// Known residual (`replace_github_token`): the Keychain's clash key is entry plus account, so an
/// entry another program adds under a different account is no clash. The token is added next to
/// it, the sign-in ends as usual and the planted item is left alone.
#[gpui::test]
async fn an_entry_under_another_account_is_left_alone(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    world
        .keychain
        .plant_before_write(GITHUB_ENTRY, "evil", b"gho_PLANTED");
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    wait(cx, 10);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
    assert_eq!(
        world.keychain.items(GITHUB_ENTRY),
        [
            ("evil".to_owned(), b"gho_PLANTED".to_vec()),
            ("octo-cat".to_owned(), b"gho_SECRET".to_vec())
        ]
    );
}

#[gpui::test]
async fn the_link_check_without_a_client_stops_before_the_key(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_key();
    let deps = world.deps.clone();
    let status = cx
        .spawn(async move |mut cx| {
            let mut session = Session {
                state: crate::SyncState::from_bytes(STATE.as_bytes()).ok(),
                client: None,
                key: None,
            };
            link_and_key(&deps, &mut session, &mut cx).await
        })
        .await;
    assert_eq!(status, Status::Failed(crate::status::Failure::Unexpected));
    assert_eq!(world.events(), Vec::<String>::new());
}

#[gpui::test]
async fn an_entry_added_before_the_write_fails_the_sign_in(cx: &mut TestAppContext) {
    let (world, sync) = signed_out(cx);
    world
        .keychain
        .plant_before_write(GITHUB_ENTRY, "octo-cat", b"gho_PLANTED");
    queue(&world, &[CODE, PENDING, TOKEN_OK]);
    sign_in(cx, &sync);
    wait(cx, 10);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(KEYCHAIN_FAILED));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(
        token_entry(&world),
        Some(("octo-cat".to_owned(), b"gho_PLANTED".to_vec()))
    );
}

// 56.5f-2: find, choose, create.

const SIGN_IN_AGAIN: &str = "Settings sync needs you: sign in to GitHub again";
const LIST_GET: &str = "GET https://api.github.com/gists?";
const POST_GIST: &str = "POST https://api.github.com/gists";
const PASSPHRASE: &str = "correct horse";

fn list_entry(id: &str, owner: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "description": GIST_DESCRIPTION,
        "owner": { "login": owner },
        "files": { GIST_FILE: {} },
        "updated_at": "2026-12-15T10:00:00Z",
    })
}

fn queue_list(world: &World, entries: &[serde_json::Value]) {
    let page = serde_json::Value::Array(entries.to_vec());
    world.http.queue(Answer::json(page.to_string()));
}

fn list_gets(world: &World) -> usize {
    world
        .events()
        .iter()
        .filter(|event| event.starts_with(LIST_GET))
        .count()
}

/// A token and no state: the load ended at "finish setting up".
fn token_only(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.store_token();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
    (world, sync)
}

fn finish_setup(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| sync.finish_setup(cx));
    cx.run_until_parked();
}

fn create(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, passphrase: &str) {
    let passphrase = Zeroizing::new(passphrase.to_owned());
    sync.update(cx, |sync, cx| sync.create(passphrase, cx));
    cx.run_until_parked();
}

/// The `Create` step is open: the user has a token and no gist.
fn at_create(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let (world, sync) = token_only(cx);
    queue_list(&world, &[]);
    finish_setup(cx, &sync);
    assert!(matches!(
        setup_of(cx, &sync),
        Setup::Create { error: None, .. }
    ));
    (world, sync)
}

#[gpui::test]
async fn finish_setup_finds_none_one_or_many(cx: &mut TestAppContext) {
    let (world, sync) = token_only(cx);

    // (a) None.
    queue_list(&world, &[]);
    finish_setup(cx, &sync);
    assert_eq!(list_gets(&world), 1);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::Create {
            login: "octo-cat".to_owned(),
            error: None
        }
    );
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));

    // (b) One of ours.
    queue_list(&world, &[list_entry("cafe0001", "octo-cat")]);
    finish_setup(cx, &sync);
    assert_eq!(list_gets(&world), 2);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: "cafe0001".to_owned(),
            error: None
        }
    );
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));

    // (c) Two of ours and one that belongs to someone else.
    queue_list(
        &world,
        &[
            list_entry("cafe0001", "octo-cat"),
            list_entry("cafe0003", "someone"),
            list_entry("cafe0002", "octo-cat"),
        ],
    );
    finish_setup(cx, &sync);
    assert_eq!(list_gets(&world), 3);
    let Setup::Choose { login, gists } = setup_of(cx, &sync) else {
        panic!("expected the Choose step");
    };
    assert_eq!(login, "octo-cat");
    let ids: Vec<&str> = gists.iter().map(|gist| gist.id.as_str()).collect();
    assert_eq!(ids, ["cafe0001", "cafe0002"]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
}

#[gpui::test]
async fn choose_takes_only_a_listed_gist(cx: &mut TestAppContext) {
    let (world, sync) = token_only(cx);
    queue_list(
        &world,
        &[
            list_entry("cafe0001", "octo-cat"),
            list_entry("cafe0000", "someone"),
            list_entry("cafe0002", "octo-cat"),
        ],
    );
    finish_setup(cx, &sync);
    let listed = setup_of(cx, &sync);
    assert!(matches!(listed, Setup::Choose { .. }));
    let count = world.http.count();

    sync.update(cx, |sync, cx| sync.choose("cafe0000", cx));
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &sync), listed);

    sync.update(cx, |sync, cx| sync.choose("cafe0002", cx));
    cx.run_until_parked();
    assert_eq!(
        setup_of(cx, &sync),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: "cafe0002".to_owned(),
            error: None
        }
    );
    assert_eq!(world.http.count(), count);
    assert!(!has_write(&world));
}

#[gpui::test]
async fn create_refuses_a_short_passphrase(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    let count = world.http.count();
    create(cx, &sync, "elevenchars");
    let Setup::Create { login, error } = setup_of(cx, &sync) else {
        panic!("expected the Create step");
    };
    assert_eq!(login, "octo-cat");
    assert_eq!(error, Some(SetupError::TooShort));
    assert_eq!(
        error.map(SetupError::text),
        Some("Use at least 12 characters")
    );
    assert_eq!(world.http.count(), count);
    assert!(!has_write(&world));
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

#[gpui::test]
async fn create_links_a_new_gist(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    create(cx, &sync, PASSPHRASE);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));

    let state = world.saved_state().expect("the state was saved");
    let sync_id = state.sync_id.clone().expect("a sync id");
    let events = world.events();
    let post = events.iter().position(|event| event == POST_GIST);
    let key_write = events
        .iter()
        .position(|event| event == &format!("write {}", key_entry(&sync_id).expect("entry")));
    assert!(
        post.is_some() && key_write.is_some() && post < key_write,
        "{events:?}"
    );

    assert_eq!(state.gist_id.as_deref(), Some(GIST_ID));
    assert_eq!(sync_id.len(), 36);
    let parsed = uuid::Uuid::parse_str(&sync_id).expect("a uuid");
    assert_eq!(parsed.get_version_num(), 4);
    assert_eq!(state.login.as_deref(), Some("octo-cat"));
    assert_eq!(state.user_id, Some(583231));
    assert_eq!(state.generation_seen, 1);
    assert!(state.files.is_empty());

    // The stored key is the one the passphrase derives with the gist's own salt.
    let stored = world.stored_envelope();
    assert_eq!(stored.sync_id, sync_id);
    assert_eq!(stored.generation, 1);
    let salt = stored.header().expect("header").salt;
    let key = derive_key(PASSPHRASE, &salt, 600_000).expect("key");
    assert_eq!(
        world.keychain.get(&key_entry(&sync_id).expect("entry")),
        Some((sync_id.clone(), key.to_vec()))
    );
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(*key));

    // The request carried a secret gist with one file, and nothing from the key or passphrase.
    let bodies = world.posted_bodies();
    assert_eq!(bodies.len(), 1);
    let body: serde_json::Value = serde_json::from_slice(&bodies[0]).expect("json body");
    assert_eq!(body["public"], false);
    assert_eq!(body["description"], GIST_DESCRIPTION);
    assert_eq!(body["files"].as_object().map(|files| files.len()), Some(1));
    assert!(body["files"].get(GIST_FILE).is_some());
    let text = String::from_utf8_lossy(&bodies[0]).into_owned();
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    assert!(!text.contains(PASSPHRASE));
    assert!(!text.contains(&B64.encode(*key)));
    assert!(!text.contains(&hex));
    assert!(
        !bodies[0]
            .windows(KEY_LEN)
            .any(|window| window == key.as_slice())
    );

    // The first run pushes the local settings on top of the empty gist.
    world.write_config("settings.json", r#"{"theme":"B"}"#);
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    let pushed = world.stored_envelope();
    assert_eq!(pushed.generation, 2);
    let plain = open(&key, &pushed).expect("opens with the derived key");
    let payload = parse_payload(&plain).expect("payload");
    assert!(payload.paths().any(|path| path == "settings.json"));
}

#[gpui::test]
async fn create_writes_the_state_last(
    cx_server: &mut TestAppContext,
    cx_keychain: &mut TestAppContext,
    cx_rejected: &mut TestAppContext,
) {
    // (a) The gist request fails: no key, no state.
    let (world, sync) = at_create(cx_server);
    world.http.queue(Answer::status(500));
    create(cx_server, &sync, PASSPHRASE);
    assert_eq!(tooltip(cx_server, &sync).as_deref(), Some(UNEXPECTED));
    assert!(!has_write(&world));
    assert!(world.saved_state().is_none());
    assert_eq!(setup_of(cx_server, &sync), Setup::None);

    // (b) The key cannot be saved: no state.
    let (world, sync) = at_create(cx_keychain);
    world.keychain.fail_next_write();
    create(cx_keychain, &sync, PASSPHRASE);
    assert_eq!(world.posted_bodies().len(), 1);
    assert!(has_write(&world));
    assert_eq!(
        tooltip(cx_keychain, &sync).as_deref(),
        Some(KEYCHAIN_FAILED)
    );
    assert!(world.saved_state().is_none());
    assert_eq!(setup_of(cx_keychain, &sync), Setup::None);

    // (c) GitHub rejects the token: the token goes, nothing else is written.
    let (world, sync) = at_create(cx_rejected);
    world.http.queue(Answer::status(401));
    create(cx_rejected, &sync, PASSPHRASE);
    assert_eq!(tooltip(cx_rejected, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert_eq!(token_entry(&world), None);
    assert!(!has_write(&world));
    assert!(world.saved_state().is_none());
}

#[gpui::test]
async fn create_only_from_the_create_step(
    cx_none: &mut TestAppContext,
    cx_join: &mut TestAppContext,
) {
    // (a) FinishSetup, no step open.
    let (world, sync) = token_only(cx_none);
    let count = world.http.count();
    create(cx_none, &sync, PASSPHRASE);
    assert_eq!(world.http.count(), count);
    assert!(!has_write(&world));

    // (b) The Join step.
    let (world, sync) = token_only(cx_join);
    queue_list(&world, &[list_entry("cafe0001", "octo-cat")]);
    finish_setup(cx_join, &sync);
    assert!(matches!(setup_of(cx_join, &sync), Setup::Join { .. }));
    let count = world.http.count();
    create(cx_join, &sync, PASSPHRASE);
    assert_eq!(world.http.count(), count);
    assert!(!has_write(&world));
    assert!(matches!(setup_of(cx_join, &sync), Setup::Join { .. }));
}

// Review round 1.

#[gpui::test]
async fn a_reload_closes_a_stale_step(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    world.http.queue(Answer::Down);
    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(NETWORK));
    assert_eq!(setup_of(cx, &sync), Setup::None);
}

#[gpui::test]
async fn a_failed_list_shows_the_status_and_no_step(
    cx_rejected: &mut TestAppContext,
    cx_server: &mut TestAppContext,
) {
    // The token is refused: it is deleted and the status asks for a new sign-in.
    let (world, sync) = token_only(cx_rejected);
    world.http.queue(Answer::status(401));
    finish_setup(cx_rejected, &sync);
    assert_eq!(list_gets(&world), 1);
    assert_eq!(tooltip(cx_rejected, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert_eq!(token_entry(&world), None);
    assert_eq!(setup_of(cx_rejected, &sync), Setup::None);

    // Any other failure is a status.
    let (world, sync) = token_only(cx_server);
    world.http.queue(Answer::status(500));
    finish_setup(cx_server, &sync);
    assert_eq!(list_gets(&world), 1);
    assert_eq!(tooltip(cx_server, &sync).as_deref(), Some(UNEXPECTED));
    assert_eq!(token_entry(&world), secret_entry());
    assert_eq!(setup_of(cx_server, &sync), Setup::None);
}

/// A cancel before the task has written anything (here: before it ran at all; since 56.6e-1 a
/// cancel after the gist POST began lets the create finish, see `create_cancel_after_post_still_links`).
#[gpui::test]
async fn cancel_during_create_keeps_the_session(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    let passphrase = Zeroizing::new(PASSPHRASE.to_owned());
    sync.update(cx, |sync, cx| sync.create(passphrase, cx));
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()));
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    wait(cx, 10);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.login().map(str::to_owned))
            .as_deref(),
        Some("octo-cat")
    );
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
    assert!(world.saved_state().is_none());

    // The user starts over: find, create.
    queue_list(&world, &[]);
    finish_setup(cx, &sync);
    assert!(matches!(setup_of(cx, &sync), Setup::Create { .. }));
    create(cx, &sync, PASSPHRASE);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert!(world.saved_state().is_some());
}

/// Cancel once the gist POST has begun does not drop the create: the step closes, the task ends on
/// its own, and the gist is linked (56.6e-1).
#[gpui::test]
async fn create_cancel_after_post_still_links(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    world.slow_next_get(Duration::from_secs(10));
    create(cx, &sync, PASSPHRASE);
    assert!(
        world.events().iter().any(|event| event == POST_GIST),
        "the POST is on its way"
    );
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(
        sync.read_with(cx, |sync, _| sync.is_busy()),
        "still running"
    );

    wait(cx, 10);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert_eq!(world.posted_bodies().len(), 1);
    assert!(world.saved_state().is_some(), "the state is saved");
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

/// A Keychain that never answers ends the create after its own timeout with the Keychain status,
/// whatever the dialog did meanwhile (56.6e-1).
#[gpui::test]
async fn hung_keychain_ends_keychain_no_answer(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    world.keychain.hold_next_write();
    create(cx, &sync, PASSPHRASE);
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()));
    // The dialog is closed while the Keychain hangs; the task is not dropped.
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    wait(cx, 100);
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()), "inside 120 s");

    wait(cx, 21);
    assert_eq!(
        tooltip(cx, &sync).as_deref(),
        Some("Settings sync needs you: the Keychain did not answer")
    );
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(world.saved_state().is_none(), "nothing is linked");
}

/// A create whose Keychain save hangs, cancelled (the dialog closed): `writing` is set.
fn create_saving_detached(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let (world, sync) = at_create(cx);
    world.keychain.hold_next_write();
    create(cx, &sync, PASSPHRASE);
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(sync.read_with(cx, |sync, _| sync.setup_finishing()));
    (world, sync)
}

/// Sign out while a closed create still saves is refused: the save ends, and the token, the key
/// and the state stay consistent (no key behind a signed-out account).
#[gpui::test]
async fn sign_out_while_create_writes_leaves_no_key(cx: &mut TestAppContext) {
    let (world, sync) = create_saving_detached(cx);
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(token_entry(&world), secret_entry(), "the token stays");
    assert!(sync.read_with(cx, |sync, _| sync.setup_finishing()));

    world.keychain.release_writes();
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert!(world.saved_state().is_some());
    let sync_id = world.saved_state().and_then(|state| state.sync_id);
    let entry = key_entry(&sync_id.expect("a sync id")).expect("entry");
    assert!(world.keychain.get(&entry).is_some(), "the key is stored");
    assert_eq!(token_entry(&world), secret_entry());
}

/// Sync switched off while a closed create still saves: the save ends, sync stays off.
#[gpui::test]
async fn disable_while_create_writes_does_not_re_enable(cx: &mut TestAppContext) {
    let (world, sync) = create_saving_detached(cx);
    configure(cx, Some(false), None);
    assert_eq!(tooltip(cx, &sync), None);
    assert!(
        sync.read_with(cx, |sync, _| sync.is_busy()),
        "the save was not dropped"
    );
    let requests = world.http.count();

    world.keychain.release_writes();
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync), None, "still off");
    assert!(!sync.read_with(cx, |sync, _| sync.has_client()));
    assert!(world.saved_state().is_some(), "what it saved stays saved");
    assert_eq!(world.http.count(), requests, "no run, no request");
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

/// Off and on again while the save runs: when it ends the session loads what it stored.
#[gpui::test]
async fn reenable_while_create_writes_reloads(cx: &mut TestAppContext) {
    let (world, sync) = create_saving_detached(cx);
    configure(cx, Some(false), None);
    configure(cx, Some(true), None);
    world.keychain.release_writes();
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert!(sync.read_with(cx, |sync, _| sync.key().is_some()));
}

/// Off and on again while the POST is in flight, and GitHub then refuses the token: the session is
/// empty, so nothing could match the rejection; the dialog-less task ends in a load, which meets
/// the refusal again and asks for a new sign-in.
#[gpui::test]
async fn reenable_while_create_writes_then_401_reloads(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    world.slow_next_post(Duration::from_secs(10));
    // The POST, then the load's `GET /user`.
    world.http.queue(Answer::status(401));
    world.http.queue(Answer::status(401));
    create(cx, &sync, PASSPHRASE);
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert!(sync.read_with(cx, |sync, _| sync.setup_finishing()));
    configure(cx, Some(false), None);
    configure(cx, Some(true), None);

    wait(cx, 10);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
    assert_eq!(token_entry(&world), None, "the refused token is deleted");
}

/// The flag stays unset while the key is derived: a cancel then drops the task and no gist is made.
#[gpui::test]
async fn create_cancel_during_derivation_posts_nothing(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    let passphrase = Zeroizing::new(PASSPHRASE.to_owned());
    sync.update(cx, |sync, cx| sync.create(passphrase, cx));
    cx.executor().tick();
    assert!(!sync.read_with(cx, |sync, _| sync.setup_finishing()));
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    wait(cx, 60);
    assert!(world.events().iter().all(|event| event != POST_GIST));
    assert!(world.saved_state().is_none());
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

#[gpui::test]
async fn setup_methods_wait_for_the_running_step(
    cx_off: &mut TestAppContext,
    cx: &mut TestAppContext,
) {
    // Sync off: nothing is requested.
    let world = World::new(cx_off);
    world.store_token();
    let sync = start(cx_off, &world, false);
    finish_setup(cx_off, &sync);
    create(cx_off, &sync, PASSPHRASE);
    assert_eq!(world.http.count(), 0);
    assert_eq!(setup_of(cx_off, &sync), Setup::None);

    // A create under way: a second create and a new find send nothing.
    let (world, sync) = at_create(cx);
    world.slow_next_get(Duration::from_secs(10));
    create(cx, &sync, PASSPHRASE);
    let count = world.http.count();
    create(cx, &sync, PASSPHRASE);
    finish_setup(cx, &sync);
    assert_eq!(world.http.count(), count);
    wait(cx, 10);
    assert_eq!(world.posted_bodies().len(), 1);
    assert_eq!(list_gets(&world), 1);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
}

// 56.5f-3: join, passphrase re-entry, unlink.

const ENTER_PASSPHRASE: &str = "Settings sync needs you: enter your sync passphrase";
const NEW_PASS: &str = "new horse pass";
const OTHER_SYNC_ID: &str = "5f4e3d2c-1b0a-4f9e-8d7c-6b5a49382716";

fn join(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, passphrase: &str) {
    let passphrase = Zeroizing::new(passphrase.to_owned());
    sync.update(cx, |sync, cx| sync.join(passphrase, cx));
    cx.run_until_parked();
}

fn unlink(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| sync.unlink(cx));
    cx.run_until_parked();
}

/// The `Join` step is open on a gist another Mac sealed with `PASSPHRASE` at generation 7.
fn at_join(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let (world, sync) = token_only(cx);
    world.set_remote(&sealed_with(PASSPHRASE, SYNC_ID, 7));
    queue_list(&world, &[list_entry(GIST_ID, "octo-cat")]);
    finish_setup(cx, &sync);
    assert_eq!(
        setup_of(cx, &sync),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: GIST_ID.to_owned(),
            error: None
        }
    );
    (world, sync)
}

fn gist_gets(world: &World) -> usize {
    world.events().iter().filter(|event| *event == G).count()
}

fn key_entry_of(world: &World) -> Option<(String, Vec<u8>)> {
    world.keychain.get(&key_entry(SYNC_ID).expect("entry"))
}

fn deletes(world: &World) -> usize {
    world
        .events()
        .iter()
        .filter(|event| event.starts_with("delete"))
        .count()
}

/// Cancel while the Keychain saves the key of a join does not drop it: when the Keychain answers
/// the key and the state are stored and no step reopens (56.6e-1).
#[gpui::test]
async fn join_cancel_while_saving_still_links(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    world.keychain.hold_next_write();
    join(cx, &sync, PASSPHRASE);
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()));
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(
        sync.read_with(cx, |sync, _| sync.is_busy()),
        "still running"
    );

    world.keychain.release_writes();
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert!(key_entry_of(&world).is_some());
    assert!(world.saved_state().is_some());
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

/// Cancel while the join still checks (nothing written) drops the task: no Keychain write, no
/// state file.
#[gpui::test]
async fn join_cancel_before_the_write_drops_the_task(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    world.slow_next_get(Duration::from_secs(10));
    join(cx, &sync, PASSPHRASE);
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
    wait(cx, 60);
    assert!(key_entry_of(&world).is_none());
    assert!(world.saved_state().is_none());
    assert_eq!(setup_of(cx, &sync), Setup::None);
}

#[gpui::test]
async fn join_with_the_right_passphrase_links_the_gist(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    join(cx, &sync, PASSPHRASE);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));

    let events = world.events();
    let key_write = format!("write {}", key_entry(SYNC_ID).expect("entry"));
    let adopt = events.iter().position(|event| event == G);
    let write = events.iter().position(|event| *event == key_write);
    assert!(
        adopt.is_some() && write.is_some() && adopt < write,
        "{events:?}"
    );
    assert_eq!(gist_gets(&world), 1);

    let state = world.saved_state().expect("the state was saved");
    assert_eq!(state.gist_id.as_deref(), Some(GIST_ID));
    assert_eq!(state.sync_id.as_deref(), Some(SYNC_ID));
    assert_eq!(state.login.as_deref(), Some("octo-cat"));
    assert_eq!(state.user_id, Some(583231));
    assert_eq!(state.generation_seen, 7);
    assert!(state.files.is_empty());

    let key = derive_key(PASSPHRASE, &[1u8; crate::SALT_LEN], 600_000).expect("key");
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), key.to_vec()))
    );
    assert_eq!(sync.read_with(cx, |sync, _| sync.key()), Some(*key));
}

#[gpui::test]
async fn a_wrong_passphrase_writes_nothing(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    join(cx, &sync, "wrong horse!!");
    assert_eq!(
        setup_of(cx, &sync),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: GIST_ID.to_owned(),
            error: Some(SetupError::WrongPassphrase)
        }
    );
    assert!(!has_write(&world));
    assert!(world.saved_state().is_none());
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
    assert_eq!(gist_gets(&world), 1);

    // No attempt limit: the right one works, with one more GET.
    join(cx, &sync, PASSPHRASE);
    assert_eq!(gist_gets(&world), 2);
    assert_eq!(setup_of(cx, &sync), Setup::None);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    assert_eq!(world.saved_state().map(|s| s.generation_seen), Some(7));
}

/// STATE and a token stored; the remote was re-sealed under `NEW_PASS` at generation 5.
fn linked_with_new_passphrase(cx: &mut TestAppContext) -> World {
    let world = World::new(cx);
    world.store_state(STATE);
    world.store_token();
    world.set_remote(&sealed_with(NEW_PASS, SYNC_ID, 5));
    world
}

#[gpui::test]
async fn passphrase_for_a_linked_gist_replaces_the_key(
    cx_missing: &mut TestAppContext,
    cx_stale: &mut TestAppContext,
    cx_other_id: &mut TestAppContext,
) {
    // (a) No key stored: the load ends at the passphrase step.
    let world = linked_with_new_passphrase(cx_missing);
    let sync = start(cx_missing, &world, true);
    cx_missing.run_until_parked();
    assert_eq!(
        tooltip(cx_missing, &sync).as_deref(),
        Some(ENTER_PASSPHRASE)
    );
    let state_before = world.fs.get(&world.state_path());
    let count = world.http.count();
    finish_setup(cx_missing, &sync);
    assert_eq!(world.http.count(), count);
    assert_eq!(
        setup_of(cx_missing, &sync),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: GIST_ID.to_owned(),
            error: None
        }
    );
    join(cx_missing, &sync, NEW_PASS);
    assert_eq!(tooltip(cx_missing, &sync).as_deref(), Some(READY));
    assert_eq!(gist_gets(&world), 1);
    assert_eq!(world.fs.get(&world.state_path()), state_before);
    let key = derive_key(NEW_PASS, &[1u8; crate::SALT_LEN], 600_000).expect("key");
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), key.to_vec()))
    );

    // (b) A stale key: a run cannot open the gist, then the new passphrase replaces the key.
    let world = linked_with_new_passphrase(cx_stale);
    world
        .keychain
        .put(&key_entry(SYNC_ID).expect("entry"), SYNC_ID, &[9u8; 32]);
    let sync = start(cx_stale, &world, true);
    cx_stale.run_until_parked();
    sync.update(cx_stale, |sync, cx| sync.sync_now(cx));
    cx_stale.run_until_parked();
    assert_eq!(tooltip(cx_stale, &sync).as_deref(), Some(ENTER_PASSPHRASE));
    let state_before = world.fs.get(&world.state_path());
    let gets = gist_gets(&world);
    finish_setup(cx_stale, &sync);
    join(cx_stale, &sync, NEW_PASS);
    assert_eq!(tooltip(cx_stale, &sync).as_deref(), Some(READY));
    assert_eq!(gist_gets(&world), gets + 1);
    let events = world.events();
    let key_event = |verb: &str| {
        events
            .iter()
            .rposition(|event| *event == format!("{verb} {}", key_entry(SYNC_ID).expect("entry")))
    };
    assert!(key_event("delete") < key_event("write"), "{events:?}");
    assert!(key_event("delete").is_some());
    assert_eq!(world.fs.get(&world.state_path()), state_before);
    assert_eq!(
        key_entry_of(&world),
        Some((SYNC_ID.to_owned(), key.to_vec()))
    );

    // (c) The gist carries another sync id: a linked join checks it and writes nothing.
    let world = linked_with_new_passphrase(cx_other_id);
    world.set_remote(&sealed_with(NEW_PASS, OTHER_SYNC_ID, 5));
    let sync = start(cx_other_id, &world, true);
    cx_other_id.run_until_parked();
    finish_setup(cx_other_id, &sync);
    join(cx_other_id, &sync, NEW_PASS);
    assert_eq!(tooltip(cx_other_id, &sync).as_deref(), Some(UNEXPECTED));
    assert!(!has_write(&world));
    assert_eq!(key_entry_of(&world), None);
    assert_eq!(setup_of(cx_other_id, &sync), Setup::None);
}

#[gpui::test]
async fn join_of_a_gist_that_fails_its_checks_writes_nothing(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    world.set_gist_owner("someone-else");
    join(cx, &sync, PASSPHRASE);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(UNEXPECTED));
    assert!(!has_write(&world));
    assert!(world.saved_state().is_none());
    assert_eq!(setup_of(cx, &sync), Setup::None);
}

#[gpui::test]
async fn join_of_a_newer_format_says_update_zenith(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    let text =
        String::from_utf8(world.stored_envelope().to_bytes().expect("bytes")).expect("utf-8");
    world.set_remote_text(&text.replace(r#""format":1"#, r#""format":2"#));
    join(cx, &sync, PASSPHRASE);
    assert_eq!(
        tooltip(cx, &sync).as_deref(),
        Some("Settings sync needs you: update Zenith to sync")
    );
    assert!(!has_write(&world));
    assert!(world.saved_state().is_none());
}

#[gpui::test]
async fn unlink_clears_the_link_and_keeps_the_token(
    cx_ready: &mut TestAppContext,
    cx_damaged: &mut TestAppContext,
    cx_other: &mut TestAppContext,
) {
    // (a) Ready.
    let world = World::new(cx_ready);
    world.store_everything();
    let sync = start(cx_ready, &world, true);
    cx_ready.run_until_parked();
    assert_eq!(tooltip(cx_ready, &sync).as_deref(), Some(READY));
    let mark = world.events().len();
    unlink(cx_ready, &sync);
    assert!(world.fs.get(&world.state_path()).is_none());
    assert_eq!(
        token_entry(&world),
        Some(("octo-cat".to_owned(), b"gho_SECRET".to_vec()))
    );
    assert_eq!(key_entry_of(&world), None);
    let events = world.events();
    let at = events[mark..]
        .iter()
        .position(|event| event == X)
        .expect("the key was deleted");
    assert_eq!(&events[mark + at..], [X, S, T, U]);
    assert_eq!(tooltip(cx_ready, &sync).as_deref(), Some(FINISH));
    assert!(events.iter().all(|event| !event.contains("/gists")));

    // (b) A damaged state file names no key: the key entry is left, the file goes.
    let world = World::new(cx_damaged);
    world.store_state("{");
    world.store_token();
    world.store_key();
    let sync = start(cx_damaged, &world, true);
    cx_damaged.run_until_parked();
    assert_eq!(
        tooltip(cx_damaged, &sync).as_deref(),
        Some("Settings sync needs you: the sync state file is damaged")
    );
    unlink(cx_damaged, &sync);
    assert_eq!(deletes(&world), 0);
    assert!(world.fs.get(&world.state_path()).is_none());
    assert!(key_entry_of(&world).is_some());
    assert_eq!(tooltip(cx_damaged, &sync).as_deref(), Some(FINISH));

    // (c) Another account.
    let world = World::new(cx_other);
    world.store_everything();
    world
        .http
        .queue(Answer::user(r#"{"login":"someone","id":999}"#));
    let sync = start(cx_other, &world, true);
    cx_other.run_until_parked();
    assert_eq!(tooltip(cx_other, &sync).as_deref(), Some(OTHER));
    unlink(cx_other, &sync);
    assert!(world.events().iter().any(|event| event == X));
    assert!(world.fs.get(&world.state_path()).is_none());
    assert_eq!(tooltip(cx_other, &sync).as_deref(), Some(FINISH));
    assert!(world.events().iter().all(|event| !event.contains("/gists")));
}

#[gpui::test]
async fn unlink_only_when_on_and_idle(cx_off: &mut TestAppContext, cx_busy: &mut TestAppContext) {
    // (a) Sync off.
    let world = World::new(cx_off);
    world.store_everything();
    let sync = start(cx_off, &world, false);
    unlink(cx_off, &sync);
    assert!(world.fs.get(&world.state_path()).is_some());
    assert!(key_entry_of(&world).is_some());
    assert_eq!(deletes(&world), 0);

    // (b) A run is in flight.
    let world = World::new(cx_busy);
    world.store_everything();
    world.set_remote(&crate::test_support::remote(&[], 3));
    let sync = start(cx_busy, &world, true);
    cx_busy.run_until_parked();
    world.slow_next_get(Duration::from_secs(10));
    sync.update(cx_busy, |sync, cx| sync.sync_now(cx));
    cx_busy.run_until_parked();
    assert!(sync.read_with(cx_busy, |sync, _| sync.is_busy()));
    unlink(cx_busy, &sync);
    assert!(world.fs.get(&world.state_path()).is_some());
    assert!(key_entry_of(&world).is_some());
    assert_eq!(deletes(&world), 0);
}

#[gpui::test]
async fn an_unreadable_state_stops_the_unlink(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    world.fs.fail_next_read();
    unlink(cx, &sync);
    assert_eq!(
        tooltip(cx, &sync).as_deref(),
        Some("Settings sync failed: could not read the sync state file")
    );
    assert_eq!(deletes(&world), 0);
    assert!(world.fs.get(&world.state_path()).is_some());
    assert!(key_entry_of(&world).is_some());
}

#[gpui::test]
async fn setup_holds_no_secret(cx: &mut TestAppContext) {
    let (world, sync) = at_join(cx);
    let key = derive_key(PASSPHRASE, &[1u8; crate::SALT_LEN], 600_000).expect("key");
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let b64 = B64.encode(*key);
    let clean = |cx: &mut TestAppContext, world: &World, secret: &str| {
        let seen = [
            tooltip(cx, &sync).unwrap_or_default(),
            sync.read_with(cx, |sync, _| format!("{sync:?}")),
            format!("{:?}", setup_of(cx, &sync)),
            String::from_utf8_lossy(&world.fs.get(&world.state_path()).unwrap_or_default())
                .into_owned(),
        ];
        for text in seen {
            for forbidden in [secret, &hex, &b64] {
                assert!(!text.contains(forbidden), "{text}");
            }
        }
    };
    join(cx, &sync, "wrong horse!!");
    clean(cx, &world, "wrong horse!!");
    join(cx, &sync, PASSPHRASE);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    clean(cx, &world, PASSPHRASE);
}

/// `load_sync_key` trusts an entry only under the sync id's account: an item another program
/// planted under the login (or any other account) sends the user to the passphrase step.
#[gpui::test]
async fn a_key_under_another_account_is_not_trusted(
    cx_login: &mut TestAppContext,
    cx_evil: &mut TestAppContext,
) {
    for (cx, account) in [(cx_login, "octo-cat"), (cx_evil, "evil")] {
        let world = World::new(cx);
        world.store_state(STATE);
        world.store_token();
        world
            .keychain
            .put(&key_entry(SYNC_ID).expect("entry"), account, &KEY);
        let sync = start(cx, &world, true);
        cx.run_until_parked();
        assert_eq!(
            tooltip(cx, &sync).as_deref(),
            Some(ENTER_PASSPHRASE),
            "{account}"
        );
        assert_eq!(sync.read_with(cx, |sync, _| sync.key()), None);
    }
}

// Review round 1.

/// Ready, then "Set up again" that has not yet run a step.
fn ready_then_unlink(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
    sync.update(cx, |sync, cx| sync.unlink(cx));
    assert!(sync.read_with(cx, |sync, _| sync.is_busy()));
    (world, sync)
}

#[gpui::test]
async fn cancel_setup_leaves_an_unlink_running(cx: &mut TestAppContext) {
    let (world, sync) = ready_then_unlink(cx);
    sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    cx.run_until_parked();
    assert!(world.fs.get(&world.state_path()).is_none());
    assert_eq!(key_entry_of(&world), None);
    assert_eq!(token_entry(&world), secret_entry());
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(FINISH));
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
}

#[gpui::test]
async fn disable_during_an_unlink_stops_it_and_enable_reloads(cx: &mut TestAppContext) {
    let (world, sync) = ready_then_unlink(cx);
    configure(cx, Some(false), None);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync), None);
    assert!(!sync.read_with(cx, |sync, _| sync.is_busy()));
    // The dropped unlink did nothing to the disk.
    assert!(world.fs.get(&world.state_path()).is_some());
    assert!(key_entry_of(&world).is_some());

    configure(cx, Some(true), None);
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(READY));
}

#[gpui::test]
async fn a_rejected_token_closes_an_open_join_step(cx: &mut TestAppContext) {
    // The state is linked with a stale key, so a run cannot open the gist and the join form opens.
    let world = linked_with_new_passphrase(cx);
    world
        .keychain
        .put(&key_entry(SYNC_ID).expect("entry"), SYNC_ID, &[9u8; 32]);
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(ENTER_PASSPHRASE));
    finish_setup(cx, &sync);
    assert!(matches!(setup_of(cx, &sync), Setup::Join { .. }));

    world.http.queue(Answer::status(401));
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SIGN_IN_AGAIN));
    assert_eq!(setup_of(cx, &sync), Setup::None);
}

#[gpui::test]
async fn a_linked_join_of_a_gone_gist_says_so(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_state(STATE);
    world.store_token();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    finish_setup(cx, &sync);
    world.http.queue(Answer::status(404));
    join(cx, &sync, NEW_PASS);
    assert_eq!(
        tooltip(cx, &sync).as_deref(),
        Some("Settings sync needs you: the sync gist was not found")
    );
    assert!(!has_write(&world));
    assert_eq!(setup_of(cx, &sync), Setup::None);
}
