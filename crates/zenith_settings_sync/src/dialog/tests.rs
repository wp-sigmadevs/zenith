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
        Answer, G, GIST_ID, STATE, SYNC_ID, USER, World, one_at_a_time, sealed_with, session,
        start, tooltip,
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

fn open(fx: &Fx, cx: &mut VisualTestContext) -> Entity<SettingsSyncModal> {
    cx.dispatch_action(Open);
    cx.run_until_parked();
    modal(fx, cx).expect("the dialog is open")
}

fn status_of(cx: &mut VisualTestContext, fx: &Fx) -> Status {
    fx.sync.read_with(cx, |sync, _| *sync.status())
}

const ICON: &str = "zenith-settings-sync-status";

#[test]
fn status_row_role_and_label() {
    let at = ClockTime::new(12, 4);
    assert_eq!(status_row(&Status::Off), None);
    for (status, role, label) in [
        (Status::Ready, Role::Status, "Settings sync is on"),
        (Status::Syncing, Role::Status, "Syncing settings…"),
        (Status::Synced(at), Role::Status, "Settings synced 12:04"),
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
    assert!(shown(cx, "zenith-settings-sync-notice"));
}

#[gpui::test]
async fn the_sign_out_notice_shows_once(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    click(cx, "zenith-settings-sync-sign-out");
    assert!(shown(cx, "zenith-settings-sync-notice"));

    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    open(&fx, cx);
    assert!(!shown(cx, "zenith-settings-sync-notice"));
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
    let (fx, cx) = fixture(cx, true, |_| {}).await;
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

#[gpui::test]
async fn focus_follows_the_status_after_turn_on(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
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
    assert!(focused(cx, &handles[0]));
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
    // The button that answers the step has focus; Tab runs Cancel, Copy, Open github.com, round.
    assert!(focused(cx, &open_github));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &cancel), "round to Cancel");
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
    assert!(focused(cx, &first), "and round to the first field");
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
/// passphrase fields. Paste works.
#[gpui::test]
async fn copy_cut_and_kill_are_blocked_in_a_passphrase_field(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    let dialog = open_create(&fx, cx);
    cx.simulate_input(PASS);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    // Select all, copy, cut; to the start of the line, kill; to the end, yank.
    cx.simulate_keystrokes("cmd-a cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"), "copy");
    cx.simulate_keystrokes("cmd-x");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"), "cut");
    assert_eq!(typed(cx, &dialog).0, PASS, "cut took nothing out");
    cx.simulate_keystrokes("ctrl-a ctrl-k");
    assert_eq!(typed(cx, &dialog).0, PASS, "the kill took nothing out");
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
    assert_eq!(typed(cx, &dialog).0, PASS, "cut to the end of the line");
    assert_eq!(clipboard_text(cx).as_deref(), Some("before"));
    cx.simulate_keystrokes("ctrl-e ctrl-y");
    assert_eq!(typed(cx, &dialog).0, PASS, "nothing is on the kill ring");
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
    assert_eq!(typed(cx, &dialog).0, format!("{PASS}xyz"));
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
