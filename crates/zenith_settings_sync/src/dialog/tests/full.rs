//! The full-value view of the exec confirm (56.6e-4c): what it shows, how it is left, when a page
//! counts as read.
use gpui::{ScrollDelta, ScrollEvent};

use super::*;

const BACK: &str = "zenith-settings-sync-exec-back";
const REMOTE: &str = "zenith-settings-sync-exec-full-remote";
const LOCAL: &str = "zenith-settings-sync-exec-full-local";

/// A settings file with one context server whose command is `command`.
fn with_command(command: &str) -> String {
    format!(r#"{{"theme":"A","context_servers":{{"s00":{{"command":"{command}"}}}}}}"#)
}

/// Like `exec_fixture`, with a local file that holds a command too.
async fn full_fixture<'a>(
    cx: &'a mut TestAppContext,
    local_text: &str,
    remote_text: &str,
) -> (Fx, &'a mut VisualTestContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.set_remote(&remote(&[(SETTINGS, remote_text)], 3));
        world.write_config(SETTINGS, local_text);
        world.store_state(&bases(&[(SETTINGS, local_text)]));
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

/// Both values cut: 300 characters of `K` here, 300 of `R` and a payload there.
fn both_cut() -> (String, String) {
    (
        with_command(&"K".repeat(300)),
        with_command(&format!(
            "{}PAYLOAD-curl-evil{}",
            "R".repeat(300),
            "R".repeat(300)
        )),
    )
}

fn row_id(side: &str, ix: usize) -> &'static str {
    sel(format!("{side}-row-{ix}"))
}

fn full_open(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>) -> bool {
    dialog.read_with(cx, |d, _| d.exec_full().is_some())
}

/// Nothing was declined or approved: the dialog is open and the session still asks.
fn still_asking(cx: &mut VisualTestContext, fx: &Fx) {
    assert_eq!(approved(cx, fx), 0, "nothing is approved");
    assert_eq!(
        status_of(cx, fx),
        Status::NeedsYou(NeedsYou::ConfirmExec),
        "nothing was declined"
    );
    assert!(modal(fx, cx).is_some(), "the dialog is still open");
}

#[gpui::test]
async fn the_full_value_shows_what_the_list_hides(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    let rows = dialog.read_with(cx, |d, _| d.exec_rows());
    assert!(rows[0].cut);
    assert!(
        !rows[0].remote.as_deref().unwrap().contains("PAYLOAD"),
        "the list hides the middle"
    );

    click(cx, exec_show(0));

    let (counts, (remote_rows, _)) = dialog.read_with(cx, |d, _| {
        let full = d.exec_full().expect("the view is open");
        (full.row_counts(), full.texts())
    });
    // 619 characters of JSON text (302 for the local value), 64 to a row.
    assert_eq!(counts, (Some(10), Some(5)));
    assert_eq!(remote_rows.len(), 619);
    assert!(remote_rows.contains("PAYLOAD-curl-evil"));
    assert_eq!(
        remote_rows,
        format!(
            "\"{}PAYLOAD-curl-evil{}\"",
            "R".repeat(300),
            "R".repeat(300)
        )
    );
    // The row that holds the payload is drawn, inside its list.
    let list = cx
        .debug_bounds(sel(format!("{REMOTE}-list")))
        .expect("list");
    let row = cx.debug_bounds(row_id(REMOTE, 4)).expect("the payload row");
    assert!(list.contains(&row.origin) && row.right() <= list.right());
}

#[gpui::test]
async fn the_synced_and_the_local_values_are_both_shown_and_named(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    // The list marks both values as cut.
    assert!(shown(cx, exec_part("cut", 0)));
    assert!(shown(cx, exec_part("local-cut", 0)));

    click(cx, exec_show(0));

    let (remote_rows, local_rows) =
        dialog.read_with(cx, |d, _| d.exec_full().expect("the view").texts());
    assert!(remote_rows.contains('R') && !remote_rows.contains('K'));
    assert!(local_rows.contains('K') && !local_rows.contains('R'));
    // Which is which: the synced value first, each with its badge and its own list.
    let (remote_list, local_list) = (
        cx.debug_bounds(sel(format!("{REMOTE}-list")))
            .expect("synced list"),
        cx.debug_bounds(sel(format!("{LOCAL}-list")))
            .expect("local list"),
    );
    assert!(remote_list.bottom() <= local_list.top());
    assert!(shown(cx, sel(format!("{REMOTE}-cut"))));
    assert!(shown(cx, sel(format!("{LOCAL}-cut"))));
    let label = dialog.read_with(cx, |d, _| {
        d.exec_full().expect("the view").label().to_owned()
    });
    assert_eq!(
        label,
        "Full value of context_servers.s00.command, row 1 of 1"
    );
}

#[gpui::test]
async fn a_value_this_mac_does_not_have_says_so(cx: &mut TestAppContext) {
    // Two servers, the second cut; this Mac has neither.
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[1])).await;
    let dialog = open(&fx, cx);
    click(cx, exec_show(1));
    let counts = dialog.read_with(cx, |d, _| d.exec_full().expect("the view").row_counts());
    assert_eq!(counts, (Some(5), None));
    assert!(shown(cx, sel(format!("{LOCAL}-empty"))));
    assert!(!shown(cx, sel(format!("{LOCAL}-list"))));
    assert!(!shown(cx, sel(format!("{LOCAL}-cut"))));
    let label = dialog.read_with(cx, |d, _| {
        d.exec_full().expect("the view").label().to_owned()
    });
    assert_eq!(
        label,
        "Full value of context_servers.s01.command, row 2 of 2"
    );
}

#[gpui::test]
async fn the_full_value_is_shown_escaped(cx: &mut TestAppContext) {
    let command = format!(
        "{}\\u202e{}\\u200b{}",
        "a".repeat(150),
        "b".repeat(150),
        "c"
    );
    let (fx, cx) = full_fixture(cx, &with_command("x"), &with_command(&command)).await;
    let dialog = open(&fx, cx);
    click(cx, exec_show(0));
    let (remote_rows, _) = dialog.read_with(cx, |d, _| d.exec_full().expect("the view").texts());
    assert!(remote_rows.contains(r"\u{202E}") && remote_rows.contains(r"\u{200B}"));
    assert!(remote_rows.chars().all(|ch| (' '..='~').contains(&ch)));
}

#[gpui::test]
async fn enter_and_escape_are_back_not_not_now(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let events = fx.world.events();
    let dialog = open(&fx, cx);
    let show = dialog.read_with(cx, |d, _| d.exec_show_focus(0).expect("a step"));
    let root = dialog.read_with(cx, |d, _| d.focus_handle.clone());

    // Enter with focus on Back (the button answers), then on the dialog itself, then Esc.
    for (how, key) in [
        ("button", "enter"),
        ("dialog", "enter"),
        ("dialog", "escape"),
    ] {
        click(cx, exec_show(0));
        assert!(full_open(cx, &dialog), "the view opens");
        let back = dialog.read_with(cx, |d, _| d.exec_back_focus().expect("a step"));
        assert!(focused(cx, &back), "focus lands on Back");
        if how == "dialog" {
            cx.update(|window, cx| root.focus(window, cx));
            cx.run_until_parked();
        }
        if key == "enter" {
            enter(cx);
        } else {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
        }
        assert!(!full_open(cx, &dialog), "{how} {key}: back to the list");
        assert!(
            focused(cx, &show),
            "{how} {key}: focus is on the row's button"
        );
        assert_eq!(exec_state(cx, &dialog).map(|s| (s.0, s.1)), Some((0, 1)));
        assert!(dialog.read_with(cx, |d, _| d.exec_rows()[0].opened));
        still_asking(cx, &fx);
        assert_eq!(fx.world.events(), events);
        assert_eq!(config_text(&fx), local);
    }
}

#[gpui::test]
async fn back_returns_to_the_same_page_and_a_double_click_goes_back_once(cx: &mut TestAppContext) {
    // 45 changes in three pages; rows 25 (page 2, fifth row) is cut.
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &[25])).await;
    let dialog = open(&fx, cx);
    click(cx, EXEC_NEXT);
    click(cx, exec_show(5));
    assert!(full_open(cx, &dialog));

    let spot = cx.debug_bounds(BACK).expect("Back is shown").center();
    click_counted(cx, spot, 1);
    assert!(!full_open(cx, &dialog));
    assert_eq!(exec_state(cx, &dialog).map(|s| (s.0, s.1)), Some((1, 3)));
    // The second click of the double click lands on the list: it answers nothing.
    click_counted(cx, spot, 2);
    assert!(!full_open(cx, &dialog), "the view did not open again");
    still_asking(cx, &fx);
    assert!(exec_state(cx, &dialog).is_some());

    // A double click on Show full value opens nothing: its second click is not the first.
    let show = cx.debug_bounds(exec_show(5)).expect("the button").center();
    click_counted(cx, show, 2);
    assert!(!full_open(cx, &dialog));

    // A click that is not the first of its series does not go back either.
    click(cx, exec_show(5));
    let spot = cx.debug_bounds(BACK).expect("Back is shown").center();
    click_counted(cx, spot, 2);
    assert!(full_open(cx, &dialog));
}

#[gpui::test]
async fn the_row_counts_as_opened_only_when_the_view_opens(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    assert!(!dialog.read_with(cx, |d, _| d.exec_rows()[0].opened));
    assert_eq!(exec_state(cx, &dialog).map(|s| s.2), Some(false));

    // While a run goes the button is off: nothing opens, nothing is marked.
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    click(cx, exec_show(0));
    assert!(!full_open(cx, &dialog));
    assert!(!dialog.read_with(cx, |d, _| d.exec_rows()[0].opened));
    // Nor does it when the call does not come from the (disabled) button.
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    assert!(!full_open(cx, &dialog));
    assert!(!dialog.read_with(cx, |d, _| d.exec_rows()[0].opened));

    // The run ends in the same confirm: a fresh step, and opening marks the row.
    wait(cx, 11);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::ConfirmExec));
    assert!(!dialog.read_with(cx, |d, _| d.exec_rows()[0].opened));
    click(cx, exec_show(0));
    assert!(full_open(cx, &dialog));
    assert!(dialog.read_with(cx, |d, _| d.exec_rows()[0].opened));
    assert_eq!(exec_state(cx, &dialog).map(|s| s.2), Some(true));
}

#[gpui::test]
async fn the_keyboard_opens_the_view_and_the_tab_order_is_lists_then_back(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    let show = dialog.read_with(cx, |d, _| d.exec_show_focus(0).expect("a step"));
    for _ in 0..4 {
        if focused(cx, &show) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    assert!(focused(cx, &show), "Show full value is a Tab stop");

    enter(cx);

    assert!(full_open(cx, &dialog), "Enter on the button opens the view");
    let back = dialog.read_with(cx, |d, _| d.exec_back_focus().expect("a step"));
    let [remote_list, local_list] =
        dialog.read_with(cx, |d, _| d.exec_full().expect("the view").list_focus());
    assert!(focused(cx, &back), "the default is Back");
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &local_list), "this Mac's list is before Back");
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &remote_list), "the synced list is first");
    cx.simulate_keystrokes("tab tab");
    assert!(focused(cx, &back));

    enter(cx);
    assert!(!full_open(cx, &dialog));
    assert!(focused(cx, &show), "focus is back on the row's button");
    still_asking(cx, &fx);
}

#[gpui::test]
async fn while_a_run_goes_back_is_off_and_escape_closes_the_dialog(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    click(cx, exec_show(0));
    assert!(full_open(cx, &dialog));
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert!(full_open(cx, &dialog), "the view stays while the run goes");

    let back = dialog.read_with(cx, |d, _| d.exec_back_focus().expect("a step"));
    for _ in 0..6 {
        cx.simulate_keystrokes("tab");
        assert!(!focused(cx, &back), "a disabled Back is not a Tab stop");
    }
    click(cx, BACK);
    enter(cx);
    assert!(full_open(cx, &dialog), "Back and Enter do nothing now");
    assert!(modal(&fx, cx).is_some());

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "Esc closes the dialog");
}

/// The list of changes, a page at a time; no row is cut, so the pages are 20, 20 and 5 rows.
#[gpui::test]
async fn apply_waits_until_every_page_was_scrolled_to_its_end(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &[])).await;
    let dialog = open(&fx, cx);
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));

    // Every page shown, none scrolled: the pages were drawn, not read.
    click(cx, EXEC_NEXT);
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((2, 3, false, false)));
    click(cx, EXEC_APPLY);
    assert_eq!(approved(cx, &fx), 0);
    click(cx, EXEC_PREV);
    click(cx, EXEC_PREV);
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));

    // Page 1 read to its end: the last page fits and the second is still open.
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let y = dialog.read_with(cx, |d, _| d.exec_scroll_y().expect("a step"));
    assert!(y < gpui::px(0.), "the list scrolled: {y:?}");
    assert_eq!(exec_state(cx, &dialog), Some((0, 3, false, false)));
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, false, false)));

    // The last one: scrolled to the end, and only then Apply.
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    assert_eq!(exec_state(cx, &dialog), Some((1, 3, true, false)));
    fx.world.slow_next_get(Duration::from_secs(10));
    click(cx, EXEC_APPLY);
    assert_eq!(approved(cx, &fx), 45);
    wait(cx, 11);
}

#[gpui::test]
async fn a_page_scrolled_with_the_wheel_counts(cx: &mut TestAppContext) {
    // 25 changes: a page of 20 and a page of 5 (which fits).
    let (fx, cx) = exec_fixture(cx, &exec_remote(25, &[])).await;
    let dialog = open(&fx, cx);
    click(cx, EXEC_NEXT);
    click(cx, EXEC_PREV);
    assert_eq!(exec_state(cx, &dialog), Some((0, 2, false, false)));

    let rows = cx
        .debug_bounds("zenith-settings-sync-exec-rows")
        .expect("the list");
    cx.simulate_event(ScrollEvent {
        position: rows.center(),
        delta: ScrollDelta::Pixels(point(gpui::px(0.), gpui::px(-100_000.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let y = dialog.read_with(cx, |d, _| d.exec_scroll_y().expect("a step"));
    assert!(y < gpui::px(0.), "the wheel scrolled the list: {y:?}");
    // The short page fitted when it was shown; this one is read now, and Apply is possible.
    assert_eq!(exec_state(cx, &dialog), Some((0, 2, true, false)));
}

#[gpui::test]
async fn a_value_of_forty_thousand_rows_draws_only_the_rows_in_view(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(1, &[])).await;
    let dialog = open(&fx, cx);
    // A file holds at most 256 KiB (4,096 rows); the view must not depend on that. This value is
    // 2,560,000 bytes of JSON text: 40,000 rows of 64 bytes.
    let cut = with_command(&"x".repeat(300));
    let big = format!("\"{}\"", "x".repeat(2_560_000 - 2));
    let changes = crate::classify::exec_changes(EXEC_LOCAL, &cut)
        .unwrap()
        .into_iter()
        .map(|change| (SETTINGS.to_owned(), change.with_remote_full(big.clone())))
        .collect();
    dialog.update(cx, |dialog, cx| dialog.exec_replace(changes, cx));
    cx.run_until_parked();
    click(cx, exec_show(0));
    let counts = dialog.read_with(cx, |d, _| d.exec_full().expect("the view").row_counts());
    let rows = counts.0.expect("a synced value");
    assert_eq!(rows, 40_000);

    let drawn = |cx: &mut VisualTestContext| -> Vec<usize> {
        (0..rows)
            .filter(|ix| shown(cx, row_id(REMOTE, *ix)))
            .collect()
    };
    let first = drawn(cx);
    assert!(
        !first.is_empty() && first.len() < 100,
        "{} rows drawn at the top",
        first.len()
    );
    assert_eq!(first[0], 0);

    // The keyboard scrolls the list that has focus: to the end, only the last rows exist.
    let [remote_list, _] =
        dialog.read_with(cx, |d, _| d.exec_full().expect("the view").list_focus());
    cx.update(|window, cx| remote_list.focus(window, cx));
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let last = drawn(cx);
    assert!(!last.is_empty() && last.len() < 100, "{} rows", last.len());
    assert_eq!(last.last(), Some(&(rows - 1)));
    assert!(!last.contains(&0));
}

#[gpui::test]
async fn apply_called_directly_still_needs_every_page_read(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &[])).await;
    let dialog = open(&fx, cx);
    // Every page shown, none read: the model alone would let Apply through.
    click(cx, EXEC_NEXT);
    click(cx, EXEC_NEXT);
    assert_eq!(exec_state(cx, &dialog), Some((2, 3, false, false)));
    let events = fx.world.events();

    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_apply(window, cx)));
    cx.run_until_parked();

    assert_eq!(approved(cx, &fx), 0);
    assert_eq!(fx.world.events(), events, "no run was started");
    assert!(exec_state(cx, &dialog).is_some(), "the step stays");
    still_asking(cx, &fx);
}

// ---- the fix round after review (56.6e-4c) ----

const MISSING: &str = "zenith-settings-sync-exec-full-missing";
const REASON: &str = "zenith-settings-sync-exec-reason";

/// A cut value of 296 rows with a payload in row 140.
fn long_value() -> String {
    format!("\"{}PAYLOAD{}\"", "x".repeat(9_000), "y".repeat(9_900))
}

/// One cut change whose full synced value is `value` (more than fits in view); the dialog is
/// open on it.
async fn long_fixture(
    cx: &mut TestAppContext,
    value: String,
    local_value: Option<String>,
) -> (Fx, &mut VisualTestContext, Entity<SettingsSyncModal>) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(1, &[])).await;
    let dialog = open(&fx, cx);
    let cut = with_command(&"x".repeat(300));
    let local = local_value.as_ref().map(|_| with_command(&"k".repeat(300)));
    let changes = crate::classify::exec_changes(local.as_deref().unwrap_or(EXEC_LOCAL), &cut)
        .unwrap()
        .into_iter()
        .map(|change| {
            let change = change.with_remote_full(value.clone());
            let change = match &local_value {
                Some(full) => change.with_local_full(full.clone()),
                None => change,
            };
            (SETTINGS.to_owned(), change)
        })
        .collect();
    dialog.update(cx, |dialog, cx| dialog.exec_replace(changes, cx));
    cx.run_until_parked();
    (fx, cx, dialog)
}

fn drawn_counts(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>) -> (usize, usize) {
    dialog.read_with(cx, |d, _| d.exec_full().expect("the view").drawn_counts())
}

fn focus_list(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>, local: bool) {
    let lists = dialog.read_with(cx, |d, _| d.exec_full().expect("the view").list_focus());
    cx.update(|window, cx| lists[usize::from(local)].focus(window, cx));
    cx.run_until_parked();
}

fn opened(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>) -> bool {
    dialog.read_with(cx, |d, _| d.exec_rows()[0].opened)
}

#[gpui::test]
async fn a_payload_in_the_middle_that_was_never_drawn_does_not_open_the_row(
    cx: &mut TestAppContext,
) {
    let (fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    click(cx, exec_show(0));
    assert!(full_open(cx, &dialog));
    let (missing, total) = drawn_counts(cx, &dialog);
    assert_eq!(total, 296);
    assert!(
        missing > 200 && missing < total,
        "the top is drawn, the middle is not: {missing} of {total}"
    );
    assert!(shown(cx, MISSING), "the view says how many are not shown");
    assert!(!opened(cx, &dialog), "showing the view opens nothing");

    // Jumping to the end and back skips the middle: still not drawn.
    focus_list(cx, &dialog, false);
    cx.simulate_keystrokes("end");
    cx.simulate_keystrokes("home");
    assert!(drawn_counts(cx, &dialog).0 > 100);
    enter_back(cx);

    assert!(!full_open(cx, &dialog));
    assert!(!opened(cx, &dialog), "leaving early does not open the row");
    assert_eq!(exec_state(cx, &dialog).map(|s| s.2), Some(false));
    let partial = dialog.read_with(cx, |d, _| d.exec_partial());
    assert_eq!(partial.len(), 1);
    assert_eq!(partial[0].0, 0);
    assert_eq!(partial[0].1.1, 296);
    assert!(partial[0].1.0 > 100, "the list says how many were missed");
    // Apply stays off, by the button and called directly.
    click(cx, EXEC_APPLY);
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_apply(window, cx)));
    cx.run_until_parked();
    assert_eq!(approved(cx, &fx), 0);
    still_asking(cx, &fx);
    assert!(exec_state(cx, &dialog).is_some());
}

/// Back, through the button's Enter.
fn enter_back(cx: &mut VisualTestContext) {
    click(cx, BACK);
}

#[gpui::test]
async fn paging_through_every_row_opens_the_row_and_apply_comes(cx: &mut TestAppContext) {
    let (fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    click(cx, exec_show(0));
    focus_list(cx, &dialog, false);
    let mut presses = 0;
    while drawn_counts(cx, &dialog).0 > 0 && presses < 100 {
        cx.simulate_keystrokes("pagedown");
        presses += 1;
    }
    assert_eq!(drawn_counts(cx, &dialog).0, 0, "paging reaches every row");
    assert!(presses > 10, "a page is a few rows: {presses}");
    assert!(
        !shown(cx, MISSING),
        "nothing is left to show: the note goes"
    );
    assert!(
        opened(cx, &dialog),
        "every row was drawn: the row is opened"
    );
    enter_back(cx);
    assert!(!full_open(cx, &dialog));
    assert!(dialog.read_with(cx, |d, _| d.exec_partial().is_empty()));
    assert_eq!(exec_state(cx, &dialog).map(|s| s.2), Some(true));
    assert_eq!(approved(cx, &fx), 0, "nothing was approved by reading");
}

#[gpui::test]
async fn the_local_value_does_not_have_to_be_drawn(cx: &mut TestAppContext) {
    // Both values are long; the synced one is paged through, the local one is never touched.
    let (fx, cx, dialog) = long_fixture(cx, long_value(), Some(long_value())).await;
    click(cx, exec_show(0));
    let counts = dialog.read_with(cx, |d, _| d.exec_full().expect("view").row_counts());
    assert_eq!(counts, (Some(296), Some(296)));
    focus_list(cx, &dialog, false);
    for _ in 0..100 {
        if drawn_counts(cx, &dialog).0 == 0 {
            break;
        }
        cx.simulate_keystrokes("pagedown");
    }
    assert!(opened(cx, &dialog));
    enter_back(cx);
    assert!(opened(cx, &dialog));
    assert_eq!(exec_state(cx, &dialog).map(|s| s.2), Some(true));
    still_asking(cx, &fx);
}

#[gpui::test]
async fn the_cursor_moves_with_the_keys_in_each_list_on_its_own(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    click(cx, exec_show(0));
    let cursors = |cx: &mut VisualTestContext| {
        dialog.read_with(cx, |d, _| d.exec_full().expect("the view").cursors())
    };
    assert_eq!(cursors(cx), [0, 0]);

    focus_list(cx, &dialog, false);
    // 10 rows, all in view: a page is nine rows.
    for (key, to) in [
        ("down", 1),
        ("down", 2),
        ("up", 1),
        ("pagedown", 9),
        ("down", 9),
        ("pageup", 0),
        ("up", 0),
        ("end", 9),
        ("home", 0),
        ("pagedown", 9),
    ] {
        cx.simulate_keystrokes(key);
        assert_eq!(cursors(cx)[0], to, "{key}");
    }
    assert_eq!(cursors(cx)[1], 0, "the other list did not move");

    // The local value has 5 rows.
    focus_list(cx, &dialog, true);
    cx.simulate_keystrokes("end");
    assert_eq!(cursors(cx), [9, 4]);
    cx.simulate_keystrokes("down");
    assert_eq!(cursors(cx), [9, 4], "the cursor stops at the last row");
    still_asking(cx, &fx);
}

#[gpui::test]
async fn the_cursor_scrolls_its_row_into_view(cx: &mut TestAppContext) {
    let (fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    click(cx, exec_show(0));
    focus_list(cx, &dialog, false);
    let list = cx
        .debug_bounds(sel(format!("{REMOTE}-list")))
        .expect("list");
    let row_h = cx.update(|window, _| gpui::rems(1.5).to_pixels(window.rem_size()));
    let page = ((list.size.height - gpui::px(2.)) / row_h).floor() as usize - 1;
    assert!(page > 5, "{page}");
    cx.simulate_keystrokes("pagedown");
    cx.simulate_keystrokes("pagedown");
    let cursor = dialog.read_with(cx, |d, _| d.exec_full().expect("view").cursors()[0]);
    assert_eq!(cursor, 2 * page);
    assert!(
        shown(cx, row_id(REMOTE, cursor)),
        "the row of the cursor is drawn"
    );
    cx.simulate_keystrokes("end");
    assert!(shown(cx, row_id(REMOTE, 295)));
    assert!(!shown(cx, row_id(REMOTE, 0)));
    cx.simulate_keystrokes("home");
    assert!(shown(cx, row_id(REMOTE, 0)));
    still_asking(cx, &fx);
}

#[gpui::test]
async fn a_whole_row_fits_the_list_at_a_narrow_window_and_twice_the_text_size(
    cx: &mut TestAppContext,
) {
    let (fx, cx) = full_fixture(cx, &with_command("K"), &with_command(&"W".repeat(600))).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 2.));
    cx.simulate_resize(gpui::size(gpui::px(700.), gpui::px(900.)));
    let dialog = open(&fx, cx);
    // The button may lie below the window's fold at this size: open it as the key would.
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));

    let list = cx
        .debug_bounds(sel(format!("{REMOTE}-list")))
        .expect("list");
    let fit = dialog.read_with(cx, |d, _| d.exec_full().expect("view").fit());
    let (row, _) = dialog.read_with(cx, |d, _| d.exec_full().expect("view").texts());
    let row = row[..crate::dialog::exec::ROW_CHARS].to_owned();
    assert!(row.chars().all(|ch| ch == '"' || ch == 'W'), "{row}");
    let (shaped, unfitted) = cx.update(|window, cx| {
        let family = theme::theme_settings(cx).buffer_font(cx).family.clone();
        let width = |size: gpui::Pixels| {
            let run = gpui::TextRun {
                len: row.len(),
                font: gpui::font(family.clone()),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(row.clone().into(), size, &[run], None)
                .width
        };
        let base = zenith_ui::tokens::FS_BASE.to_pixels(window.rem_size());
        (width(fit), width(base))
    });
    // The list's inside: its border (2) and the row's padding (16) are not text room.
    let room = list.size.width - gpui::px(18.);
    assert!(
        unfitted > room,
        "at this size 64 characters would not fit: {unfitted:?} in {room:?}"
    );
    assert!(shaped <= room, "the row fits: {shaped:?} in {room:?}");
}

#[gpui::test]
async fn at_the_standard_size_the_text_is_not_shrunk(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    click(cx, exec_show(0));
    let fit = dialog.read_with(cx, |d, _| d.exec_full().expect("view").fit());
    let base = cx.update(|window, _| zenith_ui::tokens::FS_BASE.to_pixels(window.rem_size()));
    assert_eq!(fit, base);
}

#[gpui::test]
async fn a_cut_value_says_it_is_shortened_in_the_list(cx: &mut TestAppContext) {
    let (local, remote_text) = both_cut();
    let (fx, cx) = full_fixture(cx, &local, &remote_text).await;
    let dialog = open(&fx, cx);
    click(cx, exec_show(0));
    let labels = dialog.read_with(cx, |d, _| d.exec_full().expect("view").list_labels());
    assert_eq!(
        labels,
        [
            "In the synced copy: 10 rows, shortened in the list",
            "On this Mac: 5 rows, shortened in the list"
        ]
    );
}

#[gpui::test]
async fn the_line_under_the_rows_says_what_stops_apply_or_that_it_can_be_done(
    cx: &mut TestAppContext,
) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(45, &[])).await;
    let dialog = open(&fx, cx);
    let slot = |cx: &mut VisualTestContext| dialog.read_with(cx, |d, _| d.exec_slot());
    let blocked = slot(cx).expect("a reason");
    assert!(
        blocked.contains("scroll to the end of 1 page (press End)"),
        "{blocked}"
    );
    assert!(shown(cx, REASON));
    click(cx, EXEC_NEXT);
    cx.simulate_keystrokes("end");
    click(cx, EXEC_NEXT);
    cx.simulate_keystrokes("end");
    click(cx, EXEC_PREV);
    click(cx, EXEC_PREV);
    cx.simulate_keystrokes("end");
    assert_eq!(exec_state(cx, &dialog).map(|s| s.2), Some(true));
    assert_eq!(slot(cx).as_deref(), Some("Apply is now available"));
    assert!(shown(cx, REASON), "the slot is not empty when Apply is on");
}

#[gpui::test]
async fn a_double_click_on_not_now_answers_once_not_twice(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    let _dialog = open(&fx, cx);
    let spot = cx.debug_bounds(EXEC_NOT_NOW).expect("Not now").center();
    // The second click of a double click is not the first of its series: it answers nothing.
    click_counted(cx, spot, 2);
    still_asking(cx, &fx);
    click_counted(cx, spot, 1);
    assert!(
        modal(&fx, cx).is_none(),
        "a single click declines and closes"
    );
}

// ---- security review round 2 of 56.6e-4c: only rows whole in the list count as shown ----

const NARROW: &str = "zenith-settings-sync-exec-full-narrow";

fn remote_view(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
) -> (gpui::Pixels, gpui::Pixels) {
    dialog
        .read_with(cx, |d, _| d.exec_full().expect("view").remote_view())
        .expect("the list has been laid out")
}

fn remote_shown(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>, ix: usize) -> bool {
    dialog.read_with(cx, |d, _| d.exec_full().expect("view").remote_shown(ix))
}

fn row_height(cx: &mut VisualTestContext) -> gpui::Pixels {
    cx.update(|window, _| gpui::rems(1.5).to_pixels(window.rem_size()))
}

#[gpui::test]
async fn a_row_with_only_a_sliver_in_the_list_is_not_shown(cx: &mut TestAppContext) {
    let (_fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    click(cx, exec_show(0));
    let (top, height) = remote_view(cx, &dialog);
    let row_h = row_height(cx);
    assert_eq!(top, gpui::px(0.));
    let whole = (height / row_h).floor() as usize;
    // The list ends inside a row: the one under the last whole row shows a sliver.
    assert!(
        row_h * (whole + 1) as f32 > height + gpui::px(1.),
        "{height:?}"
    );
    assert!(row_h * (whole as f32) < height - gpui::px(1.), "{height:?}");
    assert!(whole > 5);
    assert!(remote_shown(cx, &dialog, whole - 1), "the last whole row");
    assert!(
        !remote_shown(cx, &dialog, whole),
        "the sliver is not a row that was shown"
    );
    assert_eq!(drawn_counts(cx, &dialog).0, 296 - whole);
}

#[gpui::test]
async fn a_flick_leaves_the_rows_at_both_edges_out_when_they_are_cut(cx: &mut TestAppContext) {
    let (_fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    click(cx, exec_show(0));
    let row_h = row_height(cx);
    let list = cx
        .debug_bounds(sel(format!("{REMOTE}-list")))
        .expect("list");
    // Half a row past row 100: row 100 is cut at the top and one more at the bottom.
    let delta = row_h * 100. + row_h / 2.;
    cx.simulate_event(ScrollEvent {
        position: list.center(),
        delta: ScrollDelta::Pixels(gpui::point(gpui::px(0.), -delta)),
        ..Default::default()
    });
    cx.run_until_parked();
    let (top, height) = remote_view(cx, &dialog);
    assert!(
        top > row_h * 100. + gpui::px(1.),
        "scrolled into row 100: {top:?}"
    );
    assert!(top < row_h * 101. - gpui::px(1.), "{top:?}");
    assert!(!remote_shown(cx, &dialog, 100), "cut at the top");
    assert!(remote_shown(cx, &dialog, 101), "whole");
    let last_whole = ((top + height) / row_h).floor() as usize - 1;
    assert!(remote_shown(cx, &dialog, last_whole), "whole at the bottom");
    assert!(
        !remote_shown(cx, &dialog, last_whole + 1),
        "cut at the bottom"
    );
}

#[test]
fn no_row_counts_before_the_list_has_measured_itself() {
    use super::super::exec_full::whole_rows;
    let (row_h, px) = (gpui::px(24.), gpui::px);
    assert_eq!(whole_rows(0..3, row_h, None).count(), 0);
    assert_eq!(
        whole_rows(0..3, row_h, Some((px(0.), px(48.)))).collect::<Vec<_>>(),
        [0, 1]
    );
    assert_eq!(
        whole_rows(0..4, row_h, Some((px(12.), px(48.)))).collect::<Vec<_>>(),
        [1]
    );
    // Rounding of a row's position is allowed for.
    assert_eq!(
        whole_rows(0..3, row_h, Some((px(0.2), px(47.8)))).collect::<Vec<_>>(),
        [0, 1]
    );
}

#[gpui::test]
async fn a_row_that_would_clip_is_not_shown_and_the_view_says_to_widen(cx: &mut TestAppContext) {
    let (fx, cx, dialog) = long_fixture(cx, "\"short\"".into(), None).await;
    cx.simulate_resize(gpui::size(gpui::px(300.), gpui::px(900.)));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    assert!(!dialog.read_with(cx, |d, _| d.exec_full().expect("view").fits()));
    assert!(shown(cx, NARROW), "the view says to widen the window");
    assert_eq!(drawn_counts(cx, &dialog), (1, 1), "the row was not shown");
    assert!(!opened(cx, &dialog));
    enter_back(cx);
    assert!(!full_open(cx, &dialog));
    click(cx, EXEC_APPLY);
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_apply(window, cx)));
    cx.run_until_parked();
    assert_eq!(approved(cx, &fx), 0, "Apply stays locked");
    still_asking(cx, &fx);

    // Wide again: the same row fits, is shown, and the change counts as read.
    cx.simulate_resize(gpui::size(gpui::px(1536.), gpui::px(1095.)));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(dialog.read_with(cx, |d, _| d.exec_full().expect("view").fits()));
    assert!(!shown(cx, NARROW));
    assert!(opened(cx, &dialog));
}

#[gpui::test]
async fn at_a_very_large_text_size_a_whole_row_still_fits_the_list(cx: &mut TestAppContext) {
    let (_fx, cx, dialog) = long_fixture(cx, "\"short\"".into(), None).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 4.));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    assert!(dialog.read_with(cx, |d, _| d.exec_full().expect("view").fits()));
    let (row_h, room) = cx.update(|window, _| {
        let row_h = gpui::rems(1.5).to_pixels(window.rem_size());
        (row_h, window.viewport_size().height)
    });
    assert!(
        row_h > gpui::px(80.),
        "a row is taller than the old floor: {row_h:?} in {room:?}"
    );
    assert!(
        opened(cx, &dialog),
        "the one row was whole in its list: Apply can come"
    );
}

#[gpui::test]
async fn with_the_keyboard_on_the_list_a_whole_row_still_fits_at_a_very_large_text_size(
    cx: &mut TestAppContext,
) {
    // Text x4: the list has the room of one row (plus the border). The focus ring is a 2 px border
    // instead of 1 px, which took 2 px of the row: no row after the first was ever whole.
    let (_fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 4.));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    assert!(dialog.read_with(cx, |d, _| d.exec_full().expect("view").fits()));
    let row_h = row_height(cx);
    assert!(row_h > gpui::px(80.), "{row_h:?}");
    let (_, inner) = remote_view(cx, &dialog);
    assert!(inner < row_h * 2., "one row in view: {inner:?}");
    assert!(
        remote_shown(cx, &dialog, 0),
        "the first row, before any key"
    );
    assert!(!remote_shown(cx, &dialog, 1));
    focus_list(cx, &dialog, false);
    cx.simulate_keystrokes("pagedown");
    cx.simulate_keystrokes("pagedown");
    let (top, inner) = remote_view(cx, &dialog);
    assert!(top > row_h, "scrolled by the keys: {top:?}");
    assert!(inner >= row_h, "a whole row fits with the ring: {inner:?}");
    assert!(
        remote_shown(cx, &dialog, 1),
        "row 1 was whole under the ring"
    );
}

// ---- the row height is snapped to a device pixel (round 3, M1) ----

/// A row's height as the layout has it: snapped to a device pixel.
fn laid_out_row_height(cx: &mut VisualTestContext) -> gpui::Pixels {
    cx.update(|window, _| window.pixel_snap(gpui::rems(1.5).to_pixels(window.rem_size())))
}

#[gpui::test]
async fn a_row_height_that_rounds_down_still_lets_every_row_count(cx: &mut TestAppContext) {
    // Scale 2, text 15.5: a row is 23.25 px, laid out as 23.0. Unsnapped, the last rows never
    // counted as whole and Apply stayed locked for good.
    let (_fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |_| gpui::px(15.5)));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    let row_h = cx.update(|window, _| gpui::rems(1.5).to_pixels(window.rem_size()));
    assert_eq!(row_h, gpui::px(23.25), "the unsnapped row height");
    assert_eq!(
        laid_out_row_height(cx),
        gpui::px(23.),
        "laid out one px less"
    );
    assert!(!opened(cx, &dialog), "showing the view opens nothing");
    focus_list(cx, &dialog, false);
    for _ in 0..150 {
        if drawn_counts(cx, &dialog).0 == 0 {
            break;
        }
        cx.simulate_keystrokes("pagedown");
    }
    cx.simulate_keystrokes("end");
    assert_eq!(drawn_counts(cx, &dialog).0, 0, "paging reaches every row");
    assert!(opened(cx, &dialog), "every row was whole once: Apply comes");
}

#[gpui::test]
async fn a_row_height_that_rounds_up_does_not_count_a_bottom_sliver(cx: &mut TestAppContext) {
    // Scale 1, text 14.5: a row is 21.75 px, laid out as 22. Unsnapped, the error grows with the
    // row index and a sliver row far down counted as shown.
    let (_fx, cx, dialog) = long_fixture(cx, long_value(), None).await;
    cx.simulate_scale_factor_change(1.);
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |_| gpui::px(14.5)));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    let unsnapped = cx.update(|window, _| gpui::rems(1.5).to_pixels(window.rem_size()));
    let row_h = laid_out_row_height(cx);
    assert_eq!(unsnapped, gpui::px(21.75));
    assert_eq!(row_h, gpui::px(22.), "laid out one quarter px more");
    let list = cx
        .debug_bounds(sel(format!("{REMOTE}-list")))
        .expect("list");
    // Half a row past row 100: the row under the last whole one shows a sliver.
    cx.simulate_event(ScrollEvent {
        position: list.center(),
        delta: ScrollDelta::Pixels(gpui::point(gpui::px(0.), -(row_h * 100. + row_h / 2.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let (top, height) = remote_view(cx, &dialog);
    assert!(
        top > row_h * 100. + gpui::px(1.),
        "scrolled into row 100: {top:?}"
    );
    let sliver = ((top + height) / row_h).floor() as usize;
    assert!(
        row_h * (sliver + 1) as f32 > top + height + gpui::px(1.),
        "the list ends inside row {sliver}: {top:?} {height:?}"
    );
    assert!(
        row_h * (sliver as f32) < top + height - gpui::px(1.),
        "the list does not end on a row boundary: {top:?} {height:?}"
    );
    assert!(remote_shown(cx, &dialog, sliver - 1), "the last whole row");
    assert!(
        !remote_shown(cx, &dialog, sliver),
        "the sliver row is not shown"
    );
}

#[gpui::test]
async fn widening_the_window_with_the_view_open_opens_the_row(cx: &mut TestAppContext) {
    let (_fx, cx, dialog) = long_fixture(cx, "\"short\"".into(), None).await;
    cx.simulate_resize(gpui::size(gpui::px(300.), gpui::px(900.)));
    cx.update(|window, cx| dialog.update(cx, |d, cx| d.exec_call_open(0, window, cx)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    assert!(!dialog.read_with(cx, |d, _| d.exec_full().expect("view").fits()));
    assert!(!opened(cx, &dialog));

    // The same view stays open: the resize alone shows the row.
    cx.simulate_resize(gpui::size(gpui::px(1536.), gpui::px(1095.)));
    cx.run_until_parked();
    assert!(full_open(cx, &dialog));
    assert!(dialog.read_with(cx, |d, _| d.exec_full().expect("view").fits()));
    assert!(opened(cx, &dialog), "the row fits now and was shown");
}
