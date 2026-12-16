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
    test_support::{Answer, GIST_ID, K, KEY, S, STATE, T, U, World, configure, start, tooltip},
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

#[gpui::test]
async fn cancel_during_create_keeps_the_session(cx: &mut TestAppContext) {
    let (world, sync) = at_create(cx);
    world.slow_next_get(Duration::from_secs(10));
    create(cx, &sync, PASSPHRASE);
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
