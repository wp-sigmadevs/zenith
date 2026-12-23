//! The top of the dialog while sync is off or signed out (UI-56 item 4, 4a): the hero, the three
//! rows and the signed-out banner.
use gpui::size;

use super::*;
use crate::dialog::{
    section::{ROW_IDS, ROWS, SIGN_IN_NOTE, SIGNED_OUT, SIGNED_OUT_SPOKEN, SUBTITLE, TITLE},
    steps::JOIN_BODY,
};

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

fn a11y_with(cx: &mut VisualTestContext, role: &str, label: &str) -> usize {
    a11y_nodes(cx)
        .into_iter()
        .filter(|aria| aria["role"] == role && aria["label"] == label)
        .count()
}

#[test]
fn the_section_texts_are_the_approved_text() {
    assert_eq!(TITLE, "Sync your settings with GitHub");
    assert_eq!(SUBTITLE, "Same editor on every Mac.");
    assert_eq!(
        ROWS.map(|(_, words)| words),
        [
            "Encrypted with your passphrase first",
            "Kept in a secret gist: unlisted, not private",
            "Zenith only touches the gist it creates",
        ]
    );
    assert_eq!(SIGNED_OUT, "Sync paused \u{b7} sign in to resume");
    assert_eq!(SIGNED_OUT_SPOKEN, "Sync paused. Sign in to resume.");
}

#[gpui::test]
async fn off_shows_the_header_and_three_rows(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    open(&fx, cx);
    for id in [
        "zenith-settings-sync-body",
        "zenith-settings-sync-header",
        "zenith-settings-sync-title",
        "zenith-settings-sync-subtitle",
        "zenith-settings-sync-hint",
    ]
    .into_iter()
    .chain(ROW_IDS)
    {
        assert!(shown(cx, id), "{id} is shown");
    }
    for id in [
        "zenith-settings-sync-status-row",
        "zenith-settings-sync-signed-out",
    ] {
        assert!(!shown(cx, id), "{id} is not shown while sync is off");
    }
    assert_eq!(
        a11y_with(cx, "Label", "Kept in a secret gist: unlisted, not private"),
        1
    );
    assert_eq!(a11y_with(cx, "Heading", TITLE), 1);
}

#[gpui::test]
async fn signed_out_shows_the_pill_not_the_row(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    let dialog = open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-signed-out"));
    assert!(!shown(cx, "zenith-settings-sync-status-row"));
    assert!(!shown(cx, "zenith-settings-sync-hint"));
    // The hero still shows, with its three rows; the third row says what the hint said.
    assert!(shown(cx, "zenith-settings-sync-body"));
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &handle), "the pill is the status stop");
    assert_eq!(a11y_with(cx, "Status", SIGNED_OUT_SPOKEN), 1);
}

#[gpui::test]
async fn the_tile_is_44_and_the_mark_24(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    open(&fx, cx);
    let tile = cx
        .debug_bounds("zenith-settings-sync-tile")
        .expect("the tile");
    let mark = cx
        .debug_bounds("zenith-settings-sync-mark")
        .expect("the mark");
    assert_eq!(tile.size, size(px(44.), px(44.)));
    assert_eq!(mark.size, size(px(24.), px(24.)));
}

// ---- 4b: the account card, Details and the footer ----

use crate::dialog::card::{ACCOUNT_ID, DETAILS_ID, NEVER_ID};

/// The nodes of a role with a name.
fn a11y_all(cx: &mut VisualTestContext, role: &str, label: &str) -> Vec<serde_json::Value> {
    a11y_nodes(cx)
        .into_iter()
        .filter(|aria| aria["role"] == role && aria["label"] == label)
        .collect()
}

const NEVER: &str = "Not synced: API keys, tokens and passwords Zenith recognises; MCP and agent \
    server env and headers; language server, debugger, Node and PHP binary paths; open windows, \
    recent projects and the trusted-folder list.";

#[gpui::test]
async fn the_card_names_the_account_and_the_status(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    assert_eq!(
        a11y_with(cx, "Label", "Signed in to GitHub as @octo-cat"),
        1,
        "the account is named for a screen reader"
    );
    let account = cx.debug_bounds(ACCOUNT_ID).expect("the account");
    let row = cx
        .debug_bounds("zenith-settings-sync-status-row")
        .expect("the status row");
    let link = cx
        .debug_bounds("zenith-settings-sync-open-gist")
        .expect("the link");
    let card = cx
        .debug_bounds("zenith-settings-sync-card")
        .expect("the card");
    assert_eq!(account.origin.x, row.origin.x, "one left edge");
    assert!(
        row.origin.y <= link.center().y && link.center().y <= row.bottom(),
        "the link sits on the status line: {row:?} {link:?}"
    );
    assert!(
        card.contains(&row.origin)
            && card.contains(&link.center())
            && row.bottom() <= card.bottom(),
        "both are inside the card: {card:?} {row:?} {link:?} {account:?}"
    );
    // The hero is not shown, so the card has the tile.
    assert!(shown(cx, "zenith-settings-sync-tile"));
    assert!(!shown(cx, "zenith-settings-sync-body"));
    // The link shows its words and a mark; its name for a screen reader is unchanged.
    assert_eq!(a11y_all(cx, "Link", "Open gist on GitHub").len(), 1);
}

#[gpui::test]
async fn details_toggles_with_enter(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    let details = dialog.read_with(cx, |dialog, _| dialog.details_focus.clone());
    let button = a11y_all(cx, "Button", "Details");
    assert_eq!(button.len(), 1);
    assert_eq!(button[0]["expanded"], false);
    assert_eq!(
        button[0]["description"],
        "Shows everything that is never synced"
    );
    let collapsed = cx.debug_bounds(NEVER_ID).expect("the line").size.height;
    cx.update(|window, cx| details.focus(window, cx));
    enter(cx);
    let button = a11y_all(cx, "Button", "Details");
    assert_eq!(button[0]["expanded"], true, "Enter opens it");
    let open = cx.debug_bounds(NEVER_ID).expect("the line").size.height;
    assert!(open > collapsed, "{open:?} is taller than {collapsed:?}");
    assert_eq!(a11y_all(cx, "Label", NEVER).len(), 1, "the full text, open");
    assert!(focused(cx, &details), "focus stays on the toggle");
    enter(cx);
    let button = a11y_all(cx, "Button", "Details");
    assert_eq!(button[0]["expanded"], false, "Enter closes it");
    let closed = cx.debug_bounds(NEVER_ID).expect("the line").size.height;
    assert_eq!(closed, collapsed);
    assert_eq!(
        a11y_all(cx, "Label", NEVER).len(),
        1,
        "the full text, closed"
    );
    // A click opens it too.
    click(cx, DETAILS_ID);
    assert_eq!(a11y_all(cx, "Button", "Details")[0]["expanded"], true);
}

/// Space works on Details the same as Enter: once per press, and focus stays on it.
#[gpui::test]
async fn details_toggles_with_space(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    let details = dialog.read_with(cx, |dialog, _| dialog.details_focus.clone());
    cx.update(|window, cx| details.focus(window, cx));
    for expanded in [true, false] {
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").expect("a keystroke"),
        });
        cx.run_until_parked();
        assert_eq!(
            a11y_all(cx, "Button", "Details")[0]["expanded"],
            expanded,
            "Space flips it once"
        );
        assert!(focused(cx, &details), "focus stays on the toggle");
    }
}

#[gpui::test]
async fn the_footer_puts_sign_out_left_and_sync_now_right(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    // The dialog is 420 rems wide: at the test's default text size it would be 367 px.
    app_text_size(cx);
    open(&fx, cx);
    let [sign_out, change, sync_now] = [
        "zenith-settings-sync-sign-out",
        "zenith-settings-sync-change-passphrase",
        "zenith-settings-sync-sync-now",
    ]
    .map(|id| cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}")));
    assert!(
        sign_out.origin.x < change.origin.x && change.origin.x < sync_now.origin.x,
        "{sign_out:?} {change:?} {sync_now:?}"
    );
    assert!(sync_now.right() > change.right() && sync_now.right() > sign_out.right());
    assert_eq!(sign_out.origin.y, sync_now.origin.y, "one line");
    // Sign out is far left, Sync now far right: the gap between the first two is the free space.
    assert!(
        change.origin.x - sign_out.right() > px(40.),
        "Sign out is pushed to the left edge: {sign_out:?} {change:?}"
    );
}

#[gpui::test]
async fn the_card_shows_a_failure_as_an_alert(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    fx.world.http.queue(Answer::Down);
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    let status = status_of(cx, &fx);
    assert!(matches!(status, Status::Failed(_)), "{status:?}");
    let label = fx
        .sync
        .read_with(cx, |sync, _| sync.status().tooltip().expect("a label"));
    let alerts = a11y_all(cx, "Alert", &label);
    assert_eq!(alerts.len(), 1, "{label}");
    let row = cx
        .debug_bounds("zenith-settings-sync-status-row")
        .expect("the row");
    let card = cx
        .debug_bounds("zenith-settings-sync-card")
        .expect("the card");
    assert!(card.contains(&row.origin) && row.bottom() <= card.bottom());
}

#[gpui::test]
async fn focus_on_details_moves_when_it_goes(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    let [details, status] = dialog.read_with(cx, |dialog, _| {
        [dialog.details_focus.clone(), dialog.status_focus.clone()]
    });
    cx.update(|window, cx| details.focus(window, cx));
    assert!(focused(cx, &details));
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(!shown(cx, DETAILS_ID), "no account, no Details");
    assert!(focused(cx, &status), "focus went to the status stop");
}

#[gpui::test]
async fn other_account_keeps_the_status_row_not_the_banner(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_everything();
        world
            .http
            .queue(Answer::user(r#"{"login":"someone","id":999}"#));
    })
    .await;
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::OtherAccount));
    open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-status-row"));
    assert!(shown(cx, ACCOUNT_ID), "the account is in the card");
    assert!(!shown(cx, "zenith-settings-sync-signed-out"));
    // The hero shows too, so the card has no tile of its own: there is exactly one.
    assert!(shown(cx, "zenith-settings-sync-body"));
    assert_eq!(a11y_with(cx, "Status", SIGNED_OUT_SPOKEN), 0);
}

/// A sign-out closes Details, so a later sign-in in the same dialog starts with it closed.
#[gpui::test]
async fn a_sign_out_closes_details(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    click(cx, DETAILS_ID);
    assert_eq!(a11y_all(cx, "Button", "Details")[0]["expanded"], true);
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(
        !dialog.read_with(cx, |dialog, _| dialog.never_open),
        "Details is closed after a sign-out"
    );
}

/// Each row's icon sits centred on the first line of its text, not at the top of the line box.
#[gpui::test]
async fn row_icons_are_centred_on_their_text(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    // At the test's default text size the 420 rem dialog is 367 px and a row wraps.
    app_text_size(cx);
    open(&fx, cx);
    for (i, id) in ROW_IDS.into_iter().enumerate() {
        let text = cx.debug_bounds(id).expect(id);
        let icon_id = [
            "zenith-settings-sync-row-icon-0",
            "zenith-settings-sync-row-icon-1",
            "zenith-settings-sync-row-icon-2",
        ][i];
        let icon = cx.debug_bounds(icon_id).expect(icon_id);
        let gap = (icon.center().y - text.center().y).abs();
        assert!(
            gap <= gpui::px(0.5),
            "{id}: icon centre {:?} vs text centre {:?}",
            icon.center(),
            text.center()
        );
    }
}

/// The sign-out notice is a toast, not a banner in the dialog; the status stop says the same text.
#[gpui::test]
async fn the_sign_out_notice_is_a_toast_and_the_status_stop_says_it(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    assert!(
        !has_note::<SignedOutNote>(&fx, cx),
        "nothing signed out yet"
    );
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(has_note::<SignedOutNote>(&fx, cx), "the toast is up");
    assert!(
        !shown(cx, "zenith-settings-sync-notice"),
        "no notice in the dialog"
    );
    assert_eq!(
        status_description(cx, SIGNED_OUT_SPOKEN).as_deref(),
        Some(SIGNED_OUT_TEXT),
        "a screen reader gets the text at the status stop"
    );
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &handle), "focus is on the status stop");
    // A sign-in takes the toast away.
    queue(&fx, &[CODE, PENDING]);
    fx.sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
    assert!(
        !has_note::<SignedOutNote>(&fx, cx),
        "a sign-in dismisses it"
    );
}

/// A sign-in that reaches the Code step drops the held sign-out notice: after the step is cancelled
/// the status stop describes nothing (the sign-out it followed is old news).
#[gpui::test]
async fn the_code_step_clears_the_held_sign_out_notice(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    let dialog = open(&fx, cx);
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(
        status_description(cx, SIGNED_OUT_SPOKEN).as_deref(),
        Some(SIGNED_OUT_TEXT),
        "the notice is held after the sign-out"
    );
    queue(&fx, &[CODE, PENDING]);
    fx.sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
    assert_eq!(
        dialog.read_with(cx, |dialog, _| dialog.step),
        StepKind::Code,
        "the Code step is open"
    );
    fx.sync.update(cx, |sync, cx| sync.cancel_setup(cx));
    cx.run_until_parked();
    assert_eq!(
        status_description(cx, SIGNED_OUT_SPOKEN),
        None,
        "the cancelled sign-in left no notice to describe"
    );
}

/// Switching sync off ends what the sign-out said: its toast goes.
#[gpui::test]
async fn the_sign_out_toast_goes_when_sync_is_switched_off(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(has_note::<SignedOutNote>(&fx, cx), "the toast is up");
    configure(cx, Some(false), None);
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Off);
    assert!(
        !has_note::<SignedOutNote>(&fx, cx),
        "switching sync off dismisses it"
    );
}

/// A reload (`retry`) starts from the stored state again: the toast of the last sign-out goes.
#[gpui::test]
async fn the_sign_out_toast_goes_when_the_session_reloads(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(has_note::<SignedOutNote>(&fx, cx), "the toast is up");
    fx.sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert!(!has_note::<SignedOutNote>(&fx, cx), "a reload dismisses it");
}

/// A sign-in that fails before the code leaves no sign-out text behind: when the signed-out pill
/// comes back (the failure is retried away) it describes nothing. The failure is the device-code
/// request itself failing (`Answer::Down`).
#[gpui::test]
async fn a_sign_in_that_fails_before_the_code_clears_the_held_notice(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert_eq!(
        status_description(cx, SIGNED_OUT_SPOKEN).as_deref(),
        Some(SIGNED_OUT_TEXT),
        "the notice is held after the sign-out"
    );
    fx.world.http.queue(Answer::Down);
    fx.sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
    assert!(
        matches!(status_of(cx, &fx), Status::Failed(_)),
        "the code request failed: {:?}",
        status_of(cx, &fx)
    );
    fx.sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::SignIn));
    assert_eq!(
        status_description(cx, SIGNED_OUT_SPOKEN),
        None,
        "the failed sign-in left no notice to describe"
    );
}

/// The toast's title is the first sentence of the sign-out text, its message the rest.
#[test]
fn signed_out_toast_parts_are_the_title_and_the_rest() {
    assert_eq!(
        signed_out_toast_parts(),
        (
            "Signed out",
            "Zenith removed the GitHub token and the sync key from this Mac's Keychain. To \
             revoke the token on GitHub too, remove Zenith at github.com/settings/applications."
        )
    );
}

/// Signed out: a 20 px pill and no alert; the footer note sits left of the button.
#[gpui::test]
async fn the_signed_out_view_has_a_pill_and_no_alert(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    app_text_size(cx);
    open(&fx, cx);
    let pill = cx
        .debug_bounds("zenith-settings-sync-signed-out")
        .expect("the pill");
    assert_eq!(pill.size.height, px(20.), "{pill:?}");
    assert!(
        a11y_nodes(cx).iter().all(|aria| aria["role"] != "Alert"),
        "no alert node"
    );
    let note = cx
        .debug_bounds("zenith-settings-sync-sign-in-note")
        .expect("the footer note");
    let sign_in = cx
        .debug_bounds("zenith-settings-sync-sign-in")
        .expect("the button");
    assert!(note.right() < sign_in.origin.x, "{note:?} {sign_in:?}");
    // Nothing else the dialog draws is called the note: the button's description says it.
    assert_eq!(a11y_with(cx, "Label", SIGN_IN_NOTE), 0);
}

/// Signed in: the header tile is 40 and its mark 22; a dot shows for Synced and not for Failed.
#[gpui::test]
async fn the_signed_in_tile_is_40_and_the_mark_22(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    let tile = cx
        .debug_bounds("zenith-settings-sync-tile")
        .expect("the tile");
    let mark = cx
        .debug_bounds("zenith-settings-sync-mark")
        .expect("the mark");
    assert_eq!(tile.size, size(px(40.), px(40.)));
    assert_eq!(mark.size, size(px(22.), px(22.)));
    assert!(shown(cx, "zenith-settings-sync-status-dot"), "Ready");
    fx.world.http.queue(Answer::Down);
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(matches!(status_of(cx, &fx), Status::Failed(_)));
    assert!(
        !shown(cx, "zenith-settings-sync-status-dot"),
        "a failure keeps its own icon"
    );
}

/// The new words, one by one.
#[test]
fn the_dialog_texts_are_the_approved_text() {
    assert_eq!(
        NEVER_SHORT,
        "Never synced: API keys, tokens, server env, binary paths, window layout."
    );
    assert_eq!(TURN_ON, "Turn on");
    assert_eq!(SIGN_IN_NOTE, "Opens github.com");
    assert_eq!(
        JOIN_BODY,
        "Your synced settings are encrypted. Enter the passphrase you chose when you set up \
         sync. We keep it in this Mac's Keychain."
    );
}

/// The real app's text size (16 px rem), so a width in rems is the width it has on screen; the
/// test default is 14.
fn app_text_size(cx: &mut VisualTestContext) {
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |_| px(16.)));
}

/// The frame's width in the window.
fn frame_width(cx: &mut VisualTestContext) -> gpui::Pixels {
    cx.debug_bounds("zenith-dialog-frame")
        .expect("the dialog frame")
        .size
        .width
}

/// The dialog is 420 px wide signed in and signed out, and the window's width minus 32 when the
/// window is narrower than 452 px. (The passphrase steps have their own test below.)
#[gpui::test]
async fn the_dialog_is_420_in_every_view(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    app_text_size(cx);
    cx.simulate_resize(size(px(1000.), px(800.)));
    open(&fx, cx);
    assert_eq!(frame_width(cx), px(420.), "signed in");
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    assert!(shown(cx, "zenith-settings-sync-signed-out"));
    assert_eq!(frame_width(cx), px(420.), "signed out");
    cx.simulate_resize(size(px(400.), px(800.)));
    cx.run_until_parked();
    assert_eq!(frame_width(cx), px(368.), "a 400 px window");
}

#[gpui::test]
async fn the_off_dialog_is_420(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    app_text_size(cx);
    cx.simulate_resize(size(px(1000.), px(800.)));
    open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-hint"));
    assert_eq!(frame_width(cx), px(420.), "off");
}

/// The Create, Join and Rekey steps sit in the dialog frame: a Dialog called "Settings Sync", the
/// step's title as a heading, a Close button, "@login" under the title and a 44 px lock tile.
#[gpui::test]
async fn the_passphrase_step_has_the_frame(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    app_text_size(cx);
    open_create(&fx, cx);
    assert_eq!(a11y_with(cx, "Dialog", "Settings Sync"), 1, "the frame");
    assert_eq!(a11y_with(cx, "AlertDialog", "Choose a sync passphrase"), 0);
    assert_eq!(a11y_with(cx, "Heading", "Choose a sync passphrase"), 1);
    assert_eq!(a11y_with(cx, "Button", "Close"), 1);
    assert_eq!(
        a11y_with(cx, "Label", "Signed in to GitHub as @octo-cat"),
        1,
        "the account line says it whole"
    );
    let tile = cx
        .debug_bounds("zenith-settings-sync-pass-tile")
        .expect("the tile");
    let mark = cx
        .debug_bounds("zenith-settings-sync-pass-mark")
        .expect("the mark");
    assert_eq!(tile.size, size(px(44.), px(44.)));
    assert_eq!(mark.size, size(px(24.), px(24.)));
    // The frame's description is the step's body, word for word.
    let frame = a11y_all(cx, "Dialog", "Settings Sync");
    assert_eq!(
        frame[0]["description"].as_str(),
        Some(crate::dialog::steps::CREATE_BODY)
    );
}

/// The passphrase steps are 420 wide (the window's width minus 32 when it is narrower than 452).
#[gpui::test]
async fn the_passphrase_steps_are_420(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| world.store_token()).await;
    app_text_size(cx);
    cx.simulate_resize(size(px(1000.), px(800.)));
    open_create(&fx, cx);
    assert_eq!(frame_width(cx), px(420.), "create");
    cx.simulate_resize(size(px(400.), px(800.)));
    cx.run_until_parked();
    assert_eq!(frame_width(cx), px(368.), "a 400 px window");
}

#[gpui::test]
async fn the_join_step_is_420(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    app_text_size(cx);
    cx.simulate_resize(size(px(1000.), px(800.)));
    open_join(&fx, cx);
    assert_eq!(frame_width(cx), px(420.), "join");
}
