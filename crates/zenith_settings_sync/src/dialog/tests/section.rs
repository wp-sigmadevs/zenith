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
