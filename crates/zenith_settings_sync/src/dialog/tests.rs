use std::time::Duration;

use fs::Fs;
use gpui::{
    ClipboardItem, Entity, FocusHandle, Modifiers, Role, TestAppContext, VisualTestContext, point,
};
use settings::SettingsStore;
use workspace::Workspace;

use super::*;
use crate::{
    Open, Setup, SignInFailure,
    device_flow::VERIFICATION_URI,
    github::{GIST_DESCRIPTION, GIST_FILE},
    status::{ClockTime, Failure, NeedsYou, Status},
    test_support::{Answer, G, USER, World, session, start, tooltip},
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
    // The code step is gone and focus rests on the status row.
    assert!(!shown(cx, "zenith-settings-sync-code"));
    let row = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &row));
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
