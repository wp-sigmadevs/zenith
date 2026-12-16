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
const SYNCED: &str = "Settings synced 12:29";
const READY: &str = "Settings sync is on";
const UNREADABLE: &str = "Settings sync failed: could not read the sync state file";

const OPEN_HINT: &str = "Press to open Settings Sync";

fn want(icon: IconName, color: Color, spin: bool, label: &str, hint: &'static str) -> Option<Look> {
    Some(Look {
        icon,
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
            want(
                IconName::Check,
                Color::Muted,
                false,
                "Settings sync is on",
                SYNC,
            ),
        ),
        (
            Status::Synced(at(12, 4)),
            want(
                IconName::Check,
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
