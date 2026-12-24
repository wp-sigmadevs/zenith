use std::{cell::Cell, rc::Rc, time::Duration};

use fs::Fs;
use gpui::{
    ClipboardItem, Entity, FocusHandle, InputEvent as _, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, Role, TestAppContext, VisualTestContext, point,
};
use settings::SettingsStore;
use workspace::Workspace;

use super::steps::{CREATE_BODY, Entry, MIN_HINT, cancel_hint, create_entry, join_entry};
use super::*;
use crate::{
    Open, Setup, SetupError, SignInFailure, derive_key,
    device_flow::VERIFICATION_URI,
    github::{GIST_DESCRIPTION, GIST_FILE},
    keychain::key_entry,
    status::{ClockTime, Failure, NeedsYou, Status},
    test_support::{
        Answer, G, GIST_ID, P, STATE, SYNC_ID, USER, World, bases, configure, one_at_a_time,
        remote, sealed_with, sealed_with_salt, session, start, tooltip,
    },
};

const CODE: &str = r#"{"device_code":"dev_CODE_1","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#;
const SHORT_CODE: &str = r#"{"device_code":"dev_CODE_1","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":32,"interval":5}"#;
const TOKEN_OK: &str = r#"{"access_token":"gho_SECRET","token_type":"bearer","scope":"gist"}"#;
const DENIED: &str = r#"{"error":"access_denied"}"#;
const LIST_GET: &str = "GET https://api.github.com/gists?";
const USER_CODE: &str = "WDJB-MJHT";
const PENDING: &str = r#"{"error":"authorization_pending"}"#;
const SIGN_IN: &str = "Settings sync needs you: sign in with GitHub";
const DAMAGED: &str = "Settings sync needs you: the sync state file is damaged";
const FINISH: &str = "Settings sync needs you: finish setting up sync";
const SYNCED: &str = "Settings sync is on";

struct Fx {
    world: World,
    sync: Entity<SettingsSync>,
    workspace: Entity<Workspace>,
}

/// Binds the real keymap files, as the app does: Tab and Esc come from them.
fn bind_keymaps(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        for json in [
            include_str!("../../../../assets/keymaps/default-macos.json"),
            include_str!("../../../../assets/keymaps/zenith.json"),
        ] {
            let bindings = match settings::KeymapFile::load(json, cx) {
                settings::KeymapFileLoadResult::Success { key_bindings }
                | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                    key_bindings
                }
                settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                    panic!("{error:#}")
                }
            };
            cx.bind_keys(bindings);
        }
    });
}

/// A workspace window with the status icon in its bar and the `Open` action, over a session
/// started on `world` (after `prepare` stored what the test needs).
async fn fixture(
    cx: &mut TestAppContext,
    enabled: bool,
    prepare: impl FnOnce(&World),
) -> (Fx, &mut VisualTestContext) {
    let world = World::new(cx);
    prepare(&world);
    let sync = start(cx, &world, enabled);
    cx.run_until_parked();
    cx.update(crate::status_item::init);
    // The passphrase fields are the app's real editors, as in the app.
    cx.update(editor::init);
    let (workspace, cx) = World::workspace_window(cx).await;
    bind_keymaps(cx);
    (
        Fx {
            world,
            sync,
            workspace,
        },
        cx,
    )
}

fn modal(fx: &Fx, cx: &mut VisualTestContext) -> Option<Entity<SettingsSyncModal>> {
    fx.workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<SettingsSyncModal>(cx)
    })
}

fn shown(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.debug_bounds(id).is_some()
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} is not shown"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

fn focused(cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
    cx.update(|window, _| handle.is_focused(window))
}

/// The role and label of the accessibility node that holds focus (the close button has no focus
/// handle of ours, so this is how a test sees focus on it).
fn focused_node(cx: &mut VisualTestContext) -> Option<(String, String)> {
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
    let node = &tree["nodes"][tree["gpui_focus"].as_str()?]["aria"];
    Some((
        node["role"].as_str()?.to_owned(),
        node["label"].as_str()?.to_owned(),
    ))
}

/// Focus is on the frame's Close button.
fn assert_close_focused(cx: &mut VisualTestContext, when: &str) {
    assert_eq!(
        focused_node(cx),
        Some(("Button".to_owned(), "Close".to_owned())),
        "{when}"
    );
}

fn open(fx: &Fx, cx: &mut VisualTestContext) -> Entity<SettingsSyncModal> {
    cx.dispatch_action(Open);
    cx.run_until_parked();
    modal(fx, cx).expect("the dialog is open")
}

fn status_of(cx: &mut VisualTestContext, fx: &Fx) -> Status {
    fx.sync.read_with(cx, |sync, _| *sync.status())
}

const ICON: &str = "zenith-settings-sync-status";

/// Whether the workspace shows the app toast with this id (the list is process-wide: a test that
/// reads it starts from `workspace_window`, which empties it).
fn has_note<Id: 'static>(fx: &Fx, cx: &mut VisualTestContext) -> bool {
    let id = workspace::notifications::NotificationId::unique::<Id>();
    fx.workspace
        .read_with(cx, |workspace, _| workspace.has_notification(&id))
}

/// The description of the one `Status` node with this name, `None` when it has none.
fn status_description(cx: &mut VisualTestContext, label: &str) -> Option<String> {
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
    let found: Vec<_> = tree["nodes"]
        .as_object()
        .expect("nodes")
        .values()
        .map(|node| node["aria"].clone())
        .filter(|aria| aria["role"] == "Status" && aria["label"] == label)
        .collect();
    assert_eq!(found.len(), 1, "one Status called {label}");
    found[0]["description"].as_str().map(str::to_owned)
}

#[test]
fn status_row_role_and_label() {
    let at = ClockTime::new(12, 4);
    assert_eq!(status_row(&Status::Off), None);
    for (status, role, label) in [
        (Status::Ready, Role::Status, "Settings sync is on"),
        (Status::Syncing, Role::Status, "Syncing settings…"),
        (Status::Synced(at), Role::Status, "Synced at 12:04"),
        (
            Status::NeedsYou(NeedsYou::Conflict),
            Role::Status,
            "Settings sync needs you: resolve a sync conflict",
        ),
        (
            Status::RateLimited(at),
            Role::Status,
            "Settings sync paused: GitHub rate limit, try again after 12:04",
        ),
        (
            Status::Failed(Failure::Network),
            Role::Alert,
            "Settings sync failed: could not reach GitHub",
        ),
    ] {
        assert_eq!(status_row(&status), Some((role, label.to_owned())));
    }
}

#[test]
fn buttons_follow_the_status() {
    let at = ClockTime::new(12, 4);
    let only = |set: fn(&mut Buttons)| {
        let mut buttons = Buttons::default();
        set(&mut buttons);
        buttons
    };
    let cases = [
        (Status::Off, only(|b| b.turn_on = true)),
        (Status::Ready, only(|b| b.sync_now = true)),
        (Status::Syncing, only(|b| b.sync_now = true)),
        (Status::Synced(at), only(|b| b.sync_now = true)),
        (
            Status::NeedsYou(NeedsYou::SignIn),
            only(|b| b.sign_in = true),
        ),
        (
            Status::NeedsYou(NeedsYou::SignInAgain),
            only(|b| b.sign_in = true),
        ),
        (
            Status::NeedsYou(NeedsYou::OtherAccount),
            only(|b| {
                b.sign_in = true;
                b.set_up_again = true;
            }),
        ),
        (
            Status::NeedsYou(NeedsYou::StateDamaged),
            only(|b| b.set_up_again = true),
        ),
        (
            Status::NeedsYou(NeedsYou::KeychainNoAnswer),
            only(|b| b.try_again = true),
        ),
        (
            Status::NeedsYou(NeedsYou::UpdateZenith),
            only(|b| b.try_again = true),
        ),
        (
            Status::NeedsYou(NeedsYou::TooManyFiles),
            only(|b| b.try_again = true),
        ),
        (Status::NeedsYou(NeedsYou::Conflict), Buttons::default()),
        (Status::RateLimited(at), only(|b| b.try_again = true)),
        (
            Status::Failed(Failure::Network),
            only(|b| b.try_again = true),
        ),
        (
            Status::Failed(Failure::StateUnreadable),
            only(|b| {
                b.try_again = true;
                b.set_up_again = true;
            }),
        ),
    ];
    for (status, expected) in cases {
        assert_eq!(buttons(&status, false), expected, "{status:?}");
    }
    assert!(buttons(&Status::Ready, true).sign_out);
    assert!(!buttons(&Status::Ready, false).sign_out);
}

#[gpui::test]
async fn open_from_the_palette_and_the_icon(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(SIGN_IN));
    assert!(modal(&fx, cx).is_none());

    // The palette's action.
    open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-sign-in"));
    // A second `Open` keeps the dialog it has; `toggle_modal` would have hidden it.
    cx.dispatch_action(Open);
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_some());

    // Esc closes it; the icon opens it again, and sends no `SyncNow` (that would reload).
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    let events = fx.world.events().len();
    click(cx, ICON);
    assert!(modal(&fx, cx).is_some());
    assert_eq!(fx.world.events().len(), events);
}

#[gpui::test]
async fn the_icon_syncs_when_ready_and_opens_the_dialog_otherwise(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(SYNCED));
    let events = fx.world.events().len();
    click(cx, ICON);
    assert!(modal(&fx, cx).is_none());
    assert!(fx.world.events().len() > events, "the click synced");
}

#[gpui::test]
async fn sign_in_is_offered_only_when_not_ready(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    assert!(!shown(cx, "zenith-settings-sync-sign-in"));
    assert!(shown(cx, "zenith-settings-sync-sync-now"));
    assert!(shown(cx, "zenith-settings-sync-sign-out"));

    // Signing out leaves the sign-in, with the notice that says what was removed.
    click(cx, "zenith-settings-sync-sign-out");
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::SignIn));
    assert!(shown(cx, "zenith-settings-sync-sign-in"));
    assert!(!shown(cx, "zenith-settings-sync-sign-out"));
    assert!(has_note::<SignedOutNote>(&fx, cx));
}

#[gpui::test]
async fn the_sign_out_notice_shows_once(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    click(cx, "zenith-settings-sync-sign-out");
    assert!(has_note::<SignedOutNote>(&fx, cx));

    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    open(&fx, cx);
    // The reopened dialog has no notice to describe: the toast is the only place it was said.
    assert_eq!(
        status_description(cx, crate::dialog::section::SIGNED_OUT_SPOKEN),
        None,
        "the reopened dialog describes nothing"
    );
    assert!(shown(cx, "zenith-settings-sync-sign-in"));
}

#[gpui::test]
async fn the_signed_in_dialog_names_the_account(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-account"));
    assert!(shown(cx, "zenith-settings-sync-never"));
    assert!(!shown(cx, "zenith-settings-sync-body"));
    let login = fx
        .sync
        .read_with(cx, |sync, _| sync.login().map(str::to_owned));
    assert_eq!(login.as_deref(), Some("octo-cat"));
}

#[gpui::test]
async fn opening_on_needs_you_focuses_the_status_row(cx: &mut TestAppContext) {
    // A Mac that synced before (state file, no token): the signed-out pill is the status row.
    let (fx, cx) = fixture(cx, true, |world| world.store_state(STATE)).await;
    let dialog = open(&fx, cx);
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &handle));
}

#[gpui::test]
async fn opening_on_a_quiet_status_leaves_focus_alone(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(!focused(cx, &handle));
}

#[gpui::test]
async fn opening_while_off_focuses_turn_on(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    let dialog = open(&fx, cx);
    let handle = dialog.read_with(cx, |dialog, _| dialog.turn_on_focus.clone());
    assert!(focused(cx, &handle));
}

/// The focused button goes away or is disabled by its own action: focus lands on the status row,
/// where the new status is read.
#[gpui::test]
async fn focus_follows_the_status_after_sync_now(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    let (button, row) = dialog.read_with(cx, |dialog, _| {
        (dialog.sync_now_focus.clone(), dialog.status_focus.clone())
    });
    cx.update(|window, cx| button.focus(window, cx));
    assert!(focused(cx, &button));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(focused(cx, &row));
}

/// A first-time user (no state file) who presses Turn on is signed out with no pill: focus rests on
/// the Sign in button, the one control that answers the status.
#[gpui::test]
async fn a_first_time_turn_on_lands_on_sign_in(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    let fake = cx.update(|_, cx| <dyn Fs>::global(cx)).as_fake();
    fake.create_dir(paths::settings_file().parent().expect("a folder"))
        .await
        .expect("settings folder");
    fake.insert_file(paths::settings_file(), b"{}".to_vec())
        .await;
    let dialog = open(&fx, cx);
    let (button, sign_in) = dialog.read_with(cx, |dialog, _| {
        (dialog.turn_on_focus.clone(), dialog.sign_in_focus.clone())
    });
    assert!(focused(cx, &button));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    // The app's settings watcher applies the written file; the test does it by hand.
    let text = fake
        .load(paths::settings_file())
        .await
        .expect("the settings file");
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            _ = store.set_user_settings(&text, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::SignIn));
    assert!(!shown(cx, "zenith-settings-sync-signed-out"), "no pill");
    assert!(shown(cx, "zenith-settings-sync-sign-in"));
    assert!(focused(cx, &sign_in), "focus lands on Sign in");
}

#[gpui::test]
async fn focus_follows_the_status_after_turn_on(cx: &mut TestAppContext) {
    // A Mac that synced before (state file, no token): after Turn on the pill is the status row.
    let (fx, cx) = fixture(cx, false, |world| world.store_state(STATE)).await;
    let fake = cx.update(|_, cx| <dyn Fs>::global(cx)).as_fake();
    fake.create_dir(paths::settings_file().parent().expect("a folder"))
        .await
        .expect("settings folder");
    fake.insert_file(paths::settings_file(), b"{}".to_vec())
        .await;
    let dialog = open(&fx, cx);
    let (button, row) = dialog.read_with(cx, |dialog, _| {
        (dialog.turn_on_focus.clone(), dialog.status_focus.clone())
    });
    assert!(focused(cx, &button));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    // The app's settings watcher applies the written file; the test does it by hand.
    let text = fake
        .load(paths::settings_file())
        .await
        .expect("the settings file");
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            _ = store.set_user_settings(&text, cx);
        })
    });
    cx.run_until_parked();
    assert_ne!(status_of(cx, &fx), Status::Off);
    assert!(focused(cx, &row));
}

#[gpui::test]
async fn sync_now_button_runs_a_sync(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    let events = fx.world.events().len();
    click(cx, "zenith-settings-sync-sync-now");
    assert_eq!(fx.world.events()[events..], [G]);
}

#[gpui::test]
async fn try_again_loads_a_failed_session(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_everything();
        world.fs.fail_next_read();
    })
    .await;
    assert_eq!(
        tooltip(cx, &fx.sync).as_deref(),
        Some("Settings sync failed: could not read the sync state file")
    );
    open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-try-again"));
    assert!(!shown(cx, "zenith-settings-sync-sync-now"));
    click(cx, "zenith-settings-sync-try-again");
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(SYNCED));
}

#[gpui::test]
async fn set_up_again_unlinks(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_state("{");
        world.store_token();
        world.store_key();
    })
    .await;
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(DAMAGED));
    // After the unlink the dialog finishes setup by itself: the link check, then the gist list.
    fx.world.http.queue(Answer::user(USER));
    queue_list(&fx, &[]);
    let dialog = open(&fx, cx);
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &handle));

    cx.simulate_keystrokes("tab enter");
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(FINISH));
    assert!(matches!(setup_of(cx, &fx), Setup::Create { .. }));
    assert!(fx.world.fs.get(&fx.world.state_path()).is_none());
}

#[gpui::test]
async fn turn_on_writes_the_setting(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    let fake = cx.update(|_, cx| <dyn Fs>::global(cx)).as_fake();
    fake.create_dir(paths::settings_file().parent().expect("a folder"))
        .await
        .expect("settings folder");
    fake.insert_file(paths::settings_file(), b"{}".to_vec())
        .await;

    open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-turn-on"));
    assert!(!shown(cx, "zenith-settings-sync-status-row"));
    click(cx, "zenith-settings-sync-turn-on");
    let text = fake
        .load(paths::settings_file())
        .await
        .expect("the settings file");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["zenith"]["sync"]["enabled"], true, "{text}");
}

#[gpui::test]
async fn tab_cycles_the_section(cx: &mut TestAppContext) {
    // Another account: the sign-in and "Set up again" both show.
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_everything();
        world
            .http
            .queue(Answer::user(r#"{"login":"someone","id":999}"#));
    })
    .await;
    assert_eq!(
        tooltip(cx, &fx.sync).as_deref(),
        Some("Settings sync needs you: this Mac syncs with a different GitHub account")
    );
    let dialog = open(&fx, cx);
    let handles = dialog.read_with(cx, |dialog, _| {
        [
            dialog.status_focus.clone(),
            dialog.sign_out_focus.clone(),
            dialog.set_up_again_focus.clone(),
            dialog.sign_in_focus.clone(),
        ]
    });
    let details = dialog.read_with(cx, |dialog, _| dialog.details_focus.clone());
    assert!(focused(cx, &handles[0]));
    // The four kind checkboxes (no handle of their own) come first (56.6e-5c), then Details. The
    // gist link does not: this Mac is signed in to another account, so it is not linked here.
    for _ in 0..4 {
        cx.simulate_keystrokes("tab");
        assert!(
            !handles.iter().any(|handle| focused(cx, handle)),
            "a kind checkbox comes next"
        );
    }
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &details), "then Details");
    // Forward from the status row through the buttons, past the close button, and round.
    for (at, what) in [
        (1, "Sign out"),
        (2, "Set up again"),
        (3, "Sign in with GitHub"),
    ] {
        cx.simulate_keystrokes("tab");
        assert!(focused(cx, &handles[at]), "{what} comes next");
    }
    cx.simulate_keystrokes("tab");
    assert!(
        !handles.iter().any(|handle| focused(cx, handle)),
        "then the close button"
    );
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &handles[0]), "and round to the status row");
    cx.simulate_keystrokes("shift-tab shift-tab");
    assert!(
        focused(cx, &handles[3]),
        "backwards wraps to the last button"
    );
}

#[gpui::test]
async fn escape_closes_and_cancels_a_step(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    for body in [CODE, PENDING, PENDING, PENDING] {
        fx.world.http.queue(Answer::user(body));
    }
    fx.sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
    assert!(matches!(
        fx.sync.read_with(cx, |sync, _| sync.setup().clone()),
        Setup::Code { .. }
    ));
    let requests = fx.world.http.count();

    open(&fx, cx);
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(
        fx.sync.read_with(cx, |sync, _| sync.setup().clone()),
        Setup::None
    );
    // The poll is stopped: no request goes out however long we wait.
    cx.executor().advance_clock(Duration::from_secs(900));
    cx.run_until_parked();
    assert_eq!(fx.world.http.count(), requests);
    assert_eq!(tooltip(cx, &session(cx)).as_deref(), Some(SIGN_IN));
}

// 56.6b: the sign-in code, a failed sign-in, the automatic finish and the gist choice.

fn queue(fx: &Fx, bodies: &[&'static str]) {
    for body in bodies {
        fx.world.http.queue(Answer::user(body));
    }
}

fn list_entry(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "description": GIST_DESCRIPTION,
        "owner": { "login": "octo-cat" },
        "files": { GIST_FILE: {} },
        "updated_at": "2026-12-15T10:00:00Z",
    })
}

/// The answer to the gist list.
fn queue_list(fx: &Fx, ids: &[&str]) {
    let page: Vec<_> = ids.iter().map(|id| list_entry(id)).collect();
    fx.world
        .http
        .queue(Answer::json(serde_json::Value::Array(page).to_string()));
}

fn list_gets(fx: &Fx) -> usize {
    fx.world
        .events()
        .iter()
        .filter(|event| event.starts_with(LIST_GET))
        .count()
}

fn wait(cx: &mut VisualTestContext, secs: u64) {
    cx.executor().advance_clock(Duration::from_secs(secs));
    cx.run_until_parked();
}

fn setup_of(cx: &mut VisualTestContext, fx: &Fx) -> Setup {
    fx.sync.read_with(cx, |sync, _| sync.setup().clone())
}

/// Opens the dialog and presses `Sign in with GitHub`; the code answers at once.
fn begin_sign_in(fx: &Fx, cx: &mut VisualTestContext) -> Entity<SettingsSyncModal> {
    let dialog = open(fx, cx);
    click(cx, "zenith-settings-sync-sign-in");
    dialog
}

/// A full sign-in in the open dialog: code, one poll, token, link check, then `ids` listed.
fn sign_in_and_list(fx: &Fx, cx: &mut VisualTestContext, ids: &[&str]) {
    queue(fx, &[CODE, PENDING, TOKEN_OK, USER]);
    queue_list(fx, ids);
    click(cx, "zenith-settings-sync-sign-in");
    wait(cx, 10);
}

fn clipboard_text(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui::test]
async fn code_step_copies_and_opens(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    queue(&fx, &[CODE, PENDING]);
    let dialog = begin_sign_in(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-code"));
    assert!(!shown(cx, "zenith-settings-sync-sign-in"));
    assert_eq!(
        dialog.read_with(cx, |dialog, _| dialog.code.map(|code| code.minutes)),
        Some(15)
    );
    assert_eq!(clipboard_text(cx), None);

    click(cx, "zenith-settings-sync-copy");
    assert_eq!(clipboard_text(cx).as_deref(), Some(USER_CODE));
    assert_eq!(cx.opened_url(), None);

    // `Open github.com` opens the page and copies the code again.
    cx.write_to_clipboard(ClipboardItem::new_string("other".to_owned()));
    click(cx, "zenith-settings-sync-open-github");
    assert_eq!(cx.opened_url().as_deref(), Some(VERIFICATION_URI));
    assert_eq!(clipboard_text(cx).as_deref(), Some(USER_CODE));
}

#[gpui::test]
async fn the_minutes_are_fixed_when_the_code_shows(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    queue(&fx, &[CODE]);
    queue(&fx, &[PENDING; 70]);
    let dialog = begin_sign_in(&fx, cx);
    wait(cx, 300);
    // A redraw five minutes on says the same: nothing ticks.
    fx.sync.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(matches!(setup_of(cx, &fx), Setup::Code { .. }));
    assert_eq!(
        dialog.read_with(cx, |dialog, _| dialog.code.map(|code| code.minutes)),
        Some(15)
    );
}

#[gpui::test]
async fn code_step_takes_focus_and_keys(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    queue(&fx, &[CODE, PENDING]);
    let dialog = begin_sign_in(&fx, cx);
    let [cancel, copy, open_github] = dialog.read_with(cx, |dialog, _| {
        [
            dialog.cancel_focus.clone(),
            dialog.copy_focus.clone(),
            dialog.open_github_focus.clone(),
        ]
    });
    // The button that answers the step has focus; Tab runs Close, Cancel, Copy, Copy code and open
    // GitHub, round.
    assert!(focused(cx, &open_github));
    cx.simulate_keystrokes("tab");
    assert_close_focused(cx, "round to the frame's Close button");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &cancel), "then Cancel");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &copy));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &open_github));
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &copy));

    cx.simulate_keystrokes("enter");
    assert_eq!(clipboard_text(cx).as_deref(), Some(USER_CODE));
}

#[gpui::test]
async fn escape_on_the_code_step_stops_polling(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    // Only the code is queued: a poll that still ran would be a request, and is counted.
    queue(&fx, &[CODE]);
    begin_sign_in(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-code"));
    let requests = fx.world.http.count();

    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
    wait(cx, 900);
    assert_eq!(fx.world.http.count(), requests);

    // The Cancel button ends it the same way.
    queue(&fx, &[CODE]);
    begin_sign_in(&fx, cx);
    let requests = fx.world.http.count();
    click(cx, "zenith-settings-sync-cancel");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
    wait(cx, 900);
    assert_eq!(fx.world.http.count(), requests);
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(SIGN_IN));
}

#[gpui::test]
async fn expired_offers_try_again_denied_does_not(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;

    // Denied on GitHub: only Close.
    queue(&fx, &[CODE, DENIED]);
    let dialog = begin_sign_in(&fx, cx);
    wait(cx, 6);
    assert_eq!(
        setup_of(cx, &fx),
        Setup::SignInFailed(SignInFailure::Denied)
    );
    assert!(shown(cx, "zenith-settings-sync-close"));
    assert!(!shown(cx, "zenith-settings-sync-try-again"));
    let close = dialog.read_with(cx, |dialog, _| dialog.close_focus.clone());
    assert!(focused(cx, &close));
    click(cx, "zenith-settings-sync-close");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);

    // The code ran out: Try again asks for a new one.
    queue(&fx, &[SHORT_CODE]);
    queue(&fx, &[PENDING; 6]);
    let before = fx.world.http.count();
    let dialog = begin_sign_in(&fx, cx);
    wait(cx, 40);
    // The code, then polls at 5 to 30 s (the 32 s limit is not on a tick); every queued answer
    // was used, so nothing is left to answer the next code.
    assert_eq!(fx.world.http.count(), before + 1 + 6);
    assert_eq!(
        setup_of(cx, &fx),
        Setup::SignInFailed(SignInFailure::Expired)
    );
    assert!(shown(cx, "zenith-settings-sync-try-again"));
    assert!(!shown(cx, "zenith-settings-sync-sign-in"));
    let try_again = dialog.read_with(cx, |dialog, _| dialog.try_again_focus.clone());
    assert!(focused(cx, &try_again));

    queue(&fx, &[CODE, PENDING]);
    click(cx, "zenith-settings-sync-try-again");
    assert!(matches!(setup_of(cx, &fx), Setup::Code { .. }));
    assert!(shown(cx, "zenith-settings-sync-code"));
}

#[gpui::test]
async fn after_sign_in_the_dialog_finishes_setup(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    let dialog = open(&fx, cx);
    sign_in_and_list(&fx, cx, &[]);
    // Nobody pressed anything after the token: the dialog listed the gists itself, once.
    assert_eq!(list_gets(&fx), 1);
    assert_eq!(
        setup_of(cx, &fx),
        Setup::Create {
            login: "octo-cat".to_owned(),
            error: None
        }
    );
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(FINISH));
    // The code step is gone and focus rests in the Create step's first field (56.6c; it was the
    // status row while Create drew the plain dialog).
    assert!(!shown(cx, "zenith-settings-sync-code"));
    let field = dialog.read_with(cx, |dialog, _| {
        dialog.pass.as_ref().expect("fields").focus[0].clone()
    });
    assert!(focused(cx, &field));
    // Further redraws do not list again.
    fx.sync.update(cx, |_, cx| cx.notify());
    wait(cx, 60);
    assert_eq!(list_gets(&fx), 1);
}

#[gpui::test]
async fn a_cancelled_step_is_not_reopened(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    open(&fx, cx);
    sign_in_and_list(&fx, cx, &[]);
    assert_eq!(list_gets(&fx), 1);

    // The step is closed behind the dialog's back: it stays closed however often it redraws.
    fx.sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    wait(cx, 60);
    fx.sync.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(list_gets(&fx), 1);
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(FINISH));

    // Esc closes the dialog (and the step); nothing starts again.
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    wait(cx, 60);
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(list_gets(&fx), 1);
}

#[gpui::test]
async fn opening_on_finish_setup_starts_it(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(FINISH));
    assert_eq!(list_gets(&fx), 0);
    queue_list(&fx, &[]);
    open(&fx, cx);
    assert_eq!(list_gets(&fx), 1);
    assert!(matches!(setup_of(cx, &fx), Setup::Create { .. }));
}

#[gpui::test]
async fn choose_joins_the_picked_gist(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    let dialog = open(&fx, cx);
    sign_in_and_list(&fx, cx, &["cafe0001aaaa", "cafe0002bbbb"]);
    assert!(matches!(setup_of(cx, &fx), Setup::Choose { .. }));
    assert!(shown(cx, "zenith-settings-sync-gist-0"));
    assert!(shown(cx, "zenith-settings-sync-gist-1"));
    assert_eq!(dialog.read_with(cx, |dialog, _| dialog.choice), 0);

    // The circle of the second radio.
    let bounds = cx
        .debug_bounds("zenith-settings-sync-gist-1")
        .expect("the second radio");
    cx.simulate_click(
        bounds.origin + point(px(8.), bounds.size.height / 2.),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(dialog.read_with(cx, |dialog, _| dialog.choice), 1);

    click(cx, "zenith-settings-sync-continue");
    assert_eq!(
        setup_of(cx, &fx),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: "cafe0002bbbb".to_owned(),
            error: None
        }
    );
    // Cancel/Esc would have closed it; Continue keeps the dialog open on the plain view.
    assert!(modal(&fx, cx).is_some());
    assert!(!shown(cx, "zenith-settings-sync-continue"));
}

#[gpui::test]
async fn choose_defaults_to_the_first_gist(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    let dialog = open(&fx, cx);
    sign_in_and_list(&fx, cx, &["cafe0001aaaa", "cafe0002bbbb"]);
    // Focus opens on the selected (first) radio; Tab runs Cancel, then Continue.
    let first = dialog.read_with(cx, |dialog, _| dialog.radio_focus[0].clone());
    assert!(focused(cx, &first));
    cx.simulate_keystrokes("tab tab enter");
    assert!(matches!(
        setup_of(cx, &fx),
        Setup::Join { gist_id, .. } if gist_id == "cafe0001aaaa"
    ));
}

/// The gists are one Tab stop (the selected radio); the arrow keys select and move focus.
#[gpui::test]
async fn the_gist_radios_are_one_tab_stop_and_arrows_select(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    let dialog = open(&fx, cx);
    sign_in_and_list(&fx, cx, &["cafe0001aaaa", "cafe0002bbbb"]);
    let [first, second, cancel, cont] = dialog.read_with(cx, |dialog, _| {
        [
            dialog.radio_focus[0].clone(),
            dialog.radio_focus[1].clone(),
            dialog.cancel_focus.clone(),
            dialog.continue_focus.clone(),
        ]
    });
    assert!(focused(cx, &first));

    // One Tab leaves the group: the unselected radio is skipped, in both directions.
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &cancel));
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &first));

    // Down selects and focuses the second; Up wraps back; Down again, and the group's stop
    // is now the second radio.
    cx.simulate_keystrokes("down");
    assert_eq!(dialog.read_with(cx, |dialog, _| dialog.choice), 1);
    assert!(focused(cx, &second));
    cx.simulate_keystrokes("up");
    assert_eq!(dialog.read_with(cx, |dialog, _| dialog.choice), 0);
    assert!(focused(cx, &first));
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("shift-tab");
    assert!(
        focused(cx, &cont),
        "Shift-Tab from the group wraps to Continue"
    );
    cx.simulate_keystrokes("shift-tab shift-tab");
    assert!(focused(cx, &second), "and back to the selected radio");

    cx.simulate_keystrokes("tab tab");
    assert!(focused(cx, &cont));
    cx.simulate_keystrokes("enter");
    assert_eq!(
        setup_of(cx, &fx),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: "cafe0002bbbb".to_owned(),
            error: None
        }
    );
}

#[gpui::test]
async fn the_code_leaves_the_clipboard_when_the_step_ends(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    queue(&fx, &[CODE]);
    begin_sign_in(&fx, cx);
    click(cx, "zenith-settings-sync-copy");
    assert_eq!(clipboard_text(cx).as_deref(), Some(USER_CODE));
    cx.simulate_keystrokes("escape");
    assert_ne!(clipboard_text(cx).as_deref(), Some(USER_CODE));

    // Something else copied since stays.
    queue(&fx, &[CODE]);
    begin_sign_in(&fx, cx);
    click(cx, "zenith-settings-sync-copy");
    cx.write_to_clipboard(ClipboardItem::new_string("my own text".to_owned()));
    cx.simulate_keystrokes("escape");
    assert_eq!(clipboard_text(cx).as_deref(), Some("my own text"));

    // The step ending by itself (the sign-in went through) clears it too.
    queue(&fx, &[CODE, PENDING, TOKEN_OK, USER]);
    queue_list(&fx, &[]);
    begin_sign_in(&fx, cx);
    click(cx, "zenith-settings-sync-open-github");
    assert_eq!(clipboard_text(cx).as_deref(), Some(USER_CODE));
    wait(cx, 10);
    assert!(!shown(cx, "zenith-settings-sync-code"));
    assert_ne!(clipboard_text(cx).as_deref(), Some(USER_CODE));
}

#[gpui::test]
async fn opening_on_an_open_step_focuses_its_button(cx: &mut TestAppContext) {
    // Signed in and Ready, so the status asks for nothing: only the open step moves focus.
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    queue(&fx, &[CODE, PENDING]);
    fx.sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
    assert!(matches!(setup_of(cx, &fx), Setup::Code { .. }));
    let dialog = open(&fx, cx);
    let handle = dialog.read_with(cx, |dialog, _| dialog.open_github_focus.clone());
    assert!(focused(cx, &handle));
}

#[gpui::test]
async fn a_dialog_opened_over_an_open_step_does_not_reset_it(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    // Another window found two gists and shows the choice.
    queue_list(&fx, &["cafe0001aaaa", "cafe0002bbbb"]);
    fx.sync.update(cx, |sync, cx| sync.finish_setup(cx));
    cx.run_until_parked();
    assert!(matches!(setup_of(cx, &fx), Setup::Choose { .. }));
    assert_eq!(list_gets(&fx), 1);

    // This one finds the status at FinishSetup but leaves the step alone.
    open(&fx, cx);
    wait(cx, 60);
    assert_eq!(list_gets(&fx), 1);
    assert!(matches!(setup_of(cx, &fx), Setup::Choose { .. }));
    assert!(shown(cx, "zenith-settings-sync-continue"));
}

#[test]
fn the_never_synced_line_is_the_reviewed_text() {
    assert_eq!(
        NEVER_SYNCED,
        "Not synced: API keys, tokens and passwords Zenith recognises; MCP and agent server env \
         and headers; language server, debugger, Node and PHP binary paths; open windows, recent \
         projects and the trusted-folder list."
    );
}

// 56.6c: the passphrase steps (Create, Join and re-entry).

const PASS: &str = "correct horse battery";
const NEW_PASS: &str = "new horse pass";
const SUBMIT: &str = "zenith-settings-sync-submit";
const CANCEL: &str = "zenith-settings-sync-cancel";
const PASS_ERROR: &str = "zenith-settings-sync-pass-error";
const READY_OR_SYNCED: fn(&Status) -> bool =
    |status| matches!(status, Status::Ready | Status::Synced(_));

/// Dispatches keys without letting the executors run, so a task the key started is still
/// pending afterwards.
fn press(cx: &mut VisualTestContext, keys: &'static str) {
    for key in keys.split(' ') {
        let keystroke = Keystroke::parse(key).expect("a keystroke");
        cx.update(|window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        });
    }
}

/// A token and no gist: opening the dialog lists none and shows the Create step.
fn open_create(fx: &Fx, cx: &mut VisualTestContext) -> Entity<SettingsSyncModal> {
    queue_list(fx, &[]);
    let dialog = open(fx, cx);
    assert!(matches!(
        setup_of(cx, fx),
        Setup::Create { error: None, .. }
    ));
    dialog
}

/// A token and one gist another Mac sealed with `PASS`: the Join step.
async fn join_fixture(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    fixture(cx, true, |world| {
        world.store_token();
        world.set_remote(&sealed_with(PASS, SYNC_ID, 7));
    })
    .await
}

fn open_join(fx: &Fx, cx: &mut VisualTestContext) -> Entity<SettingsSyncModal> {
    queue_list(fx, &[GIST_ID]);
    let dialog = open(fx, cx);
    assert!(matches!(setup_of(cx, fx), Setup::Join { error: None, .. }));
    dialog
}

fn entry_of(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>) -> Entry {
    dialog.read_with(cx, |dialog, cx| {
        dialog.pass.as_ref().expect("the fields").entry(cx)
    })
}

/// What both fields hold (empty when there is no second one).
fn typed(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>) -> (String, String) {
    dialog.read_with(cx, |dialog, cx| {
        let (first, second) = dialog.pass.as_ref().expect("the fields").texts(cx);
        (first.to_string(), second.to_string())
    })
}

fn field_focus(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
    at: usize,
) -> FocusHandle {
    dialog.read_with(cx, |dialog, _| {
        dialog.pass.as_ref().expect("the fields").focus[at].clone()
    })
}

fn gist_gets(fx: &Fx) -> usize {
    fx.world.events().iter().filter(|event| *event == G).count()
}

fn gist_posts(fx: &Fx) -> usize {
    fx.world
        .events()
        .iter()
        .filter(|event| event.starts_with("POST"))
        .count()
}

#[test]
fn the_entry_rules_count_characters() {
    // 11 characters in 12 bytes: one composed é.
    let eleven = "abcdefghijé";
    assert_eq!((eleven.chars().count(), eleven.len()), (11, 12));
    assert_eq!(create_entry(eleven, eleven), Entry::TooShort);
    // 12 characters with the composed é.
    let twelve = "abcdefghijéé";
    assert_eq!(create_entry(twelve, twelve), Entry::Ok);
    // 12 code points but 11 characters once é is composed.
    let decomposed = "abcdefghije\u{301}";
    assert_eq!(create_entry(decomposed, decomposed), Entry::TooShort);
    // Twelve bytes of CJK are four characters.
    assert_eq!(create_entry("日本語の", "日本語の"), Entry::TooShort);

    assert_eq!(create_entry("", ""), Entry::Empty);
    assert_eq!(create_entry(PASS, ""), Entry::Unconfirmed);
    assert_eq!(create_entry(PASS, "other horse battery"), Entry::Mismatch);
    assert_eq!(create_entry(PASS, PASS), Entry::Ok);
    // Joining has no length rule: the gist's passphrase was chosen under whatever rule held.
    assert_eq!(join_entry(""), Entry::Empty);
    assert_eq!(join_entry("x"), Entry::Ok);

    assert_eq!(Entry::TooShort.message(), Some(SetupError::TooShort.text()));
    assert_eq!(
        Entry::TooShort.message(),
        Some("Use at least 12 characters")
    );
    assert_eq!(
        Entry::Mismatch.message(),
        Some("The passphrases do not match")
    );
    for quiet in [Entry::Empty, Entry::Unconfirmed, Entry::Ok] {
        assert_eq!(quiet.message(), None);
    }
}

#[gpui::test]
async fn passphrase_mismatch_disables_primary(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    // Focus opens in the first field.
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first));
    assert_eq!(entry_of(cx, &dialog), Entry::Empty);

    cx.simulate_input(PASS);
    assert_eq!(entry_of(cx, &dialog), Entry::Unconfirmed);
    assert!(!shown(cx, PASS_ERROR));
    cx.simulate_keystrokes("tab");
    cx.simulate_input("correct horse batterz");
    assert_eq!(entry_of(cx, &dialog), Entry::Mismatch);
    assert!(shown(cx, PASS_ERROR));

    // The primary is disabled: neither a click nor Enter sends anything.
    let events = fx.world.events().len();
    cx.simulate_keystrokes("enter");
    click(cx, SUBMIT);
    assert_eq!(fx.world.events().len(), events);
    assert!(matches!(
        setup_of(cx, &fx),
        Setup::Create { error: None, .. }
    ));
    assert_eq!(
        typed(cx, &dialog).0,
        PASS,
        "nothing was taken from the field"
    );

    // Fixing the second field turns the error off and enables the step.
    let second = field_focus(cx, &dialog, 1);
    cx.update(|window, cx| second.focus(window, cx));
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("y");
    assert_eq!(typed(cx, &dialog), (PASS.to_owned(), PASS.to_owned()));
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);
    assert!(!shown(cx, PASS_ERROR));
}

/// "Too short" is quiet while the first field is typed in; it shows once the field is left (Tab) or
/// the second field has text (56.6e-1).
#[gpui::test]
async fn too_short_waits_for_field_two_or_blur(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    let described = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |dialog, cx| {
            dialog.pass.as_ref().expect("the fields").descriptions(cx)
        })
    };
    let quiet = vec![Some("At least 12 characters".to_owned()), None];

    // Eleven characters in the first field, still focused: no alert, no error description.
    cx.simulate_input("abcdefghijk");
    assert_eq!(entry_of(cx, &dialog), Entry::TooShort);
    assert!(!shown(cx, PASS_ERROR));
    assert_eq!(described(cx), quiet);

    // Leaving the field shows both.
    cx.simulate_keystrokes("tab");
    assert!(shown(cx, PASS_ERROR));
    assert_eq!(
        described(cx),
        vec![Some("Use at least 12 characters".to_owned()), None]
    );
    // It stays once shown, also back in the first field.
    cx.simulate_keystrokes("shift-tab");
    assert!(shown(cx, PASS_ERROR));
}

/// The other half of the rule: text in the second field shows "too short" with the first field
/// still focused (set directly: typing there would move focus).
#[gpui::test]
async fn too_short_shows_once_the_second_field_has_text(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    cx.simulate_input("abcdefghijk");
    assert!(!shown(cx, PASS_ERROR));
    let first = field_focus(cx, &dialog, 0);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.set_second_text("abc", window, cx)
    });
    assert!(focused(cx, &first), "focus never left the first field");
    assert!(shown(cx, PASS_ERROR));
}

#[gpui::test]
async fn passphrase_min_length(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    // Eleven characters twice: the error names the rule, and Enter sends nothing.
    cx.simulate_input("abcdefghijé");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("abcdefghijé");
    assert_eq!(entry_of(cx, &dialog), Entry::TooShort);
    assert!(shown(cx, PASS_ERROR));
    let events = fx.world.events().len();
    cx.simulate_keystrokes("enter");
    assert_eq!(fx.world.events().len(), events);

    // A twelfth character in both fields passes.
    cx.simulate_input("é");
    cx.simulate_keystrokes("shift-tab");
    cx.simulate_input("é");
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);
    assert!(!shown(cx, PASS_ERROR));
}

/// Enter in a single-line field reaches `menu::Confirm` and submits; the fields are replaced with
/// empty ones at once, before the task ends.
#[gpui::test]
async fn create_submits_with_enter_and_clears(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    cx.simulate_input(PASS);
    cx.simulate_keystrokes("tab");
    cx.simulate_input(PASS);
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);

    // Enter in the second field; the task has not run yet.
    press(cx, "enter");
    assert_eq!(
        typed(cx, &dialog),
        (String::new(), String::new()),
        "the fields are empty as soon as the passphrase is sent"
    );
    assert_eq!(entry_of(cx, &dialog), Entry::Empty);
    assert!(dialog.read_with(cx, |dialog, cx| dialog.waiting_on_session(cx)));
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first), "focus stays where the user types");
    assert_eq!(gist_posts(&fx), 0);

    cx.run_until_parked();
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    assert_eq!(gist_posts(&fx), 1, "the gist was created");
    assert!(fx.world.saved_state().is_some());
    assert_eq!(setup_of(cx, &fx), Setup::None);
    // The step is gone with its fields; the dialog stays open on the status.
    assert!(modal(&fx, cx).is_some());
    assert!(dialog.read_with(cx, |dialog, _| dialog.pass.is_none()));
    assert!(!shown(cx, SUBMIT));
}

#[gpui::test]
async fn the_primary_button_submits_too(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    open_create(&fx, cx);
    cx.simulate_input(PASS);
    cx.simulate_keystrokes("tab");
    cx.simulate_input(PASS);
    click(cx, SUBMIT);
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    assert_eq!(gist_posts(&fx), 1);
}

/// A wrong passphrase clears the field, says so as an alert and leaves the user typing in it.
#[gpui::test]
async fn wrong_passphrase_keeps_focus(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    let field = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &field));
    assert!(!shown(cx, PASS_ERROR));

    cx.simulate_input("wrong horse!!!");
    // Enter, then Tab away while the check runs: the answer brings focus back.
    press(cx, "enter tab");
    assert!(!focused(cx, &field));
    cx.run_until_parked();
    assert_eq!(
        setup_of(cx, &fx),
        Setup::Join {
            login: "octo-cat".to_owned(),
            gist_id: GIST_ID.to_owned(),
            error: Some(SetupError::WrongPassphrase)
        }
    );
    assert!(shown(cx, PASS_ERROR));
    assert_eq!(typed(cx, &dialog).0, "", "the wrong text is gone");
    // Focus goes through the dialog and into the field on the next frame, so it is seen to move.
    let field = field_focus(cx, &dialog, 0);
    let root = dialog.read_with(cx, |dialog, _| dialog.focus_handle.clone());
    assert!(focused(cx, &root), "focus passes through the dialog");
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
    });
    assert!(focused(cx, &field), "focus is back in the field");
    assert!(modal(&fx, cx).is_some());
    assert_eq!(gist_gets(&fx), 1);

    // An empty field sends nothing; the right passphrase joins.
    cx.simulate_keystrokes("enter");
    assert_eq!(gist_gets(&fx), 1);
    cx.simulate_input(PASS);
    cx.simulate_keystrokes("enter");
    assert_eq!(gist_gets(&fx), 2);
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(dialog.read_with(cx, |dialog, _| dialog.pass.is_none()));
}

/// The link names a gist but the key is stale: the dialog asks for the passphrase again and calls
/// `join`, not `create`.
#[gpui::test]
async fn re_entry_after_a_stale_key(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_state(STATE);
        world.store_token();
        world.set_remote(&sealed_with(NEW_PASS, SYNC_ID, 5));
        world
            .keychain
            .put(&key_entry(SYNC_ID).expect("entry"), SYNC_ID, &[9u8; 32]);
    })
    .await;
    // The key loads; the first run cannot open the gist with it.
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(
        tooltip(cx, &fx.sync).as_deref(),
        Some("Settings sync needs you: enter your sync passphrase")
    );
    let requests = fx.world.http.count();

    let dialog = open(&fx, cx);
    assert!(matches!(setup_of(cx, &fx), Setup::Join { error: None, .. }));
    assert_eq!(
        fx.world.http.count(),
        requests,
        "a linked state asks nothing"
    );
    let field = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &field));
    assert!(shown(cx, SUBMIT));
    assert!(dialog.read_with(cx, |dialog, _| {
        dialog
            .pass
            .as_ref()
            .is_some_and(|pass| pass.focus.len() == 1)
    }));

    let gets = gist_gets(&fx);
    cx.simulate_input(NEW_PASS);
    cx.simulate_keystrokes("enter");
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    assert_eq!(gist_gets(&fx), gets + 1);
    assert_eq!(gist_posts(&fx), 0, "joined, not created");
    let key = derive_key(NEW_PASS, &[1u8; crate::SALT_LEN], 600_000).expect("key");
    assert_eq!(
        fx.world.keychain.get(&key_entry(SYNC_ID).expect("entry")),
        Some((SYNC_ID.to_owned(), key.to_vec()))
    );
}

/// Field one, field two, Show, Cancel, the primary, and round: the order they are drawn in.
#[gpui::test]
async fn tab_order_in_the_passphrase_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    cx.simulate_input(PASS);
    cx.simulate_keystrokes("tab");
    cx.simulate_input(PASS);
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);

    let [first, second, submit, cancel] = dialog.read_with(cx, |dialog, _| {
        let pass = dialog.pass.as_ref().expect("the fields");
        [
            pass.focus[0].clone(),
            pass.focus[1].clone(),
            dialog.submit_focus.clone(),
            dialog.cancel_focus.clone(),
        ]
    });
    let show = |cx: &mut VisualTestContext| dialog.read_with(cx, |dialog, _| dialog.show);

    // Back to the first field, then forward through everything.
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &first));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &second), "Tab leaves a field for the next one");
    // The checkbox has no handle of its own: Enter on it flips `Show`.
    cx.simulate_keystrokes("tab");
    for handle in [&first, &second, &submit, &cancel] {
        assert!(!focused(cx, handle), "Show comes third");
    }
    let masked = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |dialog, cx| {
            dialog.pass.as_ref().expect("the fields").masked(cx)
        })
    };
    let note = |cx: &mut VisualTestContext| dialog.read_with(cx, |dialog, _| dialog.show_note);
    assert!(!show(cx));
    assert_eq!(masked(cx), [true, true]);
    assert_eq!(note(cx), None, "nothing is said before the first toggle");
    assert!(!shown(cx, "zenith-settings-sync-pass-note"));
    cx.simulate_keystrokes("enter");
    assert!(show(cx), "Enter on Show shows the passphrases");
    assert_eq!(masked(cx), [false, false], "Show unmasks both fields");
    assert_eq!(note(cx), Some("Passphrases are now visible"));
    assert!(shown(cx, "zenith-settings-sync-pass-note"));
    cx.simulate_keystrokes("enter");
    assert!(!show(cx));
    assert_eq!(note(cx), Some("Passphrases are now hidden"));
    assert_eq!(masked(cx), [true, true], "and hiding masks them again");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &cancel));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &submit));
    cx.simulate_keystrokes("tab");
    for handle in [&first, &second, &submit, &cancel] {
        assert!(
            !focused(cx, handle),
            "the close button comes after the primary"
        );
    }
    assert_close_focused(cx, "after the primary");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &first), "and round to the first field");
    cx.simulate_keystrokes("shift-tab");
    for handle in [&first, &second, &submit, &cancel] {
        assert!(
            !focused(cx, handle),
            "backwards from the first is the close button"
        );
    }
    assert_close_focused(cx, "backwards from the first field");
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &submit), "backwards wraps to the primary");
    cx.simulate_keystrokes("shift-tab shift-tab shift-tab");
    assert!(
        focused(cx, &second),
        "back through Cancel and Show to the second field"
    );
    // Typing survived the walk.
    assert_eq!(typed(cx, &dialog), (PASS.to_owned(), PASS.to_owned()));
}

fn continues_toast(fx: &Fx, cx: &mut VisualTestContext) -> bool {
    let id = workspace::notifications::NotificationId::unique::<SetupContinues>();
    fx.workspace
        .read_with(cx, |workspace, _| workspace.has_notification(&id))
}

#[test]
fn cancel_says_what_it_does_while_the_check_runs() {
    assert_eq!(
        cancel_hint(false),
        "Closes this dialog without setting up sync"
    );
    assert_eq!(
        cancel_hint(true),
        "Closes this dialog; if sync is already being saved, setting up sync finishes in the background"
    );
}

/// The Join step: the field, Show, Cancel, the primary, the close button, and round.
#[gpui::test]
async fn tab_order_in_the_join_step(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    cx.simulate_input(PASS);
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);
    let [first, submit, cancel] = dialog.read_with(cx, |dialog, _| {
        [
            dialog.pass.as_ref().expect("the field").focus[0].clone(),
            dialog.submit_focus.clone(),
            dialog.cancel_focus.clone(),
        ]
    });
    assert!(focused(cx, &first), "focus starts in the field");
    cx.simulate_keystrokes("tab");
    for handle in [&first, &submit, &cancel] {
        assert!(!focused(cx, handle), "Show comes second");
    }
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &cancel), "then Cancel");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &submit), "then the primary");
    cx.simulate_keystrokes("tab");
    for handle in [&first, &submit, &cancel] {
        assert!(!focused(cx, handle), "then the close button");
    }
    assert_close_focused(cx, "after the primary");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &first), "and round to the field");
    cx.simulate_keystrokes("shift-tab");
    assert_close_focused(cx, "backwards from the field");
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &submit), "then the primary");
}

/// A click on the frame's close button closes a step that waits on a passphrase check, like Esc: the
/// dialog is gone and the check was dropped (nothing is written). The button has no selector of its
/// own: it is in the header's right end, at the frame's top.
#[gpui::test]
async fn closing_a_join_step_that_waits_aborts_it(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    open_join(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    cx.simulate_input("wrong horse!!!");
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(gist_gets(&fx), 1, "the check is under way");
    assert!(fx.sync.read_with(cx, |sync, _| sync.setup_running()));

    let frame = cx.debug_bounds("zenith-dialog-frame").expect("the frame");
    // The header is 44 px high; the button is 12 px from the right edge.
    cx.simulate_click(
        gpui::point(frame.right() - px(24.), frame.top() + px(22.)),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(
        modal(&fx, cx).is_none(),
        "the close button closes the dialog"
    );
    assert!(!continues_toast(&fx, cx), "nothing goes on: it was dropped");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(!fx.sync.read_with(cx, |sync, _| sync.is_busy()), "dropped");
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    let writes: Vec<_> = fx
        .world
        .events()
        .into_iter()
        .filter(|event| event.starts_with("write") || event.starts_with("delete"))
        .collect();
    assert_eq!(writes, Vec::<String>::new(), "no Keychain write");
    assert!(fx.world.saved_state().is_none(), "no state file");
}

/// Esc while a passphrase is checked closes the dialog (56.6e-1; it used to be ignored). The
/// check had not written anything, so its task is dropped: no Keychain write, no state file.
#[gpui::test]
async fn escape_while_checking_aborts_join(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    open_join(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    cx.simulate_input("wrong horse!!!");
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(gist_gets(&fx), 1, "the check is under way");
    assert!(fx.sync.read_with(cx, |sync, _| sync.setup_running()));

    press(cx, "escape");
    assert!(modal(&fx, cx).is_none(), "Esc closes the dialog");
    assert!(!continues_toast(&fx, cx), "nothing goes on: it was dropped");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(!fx.sync.read_with(cx, |sync, _| sync.is_busy()), "dropped");
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    let writes: Vec<_> = fx
        .world
        .events()
        .into_iter()
        .filter(|event| event.starts_with("write") || event.starts_with("delete"))
        .collect();
    assert_eq!(writes, Vec::<String>::new(), "no Keychain write");
    assert!(fx.world.saved_state().is_none(), "no state file");
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// Esc while the Keychain key is being saved closes the dialog and leaves the save running: another
/// modal opens meanwhile, and when the Keychain answers the gist is linked, the state is saved and
/// no step reopens.
#[gpui::test]
#[allow(clippy::await_holding_lock)]
async fn escape_while_saving_closes_and_finishes(cx: &mut TestAppContext) {
    let _gate = one_at_a_time();
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    fx.world.keychain.hold_next_write();
    cx.simulate_input(PASS);
    cx.simulate_keystrokes("tab");
    cx.simulate_input(PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(gist_posts(&fx), 1, "the gist is made");
    assert!(fx.world.saved_state().is_none(), "the key save is hung");
    assert!(dialog.read_with(cx, |dialog, cx| dialog.waiting_on_session(cx)));

    press(cx, "escape");
    assert!(modal(&fx, cx).is_none(), "the dialog is gone");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(
        fx.sync.read_with(cx, |sync, _| sync.is_busy()),
        "the save still runs"
    );
    assert!(continues_toast(&fx, cx), "the user is told it goes on");

    // Another modal opens while the save hangs; it shows no passphrase step.
    let second = open(&fx, cx);
    assert!(second.read_with(cx, |dialog, _| dialog.pass.is_none()));

    fx.world.keychain.release_writes();
    cx.run_until_parked();
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    assert!(fx.world.saved_state().is_some(), "the state is saved");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(!fx.sync.read_with(cx, |sync, _| sync.is_busy()));
    assert!(second.read_with(cx, |dialog, _| dialog.pass.is_none()));
    assert!(!shown(cx, SUBMIT), "no step reopened");
    assert!(!continues_toast(&fx, cx), "the toast went with the task");
}

/// A click that does not let the executors run between the press and the release, so the check the
/// click lands in is still under way.
fn click_at(cx: &mut VisualTestContext, position: gpui::Point<gpui::Pixels>) {
    let down = MouseDownEvent {
        position,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    };
    let up = MouseUpEvent {
        position,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 1,
    };
    for event in [down.to_platform_input(), up.to_platform_input()] {
        cx.update(|window, cx| {
            window.dispatch_event(event, cx);
        });
    }
}

/// Types a wrong passphrase and sends it; the check is under way (the task has not run).
fn send_wrong(cx: &mut VisualTestContext) {
    cx.simulate_input("wrong horse!!!");
    press(cx, "enter");
}

fn hide_modal(fx: &Fx, cx: &mut VisualTestContext) -> bool {
    fx.workspace
        .update_in(cx, |workspace, window, cx| workspace.hide_modal(window, cx))
}

/// The modal layer's own way to close the dialog works while the check runs (56.6e-1; it used to
/// say no): the step is closed and the check dropped.
#[gpui::test]
async fn the_dialog_can_be_hidden_while_a_passphrase_is_checked(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    open_join(&fx, cx);
    send_wrong(cx);
    assert!(hide_modal(&fx, cx), "hidden while the check runs");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
    cx.run_until_parked();
    assert_eq!(gist_gets(&fx), 0, "the check was dropped before it ran");
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// Cancel works while the check runs (56.6e-1; it used to be disabled): the click dismisses.
#[gpui::test]
async fn cancel_works_while_a_passphrase_is_checked(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    let dismissals = Rc::new(Cell::new(0));
    let counter = dismissals.clone();
    cx.update(|_, cx| {
        cx.subscribe(&dialog, move |_, _: &DismissEvent, _| {
            counter.set(counter.get() + 1)
        })
        .detach();
    });
    send_wrong(cx);
    let cancel = cx.debug_bounds(CANCEL).expect("Cancel is shown");
    click_at(cx, cancel.center());
    assert_eq!(dismissals.get(), 1, "Cancel dismisses during the check");
}

/// A click outside the dialog closes it while the check runs (56.6e-1; it used to be ignored).
#[gpui::test]
async fn a_click_outside_closes_while_a_passphrase_is_checked(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    open_join(&fx, cx);
    send_wrong(cx);
    click_at(cx, point(px(2.), px(2.)));
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "the click closed it");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(gist_gets(&fx), 0, "the check was dropped before it ran");
}

/// The session is busy with a run: the passphrase is refused, the text stays in the field, and
/// nothing locks (Esc and Cancel work).
async fn refused_fixture(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_state(STATE);
        world.store_token();
        world.set_remote(&sealed_with(NEW_PASS, SYNC_ID, 5));
        world
            .keychain
            .put(&key_entry(SYNC_ID).expect("entry"), SYNC_ID, &[9u8; 32]);
    })
    .await;
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    (fx, cx)
}

#[gpui::test]
async fn a_refused_submit_keeps_the_text_and_does_not_lock_escape(cx: &mut TestAppContext) {
    let (fx, cx) = refused_fixture(cx).await;
    let dialog = open(&fx, cx);
    assert!(matches!(setup_of(cx, &fx), Setup::Join { error: None, .. }));
    cx.simulate_input(NEW_PASS);
    // A run starts (not yet finished) and the passphrase is sent into it.
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    assert!(fx.sync.read_with(cx, |sync, _| sync.is_busy()));
    press(cx, "enter");
    assert_eq!(gist_gets(&fx), 1, "the join did not start");
    assert!(!dialog.read_with(cx, |dialog, cx| dialog.waiting_on_session(cx)));
    assert_eq!(typed(cx, &dialog).0, NEW_PASS, "the text was kept");

    // Nothing is locked: Esc closes the dialog.
    press(cx, "escape");
    assert!(modal(&fx, cx).is_none());
}

#[gpui::test]
async fn a_refused_submit_leaves_cancel_enabled(cx: &mut TestAppContext) {
    let (fx, cx) = refused_fixture(cx).await;
    let dialog = open(&fx, cx);
    cx.simulate_input(NEW_PASS);
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    press(cx, "enter");
    assert_eq!(typed(cx, &dialog).0, NEW_PASS);
    let dismissals = Rc::new(Cell::new(0));
    let counter = dismissals.clone();
    cx.update(|_, cx| {
        cx.subscribe(&dialog, move |_, _: &DismissEvent, _| {
            counter.set(counter.get() + 1)
        })
        .detach();
    });
    let cancel = cx.debug_bounds(CANCEL).expect("Cancel is shown");
    click_at(cx, cancel.center());
    assert_eq!(dismissals.get(), 1, "Cancel works");
}

/// A second dialog on the same session (another window's) closes like the first (56.6e-1; it used
/// to answer `Pending` and keep the running check): the step it closes takes the check with it.
#[gpui::test]
async fn a_second_dialog_closes_a_running_passphrase_check(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    open_join(&fx, cx);
    send_wrong(cx);
    let sync = fx.sync.clone();
    let other = cx.new_window_entity(|window, cx| SettingsSyncModal::new(sync, window, cx));
    let decision = other.update_in(cx, |other, window, cx| other.on_before_dismiss(window, cx));
    assert!(
        matches!(decision, DismissDecision::Dismiss(true)),
        "{decision:?}"
    );
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(gist_gets(&fx), 0, "the check was dropped before it ran");
}

/// Copy, cut and the kill ring read the real text of a masked field: they are blocked on the
/// passphrase fields. Paste works. The field in focus is `which` (0 or 1) of `dialog`'s two.
fn assert_copy_cut_blocked(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
    which: usize,
) {
    let text = |cx: &mut VisualTestContext| {
        let (first, second) = typed(cx, dialog);
        [first, second][which].clone()
    };
    cx.simulate_input(PASS);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    // Select all, copy, cut; to the start of the line, kill; to the end, yank.
    cx.simulate_keystrokes("cmd-a cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"), "copy");
    cx.simulate_keystrokes("cmd-x");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"), "cut");
    assert_eq!(text(cx), PASS, "cut took nothing out");
    cx.simulate_keystrokes("ctrl-a ctrl-k");
    assert_eq!(text(cx), PASS, "the kill took nothing out");
    // The two with no default key, by action.
    cx.simulate_keystrokes("cmd-a");
    cx.dispatch_action(editor::actions::CopyAndTrim);
    assert_eq!(
        clipboard_text(cx).as_deref(),
        Some("before"),
        "copy and trim"
    );
    cx.simulate_keystrokes("ctrl-a");
    cx.dispatch_action(editor::actions::CutToEndOfLine::default());
    assert_eq!(text(cx), PASS, "cut to the end of the line");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
    cx.simulate_keystrokes("ctrl-e ctrl-y");
    assert_eq!(text(cx), PASS, "nothing is on the kill ring");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
    // Copy as JSON carries the real text too.
    cx.simulate_keystrokes("cmd-a");
    cx.dispatch_action(editor::actions::CopyHighlightJson);
    assert_eq!(
        clipboard_text(cx).as_deref(),
        Some("before"),
        "copy highlight json"
    );
    // Back to the end of the line, nothing selected, so the paste below appends.
    cx.simulate_keystrokes("ctrl-e");

    // Paste still works.
    cx.write_to_clipboard(ClipboardItem::new_string("xyz".to_owned()));
    cx.simulate_keystrokes("cmd-v");
    assert_eq!(text(cx), format!("{PASS}xyz"));
}

/// Copy, cut and the kill ring read the real text of a masked field: they are blocked on the
/// passphrase fields. Paste works.
#[gpui::test]
async fn copy_cut_and_kill_are_blocked_in_a_passphrase_field(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    assert_copy_cut_blocked(cx, &dialog, 0);
}

/// The confirmation field of Create is blocked too.
#[gpui::test]
async fn copy_cut_and_kill_are_blocked_in_the_confirmation_field(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    cx.simulate_keystrokes("tab");
    assert!(focused(
        cx,
        &dialog.read_with(cx, |dialog, _| dialog.pass.as_ref().expect("fields").focus
            [1]
        .clone())
    ));
    assert_copy_cut_blocked(cx, &dialog, 1);
}

/// The Join field is blocked too.
#[gpui::test]
async fn copy_cut_and_kill_are_blocked_in_the_join_field(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    assert_copy_cut_blocked(cx, &dialog, 0);
}

/// The fields' descriptions carry the error on the field it belongs to.
#[gpui::test]
async fn the_field_descriptions_follow_the_entry(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    let described = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |dialog, cx| {
            dialog.pass.as_ref().expect("the fields").descriptions(cx)
        })
    };
    let some =
        |first: &str, second: Option<&str>| vec![Some(first.to_owned()), second.map(str::to_owned)];
    assert_eq!(described(cx), some("At least 12 characters", None));

    // Too short stays quiet while the first field is still being typed in (56.6e-1).
    cx.simulate_input("abcdefghijk");
    assert_eq!(described(cx), some("At least 12 characters", None));
    cx.simulate_input("l");
    assert_eq!(described(cx), some("At least 12 characters", None));
    cx.simulate_keystrokes("tab");
    cx.simulate_input("abcdefghijk");
    assert_eq!(
        described(cx),
        some(
            "At least 12 characters",
            Some("The passphrases do not match")
        )
    );
    cx.simulate_input("l");
    assert_eq!(described(cx), some("At least 12 characters", None));
}

#[gpui::test]
async fn a_wrong_passphrase_is_described_on_the_field_and_the_wait_is_shown(
    cx: &mut TestAppContext,
) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    let described = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |dialog, cx| {
            dialog.pass.as_ref().expect("the fields").descriptions(cx)
        })
    };
    assert_eq!(described(cx), [None]);
    assert!(!shown(cx, "zenith-settings-sync-pass-checking"));

    send_wrong(cx);
    assert_eq!(
        described(cx),
        [Some(
            "Checking the passphrase; available when it ends".to_owned()
        )]
    );
    assert!(shown(cx, "zenith-settings-sync-pass-checking"));
    assert!(!shown(cx, PASS_ERROR));

    cx.run_until_parked();
    assert_eq!(described(cx), [Some("Wrong passphrase".to_owned())]);
    assert!(!shown(cx, "zenith-settings-sync-pass-checking"));
    assert!(shown(cx, PASS_ERROR));
}

#[test]
fn the_create_text_states_the_length_rule() {
    assert!(CREATE_BODY.ends_with("It needs at least 12 characters."));
    assert_eq!(MIN_HINT, "At least 12 characters");
}

/// Text typed while the first passphrase is being checked stays in the field; Enter does not send
/// it as a second attempt.
#[gpui::test]
async fn typing_while_a_passphrase_is_checked_does_not_resubmit(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    cx.simulate_input("wrong horse!!!");
    press(cx, "enter");
    assert!(dialog.read_with(cx, |dialog, cx| dialog.waiting_on_session(cx)));

    // `simulate_input` runs the executors, so type with `press` (`key->text` makes a typed key).
    press(cx, "a->a b->b c->c enter");
    assert_eq!(typed(cx, &dialog).0, "abc", "the second Enter took nothing");
    cx.run_until_parked();
    assert_eq!(gist_gets(&fx), 1, "one attempt, not two");
    assert_eq!(typed(cx, &dialog).0, "abc");
}

/// Esc inside a field closes the step like Esc anywhere; what was typed goes with the dialog.
#[gpui::test]
async fn escape_in_a_field_closes_the_step_and_drops_the_text(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    cx.simulate_input("half a passphrase");
    assert_eq!(typed(cx, &dialog).0, "half a passphrase");
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(dialog.read_with(cx, |dialog, _| dialog.pass.is_none()));
}

/// After a submit neither the fields nor anything the session shows holds the passphrase.
#[gpui::test]
async fn the_ui_holds_no_passphrase(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    let secret = "wrong horse!!!";
    cx.simulate_input(secret);
    // Show is on: the fresh fields are masked again.
    dialog.update_in(cx, |dialog, window, cx| dialog.set_show(true, window, cx));
    press(cx, "enter");
    assert!(!dialog.read_with(cx, |dialog, _| dialog.show));
    for when in ["while it is checked", "after the answer"] {
        assert_eq!(typed(cx, &dialog), (String::new(), String::new()), "{when}");
        let seen = [
            format!("{:?}", setup_of(cx, &fx)),
            fx.sync.read_with(cx, |sync, _| format!("{sync:?}")),
            dialog.read_with(cx, |dialog, _| format!("{:?}", dialog.submitted)),
            tooltip(cx, &fx.sync).unwrap_or_default(),
        ];
        for text in seen {
            assert!(!text.contains(secret), "{when}: {text}");
        }
        cx.run_until_parked();
    }
    // Esc closes the dialog; the fields go with it (they were empty).
    cx.simulate_keystrokes("escape");
    assert!(dialog.read_with(cx, |dialog, _| dialog.pass.is_none()));
}

// ---- the conflict queue (56.6e-3) ----

const SETTINGS: &str = "settings.json";
const SNIP_A: &str = "snippets/a.json";
const SNIP_B: &str = "snippets/b.json";
const MERGE_LOCAL: &str = r#"{"theme":"L","ui_font_size":15}"#;
const MERGE_REMOTE: &str = r#"{"theme":"R","ui_font_size":16}"#;
const MERGE_BASE: &str = r#"{"theme":"A","ui_font_size":14}"#;
const KEEP: &str = "zenith-settings-sync-conflict-keep-local";
const USE_REMOTE: &str = "zenith-settings-sync-conflict-use-remote";
const MERGE: &str = "zenith-settings-sync-conflict-merge";
const BACK: &str = "zenith-settings-sync-conflict-back";
const APPLY: &str = "zenith-settings-sync-conflict-apply";
const SAME: &str = "zenith-settings-sync-conflict-same";
const SECRETS: &str = "zenith-settings-sync-conflict-secrets";
const DELETES: &str = "zenith-settings-sync-conflict-deletes";
const NOTE: &str = "zenith-settings-sync-conflict-note";
const HIDDEN_LOCAL: &str =
    "{\"a\":1,\"terminal\":{\"font_size\":12,\"env\":{\"PGPASSWORD\":\"hunter2\"}}}";

/// path, local text, remote text (`None`: the file is gone there), merge base.
type Spec = (
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
);
/// Both sides changed two keys: a conflict that can be merged.
const MERGEABLE: Spec = (SETTINGS, MERGE_LOCAL, Some(MERGE_REMOTE), MERGE_BASE);
/// Changed here, gone there: a conflict that cannot be merged key by key.
const GONE_A: Spec = (SNIP_A, r#"{"a":2}"#, None, r#"{"a":1}"#);
const GONE_B: Spec = (SNIP_B, r#"{"b":2}"#, None, r#"{"b":1}"#);
/// Changed on both sides: a snippet conflict that holds the file on both sides.
const BOTH_A: Spec = (SNIP_A, r#"{"a":2}"#, Some(r#"{"a":3}"#), r#"{"a":1}"#);
const BOTH_B: Spec = (SNIP_B, r#"{"b":2}"#, Some(r#"{"b":3}"#), r#"{"b":1}"#);
/// A file deleted on this Mac and changed on another machine: path, remote text, merge base.
type GoneHere = (&'static str, &'static str, &'static str);
const SNIP_B_GONE_HERE: GoneHere = (SNIP_B, r#"{"b":2}"#, r#"{"b":1}"#);

/// A session that has not run yet and will find these files in conflict.
async fn conflict_world<'a>(
    cx: &'a mut TestAppContext,
    files: &[Spec],
) -> (Fx, &'a mut VisualTestContext) {
    conflict_world_with(cx, files, &[]).await
}

/// `conflict_world` plus files that are gone on this Mac (no local file) and changed remotely.
async fn conflict_world_with<'a>(
    cx: &'a mut TestAppContext,
    files: &[Spec],
    gone_here: &[GoneHere],
) -> (Fx, &'a mut VisualTestContext) {
    fixture(cx, true, |world| {
        let mut remote_files: Vec<(&str, &str)> = files
            .iter()
            .filter_map(|(path, _, remote, _)| remote.map(|text| (*path, text)))
            .collect();
        remote_files.extend(gone_here.iter().map(|(path, remote, _)| (*path, *remote)));
        world.set_remote(&remote(&remote_files, 3));
        for (path, local, _, _) in files {
            world.write_config(path, local);
        }
        let mut bases_of: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, _, _, base)| (*path, *base))
            .collect();
        bases_of.extend(gone_here.iter().map(|(path, _, base)| (*path, *base)));
        world.store_state(&bases(&bases_of));
        world.store_token();
        world.store_key();
    })
    .await
}

/// A session that ran once and found these files in conflict.
async fn conflict_fixture<'a>(
    cx: &'a mut TestAppContext,
    files: &[Spec],
) -> (Fx, &'a mut VisualTestContext) {
    conflict_fixture_with(cx, files, &[]).await
}

/// `conflict_fixture` plus files that are gone on this Mac.
async fn conflict_fixture_with<'a>(
    cx: &'a mut TestAppContext,
    files: &[Spec],
    gone_here: &[GoneHere],
) -> (Fx, &'a mut VisualTestContext) {
    let (fx, cx) = conflict_world_with(cx, files, gone_here).await;
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(
        status_of(cx, &fx),
        Status::NeedsYou(NeedsYou::Conflict),
        "{:?}",
        fx.world.events()
    );
    (fx, cx)
}

/// A settings file that cannot be merged and holds a local secret `Use remote` would drop.
fn hidden_spec() -> Spec {
    let stripped = crate::prepare_for_push(SETTINGS, HIDDEN_LOCAL)
        .expect("strips")
        .text;
    (
        SETTINGS,
        HIDDEN_LOCAL,
        Some(r#"{"a":1}"#),
        Box::leak(stripped.into_boxed_str()),
    )
}

/// A keymap changed here and gone there: cannot be merged, holds no secrets.
const GONE_KEYMAP: Spec = (
    "keymap.json",
    r#"[{"bindings":{"cmd-k":"editor::Fold"}}]"#,
    None,
    "[]",
);

fn position(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
) -> Option<(usize, usize)> {
    dialog.read_with(cx, |dialog, _| dialog.queue_position())
}

fn handle(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
    pick: fn(&SettingsSyncModal) -> &FocusHandle,
) -> FocusHandle {
    dialog.read_with(cx, |dialog, _| pick(dialog).clone())
}

fn enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: Keystroke::parse("enter").expect("a keystroke"),
    });
    cx.run_until_parked();
}

fn open_paths(cx: &mut VisualTestContext, fx: &Fx) -> Vec<String> {
    fx.sync.read_with(cx, |sync, _| {
        sync.pending_conflicts()
            .into_iter()
            .map(|c| c.path)
            .collect()
    })
}

fn config_json(fx: &Fx, path: &str) -> serde_json::Value {
    serde_json::from_str(&fx.world.read_config(path).expect("the file")).expect("json")
}

#[gpui::test]
async fn conflict_enter_keeps_local(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 1)));
    let keep = handle(cx, &dialog, |d| &d.keep_local_focus);
    assert!(focused(cx, &keep), "the dialog opens on Keep local");
    let before = fx.world.events().len();

    enter(cx);

    // One run: Keep local pushed this Mac's copy (generation 3 -> 4); nothing was pulled.
    assert_eq!(fx.world.events()[before..], [G, G, P]);
    assert_eq!(fx.world.stored_envelope().generation, 4);
    assert_eq!(
        config_json(&fx, SETTINGS),
        serde_json::from_str::<serde_json::Value>(MERGE_LOCAL).unwrap()
    );
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
    assert!(position(cx, &dialog).is_none(), "the queue is spent");
}

#[gpui::test]
async fn enter_with_focus_on_the_dialog_keeps_local(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    let root = dialog.read_with(cx, |dialog, _| dialog.focus_handle.clone());
    cx.update(|window, cx| root.focus(window, cx));
    cx.run_until_parked();
    let before = fx.world.events().len();

    enter(cx);

    assert_eq!(fx.world.events()[before..], [G, G, P]);
}

#[gpui::test]
async fn enter_on_use_remote_is_use_remote(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    let use_remote = handle(cx, &dialog, |d| &d.use_remote_focus);
    cx.update(|window, cx| use_remote.focus(window, cx));
    enter(cx);
    assert_eq!(
        config_json(&fx, SETTINGS),
        serde_json::from_str::<serde_json::Value>(MERGE_REMOTE).unwrap()
    );
}

#[gpui::test]
async fn conflict_escape_skips_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 2)));
    let events = fx.world.events();

    cx.simulate_keystrokes("escape");
    assert_eq!(
        position(cx, &dialog),
        Some((1, 2)),
        "Esc moves to the next file"
    );
    assert!(modal(&fx, cx).is_some(), "and does not close the dialog");
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_answers()),
        0,
        "Esc answers nothing"
    );
    assert!(shown(cx, KEEP));
    assert_eq!(fx.world.events(), events, "nothing was sent");

    // The last file skipped: nothing to send, the dialog closes and the conflicts stay.
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(fx.world.events(), events);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
    assert_eq!(open_paths(cx, &fx), [SNIP_A, SNIP_B]);
    assert_eq!(fx.world.read_config(SNIP_A).as_deref(), Some(GONE_A.1));
}

#[gpui::test]
async fn a_skipped_file_asks_again_after_the_others_are_sent(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    click(cx, KEEP);
    cx.simulate_keystrokes("escape");

    // A was answered and sent; B keeps its conflict and the dialog asks about it again.
    assert_eq!(open_paths(cx, &fx), [SNIP_B]);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
    assert_eq!(position(cx, &dialog), Some((0, 1)));
    assert_eq!(
        fx.world.stored_payload().text(SNIP_A),
        Some(GONE_A.1),
        "A's local copy went up"
    );
    assert!(fx.world.stored_payload().text(SNIP_B).is_none());
}

#[gpui::test]
async fn merge_sends_key_choices(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    assert!(!shown(cx, "zenith-settings-sync-merge-0-local"));
    click(cx, MERGE);
    assert!(
        !shown(cx, KEEP),
        "the merge choices replace the three answers"
    );
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_picks()),
        [crate::Side::Local, crate::Side::Local],
        "Local to start with"
    );

    click(cx, "zenith-settings-sync-merge-0-remote");
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_picks()),
        [crate::Side::Remote, crate::Side::Local]
    );
    // An arrow key flips the group, and Local can be picked again.
    cx.simulate_keystrokes("right");
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_picks()),
        [crate::Side::Local, crate::Side::Local]
    );
    click(cx, "zenith-settings-sync-merge-0-remote");
    // Back leaves the choices closed; Merge... opens them again with the picks kept.
    click(cx, BACK);
    assert!(shown(cx, KEEP));
    click(cx, MERGE);
    let before = fx.world.events().len();

    click(cx, APPLY);

    // `theme` takes the remote value; `ui_font_size` keeps the local one.
    assert_eq!(
        config_json(&fx, SETTINGS),
        serde_json::json!({"theme":"R","ui_font_size":15})
    );
    // One run, which wrote the merged text.
    assert_eq!(fx.world.events()[before..], [G]);
}

#[gpui::test]
async fn queue_sends_once(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 3)));
    let events = fx.world.events();

    click(cx, KEEP);
    assert_eq!(position(cx, &dialog), Some((1, 3)));
    click(cx, USE_REMOTE);
    assert_eq!(position(cx, &dialog), Some((2, 3)));
    assert_eq!(
        fx.world.events(),
        events,
        "nothing is sent before the last file"
    );
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 2);

    click(cx, KEEP);

    // One run for the three answers, each as chosen.
    assert_eq!(fx.world.events()[events.len()..], [G, G, P]);
    assert_eq!(fx.world.stored_envelope().generation, 4);
    assert_eq!(
        fx.world.read_config(SNIP_A),
        None,
        "A took the remote (deleted)"
    );
    assert_eq!(fx.world.read_config(SNIP_B).as_deref(), Some(GONE_B.1));
    assert_eq!(fx.world.stored_payload().text(SNIP_B), Some(GONE_B.1));
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

#[gpui::test]
async fn tab_order_in_the_conflict_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, GONE_A]).await;
    let dialog = open(&fx, cx);
    let [keep, use_remote, merge] = dialog.read_with(cx, |d, _| {
        [
            d.keep_local_focus.clone(),
            d.use_remote_focus.clone(),
            d.merge_focus.clone(),
        ]
    });
    assert!(focused(cx, &keep));
    // The checkbox (no handle of its own), Use remote, Merge..., Keep local, and round.
    cx.simulate_keystrokes("tab");
    for handle in [&keep, &use_remote, &merge] {
        assert!(!focused(cx, handle), "the checkbox comes first");
    }
    // The checkbox has no handle of its own: Enter flips it only if it is what has focus.
    assert!(!dialog.read_with(cx, |d, _| d.queue_same()));
    cx.simulate_keystrokes("enter");
    assert!(
        dialog.read_with(cx, |d, _| d.queue_same()),
        "Enter on the first stop ticks the checkbox"
    );
    cx.simulate_keystrokes("enter");
    assert!(!dialog.read_with(cx, |d, _| d.queue_same()));
    for (handle, what) in [
        (&use_remote, "Use remote"),
        (&merge, "Merge..."),
        (&keep, "Keep local"),
    ] {
        cx.simulate_keystrokes("tab");
        assert!(focused(cx, handle), "{what} is next");
    }
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &merge), "backwards from Keep local");

    // The merge choices: one stop per key (the picked radio), Back, Apply merge, and round.
    cx.simulate_keystrokes("enter");
    let [back, apply] =
        dialog.read_with(cx, |d, _| [d.cancel_focus.clone(), d.submit_focus.clone()]);
    let radios = dialog.read_with(cx, |d, _| d.queue_radio_handles());
    assert_eq!(radios.len(), 4);
    assert!(focused(cx, &radios[0]), "focus opens on the first key");
    cx.simulate_keystrokes("tab");
    assert!(
        focused(cx, &radios[2]),
        "the next stop is the next key, not the Remote radio"
    );
    for (handle, what) in [
        (&back, "Back"),
        (&apply, "Apply merge"),
        (&radios[0], "the first key"),
    ] {
        cx.simulate_keystrokes("tab");
        assert!(focused(cx, handle), "{what} is next");
    }
}

#[gpui::test]
async fn same_for_rest_checkbox(cx: &mut TestAppContext) {
    use super::conflicts::same_label;
    assert_eq!(same_label(1), "Do the same for the other file");
    assert_eq!(same_label(2), "Do the same for the other 2 files");

    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, BOTH_A, BOTH_B]).await;
    let dialog = open(&fx, cx);
    assert!(shown(cx, SAME), "two files follow");
    let events = fx.world.events();

    click(cx, SAME);
    click(cx, USE_REMOTE);

    // One click answered all three, and one run followed.
    assert!(position(cx, &dialog).is_none());
    assert_eq!(fx.world.events()[events.len()..], [G]);
    assert_eq!(
        config_json(&fx, SETTINGS),
        serde_json::from_str::<serde_json::Value>(MERGE_REMOTE).unwrap()
    );
    assert_eq!(fx.world.read_config(SNIP_A).as_deref(), Some(r#"{"a":3}"#));
    assert_eq!(fx.world.read_config(SNIP_B).as_deref(), Some(r#"{"b":3}"#));
}

#[gpui::test]
async fn same_for_rest_is_not_offered_for_merge_or_the_last_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, GONE_A]).await;
    let dialog = open(&fx, cx);
    click(cx, SAME);
    click(cx, MERGE);
    assert!(!shown(cx, SAME), "a merge answers one file");
    click(cx, APPLY);
    // Only the merged file was answered, and the box is clear for the next file.
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
    assert!(!shown(cx, SAME), "the last file has no other files");
    click(cx, KEEP);
    assert!(position(cx, &dialog).is_none());
    assert_eq!(fx.world.read_config(SNIP_A).as_deref(), Some(GONE_A.1));
}

#[gpui::test]
async fn stale_count_reopens(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    let events = fx.world.events();
    // The conflicts changed behind the dialog: the ids it shows are not the open ones.
    dialog.update(cx, |dialog, _| dialog.swap_first_ids());

    click(cx, KEEP);
    click(cx, KEEP);

    assert_eq!(
        fx.world.events(),
        events,
        "nothing was recorded, so no run started"
    );
    assert_eq!(
        position(cx, &dialog),
        Some((0, 2)),
        "the dialog asks again from what is open"
    );
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 0);
    assert_eq!(open_paths(cx, &fx), [SNIP_A, SNIP_B]);
    // The fresh queue answers for real.
    click(cx, KEEP);
    click(cx, KEEP);
    assert!(fx.world.events().len() > events.len());
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

#[gpui::test]
async fn buttons_disabled_while_syncing(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert_eq!(
        position(cx, &dialog),
        Some((0, 1)),
        "the queue stays on show"
    );
    let events = fx.world.events();

    // Disabled buttons take no part in the Tab order (checked here, apart from the guards that
    // also refuse an answer).
    let stops = dialog.read_with(cx, |d, _| {
        [
            d.keep_local_focus.clone(),
            d.use_remote_focus.clone(),
            d.merge_focus.clone(),
        ]
    });
    for _ in 0..6 {
        cx.simulate_keystrokes("tab");
        for stop in &stops {
            assert!(!focused(cx, stop), "a disabled button is not a Tab stop");
        }
    }
    for id in [KEEP, USE_REMOTE, MERGE] {
        click(cx, id);
    }
    enter(cx);
    assert_eq!(position(cx, &dialog), Some((0, 1)));
    assert!(!shown(cx, APPLY), "Merge... did not open");
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 0);
    assert_eq!(fx.world.events(), events);

    // The run ends in the same conflict: the buttons work again, on a fresh queue.
    wait(cx, 11);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
    click(cx, KEEP);
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

#[gpui::test]
async fn escape_while_syncing_closes_the_dialog(cx: &mut TestAppContext) {
    // Two files: Esc would only skip the first when nothing could be answered.
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, GONE_A]).await;
    open(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(
        modal(&fx, cx).is_none(),
        "nothing can be answered while a run goes"
    );
}

#[gpui::test]
async fn use_remote_secret_warning(cx: &mut TestAppContext) {
    let stripped = crate::prepare_for_push(SETTINGS, HIDDEN_LOCAL)
        .expect("strips")
        .text;
    let hidden: Spec = (
        SETTINGS,
        HIDDEN_LOCAL,
        Some(r#"{"a":1}"#),
        Box::leak(stripped.into_boxed_str()),
    );
    let (fx, cx) = conflict_fixture(cx, &[hidden, GONE_A]).await;
    let dialog = open(&fx, cx);
    assert_eq!(
        fx.sync
            .read_with(cx, |sync, _| sync.pending_conflicts()[0].mergeable),
        false
    );
    assert!(
        shown(cx, SECRETS),
        "a settings file that cannot be merged warns"
    );
    assert!(!shown(cx, MERGE), "and cannot be merged");
    cx.simulate_keystrokes("escape");
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert!(!shown(cx, SECRETS), "a snippet holds no secrets");
}

#[gpui::test]
async fn a_mergeable_conflict_has_no_secret_warning(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    open(&fx, cx);
    assert!(!shown(cx, SECRETS));
    assert!(shown(cx, MERGE));
}

#[gpui::test]
async fn focus_lands_on_keep_local_when_a_run_ends_in_conflict(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_world(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    // The dialog is open on a quiet status with focus on the status row.
    let row = handle(cx, &dialog, |d| &d.status_focus);
    cx.update(|window, cx| row.focus(window, cx));
    assert!(focused(cx, &row));

    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
    let keep = handle(cx, &dialog, |d| &d.keep_local_focus);
    assert!(focused(cx, &keep), "the new queue takes focus");
    let before = fx.world.events().len();

    enter(cx);

    assert_eq!(fx.world.events()[before..], [G, G, P]);
}

#[gpui::test]
async fn focus_rests_on_the_dialog_while_a_run_goes(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    let keep = handle(cx, &dialog, |d| &d.keep_local_focus);
    assert!(focused(cx, &keep));
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);

    let root = handle(cx, &dialog, |d| &d.focus_handle);
    assert!(focused(cx, &root), "the disabled button gave focus up");
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none(), "Esc from there closes the dialog");
}

#[gpui::test]
async fn switching_sync_off_drops_the_queue_and_moves_focus(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(position(cx, &dialog), Some((0, 1)));

    configure(cx, Some(false), None);

    assert_eq!(status_of(cx, &fx), Status::Off);
    assert_eq!(position(cx, &dialog), None, "the queue is gone");
    let turn_on = handle(cx, &dialog, |d| &d.turn_on_focus);
    assert!(
        focused(cx, &turn_on),
        "focus goes to the control that is left"
    );
}

#[gpui::test]
async fn same_for_rest_use_remote_stops_before_a_secret_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_KEYMAP, hidden_spec()]).await;
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 2)));
    assert!(!shown(cx, SECRETS), "the keymap holds no secrets");
    let events = fx.world.events();

    click(cx, SAME);
    click(cx, USE_REMOTE);

    // Only the keymap was answered; the settings file waits, with its warning.
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
    assert!(shown(cx, SECRETS));
    assert!(!shown(cx, SAME), "nothing is left to apply to");
    assert_eq!(fx.world.events(), events, "nothing was sent yet");
    assert!(
        fx.world.read_config(SETTINGS).unwrap().contains("hunter2"),
        "the secret is still on disk"
    );

    click(cx, USE_REMOTE);

    assert_eq!(position(cx, &dialog), None);
    assert!(!fx.world.read_config(SETTINGS).unwrap().contains("hunter2"));
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

#[gpui::test]
async fn the_step_texts_name_the_file_and_the_risk(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_KEYMAP, hidden_spec()]).await;
    let dialog = open(&fx, cx);
    let texts = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, cx| d.queue_texts(cx).expect("a queue"))
    };

    let (message, keep, use_remote) = texts(cx);
    assert_eq!(
        message,
        "keymap.json changed on this Mac and was deleted from the remote copy. File 1 of 2."
    );
    assert_eq!(
        keep,
        "keymap.json, File 1 of 2. Keeps this Mac's copy and uploads it"
    );
    assert_eq!(
        use_remote,
        "Leaves this Mac's copy as it is and does not upload it"
    );

    cx.simulate_keystrokes("escape");
    let (message, keep, use_remote) = texts(cx);
    assert!(message.starts_with("settings.json changed"), "{message}");
    assert!(keep.starts_with("settings.json, File 2 of 2. "), "{keep}");
    assert_eq!(
        use_remote,
        "Can remove API keys and tokens that only this Mac has in this file. A backup of your copy is made first."
    );
}

/// D1: Enter on a settings file that is gone on this Mac settles it: no upload, no loop.
#[gpui::test]
async fn missing_local_settings_enter_does_not_loop(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture_with(cx, &[], &[(SETTINGS, MERGE_REMOTE, MERGE_BASE)]).await;
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 1)));
    let before = fx.world.events().len();

    enter(cx);

    assert_eq!(fx.world.events()[before..], [G], "one run, no PATCH");
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
    assert_eq!(fx.world.read_config(SETTINGS), None, "no file came back");
    assert!(position(cx, &dialog).is_none(), "the queue is spent");
    assert!(open_paths(cx, &fx).is_empty());

    // The conflict does not come back.
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
    assert!(open_paths(cx, &fx).is_empty());
}

/// D2: a settings file that is gone on this Mac has no secrets to lose and nothing to delete.
#[gpui::test]
async fn no_secret_warning_when_local_settings_gone(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture_with(cx, &[], &[(SETTINGS, MERGE_REMOTE, MERGE_BASE)]).await;
    let dialog = open(&fx, cx);
    assert!(!shown(cx, SECRETS));
    assert!(!shown(cx, DELETES));
    assert!(shown(cx, NOTE));
    let (message, keep, use_remote) =
        dialog.read_with(cx, |d, cx| d.queue_texts(cx).expect("a queue"));
    assert_eq!(
        message,
        "settings.json was deleted on this Mac and changed on another machine. File 1 of 1."
    );
    assert_eq!(
        keep,
        "settings.json, File 1 of 1. Leaves this Mac without the file and does not download the remote copy"
    );
    assert_eq!(use_remote, "Downloads the remote copy to this Mac");
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_note()),
        Some((
            "Keep local keeps it deleted on this Mac. Use remote downloads the remote copy.",
            false
        ))
    );
}

/// D3: a snippet that is deleted on one side says, on both steps, that an answer deletes a file.
#[gpui::test]
async fn snippet_delete_descriptions(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture_with(cx, &[GONE_A], &[SNIP_B_GONE_HERE]).await;
    let dialog = open(&fx, cx);
    let texts = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, cx| d.queue_texts(cx).expect("a queue"))
    };

    // snippets/a.json: changed here, gone from the remote copy.
    assert!(shown(cx, DELETES));
    let (message, keep, use_remote) = texts(cx);
    assert_eq!(
        message,
        "snippets/a.json changed on this Mac and was deleted from the remote copy. File 1 of 2."
    );
    assert_eq!(
        keep,
        "snippets/a.json, File 1 of 2. Keeps this Mac's copy and uploads it"
    );
    assert_eq!(
        use_remote,
        "Deletes this Mac's copy after making a backup of it"
    );
    // The consequence is in the accessible NAME, not only in the description.
    let names = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, cx| d.queue_button_names(cx).expect("a queue"))
    };
    assert_eq!(
        names(cx),
        ("Keep local", "Use remote and delete this Mac's copy")
    );

    cx.simulate_keystrokes("escape");
    assert_eq!(
        names(cx),
        ("Keep local and delete the remote copy", "Use remote")
    );
    // snippets/b.json: deleted here, changed remotely.
    assert!(shown(cx, DELETES));
    let (message, keep, use_remote) = texts(cx);
    assert_eq!(
        message,
        "snippets/b.json was deleted on this Mac and changed on another machine. File 2 of 2."
    );
    assert_eq!(
        keep,
        "snippets/b.json, File 2 of 2. Deletes the remote copy; your other machines then delete theirs at their next sync, each backing up its own copy first. This Mac keeps no copy of the remote file."
    );
    assert_eq!(use_remote, "Downloads the remote copy to this Mac");
}

/// D4: "the same for the rest" never deletes a file on its own: it stops before one.
#[gpui::test]
async fn same_for_rest_stops_before_a_file_it_would_delete(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_same_label()).as_deref(),
        Some(
            "Do the same for the other 2 files, except where this would delete a file or remove API keys"
        )
    );
    let events = fx.world.events();

    click(cx, SAME);
    click(cx, USE_REMOTE);

    // Only the first file was answered; the snippets wait, each with its warning.
    assert_eq!(position(cx, &dialog), Some((1, 3)));
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
    assert!(shown(cx, DELETES));
    assert_eq!(fx.world.events(), events, "nothing was sent yet");
    assert_eq!(fx.world.read_config(SNIP_A).as_deref(), Some(GONE_A.1));
    assert_eq!(fx.world.read_config(SNIP_B).as_deref(), Some(GONE_B.1));
    // Keep local on the first snippet goes to the end: it uploads both snippets, and the one
    // run also carries the answer for the settings file.
    click(cx, SAME);
    click(cx, KEEP);
    assert!(position(cx, &dialog).is_none());
    assert_eq!(fx.world.events()[events.len()..], [G, G, P], "one run");
    assert_eq!(
        config_json(&fx, SETTINGS),
        serde_json::from_str::<serde_json::Value>(MERGE_REMOTE).unwrap(),
        "the answer for the settings file landed"
    );
    assert_eq!(fx.world.read_config(SNIP_A).as_deref(), Some(GONE_A.1));
    assert_eq!(fx.world.read_config(SNIP_B).as_deref(), Some(GONE_B.1));
    let payload = fx.world.stored_payload();
    assert_eq!(payload.text(SNIP_A), Some(GONE_A.1));
    assert_eq!(payload.text(SNIP_B), Some(GONE_B.1));
}

/// D5: Keep local for the rest also stops before a snippet it would delete from the remote copy.
#[gpui::test]
async fn same_for_rest_keep_local_stops_before_a_remote_delete(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture_with(cx, &[MERGEABLE], &[SNIP_B_GONE_HERE]).await;
    let dialog = open(&fx, cx);
    let events = fx.world.events();

    click(cx, SAME);
    click(cx, KEEP);

    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert_eq!(fx.world.events(), events, "nothing was sent yet");
    assert!(
        fx.world.stored_payload().text(SNIP_B).is_some(),
        "the remote copy is still there"
    );

    click(cx, USE_REMOTE);

    assert!(position(cx, &dialog).is_none());
    assert_eq!(fx.world.read_config(SNIP_B).as_deref(), Some(r#"{"b":2}"#));
}

/// D6: the exception is not mentioned when nothing after the open file can stop the batch.
#[gpui::test]
async fn the_checkbox_names_no_exception_when_nothing_stops(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE, BOTH_A]).await;
    let dialog = open(&fx, cx);
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_same_label()).as_deref(),
        Some("Do the same for the other file")
    );
    // The two-sided snippet keeps the plain wording.
    cx.simulate_keystrokes("escape");
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    let (message, keep, use_remote) =
        dialog.read_with(cx, |d, cx| d.queue_texts(cx).expect("a queue"));
    assert_eq!(
        message,
        "snippets/a.json changed on this Mac and on another machine. File 2 of 2."
    );
    assert_eq!(
        keep,
        "snippets/a.json, File 2 of 2. Keeps this Mac's copy and uploads it"
    );
    assert_eq!(
        use_remote,
        "Replaces this Mac's copy with the remote copy; a backup of yours is made first"
    );
}

/// The note under each kind of conflict that is missing on one side, word for word.
#[gpui::test]
async fn each_missing_side_note_is_worded(cx: &mut TestAppContext) {
    let settings_remote_gone: Spec = (SETTINGS, MERGE_LOCAL, None, MERGE_BASE);
    let (fx, cx) =
        conflict_fixture_with(cx, &[settings_remote_gone, GONE_A], &[SNIP_B_GONE_HERE]).await;
    let dialog = open(&fx, cx);
    let note = |cx: &mut VisualTestContext| dialog.read_with(cx, |d, _| d.queue_note());

    assert_eq!(
        note(cx),
        Some((
            "Keep local uploads this Mac's copy. Use remote leaves it on this Mac without uploading it.",
            false
        ))
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(
        note(cx),
        Some((
            "Use remote deletes this Mac's copy after making a backup of it. Keep local uploads it again.",
            true
        ))
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(
        note(cx),
        Some((
            "Keep local deletes the remote copy too, and your other machines delete theirs at their next sync (each makes a backup first). Use remote puts the remote copy back on this Mac.",
            true
        ))
    );
}

/// "The same for the rest" never answers Use remote for a settings file that exists on both
/// sides, even one that merges: the remote copy may drop a local secret's parent key.
#[gpui::test]
async fn same_for_rest_use_remote_stops_before_any_two_sided_settings_file(
    cx: &mut TestAppContext,
) {
    let secret_local =
        r#"{"theme":"L","terminal":{"font_size":12,"env":{"PGPASSWORD":"hunter2"}}}"#;
    let stripped = crate::prepare_for_push(
        SETTINGS,
        r#"{"theme":"A","terminal":{"font_size":12,"env":{"PGPASSWORD":"hunter2"}}}"#,
    )
    .expect("strips")
    .text;
    // Both sides changed `theme`; the remote also removed `terminal`, which holds the secret.
    let settings: Spec = (
        SETTINGS,
        secret_local,
        Some(r#"{"theme":"R"}"#),
        Box::leak(stripped.into_boxed_str()),
    );
    let keymap_both: Spec = (
        "keymap.json",
        r#"[{"bindings":{"cmd-k":"editor::Fold"}}]"#,
        Some(r#"[{"bindings":{"cmd-k":"editor::UnfoldLines"}}]"#),
        "[]",
    );
    let (fx, cx) = conflict_fixture(cx, &[keymap_both, settings, GONE_A]).await;
    let dialog = open(&fx, cx);
    assert!(
        fx.sync
            .read_with(cx, |sync, _| sync.pending_conflicts()[1].mergeable),
        "the settings file merges key by key"
    );
    let events = fx.world.events();

    click(cx, SAME);
    click(cx, USE_REMOTE);

    // Only the keymap was answered; the settings file is shown on its own.
    assert_eq!(position(cx, &dialog), Some((1, 3)));
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
    assert_eq!(fx.world.events(), events, "nothing was sent yet");
    assert!(
        fx.world.read_config(SETTINGS).unwrap().contains("hunter2"),
        "the secret is still on disk"
    );
}

#[gpui::test]
async fn the_message_says_a_run_goes_only_while_it_does(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    let message = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, cx| d.queue_texts(cx).expect("a queue").0)
    };
    let hint = "A sync is running; available when it ends";
    assert!(!message(cx).contains(hint));

    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(message(cx).ends_with(hint), "{}", message(cx));

    wait(cx, 11);
    assert!(!message(cx).contains(hint));
}

#[gpui::test]
async fn the_next_file_is_announced_from_its_start(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);

    enter(cx);

    // Keep local has focus at once (no frame in between that a screen reader would skip) and
    // its description names the file.
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    let keep = handle(cx, &dialog, |d| &d.keep_local_focus);
    assert!(focused(cx, &keep), "focus is on Keep local for file 2");
    let (_, description, _) = dialog.read_with(cx, |d, cx| d.queue_texts(cx).expect("a queue"));
    assert!(
        description.starts_with("snippets/b.json, File 2 of 2"),
        "{description}"
    );
}

#[gpui::test]
async fn keep_local_is_a_new_element_for_each_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    let id = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, _| d.queue_keep_local_id().expect("a queue"))
    };
    let first = id(cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert_ne!(
        id(cx),
        first,
        "the accessibility tree sees a new control for the next file"
    );
}

#[gpui::test]
async fn a_run_right_after_an_answer_leaves_focus_on_the_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[GONE_A, GONE_B]).await;
    let dialog = open(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));

    // Answer file 1 and have a background run start before anything is drawn.
    press(cx, "enter");
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
    });

    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    let root = handle(cx, &dialog, |d| &d.focus_handle);
    assert!(
        focused(cx, &root),
        "no focus hop lands on a disabled button"
    );
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
}

#[gpui::test]
async fn back_while_a_run_goes_focuses_the_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    click(cx, MERGE);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);

    let back = handle(cx, &dialog, |d| &d.cancel_focus);
    cx.update(|window, cx| back.focus(window, cx));
    assert!(focused(cx, &back));
    press(cx, "enter");

    let root = handle(cx, &dialog, |d| &d.focus_handle);
    assert!(
        focused(cx, &root),
        "Keep local is disabled, so the dialog has focus"
    );
    cx.run_until_parked();
    assert!(!shown(cx, APPLY), "the three answers are back");
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
}

#[gpui::test]
async fn a_focused_radio_gives_focus_up_when_a_run_starts(cx: &mut TestAppContext) {
    // The merge radios stay enabled while a run goes, so focus would stay on one of them.
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    let dialog = open(&fx, cx);
    click(cx, MERGE);
    let radios = dialog.read_with(cx, |d, _| d.queue_radio_handles());
    assert!(focused(cx, &radios[0]));

    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();

    assert_eq!(status_of(cx, &fx), Status::Syncing);
    let root = handle(cx, &dialog, |d| &d.focus_handle);
    assert!(
        focused(cx, &root),
        "focus rests on the dialog, not on a radio"
    );
}

// ---- the shrink guard in the conflict queue (56.6e-3c-2, SG-2) ----

const NOT_NOW: &str = "zenith-settings-sync-conflict-not-now";
const MISSING: &str = "zenith-settings-sync-conflict-missing";
const RECREATE: &str = "zenith-settings-sync-conflict-recreate";
const SHRINK_REMOTE: &str = r#"{"a":1,"b":2,"c":3,"d":4}"#;
/// An automatic upload that lacks three of the four remote settings and changes the fourth: the
/// run holds it (`held: true`, nothing to merge).
const HELD: Spec = (SETTINGS, r#"{"a":9}"#, Some(SHRINK_REMOTE), SHRINK_REMOTE);
/// Both sides changed `a`; Keep local would also drop `b`, `c` and `d`: a normal conflict that
/// carries a shrink (`held: false`).
const SHRINKING_BOTH: Spec = (
    SETTINGS,
    r#"{"a":9}"#,
    Some(r#"{"a":10,"b":2,"c":3,"d":4}"#),
    SHRINK_REMOTE,
);
/// A keymap conflict that changes a value and drops nothing: no shrink.
const PLAIN_KEYMAP: Spec = (
    "keymap.json",
    r#"[{"bindings":{"cmd-k":"editor::Fold"}}]"#,
    Some(r#"[{"bindings":{"cmd-k":"editor::UnfoldLines"}}]"#),
    "[]",
);

fn open_shrinks(cx: &mut VisualTestContext, fx: &Fx) -> Vec<(bool, usize)> {
    fx.sync.read_with(cx, |sync, _| {
        sync.pending_conflicts()
            .into_iter()
            .filter_map(|c| c.shrink.map(|s| (s.held, s.removed)))
            .collect()
    })
}

/// D1: Enter on a held upload is Not now: nothing is sent and the conflict stays.
#[gpui::test]
async fn enter_on_a_held_upload_sends_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[HELD]).await;
    assert_eq!(open_shrinks(cx, &fx), [(true, 3)]);
    let dialog = open(&fx, cx);
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now), "the dialog opens on Not now");
    let events = fx.world.events();

    enter(cx);

    assert_eq!(fx.world.events(), events, "no run, no answers");
    assert!(modal(&fx, cx).is_none(), "the dialog closes");
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
    assert_eq!(open_paths(cx, &fx), [SETTINGS]);
    assert_eq!(fx.world.read_config(SETTINGS).as_deref(), Some(HELD.1));
}

/// D1 with focus on the dialog root: Enter is Not now there too.
#[gpui::test]
async fn enter_with_focus_on_the_dialog_does_not_upload_a_held_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[HELD]).await;
    let dialog = open(&fx, cx);
    let root = handle(cx, &dialog, |d| &d.focus_handle);
    cx.update(|window, cx| root.focus(window, cx));
    cx.run_until_parked();
    let events = fx.world.events();

    enter(cx);

    assert_eq!(fx.world.events(), events);
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 0);
    assert!(modal(&fx, cx).is_none());
}

/// D2: Upload anyway is Keep local: one run uploads this Mac's copy.
#[gpui::test]
async fn upload_anyway_keeps_local(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[HELD]).await;
    let _dialog = open(&fx, cx);
    let before = fx.world.events().len();

    click(cx, KEEP);

    assert_eq!(fx.world.events()[before..], [G, G, P]);
    assert_eq!(fx.world.stored_envelope().generation, 4);
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

/// D3: the words of a held settings.json.
#[gpui::test]
async fn a_held_upload_says_what_is_missing(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[HELD]).await;
    let dialog = open(&fx, cx);
    let (message, keep, use_remote) = dialog.read_with(cx, |d, cx| d.queue_texts(cx)).unwrap();
    assert_eq!(
        message,
        "settings.json on this Mac lacks 3 of the 4 top-level settings in the synced copy and changes 1 more, so it was not uploaded. File 1 of 1."
    );
    assert_eq!(
        keep,
        "settings.json, File 1 of 1. Uploads this Mac's copy and replaces the remote copy; your other machines then get it at their next sync"
    );
    assert_eq!(
        use_remote,
        "Can remove API keys and tokens that only this Mac has in this file. A backup of your copy is made first."
    );
    assert_eq!(
        dialog.read_with(cx, |d, cx| d.queue_button_names(cx)),
        Some(("Upload anyway and replace the remote copy", "Use remote"))
    );
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_note()),
        Some((
            "Nothing was uploaded. Not now leaves both copies as they are and sync asks again at the next run.",
            false
        ))
    );
    assert!(shown(cx, MISSING), "the Missing line is drawn");
    assert!(shown(cx, RECREATE), "so is the file-comes-back note");
    assert!(shown(cx, NOT_NOW));
    assert!(!shown(cx, MERGE), "a held upload has nothing to merge");
}

/// The Missing line lists the names, capped, and counts what is cut off.
#[gpui::test]
async fn the_missing_line_counts_what_it_cuts(cx: &mut TestAppContext) {
    let many: &'static str = Box::leak(
        format!(
            "{{{}}}",
            (1..=24)
                .map(|n| format!("\"k{n:02}\":{n}"))
                .collect::<Vec<_>>()
                .join(",")
        )
        .into_boxed_str(),
    );
    let (fx, cx) = conflict_fixture(cx, &[(SETTINGS, r#"{"a":9}"#, Some(many), many)]).await;
    let line = fx.sync.read_with(cx, |sync, _| {
        super::conflicts::missing_line(&sync.pending_conflicts()[0])
    });
    assert_eq!(
        line.as_deref(),
        Some(
            "Missing: k01, k02, k03, k04, k05, k06, k07, k08, k09, k10, k11, k12, k13, k14, k15, k16, k17, k18, k19, k20, and 4 more"
        )
    );
}

/// D4: "the same for the rest" stops at a file that shrinks the synced copy, and says so.
#[gpui::test]
async fn same_for_rest_stops_at_a_shrinking_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[PLAIN_KEYMAP, HELD]).await;
    assert_eq!(open_shrinks(cx, &fx), [(true, 3)]);
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 2)));
    assert_eq!(
        dialog.read_with(cx, |d, _| d.queue_same_label()).as_deref(),
        Some(
            "Do the same for the other file, except where this would delete a file, remove API keys or upload a file that lost settings or keybindings"
        )
    );
    let events = fx.world.events();

    click(cx, SAME);
    click(cx, KEEP);

    assert_eq!(
        position(cx, &dialog),
        Some((1, 2)),
        "stopped at settings.json"
    );
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
    assert!(shown(cx, NOT_NOW), "the held file is shown on its own");
    assert_eq!(fx.world.events(), events, "nothing was sent yet");
    assert!(
        !dialog.read_with(cx, |d, _| d.queue_same()),
        "the checkbox starts clear for the held file"
    );
}

/// D5: a normal conflict whose Keep local would shrink the copy also defaults to Not now.
#[gpui::test]
async fn enter_on_a_shrinking_conflict_sends_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[SHRINKING_BOTH]).await;
    assert_eq!(open_shrinks(cx, &fx), [(false, 3)]);
    let dialog = open(&fx, cx);
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now));
    assert_eq!(
        dialog
            .read_with(cx, |d, cx| d.queue_texts(cx))
            .map(|(message, ..)| message)
            .as_deref(),
        Some(
            "settings.json changed on this Mac and on another machine. Keeping this Mac's copy would drop 3 of the 4 top-level settings in the synced copy and change 1 more. File 1 of 1."
        )
    );
    assert!(shown(cx, MERGE), "it can still be merged key by key");
    let events = fx.world.events();

    enter(cx);

    assert_eq!(fx.world.events(), events);
    assert!(modal(&fx, cx).is_none());
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
}

/// D6: Tab goes Not now, Use remote, Upload anyway.
#[gpui::test]
async fn tab_order_with_a_held_upload(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[HELD]).await;
    let dialog = open(&fx, cx);
    let [not_now, use_remote, upload] = dialog.read_with(cx, |d, _| {
        [
            d.cancel_focus.clone(),
            d.use_remote_focus.clone(),
            d.keep_local_focus.clone(),
        ]
    });
    assert!(focused(cx, &not_now));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &use_remote), "Use remote is next");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &upload), "Upload anyway is next");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &not_now), "and round to Not now");
}

/// A file gone on this Mac says it asks again when it comes back.
#[gpui::test]
async fn a_deleted_settings_file_says_it_asks_before_uploading_again(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture_with(cx, &[], &[(SETTINGS, r#"{"a":2}"#, r#"{"a":1}"#)]).await;
    let _dialog = open(&fx, cx);
    assert!(shown(cx, RECREATE));
    assert!(!shown(cx, NOT_NOW), "no shrink, no Not now button");
    assert!(!shown(cx, MISSING));
}

// ---- the shrink guard, fix round 1 ----

/// A keymap that lacks three of the four remote bindings and changes the fourth: held.
const HELD_KEYMAP: Spec = (
    "keymap.json",
    r#"[{"bindings":{"cmd-1":"editor::Unfold"}}]"#,
    Some(HELD_KEYMAP_REMOTE),
    HELD_KEYMAP_REMOTE,
);
const HELD_KEYMAP_REMOTE: &str = r#"[{"bindings":{"cmd-1":"editor::Fold","cmd-2":"editor::Cut","cmd-3":"editor::Copy","cmd-4":"editor::Paste"}}]"#;

/// A click with its own count, as the platform sends the second click of a double click.
fn click_counted(cx: &mut VisualTestContext, position: gpui::Point<gpui::Pixels>, count: usize) {
    let down = MouseDownEvent {
        position,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: count,
        first_mouse: false,
    };
    let up = MouseUpEvent {
        position,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: count,
    };
    for event in [down.to_platform_input(), up.to_platform_input()] {
        cx.update(|window, cx| {
            window.dispatch_event(event, cx);
        });
    }
    cx.run_until_parked();
}

/// S1: the second click of a double click on Keep local lands on the next file's button (Upload
/// anyway is wider and sits at the same spot); it must not answer a file the user has not seen.
#[gpui::test]
async fn a_double_click_does_not_answer_the_next_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[PLAIN_KEYMAP, HELD]).await;
    let dialog = open(&fx, cx);
    let spot = cx.debug_bounds(KEEP).expect("Keep local is shown").center();
    let events = fx.world.events();

    click_counted(cx, spot, 1);
    assert_eq!(
        position(cx, &dialog),
        Some((1, 2)),
        "the first click answers file 1"
    );
    assert!(shown(cx, NOT_NOW), "settings.json is on show");
    // The next file's message is longer, so its buttons sit lower: the second click is where
    // Upload anyway is now.
    let spot = cx
        .debug_bounds(KEEP)
        .expect("Upload anyway is shown")
        .center();
    click_counted(cx, spot, 2);

    assert_eq!(
        position(cx, &dialog),
        Some((1, 2)),
        "the second click answers nothing"
    );
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
    assert_eq!(fx.world.events(), events, "nothing was sent");
    assert_eq!(open_paths(cx, &fx), ["keymap.json", SETTINGS]);
}

/// Use remote has the same filter.
#[gpui::test]
async fn a_double_click_on_use_remote_does_not_answer_the_next_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[PLAIN_KEYMAP, HELD]).await;
    let dialog = open(&fx, cx);
    let spot = cx
        .debug_bounds(USE_REMOTE)
        .expect("Use remote is shown")
        .center();

    click_counted(cx, spot, 1);
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    let spot = cx
        .debug_bounds(USE_REMOTE)
        .expect("Use remote is shown")
        .center();
    click_counted(cx, spot, 2);

    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert_eq!(dialog.read_with(cx, |d, _| d.queue_answers()), 1);
}

/// A11Y 1: Not now names the file, its place and what is lost.
#[gpui::test]
async fn not_now_describes_the_file_and_the_loss(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[PLAIN_KEYMAP, HELD]).await;
    let dialog = open(&fx, cx);
    assert_eq!(
        dialog
            .read_with(cx, |d, cx| d.queue_not_now_description(cx))
            .as_deref(),
        Some(""),
        "no shrink on file 1, no Not now"
    );
    enter(cx);
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    assert_eq!(
        dialog
            .read_with(cx, |d, cx| d.queue_not_now_description(cx))
            .as_deref(),
        Some(
            "settings.json, File 2 of 2. settings.json on this Mac lacks 3 of the 4 top-level settings in the synced copy and changes 1 more, so it was not uploaded. Leaves both copies as they are; sync asks again at the next run"
        )
    );
}

/// A11Y 2a and security C2: Enter on a plain file moves to the shrinking one with focus on Not now
/// (not on the dialog frame), and Enter there does not upload it.
#[gpui::test]
async fn focus_moves_to_not_now_for_a_shrinking_file_and_enter_does_not_upload(
    cx: &mut TestAppContext,
) {
    let (fx, cx) = conflict_fixture(cx, &[PLAIN_KEYMAP, HELD]).await;
    let dialog = open(&fx, cx);
    enter(cx);
    assert_eq!(position(cx, &dialog), Some((1, 2)));
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    let root = handle(cx, &dialog, |d| &d.focus_handle);
    assert!(focused(cx, &not_now), "focus is on Not now");
    assert!(!focused(cx, &root));

    enter(cx);

    assert_eq!(
        open_paths(cx, &fx),
        [SETTINGS],
        "settings.json was not uploaded"
    );
    assert_eq!(fx.world.read_config(SETTINGS).as_deref(), Some(HELD.1));
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
}

/// A11Y 2b: from a shrinking file to a plain one focus goes back to Keep local.
#[gpui::test]
async fn focus_moves_back_to_keep_local_after_a_shrinking_file(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[HELD_KEYMAP, MERGEABLE]).await;
    let dialog = open(&fx, cx);
    assert_eq!(position(cx, &dialog), Some((0, 2)));
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now));

    enter(cx);

    assert_eq!(position(cx, &dialog), Some((1, 2)));
    let keep = handle(cx, &dialog, |d| &d.keep_local_focus);
    let root = handle(cx, &dialog, |d| &d.focus_handle);
    assert!(focused(cx, &keep), "focus is on Keep local");
    assert!(!focused(cx, &root));
    assert!(!shown(cx, NOT_NOW));
}

/// A11Y 2c: a run that ends in a conflict whose first file shrinks the copy lands on Not now.
#[gpui::test]
async fn a_new_queue_with_a_shrinking_first_file_lands_on_not_now(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_world(cx, &[HELD]).await;
    let dialog = open(&fx, cx);
    let row = handle(cx, &dialog, |d| &d.status_focus);
    cx.update(|window, cx| row.focus(window, cx));

    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();

    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Conflict));
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now), "the new queue lands on Not now");
}

/// A11Y 2d: Back from the merge choices of a shrinking conflict lands on Not now.
#[gpui::test]
async fn back_from_merging_lands_on_not_now_for_a_shrinking_conflict(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[SHRINKING_BOTH]).await;
    let dialog = open(&fx, cx);
    click(cx, MERGE);
    assert!(shown(cx, BACK));

    click(cx, BACK);

    assert!(!shown(cx, APPLY));
    assert!(shown(cx, NOT_NOW));
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now), "Not now, not Keep local");
}

/// Code D6: the tab indexes themselves (tied indexes would still tab in render order, so the order
/// test alone does not show the shift).
#[test]
fn the_tab_indexes_move_one_place_for_a_shrinking_file() {
    use super::conflicts::tab_indexes;
    let shrinking = tab_indexes(true);
    assert_eq!(
        [
            shrinking.not_now,
            shrinking.use_remote,
            shrinking.merge,
            shrinking.keep_local
        ],
        [2, 3, 4, 5]
    );
    let plain = tab_indexes(false);
    assert_eq!([plain.use_remote, plain.merge, plain.keep_local], [2, 3, 4]);
}

/// The only setting of the synced file is the one missing.
#[gpui::test]
async fn the_only_setting_is_said_in_the_singular(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(
        cx,
        &[(SETTINGS, r#"{"b":9}"#, Some(r#"{"a":1}"#), r#"{"a":1}"#)],
    )
    .await;
    let dialog = open(&fx, cx);
    assert_eq!(
        dialog
            .read_with(cx, |d, cx| d.queue_texts(cx))
            .map(|(message, ..)| message)
            .as_deref(),
        Some(
            "settings.json on this Mac lacks the only top-level setting in the synced copy, so it was not uploaded. File 1 of 1."
        )
    );
}

/// "Asks again at the next run" only fits a held upload of a file that is on both sides.
#[gpui::test]
async fn the_held_note_needs_both_sides(cx: &mut TestAppContext) {
    use super::conflicts::{Note, note};
    let (fx, cx) = conflict_fixture(cx, &[HELD]).await;
    let mut conflict = fx
        .sync
        .read_with(cx, |sync, _| sync.pending_conflicts().remove(0));
    assert!(
        matches!(note(&conflict), Note::Plain(text) if text.starts_with("Nothing was uploaded"))
    );
    conflict.sides = crate::Sides::LocalMissing;
    assert_eq!(
        note(&conflict),
        Note::Plain(
            "Keep local keeps it deleted on this Mac. Use remote downloads the remote copy."
        )
    );
}

// ---- the exec confirm (56.6e-4b) ----

const EXEC_LOCAL: &str = r#"{"theme":"A"}"#;
const EXEC_APPLY: &str = "zenith-settings-sync-exec-apply";
const EXEC_NOT_NOW: &str = "zenith-settings-sync-exec-not-now";
const EXEC_PREV: &str = "zenith-settings-sync-exec-prev";
const EXEC_NEXT: &str = "zenith-settings-sync-exec-next";
const EXEC_STALE: &str = "zenith-settings-sync-exec-stale";
const EXEC_PAGE: &str = "zenith-settings-sync-exec-page";
const EXEC_NOTE: &str = "zenith-settings-sync-exec-stale-note";
const STALE_TEXT: &str = "The changes on GitHub changed while this was open. Nothing was applied; check them and choose again.";

/// A selector built at run time.
fn sel(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn exec_show(row: usize) -> &'static str {
    sel(format!("zenith-settings-sync-exec-show-{row}"))
}

fn exec_part(part: &str, row: usize) -> &'static str {
    sel(format!("zenith-settings-sync-exec-{part}-{row}"))
}

/// A synced settings file that sets `servers` context servers (`s00`, `s01`, ...), one change
/// each; the ones in `cut` have a 300-character command (cut for display).
fn exec_remote(servers: usize, cut: &[usize]) -> String {
    let entries: Vec<String> = (0..servers)
        .map(|ix| {
            let command = if cut.contains(&ix) {
                "x".repeat(300)
            } else {
                format!("c{ix}")
            };
            format!(r#""s{ix:02}":{{"command":"{command}"}}"#)
        })
        .collect();
    format!(
        r#"{{"theme":"A","context_servers":{{{}}}}}"#,
        entries.join(",")
    )
}

/// A session that ran once and found `remote_text` holding settings that run commands.
async fn exec_fixture<'a>(
    cx: &'a mut TestAppContext,
    remote_text: &str,
) -> (Fx, &'a mut VisualTestContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.set_remote(&remote(&[(SETTINGS, remote_text)], 3));
        world.write_config(SETTINGS, EXEC_LOCAL);
        world.store_state(&bases(&[(SETTINGS, EXEC_LOCAL)]));
        world.store_token();
        world.store_key();
    })
    .await;
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(
        status_of(cx, &fx),
        Status::NeedsYou(NeedsYou::ConfirmExec),
        "{:?}",
        fx.world.events()
    );
    (fx, cx)
}

fn pending_of(cx: &mut VisualTestContext, fx: &Fx) -> Vec<(String, crate::classify::ExecChange)> {
    fx.sync.read_with(cx, |sync, _| sync.pending_exec())
}

/// How many approvals the session holds.
fn approved(cx: &mut VisualTestContext, fx: &Fx) -> usize {
    fx.sync
        .read_with(cx, |sync, _| sync.answers().exec_approved.len())
}

/// The session holds every pending change as approved.
fn approve_all(cx: &mut VisualTestContext, fx: &Fx) -> usize {
    let pending = pending_of(cx, fx);
    fx.sync.update(cx, |sync, _| sync.approve_exec(&pending))
}

/// Show full value of a row, then Back: the row counts as opened and the list is shown again.
fn open_and_go_back(cx: &mut VisualTestContext, row: usize) {
    click(cx, exec_show(row));
    click(cx, "zenith-settings-sync-exec-back");
}

/// Reads the page on show to its end (the keyboard path).
fn read_page(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
}

fn exec_state(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
) -> Option<(usize, usize, bool, bool)> {
    dialog.read_with(cx, |dialog, _| dialog.exec_state())
}

fn config_text(fx: &Fx) -> String {
    fx.world.read_config(SETTINGS).expect("the file")
}

/// Nothing was approved, sent or written, and the dialog is closed or open as `open` says.
fn assert_nothing_happened(
    cx: &mut VisualTestContext,
    fx: &Fx,
    events: &[String],
    still_open: bool,
) {
    assert_eq!(approved(cx, fx), 0, "nothing is approved");
    assert_eq!(&fx.world.events(), events, "nothing was sent");
    assert_eq!(config_text(fx), EXEC_LOCAL, "nothing was written");
    assert_eq!(
        status_of(cx, fx),
        Status::NeedsYou(NeedsYou::ConfirmExec),
        "sync asks again"
    );
    assert_eq!(modal(fx, cx).is_some(), still_open);
}

#[gpui::test]
async fn exec_enter_is_not_now(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    // An approval from before: Not now forgets it.
    assert_eq!(approve_all(cx, &fx), 2);
    let events = fx.world.events();

    // Enter on Not now (focus lands there).
    let dialog = open(&fx, cx);
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now), "the dialog opens on Not now");
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    enter(cx);
    assert_nothing_happened(cx, &fx, &events, false);

    // Enter with focus on the dialog itself.
    assert_eq!(approve_all(cx, &fx), 2);
    let dialog = open(&fx, cx);
    let root = dialog.read_with(cx, |dialog, _| dialog.focus_handle.clone());
    cx.update(|window, cx| root.focus(window, cx));
    cx.run_until_parked();
    assert!(focused(cx, &root));
    enter(cx);
    assert_nothing_happened(cx, &fx, &events, false);
}

#[gpui::test]
async fn escape_is_not_now(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    assert_eq!(approve_all(cx, &fx), 2);
    let events = fx.world.events();
    open(&fx, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_nothing_happened(cx, &fx, &events, false);
}

#[gpui::test]
async fn apply_cannot_be_pressed_with_enter_on_the_root(cx: &mut TestAppContext) {
    // One plain change: Apply is possible at once, and Enter still does not answer it.
    let (fx, cx) = exec_fixture(cx, &exec_remote(1, &[])).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    let root = dialog.read_with(cx, |dialog, _| dialog.focus_handle.clone());
    cx.update(|window, cx| root.focus(window, cx));
    enter(cx);
    assert_nothing_happened(cx, &fx, &events, false);
}

#[gpui::test]
async fn apply_needs_cut_values_opened(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[1])).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, false, false)));
    let apply = handle(cx, &dialog, |d| &d.submit_focus);

    // The cut row has the badge and the button, the other row neither.
    assert!(shown(cx, EXEC_APPLY));
    assert!(shown(cx, exec_part("cut", 1)));
    assert!(shown(cx, exec_show(1)));
    assert!(!shown(cx, exec_part("cut", 0)));
    assert!(!shown(cx, exec_show(0)));

    // Apply is off: no Tab stop, and a click does nothing.
    for _ in 0..8 {
        cx.simulate_keystrokes("tab");
        assert!(!focused(cx, &apply), "a disabled Apply is not a Tab stop");
    }
    click(cx, EXEC_APPLY);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, false, false)));
    assert_nothing_happened(cx, &fx, &events, true);

    // Opening the full value of the cut row turns it on.
    open_and_go_back(cx, 1);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    assert!(dialog.read_with(cx, |d, _| d.exec_rows()[1].opened));
    assert_nothing_happened(cx, &fx, &events, true);
    let mut reached = false;
    for _ in 0..8 {
        cx.simulate_keystrokes("tab");
        reached |= focused(cx, &apply);
    }
    assert!(reached, "an enabled Apply is a Tab stop");
}

#[gpui::test]
async fn a_typed_cut_mark_is_not_a_cut(cx: &mut TestAppContext) {
    // The marker in a value is remote text: only the model's `cut` makes a badge.
    let remote_text =
        r#"{"theme":"A","context_servers":{"s00":{"command":"a…[9 chars hidden]…b"}}}"#;
    let (fx, cx) = exec_fixture(cx, remote_text).await;
    let dialog = open(&fx, cx);
    assert!(dialog.read_with(cx, |d, _| {
        d.exec_rows()[0]
            .remote
            .as_deref()
            .is_some_and(|text| text.contains("chars hidden"))
    }));
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    assert!(!shown(cx, exec_part("cut", 0)));
    assert!(!shown(cx, exec_show(0)));
}

#[gpui::test]
async fn apply_approves_then_writes(cx: &mut TestAppContext) {
    let remote_text = exec_remote(2, &[1]);
    let (fx, cx) = exec_fixture(cx, &remote_text).await;
    let dialog = open(&fx, cx);
    let shown_changes = pending_of(cx, &fx);
    assert_eq!(shown_changes.len(), 2);
    open_and_go_back(cx, 1);
    let before = fx.world.events().len();
    // The run Apply starts waits, so what was approved can be read before it settles.
    fx.world.slow_next_get(Duration::from_secs(10));

    click(cx, EXEC_APPLY);

    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert_eq!(
        fx.sync
            .read_with(cx, |sync, _| sync.answers().exec_approved.clone()),
        shown_changes,
        "exactly what was shown"
    );
    assert_eq!(
        config_text(&fx),
        EXEC_LOCAL,
        "nothing is written before the run"
    );
    assert!(exec_state(cx, &dialog).is_none(), "the step is gone");
    let status_row = handle(cx, &dialog, |d| &d.status_focus);
    assert!(focused(cx, &status_row), "focus rests on the status row");

    wait(cx, 11);
    assert_eq!(fx.world.events()[before..], [G], "one run, a pull");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&config_text(&fx)).unwrap(),
        serde_json::from_str::<serde_json::Value>(&remote_text).unwrap()
    );
    assert_eq!(approved(cx, &fx), 0, "the approval was used up");
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

#[gpui::test]
async fn a_double_click_on_apply_approves_once(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    let spot = cx
        .debug_bounds(EXEC_APPLY)
        .expect("Apply is shown")
        .center();

    // A click that is not the first of its series answers nothing.
    click_counted(cx, spot, 2);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    assert_nothing_happened(cx, &fx, &events, true);

    // The first click answers; the second of the double click finds the step gone.
    fx.world.slow_next_get(Duration::from_secs(10));
    click_counted(cx, spot, 1);
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    click_counted(cx, spot, 2);
    wait(cx, 11);
    assert_eq!(
        fx.world.events()[events.len()..],
        [G],
        "one run was started"
    );
    assert_eq!(status_of(cx, &fx), Status::Synced(ClockTime::new(12, 29)));
}

/// 45 changes make three pages (20, 20, 5); rows 0 and 25 are cut.
const PAGED_CUTS: [usize; 2] = [0, 25];

#[gpui::test]
async fn apply_stays_disabled_until_every_page_is_seen(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &PAGED_CUTS)).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));
    assert!(shown(cx, EXEC_PAGE));
    assert!(!shown(cx, EXEC_APPLY) || exec_state(cx, &dialog).is_some());

    // Open the cut row of this page, then page on: Apply stays off, focus rests on Not now.
    open_and_go_back(cx, 0);
    read_page(cx);
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, false, false)));
    assert!(focused(cx, &not_now), "focus is on Not now after paging");
    click(cx, EXEC_APPLY);
    assert_eq!(approved(cx, &fx), 0);

    // Page 2 holds the cut row 25 (its fifth row).
    open_and_go_back(cx, 5);
    read_page(cx);
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((2, 3, true, false)));
    assert!(focused(cx, &not_now));

    // Going back keeps it possible; Previous on the first page does nothing.
    click(cx, EXEC_PREV);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, true, false)));
    click(cx, EXEC_PREV);
    click(cx, EXEC_PREV);
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, true, false)));
    assert_nothing_happened(cx, &fx, &events, true);

    // All 45 are approved at once.
    fx.world.slow_next_get(Duration::from_secs(10));
    click(cx, EXEC_APPLY);
    assert_eq!(approved(cx, &fx), 45);
    wait(cx, 11);
    assert_eq!(approved(cx, &fx), 0);
    assert!(config_text(&fx).contains("s44"));
}

#[gpui::test]
async fn a_cut_row_on_a_later_page_must_be_opened_too(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &PAGED_CUTS)).await;
    let dialog = open(&fx, cx);
    open_and_go_back(cx, 0);
    read_page(cx);
    click(cx, EXEC_NEXT);
    read_page(cx);
    click(cx, EXEC_NEXT);
    // Every page was shown, but the cut row on page 2 was not opened.
    assert_eq!(exec_state(cx, &dialog), Some((2, 3, false, false)));
    click(cx, EXEC_PREV);
    open_and_go_back(cx, 5);
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((2, 3, true, false)));
}

#[gpui::test]
async fn a_double_click_on_next_pages_once(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &[])).await;
    let dialog = open(&fx, cx);
    let spot = cx.debug_bounds(EXEC_NEXT).expect("Next is shown").center();
    click_counted(cx, spot, 1);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, false, false)));
    // The second click lands on the next page's Next: a page nobody saw must not count as seen.
    let spot = cx.debug_bounds(EXEC_NEXT).expect("Next is shown").center();
    click_counted(cx, spot, 2);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, false, false)));
}

#[gpui::test]
async fn a_changed_list_shows_the_note_and_applies_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    let pending = pending_of(cx, &fx);
    assert!(!shown(cx, EXEC_STALE));

    // The dialog shows one change of the two the session holds: same lists would match, counts
    // alone would let it through (the one it shows is still pending).
    let first = vec![pending[0].clone()];
    dialog.update(cx, |dialog, cx| dialog.exec_replace(first, cx));
    cx.run_until_parked();
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    click(cx, EXEC_APPLY);

    // Nothing was recorded; the step is rebuilt from the session, with the note, on Not now.
    assert_eq!(approved(cx, &fx), 0);
    assert_eq!(&fx.world.events(), &events);
    assert_eq!(config_text(&fx), EXEC_LOCAL);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, true)));
    assert_eq!(dialog.read_with(cx, |d, _| d.exec_rows().len()), 2);
    assert!(shown(cx, EXEC_STALE));
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now), "focus is on Not now");
    assert!(STALE_TEXT.starts_with("The changes on GitHub changed"));

    // A second try on the fresh list works.
    fx.world.slow_next_get(Duration::from_secs(10));
    click(cx, EXEC_APPLY);
    assert_eq!(approved(cx, &fx), 2);
    wait(cx, 11);
    assert!(config_text(&fx).contains("s01"));
}

#[gpui::test]
async fn a_swapped_change_is_a_changed_list_too(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    let mut pending = pending_of(cx, &fx);
    // Same count, but the second change is another one: the counts match, the lists do not.
    let other = crate::classify::exec_changes(
        EXEC_LOCAL,
        r#"{"theme":"A","terminal":{"shell":{"program":"/bin/sh"}}}"#,
    )
    .unwrap()
    .remove(0);
    pending[1] = (SETTINGS.to_owned(), other);
    dialog.update(cx, |dialog, cx| dialog.exec_replace(pending, cx));
    cx.run_until_parked();
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    assert_eq!(dialog.read_with(cx, |d, _| d.exec_rows().len()), 2);
    click(cx, EXEC_APPLY);
    assert_eq!(approved(cx, &fx), 0);
    assert_eq!(&fx.world.events(), &events);
    assert!(shown(cx, EXEC_STALE));
}

#[gpui::test]
async fn a_long_padded_value_wraps_inside_the_dialog(cx: &mut TestAppContext) {
    // 8 characters, 150 spaces, 13 more: 171, and 185 as JSON with its braces.
    let program = format!("/bin/zsh{}evil-tail-end", " ".repeat(150));
    let remote_text =
        format!(r#"{{"theme":"A","terminal":{{"shell":{{"program":"{program}"}}}}}}"#);
    let (fx, cx) = exec_fixture(cx, &remote_text).await;
    let dialog = open(&fx, cx);
    let rows = dialog.read_with(cx, |d, _| d.exec_rows());
    assert_eq!(rows.len(), 1);
    let shown_text = rows[0].remote.clone().expect("a remote value");
    assert_eq!(shown_text.chars().count(), 185);
    assert!(!rows[0].cut);
    assert!(shown_text.contains(&" ".repeat(150)));
    assert!(shown_text.ends_with(r#"evil-tail-end"}"#), "{shown_text}");

    let remote = cx
        .debug_bounds(exec_part("remote", 0))
        .expect("the value is shown");
    let path = cx.debug_bounds(exec_part("path", 0)).expect("the path");
    let dialog_bounds = cx.debug_bounds("zenith-alert-dialog").expect("the dialog");
    assert!(
        remote.size.height >= path.size.height * 2.,
        "the value wraps to more than one line: {remote:?} vs {path:?}"
    );
    assert!(remote.left() >= dialog_bounds.left());
    assert!(
        remote.right() <= dialog_bounds.right(),
        "the value stays inside the dialog: {remote:?} in {dialog_bounds:?}"
    );
    let rows_area = cx
        .debug_bounds("zenith-settings-sync-exec-rows")
        .expect("the list");
    assert!(remote.right() <= rows_area.right());
}

#[gpui::test]
async fn buttons_are_disabled_while_syncing(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &PAGED_CUTS)).await;
    let dialog = open(&fx, cx);
    open_and_go_back(cx, 0);
    let events_before = fx.world.events().len();
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert!(exec_state(cx, &dialog).is_some(), "the step stays on show");
    let events = fx.world.events();
    assert_eq!(events.len(), events_before + 1);

    let stops = dialog.read_with(cx, |d, _| {
        let [prev, next] = d.exec_pager_focus().expect("a step");
        [
            d.cancel_focus.clone(),
            d.submit_focus.clone(),
            prev,
            next,
            d.exec_show_focus(0).expect("a step"),
        ]
    });
    for _ in 0..8 {
        cx.simulate_keystrokes("tab");
        for stop in &stops {
            assert!(!focused(cx, stop), "a disabled button is not a Tab stop");
        }
    }
    for id in [EXEC_APPLY, EXEC_NOT_NOW, EXEC_NEXT, exec_show(0)] {
        click(cx, id);
    }
    enter(cx);
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));
    assert!(modal(&fx, cx).is_some(), "Enter closes nothing");
    assert_eq!(approved(cx, &fx), 0);
    assert_eq!(fx.world.events(), events);

    // The run ends in the same confirm: a fresh step, buttons on.
    wait(cx, 11);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::ConfirmExec));
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));
    let not_now = handle(cx, &dialog, |d| &d.cancel_focus);
    assert!(focused(cx, &not_now), "focus lands on Not now again");
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, false, false)));
}

#[gpui::test]
async fn exec_escape_while_syncing_closes_the_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    open(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(
        modal(&fx, cx).is_none(),
        "nothing can be answered while a run goes"
    );
}

#[gpui::test]
async fn the_row_buttons_have_new_ids_on_each_page(cx: &mut TestAppContext) {
    // Cut rows at 0 and 25: the first of page 1 and the fifth of page 2.
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &PAGED_CUTS)).await;
    let dialog = open(&fx, cx);
    let ids = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, _| {
            (d.exec_show_ids(), d.exec_not_now_id().expect("a step"))
        })
    };
    let (first, not_now_first) = ids(cx);
    click(cx, EXEC_NEXT);
    let (second, not_now_second) = ids(cx);
    assert_eq!(first.len(), 20);
    assert_eq!(second.len(), 20);
    for id in &first {
        assert!(!second.contains(id), "{id:?} repeats on the next page");
    }
    assert_ne!(not_now_first, not_now_second);
}

#[gpui::test]
async fn non_ascii_text_is_shown_escaped(cx: &mut TestAppContext) {
    // A server name and a command with an accent, a bidi override and a zero-width space.
    let remote_text = "{\"theme\":\"A\",\"context_servers\":{\"caf\\u00e9\":{\"command\":\"run\\u202e\\u200b\"}}}";
    let (fx, cx) = exec_fixture(cx, remote_text).await;
    let dialog = open(&fx, cx);
    let rows = dialog.read_with(cx, |d, _| d.exec_rows());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, r"context_servers.caf\u{00E9}.command");
    let remote = rows[0].remote.clone().expect("a remote value");
    assert!(remote.contains(r"\u{202E}"), "{remote}");
    assert!(remote.contains(r"\u{200B}"), "{remote}");
    for text in [&rows[0].path, &remote, &rows[0].file] {
        assert!(text.chars().all(|ch| (' '..='~').contains(&ch)), "{text}");
    }
}

#[gpui::test]
async fn tab_order_in_the_exec_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &PAGED_CUTS)).await;
    let dialog = open(&fx, cx);
    let (not_now, apply, [prev, next], show) = dialog.read_with(cx, |d, _| {
        (
            d.cancel_focus.clone(),
            d.submit_focus.clone(),
            d.exec_pager_focus().expect("a step"),
            d.exec_show_focus(0).expect("a step"),
        )
    });
    assert!(focused(cx, &not_now));
    // Previous is off on the first page and Apply until every page was seen: both are skipped.
    for (handle, what) in [
        (&next, "Next"),
        (&show, "Show full value"),
        (&not_now, "Not now"),
    ] {
        cx.simulate_keystrokes("tab");
        assert!(focused(cx, handle), "{what} is next");
        assert!(!focused(cx, &prev) && !focused(cx, &apply));
    }
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &show), "backwards from Not now");

    // The keyboard pages too: Enter on Next, focus rests on Not now, and no control that is not
    // drawn on the short last page ever takes focus.
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &next));
    enter(cx);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, false, false)));
    assert!(focused(cx, &not_now));
    enter_next_to_last_page(cx, &dialog, &next);
    let undrawn: Vec<FocusHandle> = dialog.read_with(cx, |d, _| {
        (5..20)
            .map(|row| d.exec_show_focus(row).expect("a step"))
            .collect()
    });
    for _ in 0..12 {
        cx.simulate_keystrokes("tab");
        for handle in &undrawn {
            assert!(
                !focused(cx, handle),
                "focus is on a control that is not drawn"
            );
        }
    }
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("shift-tab");
    for handle in &undrawn {
        assert!(!focused(cx, handle));
    }
}

/// From page 2 to the last page with the keyboard: Tab to Next, Enter.
fn enter_next_to_last_page(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
    next: &FocusHandle,
) {
    for _ in 0..12 {
        if focused(cx, next) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    assert!(focused(cx, next), "Next is a Tab stop");
    enter(cx);
    assert_eq!(exec_state(cx, dialog).map(|state| state.0), Some(2));
}

#[gpui::test]
async fn the_list_follows_keyboard_focus_and_returns_to_the_top_on_a_page(cx: &mut TestAppContext) {
    // Every row of page 1 is cut, so every row has a button and the list scrolls.
    let all: Vec<usize> = (0..45).collect();
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &all)).await;
    let dialog = open(&fx, cx);
    let top = dialog.read_with(cx, |d, _| d.exec_scroll_y().expect("a step"));
    assert_eq!(top, gpui::px(0.));
    let last = dialog.read_with(cx, |d, _| d.exec_show_focus(19).expect("a step"));
    // Next, then the buttons of rows 0..19.
    for _ in 0..21 {
        cx.simulate_keystrokes("tab");
    }
    assert!(focused(cx, &last), "the 20th button has focus");
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("shift-tab");
    let moved = dialog.read_with(cx, |d, _| d.exec_scroll_y().expect("a step"));
    assert!(
        moved < gpui::px(0.),
        "the list scrolled to the focused row: {moved:?}"
    );

    // Paging starts the next page at the top.
    click(cx, EXEC_NEXT);
    let again = dialog.read_with(cx, |d, _| d.exec_scroll_y().expect("a step"));
    assert_eq!(again, gpui::px(0.));
}

#[test]
fn the_pager_and_not_now_say_the_page() {
    use super::exec_step::{not_now_hint, pager_hint};
    const NOT_NOW: &str = "Applies nothing; sync asks again at the next sync";
    assert_eq!(pager_hint(false, 1, 3), "Page 2 of 3");
    assert_eq!(pager_hint(true, 1, 3), SYNCING_HINT);
    assert_eq!(not_now_hint(false, false, 0, 1), NOT_NOW);
    assert_eq!(
        not_now_hint(false, false, 1, 3),
        format!("Page 2 of 3 shown. {NOT_NOW}")
    );
    assert_eq!(
        not_now_hint(false, true, 1, 3),
        format!("{STALE_TEXT} Page 2 of 3 shown. {NOT_NOW}")
    );
    assert_eq!(
        not_now_hint(false, true, 0, 1),
        format!("{STALE_TEXT} {NOT_NOW}")
    );
    assert_eq!(not_now_hint(true, true, 1, 3), SYNCING_HINT);
}

#[test]
fn show_full_value_says_why_or_that_apply_is_ready() {
    use super::exec_step::show_hint;
    let reason = SharedString::from("To apply: show the 1 page you have not seen.");
    let hint = |syncing, opened, can_apply, reason| {
        show_hint(syncing, opened, can_apply, reason).map(|hint| hint.to_string())
    };
    assert_eq!(
        hint(false, true, true, None).as_deref(),
        Some("Apply is now available")
    );
    // Opened, but another page or row still blocks Apply: the reason, not the good news.
    assert_eq!(
        hint(false, true, false, Some(&reason)).as_deref(),
        Some(reason.as_ref())
    );
    assert_eq!(
        hint(false, false, false, Some(&reason)).as_deref(),
        Some(reason.as_ref())
    );
    assert_eq!(hint(true, true, true, None).as_deref(), Some(SYNCING_HINT));
}

#[gpui::test]
async fn show_full_value_by_keyboard(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[1])).await;
    let dialog = open(&fx, cx);
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, false, false)));
    let show = dialog.read_with(cx, |d, _| d.exec_show_focus(1).expect("a step"));
    for _ in 0..4 {
        if focused(cx, &show) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    assert!(focused(cx, &show), "the button is a Tab stop");

    enter(cx);
    // The full value opens, focus on Back; Enter there is Back.
    let back = dialog.read_with(cx, |d, _| d.exec_back_focus().expect("a step"));
    assert!(focused(cx, &back));
    enter(cx);

    assert!(dialog.read_with(cx, |d, _| d.exec_rows()[1].opened));
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));
    assert!(focused(cx, &show), "focus returns to the button");
    assert!(
        modal(&fx, cx).is_some(),
        "Enter on the button does not reach Not now"
    );
    assert_eq!(approved(cx, &fx), 0);
}

#[gpui::test]
async fn a_long_path_is_shown_in_full(cx: &mut TestAppContext) {
    let name = "s".repeat(300);
    let remote_text =
        format!(r#"{{"theme":"A","context_servers":{{"{name}":{{"command":"c"}}}}}}"#);
    let (fx, cx) = exec_fixture(cx, &remote_text).await;
    let dialog = open(&fx, cx);
    let rows = dialog.read_with(cx, |d, _| d.exec_rows());
    assert_eq!(rows[0].path, format!("context_servers.{name}.command"));
}

#[gpui::test]
async fn nothing_left_to_confirm_says_nothing_was_applied(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    assert!(!shown(cx, EXEC_NOTE));
    let held = pending_of(cx, &fx);
    // Sync is switched off behind the dialog and the step is shown again, as when the dialog is
    // slower than the session: the session holds nothing to approve.
    configure(cx, Some(false), None);
    dialog.update(cx, |dialog, cx| dialog.exec_replace(held, cx));
    cx.run_until_parked();
    assert_eq!(exec_state(cx, &dialog), Some((0, 1, true, false)));

    click(cx, EXEC_APPLY);

    assert_eq!(exec_state(cx, &dialog), None, "no step is left");
    assert!(shown(cx, EXEC_NOTE), "the status view says it");
    assert_eq!(approved(cx, &fx), 0);
    assert_eq!(&fx.world.events(), &events);
    assert_eq!(config_text(&fx), EXEC_LOCAL);
    assert!(modal(&fx, cx).is_some());
}

#[gpui::test]
async fn the_list_leaves_room_for_the_footer_at_twice_the_text_size(cx: &mut TestAppContext) {
    let all: Vec<usize> = (0..45).collect();
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &all)).await;
    let before = cx.update(|window, _| window.rem_size());
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 2.));
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(900.)));
    open(&fx, cx);
    let rem = cx.update(|window, _| window.rem_size());
    assert!(
        rem >= before * 1.9,
        "the text size doubled: {before:?} to {rem:?}"
    );

    let window = gpui::Bounds::from_corners(
        gpui::point(gpui::px(0.), gpui::px(0.)),
        gpui::point(gpui::px(1400.), gpui::px(900.)),
    );
    // The list's share of the window follows the text size: its chrome (title, pager, footer)
    // grows with it, and the dialog itself keeps within the window either way.
    let list = cx
        .debug_bounds("zenith-settings-sync-exec-rows")
        .expect("the list");
    assert_eq!(
        list.size.height,
        window.size.height - gpui::rems(300. / 16.).to_pixels(rem)
    );
    for id in [EXEC_NOT_NOW, EXEC_APPLY] {
        let button = cx.debug_bounds(id).expect(id);
        assert!(
            window.contains(&button.origin) && window.contains(&button.bottom_right()),
            "{id} is inside the window: {button:?}"
        );
    }
}

// ---- the exec full-value view (56.6e-4c) ----

mod full;

mod rekey_step;

mod rollback_step;

mod sync_kinds;

mod section;
