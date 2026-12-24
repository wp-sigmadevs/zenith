//! The kind checkboxes and the gist link of the signed-in view (56.6e-5c).
use std::{cell::Cell, rc::Rc, sync::Arc};

use super::*;
use crate::test_support::configure_with;

fn handle(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
    pick: fn(&SettingsSyncModal) -> FocusHandle,
) -> FocusHandle {
    dialog.read_with(cx, |dialog, _| pick(dialog))
}

const GIST_PAGE: &str = "https://gist.github.com/aa5a315d61ae9438b18d";
/// Sync on, and two keys no click may touch.
const ON: &str = r#"{"zenith":{"sync":{"enabled":true,"debounce_seconds":30,"extensions":false}}}"#;
const ALL_OFF: &str = r#"{"zenith":{"sync":{"enabled":true,"debounce_seconds":30,"extensions":false,"settings":false,"keymap":false,"snippets":false,"themes":false}}}"#;
const LINK: &str = "zenith-settings-sync-open-gist";
/// The four keys, written out here (not taken from the code under test), in the order drawn.
const KEYS: [&str; 4] = ["settings", "keymap", "snippets", "themes"];
const BOXES: [&str; 4] = [
    "zenith-settings-sync-kind-settings",
    "zenith-settings-sync-kind-keymap",
    "zenith-settings-sync-kind-snippets",
    "zenith-settings-sync-kind-themes",
];
const LABELS: [&str; 4] = ["Settings", "Keymap", "Snippets", "Themes"];

/// A signed-in dialog over a settings file the writer can edit.
async fn signed_in(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext, Arc<fs::FakeFs>) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let fake = cx.update(|_, cx| <dyn Fs>::global(cx)).as_fake();
    fake.create_dir(paths::settings_file().parent().expect("a folder"))
        .await
        .expect("settings folder");
    reset(&fake).await;
    open(&fx, cx);
    (fx, cx, fake)
}

/// `zenith.sync` in the settings file as it is now, raw.
async fn written(cx: &mut VisualTestContext, fake: &fs::FakeFs) -> serde_json::Value {
    cx.run_until_parked();
    let text = fake
        .load(paths::settings_file())
        .await
        .expect("the settings file");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    value["zenith"]["sync"].clone()
}

/// The settings file of a Mac that has sync on and nothing else set (a write is applied to the
/// settings at once, so a file without `enabled` would switch sync off under the test).
async fn reset(fake: &fs::FakeFs) {
    fake.insert_file(paths::settings_file(), ON.as_bytes().to_vec())
        .await;
}

/// The accessibility tree of the last frame.
fn a11y_nodes(cx: &mut VisualTestContext) -> Vec<serde_json::Value> {
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
    tree["nodes"]
        .as_object()
        .expect("nodes")
        .values()
        .map(|node| node["aria"].clone())
        .collect()
}

/// The nodes of a role with a name, as a screen reader gets them.
fn a11y_with(cx: &mut VisualTestContext, role: &str, label: &str) -> Vec<serde_json::Value> {
    a11y_nodes(cx)
        .into_iter()
        .filter(|aria| aria["role"] == role && aria["label"] == label)
        .collect()
}

/// What a screen reader gets for a checkbox: `Some(checked)`, `None` when there is none.
fn checked(cx: &mut VisualTestContext, label: &str) -> Option<bool> {
    a11y_with(cx, "CheckBox", label)
        .first()
        .map(|aria| aria["toggled"] == "True")
}

/// The file as `reset` left it, plus the one key a click is to write.
fn on_with(key: &str, value: bool) -> serde_json::Value {
    serde_json::json!({ "enabled": true, "debounce_seconds": 30, "extensions": false, key: value })
}

fn all_checked(cx: &mut VisualTestContext) -> [Option<bool>; 4] {
    LABELS.map(|label| checked(cx, label))
}

fn key_up(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: Keystroke::parse(key).expect("a keystroke"),
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn each_checkbox_writes_its_own_key_and_no_other(cx: &mut TestAppContext) {
    let (_fx, cx, fake) = signed_in(cx).await;
    assert_eq!(all_checked(cx), [Some(true); 4], "all four start on");
    for (key, id) in KEYS.into_iter().zip(BOXES) {
        reset(&fake).await;
        click(cx, id);
        assert_eq!(
            written(cx, &fake).await,
            on_with(key, false),
            "{id} writes {key} only"
        );
    }
}

#[gpui::test]
async fn a_checkbox_that_is_off_writes_true(cx: &mut TestAppContext) {
    let (_fx, cx, fake) = signed_in(cx).await;
    for (key, id) in KEYS.into_iter().zip(BOXES) {
        // All four off in the file and in the settings, as a pull of settings.json would leave them.
        fake.insert_file(paths::settings_file(), ALL_OFF.as_bytes().to_vec())
            .await;
        configure_with(cx, |sync| {
            sync.settings = Some(false);
            sync.keymap = Some(false);
            sync.snippets = Some(false);
            sync.themes = Some(false);
        });
        assert_eq!(all_checked(cx), [Some(false); 4]);
        click(cx, id);
        let mut expected = serde_json::json!({
            "enabled": true, "debounce_seconds": 30, "extensions": false,
            "settings": false, "keymap": false, "snippets": false, "themes": false
        });
        expected[key] = serde_json::json!(true);
        assert_eq!(written(cx, &fake).await, expected, "{id} writes {key} only");
    }
}

#[gpui::test]
async fn a_change_from_outside_updates_the_checkboxes_and_keeps_focus(cx: &mut TestAppContext) {
    let (fx, cx, fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let status = handle(cx, &dialog, |d| d.status_focus.clone());
    cx.update(|window, cx| status.focus(window, cx));
    // Status row, link, Settings, Keymap.
    cx.simulate_keystrokes("tab tab tab");
    let on_keymap = cx.update(|window, cx| window.focused(cx)).expect("a focus");
    assert_ne!(on_keymap, status);

    // settings.json changes behind the dialog: Keymap and Themes go off. The dialog is told, so it
    // draws again (a write from its own checkbox changes the settings without a window refresh).
    let told = Rc::new(Cell::new(0));
    let _watch = cx.update(|_, cx| {
        let told = told.clone();
        cx.observe(&dialog, move |_, _| told.set(told.get() + 1))
    });
    configure_with(cx, |sync| {
        sync.keymap = Some(false);
        sync.themes = Some(false);
    });
    assert!(told.get() > 0, "the dialog is notified of the change");
    assert_eq!(
        all_checked(cx),
        [Some(true), Some(false), Some(true), Some(false)]
    );
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)),
        Some(on_keymap),
        "focus stays on the checkbox"
    );
    // And it is still the Keymap checkbox that Enter acts on (it was off, so it writes true).
    reset(&fake).await;
    cx.simulate_keystrokes("enter");
    assert_eq!(written(cx, &fake).await, on_with("keymap", true));

    // Back to the defaults.
    configure_with(cx, |_| {});
    assert_eq!(all_checked(cx), [Some(true); 4]);
}

#[gpui::test]
async fn the_checkboxes_stay_on_while_a_sync_runs(cx: &mut TestAppContext) {
    let (fx, cx, fake) = signed_in(cx).await;
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    for (key, id) in KEYS.into_iter().zip(BOXES) {
        assert!(shown(cx, id), "{id} is shown while syncing");
        reset(&fake).await;
        click(cx, id);
        assert_eq!(
            written(cx, &fake).await,
            on_with(key, false),
            "{id} still writes while a run goes"
        );
    }
}

#[gpui::test]
async fn open_gist_opens_the_gist_page_only(cx: &mut TestAppContext) {
    let (fx, cx, _fake) = signed_in(cx).await;
    let events = fx.world.events();
    assert_eq!(cx.opened_url(), None);
    click(cx, LINK);
    assert_eq!(cx.opened_url().as_deref(), Some(GIST_PAGE));
    assert!(modal(&fx, cx).is_some(), "the dialog stays");
    assert_eq!(fx.world.events(), events, "nothing is sent");

    // The keyboard: Enter, then Space, on the focused link.
    let dialog = open(&fx, cx);
    let link = handle(cx, &dialog, |d| d.open_github_focus.clone());
    cx.update(|window, cx| link.focus(window, cx));
    for (key, what) in [("enter", "Enter"), ("space", "Space")] {
        cx.update(|_, cx| cx.open_url("about:blank"));
        cx.simulate_keystrokes(key);
        key_up(cx, key);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some(GIST_PAGE),
            "{what} opens it"
        );
        assert!(modal(&fx, cx).is_some(), "{what} closes nothing");
    }
    assert_eq!(fx.world.events(), events);
}

#[gpui::test]
async fn the_link_is_a_link_with_a_name(cx: &mut TestAppContext) {
    let (_fx, cx, _fake) = signed_in(cx).await;
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
    let link = tree["nodes"]
        .as_object()
        .expect("nodes")
        .values()
        .find(|node| node["aria"]["role"] == "Link")
        .expect("a link");
    assert_eq!(link["aria"]["label"], "Open gist on GitHub");
}

#[gpui::test]
async fn there_is_no_link_without_a_gist_id(cx: &mut TestAppContext) {
    // A linked Mac whose state holds no gist id.
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_state(&STATE.replace(r#""gist_id":"aa5a315d61ae9438b18d","#, ""));
        world.store_token();
        world.store_key();
    })
    .await;
    open(&fx, cx);
    assert!(
        fx.sync.read_with(cx, |sync, _| sync.gist_id().is_none()),
        "{:?}",
        fx.world.events()
    );
    assert!(!shown(cx, LINK), "no gist, no link");
}

#[gpui::test]
async fn the_link_goes_when_sync_is_switched_off(cx: &mut TestAppContext) {
    let (_fx, cx, _fake) = signed_in(cx).await;
    assert!(shown(cx, LINK));
    configure_with(cx, |sync| sync.enabled = Some(false));
    assert!(!shown(cx, LINK), "sync off, no link");
}

#[gpui::test]
async fn tab_goes_status_link_checkboxes_details_buttons(cx: &mut TestAppContext) {
    let (fx, cx, fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let [status, link, details, sign_out, change, sync_now] = [
        |d: &SettingsSyncModal| d.status_focus.clone(),
        |d: &SettingsSyncModal| d.open_github_focus.clone(),
        |d: &SettingsSyncModal| d.details_focus.clone(),
        |d: &SettingsSyncModal| d.sign_out_focus.clone(),
        |d: &SettingsSyncModal| d.change_passphrase_focus.clone(),
        |d: &SettingsSyncModal| d.sync_now_focus.clone(),
    ]
    .map(|pick| handle(cx, &dialog, pick));
    cx.update(|window, cx| status.focus(window, cx));

    // The link is in the card, under the status row, so it comes first.
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &link), "the link comes first");

    // Four checkboxes in the order drawn: Enter on each writes its own key.
    for key in KEYS {
        cx.simulate_keystrokes("tab");
        assert!(
            !focused(cx, &link) && !focused(cx, &details) && !focused(cx, &sign_out),
            "{key} first"
        );
        reset(&fake).await;
        enter(cx);
        assert_eq!(
            written(cx, &fake).await,
            on_with(key, false),
            "the next stop is {key}"
        );
    }
    for (handle, what) in [
        (&details, "Details"),
        (&sign_out, "Sign out"),
        (&change, "Change passphrase"),
        (&sync_now, "Sync now"),
    ] {
        cx.simulate_keystrokes("tab");
        assert!(focused(cx, handle), "then {what}");
    }

    // Backwards: Change passphrase, Sign out, Details, then the last checkbox (Themes).
    cx.simulate_keystrokes("shift-tab shift-tab shift-tab");
    assert!(focused(cx, &details));
    cx.simulate_keystrokes("shift-tab");
    reset(&fake).await;
    enter(cx);
    assert_eq!(
        written(cx, &fake).await,
        on_with("themes", true),
        "Themes was switched off by the forward pass, so this switches it on"
    );
}

// ---- round 2: focus, sign-in gate, layout, announcements ----

const ACCOUNT: &str = "zenith-settings-sync-account";
const SIGN_OUT: &str = "zenith-settings-sync-sign-out";
const SYNC_NOW: &str = "zenith-settings-sync-sync-now";
const SYNCING_NOTE: &str = "Changes apply from the next sync";

fn focus_of(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, cx| window.focused(cx))
}

/// Counts every change of the settings store (a write from a checkbox is one).
fn count_setting_changes(cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    cx.update(|_, cx| {
        cx.observe_global::<settings::SettingsStore>(move |_| seen.set(seen.get() + 1))
            .detach()
    });
    count
}

#[gpui::test]
async fn focus_on_a_checkbox_moves_to_turn_on_when_sync_goes_off(cx: &mut TestAppContext) {
    let (fx, cx, _fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let status = handle(cx, &dialog, |d| d.status_focus.clone());
    cx.update(|window, cx| status.focus(window, cx));
    cx.simulate_keystrokes("tab tab");
    let on_box = focus_of(cx).expect("a focus");
    assert_ne!(on_box, status, "focus is on a checkbox");

    configure_with(cx, |sync| sync.enabled = Some(false));
    let turn_on = handle(cx, &dialog, |d| d.turn_on_focus.clone());
    assert!(shown(cx, "zenith-settings-sync-turn-on"));
    assert!(focused(cx, &turn_on), "focus lands on Turn on");
}

#[gpui::test]
async fn focus_on_the_link_moves_to_turn_on_when_sync_goes_off(cx: &mut TestAppContext) {
    let (fx, cx, _fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let link = handle(cx, &dialog, |d| d.open_github_focus.clone());
    cx.update(|window, cx| link.focus(window, cx));
    assert!(focused(cx, &link));

    configure_with(cx, |sync| sync.enabled = Some(false));
    let turn_on = handle(cx, &dialog, |d| d.turn_on_focus.clone());
    assert!(!focused(cx, &link));
    assert!(focused(cx, &turn_on), "focus lands on Turn on");
}

#[gpui::test]
async fn kinds_and_link_go_when_sync_is_switched_off(cx: &mut TestAppContext) {
    let (_fx, cx, _fake) = signed_in(cx).await;
    for id in BOXES {
        assert!(shown(cx, id), "{id} is shown while sync is on");
    }
    configure_with(cx, |sync| sync.enabled = Some(false));
    for id in BOXES.into_iter().chain([LINK]) {
        assert!(!shown(cx, id), "{id} goes with sync");
    }
    assert_eq!(all_checked(cx), [None; 4], "and so do the nodes");
}

#[gpui::test]
async fn a_state_without_a_sign_in_shows_no_kinds_and_no_link(cx: &mut TestAppContext) {
    // State and key stored, no token: this Mac is linked but nobody is signed in.
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_state(STATE);
        world.store_key();
    })
    .await;
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::SignIn));
    open(&fx, cx);
    for id in BOXES.into_iter().chain([LINK]) {
        assert!(!shown(cx, id), "{id} is not shown");
    }
    assert!(!shown(cx, ACCOUNT));
}

#[gpui::test]
async fn sign_out_takes_the_kinds_and_the_link_away(cx: &mut TestAppContext) {
    let (_fx, cx, _fake) = signed_in(cx).await;
    assert!(shown(cx, BOXES[0]) && shown(cx, LINK));
    click(cx, SIGN_OUT);
    for id in BOXES.into_iter().chain([LINK]) {
        assert!(!shown(cx, id), "{id} is gone after sign-out");
    }
}

#[gpui::test]
async fn nothing_moves_and_the_link_stays_during_a_run(cx: &mut TestAppContext) {
    let (fx, cx, _fake) = signed_in(cx).await;
    let before: Vec<_> = BOXES.iter().map(|id| cx.debug_bounds(id)).collect();
    assert!(shown(cx, ACCOUNT));
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert!(shown(cx, ACCOUNT), "the account line stays during a run");
    assert!(shown(cx, LINK), "so does the link");
    let after: Vec<_> = BOXES.iter().map(|id| cx.debug_bounds(id)).collect();
    assert!(before.iter().all(Option::is_some));
    assert_eq!(before, after, "the checkboxes do not move");
}

#[gpui::test]
async fn the_group_has_one_name_and_a_note_while_a_run_goes(cx: &mut TestAppContext) {
    let (fx, cx, _fake) = signed_in(cx).await;
    let named = |cx: &mut VisualTestContext| {
        a11y_nodes(cx)
            .into_iter()
            .filter(|aria| aria["label"] == "What to sync")
            .collect::<Vec<_>>()
    };
    let nodes = named(cx);
    assert_eq!(nodes.len(), 1, "the caption is not a node of its own");
    assert_eq!(nodes[0]["role"], "Group");
    assert!(nodes[0]["description"].is_null(), "no note while idle");

    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    let nodes = named(cx);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["description"], SYNCING_NOTE);
}

#[gpui::test]
async fn space_on_a_checkbox_toggles_it_once(cx: &mut TestAppContext) {
    let (fx, cx, fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let status = handle(cx, &dialog, |d| d.status_focus.clone());
    cx.update(|window, cx| status.focus(window, cx));
    // Status row, link, Settings.
    cx.simulate_keystrokes("tab tab");
    let writes = count_setting_changes(cx);
    cx.simulate_keystrokes("space");
    key_up(cx, "space");
    assert_eq!(written(cx, &fake).await, on_with("settings", false));
    assert_eq!(writes.get(), 1, "one write for one press");
    assert_eq!(checked(cx, "Settings"), Some(false));
}

#[gpui::test]
async fn a_keyboard_toggle_during_a_run_keeps_focus_on_the_checkbox(cx: &mut TestAppContext) {
    let (fx, cx, fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let status = handle(cx, &dialog, |d| d.status_focus.clone());
    cx.update(|window, cx| status.focus(window, cx));
    // Status row, link, Settings, Keymap.
    cx.simulate_keystrokes("tab tab tab");
    let on_keymap = focus_of(cx).expect("a focus");
    assert_ne!(on_keymap, status);

    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert_eq!(
        focus_of(cx),
        Some(on_keymap.clone()),
        "the run moves nothing"
    );

    reset(&fake).await;
    enter(cx);
    assert_eq!(written(cx, &fake).await, on_with("keymap", false));
    assert_eq!(checked(cx, "Keymap"), Some(false));
    assert_eq!(focus_of(cx), Some(on_keymap), "focus stays on the checkbox");
}

#[gpui::test]
async fn the_signed_in_footer_stays_in_the_window_at_twice_the_text_size(cx: &mut TestAppContext) {
    let (_fx, cx, _fake) = signed_in(cx).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 2.));
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(900.)));
    cx.run_until_parked();
    let window = gpui::Bounds::from_corners(
        gpui::point(gpui::px(0.), gpui::px(0.)),
        gpui::point(gpui::px(1400.), gpui::px(900.)),
    );
    for id in [SIGN_OUT, SYNC_NOW, LINK, BOXES[3]] {
        let bounds = cx.debug_bounds(id).expect(id);
        assert!(
            window.contains(&bounds.origin) && window.contains(&bounds.bottom_right()),
            "{id} is inside the window: {bounds:?}"
        );
    }
}

#[gpui::test]
async fn another_account_gets_no_link_to_the_gist(cx: &mut TestAppContext) {
    // Connected as someone else: the checkboxes are this Mac's own settings, the gist is not
    // theirs to open from here.
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_everything();
        world
            .http
            .queue(Answer::user(r#"{"login":"someone","id":999}"#));
    })
    .await;
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::OtherAccount));
    open(&fx, cx);
    assert!(shown(cx, BOXES[0]), "the kinds show");
    assert!(!shown(cx, LINK), "the link does not");
}

#[gpui::test]
async fn a_rejected_token_takes_the_kinds_and_the_link_away_and_moves_focus(
    cx: &mut TestAppContext,
) {
    let (fx, cx, _fake) = signed_in(cx).await;
    let dialog = open(&fx, cx);
    let link = handle(cx, &dialog, |d| d.open_github_focus.clone());
    cx.update(|window, cx| link.focus(window, cx));
    assert!(focused(cx, &link));
    assert!(fx.sync.read_with(cx, |sync, _| sync.linked()));

    // GitHub refuses the token on the next run.
    fx.world.http.queue(Answer::status(401));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();

    let status = status_of(cx, &fx);
    assert!(
        !fx.sync.read_with(cx, |sync, _| sync.linked()),
        "{status:?}"
    );
    for id in BOXES.into_iter().chain([LINK]) {
        assert!(!shown(cx, id), "{id} is gone ({status:?})");
    }
    let landing = dialog.read_with(cx, |d, _| d.landing(&status).clone());
    assert!(!focused(cx, &link), "focus left the link");
    assert!(
        focused(cx, &landing),
        "focus is where landing says ({status:?})"
    );
}
