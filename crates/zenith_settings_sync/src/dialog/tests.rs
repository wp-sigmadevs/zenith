use std::time::Duration;

use fs::Fs;
use gpui::{Entity, FocusHandle, Modifiers, Role, TestAppContext, VisualTestContext};
use settings::SettingsStore;
use workspace::Workspace;

use super::*;
use crate::{
    Open, Setup,
    status::{ClockTime, Failure, NeedsYou, Status},
    test_support::{Answer, G, World, session, start, tooltip},
};

const CODE: &str = r#"{"device_code":"dev_CODE_1","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#;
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
    let dialog = open(&fx, cx);
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &handle));

    cx.simulate_keystrokes("tab enter");
    cx.run_until_parked();
    assert_eq!(tooltip(cx, &fx.sync).as_deref(), Some(FINISH));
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
