use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use fs::{FakeFs, Fs};
use gpui::{Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};
use http_client::{AsyncBody, FakeHttpClient, Response};
use ui::{Color, IconName};
use workspace::{AppState, MultiWorkspace};

use super::*;
use crate::{
    runtime::{GlobalSettingsSync, SettingsSync},
    status::{ClockTime, Failure, NeedsYou, Status},
    test_support::{
        G, K, S, STATE, T, U, World, configure, item_window, session, settings, start, tooltip,
    },
};

const SELECTOR: &str = "zenith-settings-sync-status";
const TEXT_SELECTOR: &str = "zenith-settings-sync-text";
const SYNCED: &str = "Settings synced 12:29";
const READY: &str = "Settings sync is on";
const UNREADABLE: &str = "Settings sync failed: could not read the sync state file";

const OPEN_HINT: &str = "Press to open Settings Sync";

fn want(icon: IconName, color: Color, spin: bool, label: &str, hint: &'static str) -> Option<Look> {
    want_path(&icon.path(), color, spin, label, hint)
}

fn want_path(
    icon: &str,
    color: Color,
    spin: bool,
    label: &str,
    hint: &'static str,
) -> Option<Look> {
    Some(Look {
        icon: icon.to_owned().into(),
        color,
        spin,
        label: label.to_owned(),
        hint,
        opens: hint == OPEN_HINT,
    })
}

#[test]
fn look_follows_status() {
    const SYNC: &str = "Press to sync now";
    let at = |hour, minute| ClockTime::new(hour, minute);
    let cases = [
        (Status::Off, None),
        (
            Status::Syncing,
            want(
                IconName::ArrowCircle,
                Color::Accent,
                true,
                "Syncing settings…",
                SYNC,
            ),
        ),
        (
            Status::Ready,
            want_path(
                "icons/zenith_cloud_sync.svg",
                Color::Muted,
                false,
                "Settings sync is on",
                SYNC,
            ),
        ),
        (
            Status::Synced(at(12, 4)),
            want_path(
                "icons/zenith_cloud_sync.svg",
                Color::Muted,
                false,
                "Settings synced 12:04",
                SYNC,
            ),
        ),
        (
            Status::NeedsYou(NeedsYou::Conflict),
            want(
                IconName::Warning,
                Color::Warning,
                false,
                "Settings sync needs you: resolve a sync conflict",
                OPEN_HINT,
            ),
        ),
        (
            Status::NeedsYou(NeedsYou::SignInAgain),
            want(
                IconName::Warning,
                Color::Warning,
                false,
                "Settings sync needs you: sign in to GitHub again",
                OPEN_HINT,
            ),
        ),
        (
            Status::Failed(Failure::Network),
            want(
                IconName::XCircle,
                Color::Error,
                false,
                "Settings sync failed: could not reach GitHub",
                OPEN_HINT,
            ),
        ),
        (
            Status::RateLimited(at(12, 31)),
            want(
                IconName::Warning,
                Color::Warning,
                false,
                "Settings sync paused: GitHub rate limit, try again after 12:31",
                OPEN_HINT,
            ),
        ),
    ];
    for (status, expected) in cases {
        assert_eq!(look(&status), expected, "{status:?}");
    }
}

/// READY+: a watched world, loaded, the startup run done.
async fn ready_plus(cx: &mut TestAppContext) -> (World, Entity<SettingsSync>) {
    let world = World::watched(cx).await;
    world.store_state(STATE);
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SYNCED));
    (world, sync)
}

/// The events after READY+ (five entries).
fn since_ready(world: &World) -> Vec<String> {
    world.events().into_iter().skip(5).collect()
}

fn text(cx: &VisualTestContext, sync: &Entity<SettingsSync>) -> Option<String> {
    sync.read_with(cx, |sync, _| sync.tooltip())
}

#[gpui::test]
async fn item_shows_only_while_sync_is_on(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, false);
    let (_, cx) = item_window(cx);
    assert_eq!(cx.debug_bounds(SELECTOR), None);

    configure(cx, Some(true), None);
    assert!(cx.debug_bounds(SELECTOR).is_some());
    assert_eq!(text(cx, &sync).as_deref(), Some(READY));

    configure(cx, Some(false), None);
    assert_eq!(cx.debug_bounds(SELECTOR), None);

    // A failed sign-out stays visible while sync is off. It is a status change with no settings
    // update behind it.
    world.keychain.fail_next_read();
    sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds(SELECTOR).is_some());
}

#[gpui::test]
async fn click_action_and_enter_sync_when_ready(cx: &mut TestAppContext) {
    let (world, sync) = ready_plus(cx).await;
    let (_, cx) = item_window(cx);

    // (a) a click on the icon.
    let bounds = cx.debug_bounds(SELECTOR).expect("the item is drawn");
    cx.simulate_click(bounds.center(), Modifiers::none());
    assert_eq!(since_ready(&world), [G]);
    assert_eq!(text(cx, &sync).as_deref(), Some(SYNCED));

    // (b) the action, as the palette sends it.
    cx.dispatch_action(SyncNow);
    assert_eq!(since_ready(&world), [G, G]);
    assert_eq!(text(cx, &sync).as_deref(), Some(SYNCED));

    // (c) Tab to the icon, Enter. A keyboard click fires on key up; `simulate_keystrokes` only
    // sends the key down.
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").expect("a key"),
    });
    assert_eq!(since_ready(&world), [G, G, G]);
    assert_eq!(text(cx, &sync).as_deref(), Some(SYNCED));

    // (d) Space does the same.
    cx.simulate_keystrokes("space");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").expect("a key"),
    });
    assert_eq!(since_ready(&world), [G, G, G, G]);
    assert_eq!(text(cx, &sync).as_deref(), Some(SYNCED));
}

#[gpui::test]
async fn a_click_during_a_load_queues_a_run(cx: &mut TestAppContext) {
    // No watcher, so no run starts on its own: the one G can only come from the queued click.
    let world = World::new(cx);
    world.store_everything();
    let sync = start(cx, &world, true);
    sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K, G]);
    assert_eq!(tooltip(cx, &sync).as_deref(), Some(SYNCED));
}

#[gpui::test]
async fn sync_now_retries_a_failed_load(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.fs.fail_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S]);
    let (_, cx) = item_window(cx);
    assert_eq!(text(cx, &sync).as_deref(), Some(UNREADABLE));

    cx.dispatch_action(SyncNow);
    let events = world.events();
    assert_eq!(events[1..], [S, T, U, K]);
    assert_eq!(text(cx, &sync).as_deref(), Some(READY));
}

#[gpui::test]
async fn init_adds_one_icon_to_each_workspace(cx: &mut TestAppContext) {
    // Sync stays off: `Deps::system` uses the real Keychain.
    settings(cx, false);
    let icons = Arc::new(AtomicUsize::new(0));
    let counted = icons.clone();
    cx.update(|cx| {
        cx.observe_new(move |_: &mut SyncStatusItem, _, _| {
            counted.fetch_add(1, Ordering::SeqCst);
        })
        .detach();
    });
    let app_state = cx.update(AppState::test);
    cx.update(|cx| {
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        crate::init(cx);
    });
    let project = project::Project::test(app_state.fs.clone(), [], cx).await;
    let (multi, vcx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let workspace = multi.read_with(vcx, |multi, _| multi.workspace().clone());
    let found = workspace.read_with(vcx, |workspace, cx| {
        workspace
            .status_bar()
            .read(cx)
            .item_of_type::<SyncStatusItem>()
            .is_some()
    });
    assert!(found, "the status bar holds the icon");
    assert_eq!(icons.load(Ordering::SeqCst), 1);
}

#[gpui::test]
async fn init_wires_the_session_and_the_action(cx: &mut TestAppContext) {
    // Sync stays off: `Deps::system` uses the real Keychain.
    settings(cx, false);
    let requests = Arc::new(AtomicUsize::new(0));
    let counted = requests.clone();
    let http = FakeHttpClient::create(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        async { Ok(Response::builder().status(404).body(AsyncBody::empty())?) }
    });
    let fake_fs = FakeFs::new(cx.executor());
    let id_after_init = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            crate::init(cx);
            cx.global::<GlobalSettingsSync>().0.entity_id()
        })
    };
    cx.update(|cx| {
        <dyn Fs>::set_global(fake_fs, cx);
        cx.set_http_client(http);
    });
    let first = id_after_init(cx);
    let second = id_after_init(cx);
    assert_eq!(first, second);
    assert_eq!(tooltip(cx, &session(cx)), None);

    let (_, cx) = cx.add_window_view(|_, cx| SyncStatusItem::new(cx));
    let actions = cx.update(|window, cx| window.available_actions(cx));
    assert!(actions.iter().any(|action| action.as_any().is::<SyncNow>()));
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}

#[test]
fn text_follows_status() {
    let at = |hour, minute| ClockTime::new(hour, minute);
    assert_eq!(super::text(&Status::Off), None);
    assert_eq!(super::text(&Status::Syncing).as_deref(), Some("Syncing…"));
    assert_eq!(super::text(&Status::Ready).as_deref(), Some("Sync on"));
    assert_eq!(
        super::text(&Status::Synced(at(12, 4))).as_deref(),
        Some("Synced 12:04")
    );
    for need in ALL_NEEDS {
        let expected = match need {
            NeedsYou::SignIn | NeedsYou::SignInAgain => "Sync: sign in",
            _ => "Sync: needs you",
        };
        assert_eq!(
            super::text(&Status::NeedsYou(need)).as_deref(),
            Some(expected),
            "{need:?}"
        );
    }
    assert_eq!(
        super::text(&Status::RateLimited(at(12, 31))).as_deref(),
        Some("Sync paused")
    );
    for failure in ALL_FAILURES {
        assert_eq!(
            super::text(&Status::Failed(failure)).as_deref(),
            Some("Sync failed"),
            "{failure:?}"
        );
    }
}

const ALL_NEEDS: [NeedsYou; 13] = [
    NeedsYou::SignIn,
    NeedsYou::SignInAgain,
    NeedsYou::StateDamaged,
    NeedsYou::FinishSetup,
    NeedsYou::Passphrase,
    NeedsYou::KeychainNoAnswer,
    NeedsYou::OtherAccount,
    NeedsYou::Conflict,
    NeedsYou::ConfirmExec,
    NeedsYou::Rollback,
    NeedsYou::UpdateZenith,
    NeedsYou::GistGone,
    NeedsYou::TooManyFiles,
];

const ALL_FAILURES: [Failure; 11] = [
    Failure::Network,
    Failure::Unexpected,
    Failure::Keychain,
    Failure::StateUnreadable,
    Failure::Folder,
    Failure::RemoteInvalid,
    Failure::KeptChanging,
    Failure::Backup,
    Failure::LocalWrite,
    Failure::TooLarge,
    Failure::StateWrite,
];

fn every_status() -> Vec<Status> {
    let at = ClockTime::new(12, 4);
    [
        Status::Off,
        Status::Syncing,
        Status::Ready,
        Status::Synced(at),
    ]
    .into_iter()
    .chain(ALL_NEEDS.map(Status::NeedsYou))
    .chain([Status::RateLimited(at)])
    .chain(ALL_FAILURES.map(Status::Failed))
    .collect()
}

#[test]
fn title_look_off_invites_sign_in() {
    assert_eq!(
        title_look_for(&Status::Off),
        StatusIcon {
            path: "icons/person.svg".into(),
            color: Color::Default,
            spin: false,
            label: "Sign in to Settings Sync".into(),
        }
    );
    assert_eq!(
        title_look_for(&Status::Synced(ClockTime::new(12, 4))),
        StatusIcon {
            path: "icons/person.svg".into(),
            color: Color::Default,
            spin: false,
            label: "Settings synced 12:04".into(),
        }
    );
    assert_eq!(
        title_look_for(&Status::Ready),
        StatusIcon {
            path: "icons/person.svg".into(),
            color: Color::Default,
            spin: false,
            label: "Settings sync is on".into(),
        }
    );
    assert_eq!(
        title_look_for(&Status::Failed(Failure::Network)),
        StatusIcon {
            path: "icons/x_circle.svg".into(),
            color: Color::Error,
            spin: false,
            label: "Settings sync failed: could not reach GitHub".into(),
        }
    );
    assert_eq!(
        title_look_for(&Status::NeedsYou(NeedsYou::SignIn)).path,
        "icons/warning.svg"
    );
    assert_eq!(
        title_look_for(&Status::RateLimited(ClockTime::new(12, 31))).path,
        "icons/warning.svg"
    );
    let syncing = title_look_for(&Status::Syncing);
    assert!(syncing.spin);
    assert_eq!(syncing.path, "icons/arrow_circle.svg");
}

#[gpui::test]
async fn title_look_none_without_session(cx: &mut TestAppContext) {
    assert_eq!(cx.update(|cx| title_look(cx)), None);
}

#[gpui::test]
async fn title_look_follows_the_session(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let _sync = start(cx, &world, false);
    // A session that is off: the invitation to sign in.
    assert_eq!(
        cx.update(|cx| title_look(cx)).map(|icon| icon.label),
        Some("Sign in to Settings Sync".into())
    );
    configure(cx, Some(true), None);
    assert_eq!(
        cx.update(|cx| title_look(cx)).map(|icon| icon.label),
        Some(READY.into())
    );
}

#[gpui::test]
async fn text_drops_below_900(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let _sync = start(cx, &world, true);
    let (_, cx) = item_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds(TEXT_SELECTOR).is_some());
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(600.)));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds(TEXT_SELECTOR), None);
    assert!(cx.debug_bounds(SELECTOR).is_some());
    // The breakpoint itself shows the words.
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(600.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds(TEXT_SELECTOR).is_some());
}

#[gpui::test]
async fn off_draws_no_text(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let _sync = start(cx, &world, false);
    let (_, cx) = item_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds(TEXT_SELECTOR), None);
    assert_eq!(cx.debug_bounds(SELECTOR), None);
}

#[test]
fn no_label_names_the_upstream_editor() {
    for status in every_status() {
        let look = title_look_for(&status);
        let mut words = vec![look.label.to_string()];
        words.extend(super::text(&status));
        words.extend(super::look(&status).map(|look| look.hint.to_owned()));
        for word in words {
            assert!(!word.to_lowercase().contains("zed"), "{status:?}: {word}");
        }
    }
}

/// Fails to compile when a `NeedsYou` variant is added without a row in `ALL_NEEDS`.
fn need_slot(need: NeedsYou) -> usize {
    match need {
        NeedsYou::SignIn => 0,
        NeedsYou::SignInAgain => 1,
        NeedsYou::StateDamaged => 2,
        NeedsYou::FinishSetup => 3,
        NeedsYou::Passphrase => 4,
        NeedsYou::KeychainNoAnswer => 5,
        NeedsYou::OtherAccount => 6,
        NeedsYou::Conflict => 7,
        NeedsYou::ConfirmExec => 8,
        NeedsYou::Rollback => 9,
        NeedsYou::UpdateZenith => 10,
        NeedsYou::GistGone => 11,
        NeedsYou::TooManyFiles => 12,
    }
}

/// Fails to compile when a `Failure` variant is added without a row in `ALL_FAILURES`.
fn failure_slot(failure: Failure) -> usize {
    match failure {
        Failure::Network => 0,
        Failure::Unexpected => 1,
        Failure::Keychain => 2,
        Failure::StateUnreadable => 3,
        Failure::Folder => 4,
        Failure::RemoteInvalid => 5,
        Failure::KeptChanging => 6,
        Failure::Backup => 7,
        Failure::LocalWrite => 8,
        Failure::TooLarge => 9,
        Failure::StateWrite => 10,
    }
}

#[test]
fn the_status_lists_cover_every_variant() {
    let needs: Vec<usize> = ALL_NEEDS.into_iter().map(need_slot).collect();
    assert_eq!(needs, (0..13).collect::<Vec<_>>());
    let failures: Vec<usize> = ALL_FAILURES.into_iter().map(failure_slot).collect();
    assert_eq!(failures, (0..11).collect::<Vec<_>>());
}

#[test]
fn aria_label_starts_with_the_visible_words() {
    assert_eq!(aria_label(&Status::Off), None);
    for status in every_status().into_iter().filter(|s| *s != Status::Off) {
        let spoken = aria_label(&status).expect("sync is on");
        let words = super::text(&status).expect("sync is on");
        assert!(
            spoken.starts_with(&words),
            "{status:?}: {spoken:?} does not start with {words:?}"
        );
        assert!(!spoken.to_lowercase().contains("zed"), "{spoken}");
    }
}

#[test]
fn aria_label_follows_status() {
    let at = |hour, minute| ClockTime::new(hour, minute);
    let spoken = |status: Status| aria_label(&status).map(|label| label.to_string());
    let cases = [
        (Status::Syncing, "Syncing… your settings"),
        (Status::Ready, "Sync on: settings sync is running"),
        (
            Status::Synced(at(12, 4)),
            "Synced 12:04: settings are up to date",
        ),
        (
            Status::NeedsYou(NeedsYou::SignIn),
            "Sync: sign in with GitHub",
        ),
        (
            Status::NeedsYou(NeedsYou::SignInAgain),
            "Sync: sign in to GitHub again",
        ),
        (
            Status::NeedsYou(NeedsYou::Conflict),
            "Sync: needs you, resolve a sync conflict",
        ),
        (
            Status::NeedsYou(NeedsYou::KeychainNoAnswer),
            "Sync: needs you, the Keychain did not answer",
        ),
        (
            Status::RateLimited(at(12, 31)),
            "Sync paused: GitHub rate limit, try again after 12:31",
        ),
        (
            Status::Failed(Failure::Network),
            "Sync failed: could not reach GitHub",
        ),
    ];
    for (status, expected) in cases {
        assert_eq!(spoken(status).as_deref(), Some(expected), "{status:?}");
    }
}

/// What a screen reader gets for the item: its button's name starts with the words on screen.
#[gpui::test]
async fn the_item_button_is_named_from_its_visible_words(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let _sync = start(cx, &world, true);
    let (_, cx) = item_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
    let buttons: Vec<String> = tree["nodes"]
        .as_object()
        .expect("nodes")
        .values()
        .map(|node| &node["aria"])
        .filter(|aria| aria["role"] == "Button")
        .filter_map(|aria| aria["label"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(buttons, ["Sync on: settings sync is running"]);
}

/// Reads `title_look` while it renders, as the title bar does, and notes what it saw.
struct TitleProbe(Arc<std::sync::Mutex<Vec<Option<String>>>>);

impl Render for TitleProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let seen = title_look(cx).map(|icon| icon.label.to_string());
        self.0.lock().expect("lock").push(seen);
        div()
    }
}

/// The title bar has no observer on the session: it repaints because `title_look` reads the
/// session while the bar renders and `set_status` notifies. No `window.refresh()` below.
#[gpui::test]
async fn a_view_reading_title_look_repaints_on_a_status_change(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    let _sync = start(cx, &world, false);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    let (_, cx) = cx.add_window_view(move |_, _| TitleProbe(log));
    cx.run_until_parked();
    let last = |seen: &Arc<std::sync::Mutex<Vec<Option<String>>>>| {
        seen.lock().expect("lock").last().cloned().flatten()
    };
    assert_eq!(last(&seen).as_deref(), Some("Sign in to Settings Sync"));

    configure(cx, Some(true), None);
    assert_eq!(last(&seen).as_deref(), Some(READY));

    configure(cx, Some(false), None);
    assert_eq!(last(&seen).as_deref(), Some("Sign in to Settings Sync"));
}

#[test]
fn only_problems_keep_their_words_at_every_width() {
    let at = ClockTime::new(12, 4);
    for status in [Status::Syncing, Status::Ready, Status::Synced(at)] {
        assert!(!text_always(&status), "{status:?}");
    }
    for need in ALL_NEEDS {
        assert!(text_always(&Status::NeedsYou(need)), "{need:?}");
    }
    assert!(text_always(&Status::RateLimited(at)));
    for failure in ALL_FAILURES {
        assert!(text_always(&Status::Failed(failure)), "{failure:?}");
    }
}

#[gpui::test]
async fn a_synced_item_drops_its_words_below_900(cx: &mut TestAppContext) {
    let (_world, _sync) = ready_plus(cx).await;
    let (_, cx) = item_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds(TEXT_SELECTOR).is_some(), "synced, wide");
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(600.)));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds(TEXT_SELECTOR), None, "synced, narrow");
}

#[gpui::test]
async fn a_failed_item_shows_its_words_at_850(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.store_everything();
    world.fs.fail_next_read();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    let (_, cx) = item_window(cx);
    assert_eq!(text(cx, &sync).as_deref(), Some(UNREADABLE));
    for width in [1200., 850.] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(600.)));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds(TEXT_SELECTOR).is_some(),
            "failed at {width}"
        );
    }
}
