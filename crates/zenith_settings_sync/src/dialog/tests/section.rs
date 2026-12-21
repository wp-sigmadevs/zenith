//! The top of the dialog while sync is off or signed out (UI-56 item 4, 4a): the hero, the three
//! rows and the signed-out banner.
use gpui::size;

use super::*;
use crate::dialog::section::{ROW_IDS, ROWS, SIGNED_OUT, SUBTITLE, TITLE};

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
    assert_eq!(
        SIGNED_OUT,
        "Sync is on but signed out. Sign in to keep syncing."
    );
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
async fn signed_out_shows_the_banner_not_the_row(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    let dialog = open(&fx, cx);
    assert!(shown(cx, "zenith-settings-sync-signed-out"));
    assert!(!shown(cx, "zenith-settings-sync-status-row"));
    assert!(!shown(cx, "zenith-settings-sync-hint"));
    // The hero still shows, with its three rows; the third row says what the hint said.
    assert!(shown(cx, "zenith-settings-sync-body"));
    let handle = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    assert!(focused(cx, &handle), "the banner is the status stop");
    assert_eq!(a11y_with(cx, "Status", SIGNED_OUT), 1);
}

#[gpui::test]
async fn the_tile_is_44_and_the_mark_32(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, |_| {}).await;
    open(&fx, cx);
    let tile = cx
        .debug_bounds("zenith-settings-sync-tile")
        .expect("the tile");
    let mark = cx
        .debug_bounds("zenith-settings-sync-mark")
        .expect("the mark");
    assert_eq!(tile.size, size(px(44.), px(44.)));
    assert_eq!(mark.size, size(px(32.), px(32.)));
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
    assert_eq!(a11y_with(cx, "Status", SIGNED_OUT), 0);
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

/// The long sign-out notice wraps inside the dialog instead of running past its edge.
#[gpui::test]
async fn the_sign_out_notice_wraps_inside_the_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    open(&fx, cx);
    fx.sync.update(cx, |sync, cx| sync.sign_out(cx));
    cx.run_until_parked();
    let notice = cx
        .debug_bounds("zenith-settings-sync-notice")
        .expect("the notice");
    let banner = cx
        .debug_bounds("zenith-settings-sync-signed-out")
        .expect("the banner");
    // One line of text fits in the banner's 36 px; the notice is three times longer, so it wraps.
    assert!(
        notice.size.height > banner.size.height + gpui::px(10.),
        "the notice wraps: {notice:?} vs one line {banner:?}"
    );
}
