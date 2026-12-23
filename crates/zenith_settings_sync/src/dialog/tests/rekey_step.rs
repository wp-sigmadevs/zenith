//! Changing the sync passphrase from the dialog (56.6e-6b): the section button, the form, the done
//! step, the texts and the notices that say how a change ended when its step was closed.
use workspace::notifications::NotificationId;

use super::super::rekey_step::{
    CAVEAT, CHANGE_HINT, CHANGE_ID, CHANGE_LABEL, CHANGE_RUNNING_HINT, CHANGE_SYNCING_HINT,
    CHANGED_HERE_NOTE, CHANGED_NOTE, NOT_CHANGED_NOTE, NOT_LANDED_NOTE, REFUSED_NOTE, REKEY_BODY,
    REKEY_CANCEL_HINT, REKEY_CANCEL_WAITING_HINT, REKEY_CONTINUES, REKEY_FINISHING_HINT,
    REKEY_NOT_READY_HINT, REKEY_OK_HINT, REKEY_PRIMARY, REKEY_TITLE, REKEY_WAIT_HINT,
    REKEY_WORKING, REKEYED_BODY, REKEYED_DONE, REKEYED_TITLE, RekeyChangedNote,
    RekeyNotChangedNote, RekeyNote, RekeyRefusedNote, RekeyUnclearNote, UNCLEAR,
    can_change_passphrase, rekey_note,
};
use super::*;
use crate::ChangePassphrase;

const UNCLEAR_BANNER: &str = "zenith-settings-sync-rekey-unclear";
const ROLLBACK_TEXT: &str = r#"{"theme":"A"}"#;
const PASS_WORKING: &str = "zenith-settings-sync-pass-checking";

async fn ready(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let (fx, cx) = fixture(cx, true, World::store_everything).await;
    assert_eq!(status_of(cx, &fx), Status::Ready);
    (fx, cx)
}

/// Opens the dialog and the form with the button, as a user does.
fn open_form(fx: &Fx, cx: &mut VisualTestContext) -> Entity<SettingsSyncModal> {
    let dialog = open(fx, cx);
    click(cx, CHANGE_ID);
    assert!(matches!(setup_of(cx, fx), Setup::Rekey { error: None, .. }));
    dialog
}

/// Types the new passphrase in both fields.
fn type_both(cx: &mut VisualTestContext, first: &str, second: &str) {
    cx.simulate_input(first);
    cx.simulate_keystrokes("tab");
    cx.simulate_input(second);
}

fn patches(fx: &Fx) -> usize {
    fx.world.events().iter().filter(|event| *event == P).count()
}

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

/// The nodes with this role and label.
fn nodes(cx: &mut VisualTestContext, role: &str, label: &str) -> Vec<serde_json::Value> {
    a11y_nodes(cx)
        .into_iter()
        .filter(|aria| aria["role"] == role && aria["label"] == label)
        .collect()
}

fn has_note<Id: 'static>(fx: &Fx, cx: &mut VisualTestContext) -> bool {
    let id = NotificationId::unique::<Id>();
    fx.workspace
        .read_with(cx, |workspace, _| workspace.has_notification(&id))
}

/// The fields and the buttons are on screen and a passphrase change that goes through ends here.
async fn done_fixture(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    (fx, cx)
}

#[test]
fn the_button_shows_for_a_linked_ready_synced_or_syncing_session() {
    let time = ClockTime::new(10, 0);
    let rows: [(Status, bool, bool); 14] = [
        (Status::Ready, true, true),
        (Status::Synced(time), true, true),
        (Status::Syncing, true, true),
        (Status::Ready, false, false),
        (Status::Synced(time), false, false),
        (Status::Syncing, false, false),
        (Status::Off, true, false),
        (Status::RateLimited(time), true, false),
        (Status::Failed(Failure::Network), true, false),
        (Status::NeedsYou(NeedsYou::SignIn), true, false),
        (Status::NeedsYou(NeedsYou::Passphrase), true, false),
        (Status::NeedsYou(NeedsYou::Conflict), true, false),
        (Status::NeedsYou(NeedsYou::Rollback), true, false),
        (Status::NeedsYou(NeedsYou::GistGone), true, false),
    ];
    for (status, linked, shown) in rows {
        assert_eq!(can_change_passphrase(&status, linked), shown, "{status:?}");
    }
}

/// C1: shown and described when idle; while a sync runs it stays, is described as waiting for the
/// sync, and focus on it moves to the status row.
#[gpui::test]
async fn change_passphrase_button_rules(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open(&fx, cx);
    assert!(shown(cx, CHANGE_ID));
    let idle = nodes(cx, "Button", "Change passphrase...");
    assert_eq!(idle.len(), 1);
    assert_eq!(
        idle[0]["description"],
        "Opens a form to choose a new sync passphrase"
    );

    let button = dialog.read_with(cx, |dialog, _| dialog.change_passphrase_focus.clone());
    let status = dialog.read_with(cx, |dialog, _| dialog.status_focus.clone());
    cx.update(|window, cx| button.focus(window, cx));
    assert!(focused(cx, &button));

    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert!(shown(cx, CHANGE_ID), "it stays while a sync runs");
    let busy = nodes(cx, "Button", "Change passphrase..., unavailable");
    assert_eq!(busy[0]["description"], "Available when the sync ends");
    assert!(!focused(cx, &button), "focus never stays on it");
    assert!(focused(cx, &status), "it moves to the status row");
    click(cx, CHANGE_ID);
    assert_eq!(
        setup_of(cx, &fx),
        Setup::None,
        "a disabled button opens nothing"
    );

    wait(cx, 10);
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    let idle = nodes(cx, "Button", "Change passphrase...");
    assert_eq!(
        idle[0]["description"],
        "Opens a form to choose a new sync passphrase"
    );
}

/// C2: 11 characters are too short, two different 12-character entries are a mismatch, and the
/// primary does nothing until both agree.
#[gpui::test]
async fn rekey_form_rules(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    assert_eq!(
        dialog.read_with(cx, |dialog, _| dialog
            .pass
            .as_ref()
            .map(|pass| pass.focus.len())),
        Some(2),
        "a new passphrase and its confirmation"
    );
    assert!(shown(cx, "zenith-settings-sync-pass-second"));

    type_both(cx, "eleven char", "eleven char");
    assert_eq!(entry_of(cx, &dialog), Entry::TooShort);
    assert!(shown(cx, PASS_ERROR));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(patches(&fx), 0, "11 characters send nothing");
    assert!(matches!(setup_of(cx, &fx), Setup::Rekey { .. }));

    // 12 characters against another 12: the first one counts characters, not bytes.
    cx.simulate_keystrokes("shift-tab");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("twelve chars");
    cx.simulate_keystrokes("tab cmd-a");
    cx.simulate_input("twelve chaos");
    assert_eq!(entry_of(cx, &dialog), Entry::Mismatch);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(patches(&fx), 0, "a mismatch sends nothing");

    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("twelve chars");
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);
    assert_eq!(patches(&fx), 0);
}

/// The caveat word for word (not taken from the code under test): no Mac is signed out by the
/// change, and access is revoked at the OAuth app list.
const CAVEAT_LITERAL: &str = "Older copies stay in the gist's history on GitHub and still open \
    with the old passphrase. To remove them, delete the gist on github.com, then choose Set up \
    again. Changing the passphrase signs no Mac out. If a Mac, or the GitHub sign-in Zenith saved \
    on it, may be in the wrong hands, revoke Zenith's access by removing Zenith at \
    github.com/settings/applications. Each Mac then asks you to sign in again.";

/// What a screen reader reads after a dialog's title: its message.
fn dialog_description(cx: &mut VisualTestContext, title: &str) -> Option<String> {
    let found = nodes(cx, "AlertDialog", title);
    assert_eq!(found.len(), 1, "one dialog called {title}");
    found[0]["description"].as_str().map(str::to_owned)
}

/// C3: the caveat is part of the form's message, word for word, after the body.
#[gpui::test]
async fn rekey_caveat_shown(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    let expected = format!(
        "Your synced settings are encrypted again with the new passphrase. Each of your other \
         Macs asks for it at its next sync. It needs at least 12 characters.\n\n{CAVEAT_LITERAL}"
    );
    let frame = nodes(cx, "Dialog", "Settings Sync");
    assert_eq!(frame.len(), 1, "one dialog called Settings Sync");
    assert_eq!(
        frame[0]["description"].as_str().map(str::to_owned),
        Some(expected),
        "body and caveat are one message"
    );
    assert_eq!(
        nodes(cx, "Heading", "Change your sync passphrase").len(),
        1,
        "the step's title is a heading"
    );
    assert!(
        !shown(cx, "zenith-settings-sync-rekey-caveat"),
        "no body row"
    );
}

/// C3b: the done step has the same caveat after its own body.
#[gpui::test]
async fn rekey_caveat_shown_on_the_done_step(cx: &mut TestAppContext) {
    let (_fx, cx) = done_fixture(cx).await;
    let expected = format!(
        "Enter the new passphrase on each of your other Macs when they ask for it.\n\n{CAVEAT_LITERAL}"
    );
    assert_eq!(
        dialog_description(cx, "Sync passphrase changed"),
        Some(expected)
    );
    assert!(!shown(cx, "zenith-settings-sync-rekey-caveat"));
}

#[test]
fn every_rekey_text_is_printable_ascii() {
    let texts = [
        CAVEAT,
        CHANGED_NOTE,
        CHANGE_HINT,
        CHANGE_LABEL,
        CHANGE_RUNNING_HINT,
        CHANGE_SYNCING_HINT,
        REFUSED_NOTE,
        NOT_CHANGED_NOTE,
        REKEY_NOT_READY_HINT,
        REKEYED_BODY,
        REKEYED_TITLE,
        REKEY_BODY,
        REKEY_CANCEL_HINT,
        REKEY_CANCEL_WAITING_HINT,
        REKEY_CONTINUES,
        REKEY_FINISHING_HINT,
        REKEY_OK_HINT,
        REKEY_PRIMARY,
        REKEY_TITLE,
        REKEY_WAIT_HINT,
        REKEY_WORKING,
        UNCLEAR,
    ];
    for text in texts {
        assert!(
            text.chars().all(|c| (' '..='~').contains(&c)),
            "not printable ASCII: {text}"
        );
        assert!(!text.contains('\u{2026}'), "{text}");
    }
    assert_eq!(CAVEAT, CAVEAT_LITERAL);
    assert!(CAVEAT.contains("Changing the passphrase signs no Mac out."));
    assert!(
        !CAVEAT.contains("sign out and sign in"),
        "the wrong claim is gone"
    );
    assert!(REKEY_WORKING.ends_with("..."));
    assert!(CHANGE_LABEL.ends_with("..."));
    assert_eq!(
        REKEY_CONTINUES,
        "Changing the sync passphrase continues in the background"
    );
    assert_eq!(REKEY_FINISHING_HINT, "The passphrase change is finishing");
    assert_eq!(
        UNCLEAR,
        "Passphrase change unclear: if asked for a passphrase, try the new one first."
    );
    assert_eq!(
        CHANGED_NOTE,
        "Sync passphrase changed. Enter it on your other Macs when they ask."
    );
    assert_eq!(
        REFUSED_NOTE,
        "Passphrase not changed. The synced copy changed. Choose Sync now, then try again."
    );
}

/// C4: Enter in a field sends the passphrase once and clears both fields at once; the work shows
/// as "Changing the passphrase..." and ends on the done step.
#[gpui::test]
async fn rekey_submits_with_enter_and_clears(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    assert_eq!(entry_of(cx, &dialog), Entry::Ok);

    press(cx, "enter");
    assert_eq!(
        typed(cx, &dialog),
        (String::new(), String::new()),
        "the fields are empty as soon as the passphrase is sent"
    );
    assert!(dialog.read_with(cx, |dialog, cx| dialog.waiting_on_session(cx)));
    assert_eq!(patches(&fx), 0, "the task has not run yet");
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first), "focus stays where the user types");
    // A second Enter while it works sends nothing.
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(patches(&fx), 1, "one change, one write");
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    assert!(dialog.read_with(cx, |dialog, _| dialog.pass.is_none()));
    assert!(!shown(cx, SUBMIT));
}

/// C4b: while it works the line says so and the primary is described as waiting.
#[gpui::test]
async fn the_form_says_the_passphrase_is_being_changed(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(dialog.read_with(cx, |dialog, cx| dialog.waiting_on_session(cx)));
    assert!(shown(cx, PASS_WORKING));
    assert_eq!(nodes(cx, "Status", "Changing the passphrase...").len(), 1);
    let primary = nodes(cx, "Button", "Change passphrase, unavailable");
    assert_eq!(
        primary[0]["description"],
        "Changing the passphrase; available when it ends"
    );
    let cancel = nodes(cx, "Button", "Cancel");
    assert_eq!(
        cancel[0]["description"],
        "Closes this dialog; if the new copy is already being saved, the change finishes in the background; otherwise nothing changes"
    );
    wait(cx, 10);
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
}

/// C5: field 1, field 2, Show, Cancel, the primary, then round.
#[gpui::test]
async fn tab_order_in_the_rekey_step(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    let [first, second, submit, cancel] = dialog.read_with(cx, |dialog, _| {
        let pass = dialog.pass.as_ref().expect("the fields");
        [
            pass.focus[0].clone(),
            pass.focus[1].clone(),
            dialog.submit_focus.clone(),
            dialog.cancel_focus.clone(),
        ]
    });
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &first));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &second), "the confirmation is second");
    cx.simulate_keystrokes("tab");
    for handle in [&first, &second, &submit, &cancel] {
        assert!(!focused(cx, handle), "Show comes third");
    }
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &cancel), "then Cancel");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &submit), "then the primary");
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
}

/// Copy, cut and the kill ring are blocked on both fields of the Rekey form, like on Create's.
#[gpui::test]
async fn copy_cut_and_kill_are_blocked_in_the_rekey_fields(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    assert_copy_cut_blocked(cx, &dialog, 0);
    cx.simulate_keystrokes("tab");
    assert_copy_cut_blocked(cx, &dialog, 1);
}

/// C6: the done step lands on Done; Enter closes the dialog and sends nothing; Esc does too.
#[gpui::test]
async fn rekeyed_enter_closes_and_sends_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = done_fixture(cx).await;
    let dialog = modal(&fx, cx).expect("the dialog");
    let done = dialog.read_with(cx, |dialog, _| dialog.close_focus.clone());
    assert!(shown(cx, REKEYED_DONE));
    assert!(focused(cx, &done), "focus lands on Done");
    let done_button = nodes(cx, "Button", "Done");
    assert_eq!(done_button[0]["description"], "Closes this dialog");
    let (patched, requests) = (patches(&fx), fx.world.http.count());

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "Enter on Done closes the dialog");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(patches(&fx), patched, "no second change");
    assert_eq!(fx.world.http.count(), requests, "no request at all");
}

/// C6b: Esc closes the done step too.
#[gpui::test]
async fn escape_closes_the_done_step(cx: &mut TestAppContext) {
    let (fx, cx) = done_fixture(cx).await;
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// C7: a copy that changed behind the form is refused: the form stays, says why as an alert, and
/// takes the next try; nothing was written.
#[gpui::test]
async fn a_refused_rekey_keeps_the_step_and_says_why(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    fx.world.queue_other_writes(vec![remote(&[], 4)]);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();

    assert!(matches!(
        setup_of(cx, &fx),
        Setup::Rekey {
            error: Some(SetupError::Changed),
            ..
        }
    ));
    assert_eq!(patches(&fx), 0, "nothing was written");
    assert!(shown(cx, PASS_ERROR));
    let alert = nodes(
        cx,
        "Alert",
        "The synced copy changed. Close this, choose Sync now, then try again.",
    );
    assert_eq!(alert.len(), 1, "the error is an alert");
    // Focus goes through the dialog and into the field on the next frame.
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
    });
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first), "focus is back in the field");
    assert_eq!(typed(cx, &dialog), (String::new(), String::new()));
}

/// C8: the section's Tab order: status row, the gist link, the checkboxes, Details, Sign out,
/// Change passphrase, Sync now, then the close button and round.
#[gpui::test]
async fn section_tab_order_with_change_passphrase(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open(&fx, cx);
    let [status, link, details, sign_out, sync_now, change] = dialog.read_with(cx, |dialog, _| {
        [
            dialog.status_focus.clone(),
            dialog.open_github_focus.clone(),
            dialog.details_focus.clone(),
            dialog.sign_out_focus.clone(),
            dialog.sync_now_focus.clone(),
            dialog.change_passphrase_focus.clone(),
        ]
    });
    let all = [&status, &link, &details, &sign_out, &sync_now, &change];
    cx.update(|window, cx| status.focus(window, cx));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &link), "the gist link comes next");
    for _ in 0..4 {
        cx.simulate_keystrokes("tab");
        assert!(
            !all.iter().any(|handle| focused(cx, handle)),
            "a kind checkbox comes next"
        );
    }
    for (handle, what) in [
        (&details, "Details"),
        (&sign_out, "Sign out"),
        (&change, "Change passphrase"),
        (&sync_now, "Sync now"),
    ] {
        cx.simulate_keystrokes("tab");
        assert!(focused(cx, handle), "{what} comes next");
    }
    cx.simulate_keystrokes("tab");
    assert!(
        !all.iter().any(|handle| focused(cx, handle)),
        "then the close button"
    );
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &status), "and round to the status row");
    cx.simulate_keystrokes("shift-tab shift-tab");
    assert!(focused(cx, &sync_now), "backwards wraps to the last button");
}

/// Enter on the focused button opens the form, and focus lands in its first field.
#[gpui::test]
async fn enter_on_the_button_opens_the_form(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open(&fx, cx);
    let change = dialog.read_with(cx, |dialog, _| dialog.change_passphrase_focus.clone());
    cx.update(|window, cx| change.focus(window, cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(matches!(setup_of(cx, &fx), Setup::Rekey { .. }));
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first));
    assert_eq!(patches(&fx), 0, "opening the form writes nothing");
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// C9: the toast for a closed step says it is the passphrase change that goes on, and Sign out
/// says the change is finishing.
#[gpui::test]
async fn dismiss_toast_says_changing_the_passphrase(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(fx.sync.read_with(cx, |sync, _| sync.setup_finishing()));

    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert!(continues_toast(&fx, cx), "the user is told it goes on");
    assert_eq!(
        continues_text(true),
        "Changing the sync passphrase continues in the background"
    );
    assert_eq!(
        continues_text(false),
        "Setting up sync continues in the background"
    );

    // Another dialog while it writes: Sign out and the new button wait for it.
    open(&fx, cx);
    let sign_out = nodes(cx, "Button", "Sign out, unavailable");
    assert_eq!(
        sign_out[0]["description"],
        "The passphrase change is finishing"
    );
    let change = nodes(cx, "Button", "Change passphrase..., unavailable");
    assert_eq!(
        change[0]["description"],
        "Available when the passphrase change ends"
    );
    click(cx, CHANGE_ID);
    assert!(
        !matches!(setup_of(cx, &fx), Setup::Rekey { .. }),
        "no second form while one change runs"
    );

    wait(cx, 10);
    assert!(!continues_toast(&fx, cx), "the toast went with the task");
    assert!(
        has_note::<RekeyChangedNote>(&fx, cx),
        "and the result is said"
    );
}

/// C10a: a change that ended without its key saved says the new passphrase may be in effect, never
/// success.
#[gpui::test]
async fn an_unclear_change_says_the_new_passphrase_may_be_in_effect(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.keychain.fail_next_write();
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();

    assert_eq!(status_of(cx, &fx), Status::Failed(Failure::Keychain));
    assert_ne!(setup_of(cx, &fx), Setup::Rekeyed);
    assert!(!shown(cx, REKEYED_DONE), "never a success");
    assert!(shown(cx, UNCLEAR_BANNER));
    assert_eq!(nodes(cx, "Alert", UNCLEAR).len(), 1);
    assert!(
        !has_note::<RekeyChangedNote>(&fx, cx),
        "no success notice either"
    );

    // The next load asks for the passphrase: the note is still there to say which one to try.
    fx.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Passphrase));
    assert!(
        matches!(setup_of(cx, &fx), Setup::Join { .. }),
        "the dialog asks for the passphrase"
    );
    assert!(shown(cx, UNCLEAR_BANNER), "and says which one to try");
    assert_eq!(nodes(cx, "Alert", UNCLEAR).len(), 1);
    // The field says it too, after its label.
    let dialog = modal(&fx, cx).expect("the dialog");
    let described = dialog.read_with(cx, |dialog, cx| {
        dialog.pass.as_ref().expect("the fields").descriptions(cx)
    });
    assert_eq!(described, [Some(UNCLEAR.to_owned())]);
}

/// C10b: a dialog that never saw a change shows no such note.
#[gpui::test]
async fn no_note_without_an_unclear_change(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.store_token();
    })
    .await;
    open(&fx, cx);
    assert!(!shown(cx, UNCLEAR_BANNER));
}

/// C10c: a step closed while the change was writing: a notice says it changed.
#[gpui::test]
async fn a_closed_step_that_changed_the_passphrase_says_so(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
    wait(cx, 10);
    assert!(has_note::<RekeyChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyRefusedNote>(&fx, cx));
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx));
    assert_eq!(setup_of(cx, &fx), Setup::None, "a closed step stays closed");
}

/// C10d: a step closed (synthetically) before the refusal: a notice says nothing changed. An open
/// step needs none.
#[gpui::test]
async fn a_closed_step_that_was_refused_says_so(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(5));
    fx.world.queue_other_writes(vec![remote(&[], 4)]);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    // The step goes (as an Esc that lands once the task has begun would); the task goes on.
    fx.sync
        .update(cx, |sync, cx| sync.show_setup(Setup::None, cx));
    wait(cx, 5);
    assert_eq!(patches(&fx), 0);
    assert!(has_note::<RekeyRefusedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// An open step says it itself: no notice.
#[gpui::test]
async fn an_open_step_needs_no_notice(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.queue_other_writes(vec![remote(&[], 4)]);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(!has_note::<RekeyRefusedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
}

/// A change that ended without its key saved (the Keychain write failed): the unclear state.
async fn unclear_fixture(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.keychain.fail_next_write();
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Failed(Failure::Keychain));
    assert!(fx.sync.read_with(cx, |sync, _| sync.rekey_unclear()));
    (fx, cx)
}

fn unclear(fx: &Fx, cx: &mut VisualTestContext) -> bool {
    fx.sync.read_with(cx, |sync, _| sync.rekey_unclear())
}

/// S2, the reviewer's repro: the PATCH landed but its answer and the confirming GET were lost.
/// The reload asks for the passphrase, and the dialog still says which one to try.
#[gpui::test]
async fn an_unclear_patch_keeps_the_note_until_the_passphrase_is_asked(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.fault_next_patch(Answer::Down, true);
    fx.world.fault_get_after_patch(Answer::Down);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(unclear(&fx, cx), "the PATCH may have landed");
    assert_ne!(setup_of(cx, &fx), Setup::Rekeyed);

    // The reload reaches Ready (the link is fine); the first sync then finds the copy the old key
    // no longer opens. Ready must not have cleared the note on the way.
    fx.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Ready);
    assert!(unclear(&fx, cx), "Ready proves nothing about the key");
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Passphrase));
    assert!(unclear(&fx, cx));
    assert!(
        shown(cx, UNCLEAR_BANNER),
        "and the dialog says which one to try"
    );
}

/// A3: the note sits right under the status row, which says it too.
#[gpui::test]
async fn the_unclear_note_is_under_the_status_row_and_the_row_says_it(cx: &mut TestAppContext) {
    let (_fx, cx) = unclear_fixture(cx).await;
    let row = cx
        .debug_bounds("zenith-settings-sync-status-row")
        .expect("the status row");
    let banner = cx.debug_bounds(UNCLEAR_BANNER).expect("the note");
    let card = cx
        .debug_bounds("zenith-settings-sync-card")
        .expect("the account card");
    assert!(
        banner.origin.y >= row.bottom() && banner.origin.y >= card.bottom(),
        "the note sits under the status row and the card: {row:?} {card:?} {banner:?}"
    );
    let rows: Vec<_> = a11y_nodes(cx)
        .into_iter()
        .filter(|aria| {
            aria["role"] == "Alert"
                && aria["label"]
                    == "Settings sync failed: the Keychain could not complete the request"
        })
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["description"], UNCLEAR);
}

/// C-2a: a join with the new passphrase opened the gist: it takes the note and its notice away
/// (round 2: Ready alone used to keep them), and the next sync ends Synced without them.
#[gpui::test]
async fn the_note_goes_when_a_sync_proves_the_new_passphrase(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    fx.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert!(matches!(setup_of(cx, &fx), Setup::Join { .. }));
    cx.update(|_, cx| rekey_note(RekeyNote::Unclear, cx));
    cx.run_until_parked();
    assert!(has_note::<RekeyUnclearNote>(&fx, cx));
    cx.simulate_input(PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Ready);
    assert!(!unclear(&fx, cx), "the passphrase opened the gist");
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx), "and its notice");

    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(matches!(status_of(cx, &fx), Status::Synced(_)));
    assert!(!unclear(&fx, cx), "a sync with the new key clears it");
    assert!(!shown(cx, UNCLEAR_BANNER));
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx), "and its notice");
}

/// C-2b: sign-out clears the note and the notices of the old change.
#[gpui::test]
async fn sign_out_clears_the_note_and_the_notices(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    cx.update(|_, cx| rekey_note(RekeyNote::Refused, cx));
    cx.run_until_parked();
    assert!(has_note::<RekeyRefusedNote>(&fx, cx));
    click(cx, "zenith-settings-sync-sign-out");
    assert!(!unclear(&fx, cx));
    assert!(!shown(cx, UNCLEAR_BANNER));
    assert!(!has_note::<RekeyRefusedNote>(&fx, cx));
}

/// C-2c: Set up again clears the note and the notices of the old change.
#[gpui::test]
async fn set_up_again_clears_the_note_and_the_notices(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    cx.update(|_, cx| rekey_note(RekeyNote::Refused, cx));
    cx.run_until_parked();
    assert!(has_note::<RekeyRefusedNote>(&fx, cx));
    fx.sync.update(cx, |sync, cx| sync.unlink(cx));
    cx.run_until_parked();
    assert!(!unclear(&fx, cx));
    assert!(!has_note::<RekeyRefusedNote>(&fx, cx));
}

/// C-3: a new change takes the notices of an older one away.
#[gpui::test]
async fn a_new_change_takes_the_old_notices_away(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    cx.update(|_, cx| rekey_note(RekeyNote::Refused, cx));
    cx.run_until_parked();
    assert!(has_note::<RekeyRefusedNote>(&fx, cx));
    open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    assert!(
        !has_note::<RekeyRefusedNote>(&fx, cx),
        "the stale notice is gone"
    );
}

/// S3: a closed step whose change stopped (GitHub refused the write) says nothing changed.
#[gpui::test]
async fn a_closed_step_that_stopped_says_not_changed(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    fx.world.fault_next_patch(Answer::status(422), false);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(fx.sync.read_with(cx, |sync, _| sync.setup_finishing()));
    cx.simulate_keystrokes("escape");
    assert!(!has_note::<RekeyNotChangedNote>(&fx, cx));
    wait(cx, 10);
    assert!(has_note::<RekeyNotChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx));
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(!unclear(&fx, cx), "nothing may be in effect");
}

/// S3b: the same when GitHub rejects the token while the closed step's change writes.
#[gpui::test]
async fn a_closed_step_with_a_rejected_token_says_not_changed(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    fx.world.fault_next_patch(Answer::status(401), false);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    wait(cx, 10);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::SignInAgain));
    assert!(has_note::<RekeyNotChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
}

/// C-4: a real Esc after the write began, then a copy that changed behind it: the notice says
/// nothing changed.
#[gpui::test]
async fn a_refused_rekey_after_a_real_escape_says_so(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.queue_other_writes(vec![remote(&[], 4)]);
    // The fresh GET inside the PATCH step comes second, after the writing flag is set.
    fx.world.slow_get_after(1, Duration::from_secs(5));
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(
        fx.sync.read_with(cx, |sync, _| sync.setup_finishing()),
        "the task is writing"
    );
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert!(
        fx.sync.read_with(cx, |sync, _| sync.is_busy()),
        "it goes on"
    );
    wait(cx, 5);
    assert_eq!(patches(&fx), 0);
    assert!(has_note::<RekeyRefusedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
    assert_eq!(setup_of(cx, &fx), Setup::None, "a closed step stays closed");
}

/// C-1: while a sync runs the form's primary is off and says why; Enter sends nothing; when the
/// sync ends the primary comes back.
#[gpui::test]
async fn the_form_waits_while_a_sync_runs(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert!(
        matches!(setup_of(cx, &fx), Setup::Rekey { .. }),
        "the form stays"
    );
    let blocked = nodes(cx, "Button", "Change passphrase, unavailable");
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0]["description"], "Available when the sync ends");
    assert!(shown(cx, "zenith-settings-sync-rekey-blocked"));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(patches(&fx), 0, "Enter sends nothing now");
    assert!(matches!(setup_of(cx, &fx), Setup::Rekey { .. }));

    wait(cx, 10);
    assert!(READY_OR_SYNCED(&status_of(cx, &fx)));
    assert!(!shown(cx, "zenith-settings-sync-rekey-blocked"));
    assert_eq!(
        nodes(cx, "Button", "Change passphrase").len(),
        1,
        "the primary is back"
    );
}

/// C-1b: Cancel closes the form while it waits.
#[gpui::test]
async fn cancel_works_while_the_form_waits(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    click(cx, CANCEL);
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// A1: at twice the text size in a narrow window the footer wraps: its buttons keep the width
/// they have in a wide window (they are not squeezed), and stay inside the window.
#[gpui::test]
async fn the_footer_wraps_at_twice_the_text_size(cx: &mut TestAppContext) {
    const IDS: [&str; 3] = [
        CHANGE_ID,
        "zenith-settings-sync-sync-now",
        "zenith-settings-sync-sign-out",
    ];
    let (fx, cx) = ready(cx).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 2.));
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(900.)));
    open(&fx, cx);
    let wide = IDS.map(|id| cx.debug_bounds(id).expect(id).size.width);
    cx.simulate_resize(gpui::size(gpui::px(500.), gpui::px(900.)));
    cx.run_until_parked();
    for (id, width) in IDS.into_iter().zip(wide) {
        let button = cx.debug_bounds(id).expect(id);
        assert_eq!(button.size.width, width, "{id} keeps its width: {button:?}");
        assert!(
            button.origin.x >= gpui::px(0.) && button.bottom_right().x <= gpui::px(500.),
            "{id} is inside the window: {button:?}"
        );
    }
}

/// A2: at twice the text size in a short window the form's buttons stay inside the window (the
/// body scrolls inside the frame).
#[gpui::test]
async fn the_form_buttons_stay_inside_at_twice_the_text_size(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 2.));
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(650.)));
    open_form(&fx, cx);
    for id in [SUBMIT, CANCEL] {
        let button = cx.debug_bounds(id).expect(id);
        assert!(
            button.bottom_right().y <= gpui::px(650.) && button.bottom_right().x <= gpui::px(1400.),
            "{id} is inside the window: {button:?}"
        );
    }
}

/// A2b: the same for Done, in a window too short for the caveat as a body row.
#[gpui::test]
async fn done_stays_inside_at_twice_the_text_size(cx: &mut TestAppContext) {
    let (_fx, cx) = done_fixture(cx).await;
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size * 2.));
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(450.)));
    cx.run_until_parked();
    let done = cx.debug_bounds(REKEYED_DONE).expect("Done");
    assert!(
        done.bottom_right().y <= gpui::px(450.) && done.bottom_right().x <= gpui::px(1400.),
        "Done is inside the window: {done:?}"
    );
}

/// The PATCH never landed and nothing could be confirmed: unclear, but the old key still works.
async fn unlanded_fixture(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.fault_next_patch(Answer::Down, false);
    fx.world.fault_get_after_patch(Answer::Down);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(unclear(&fx, cx));
    // The reload finds the old key in the Keychain and reaches Ready.
    fx.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Ready);
    assert!(unclear(&fx, cx), "Ready proves nothing about the key");
    (fx, cx)
}

/// S1 (round 2): a sync that opened the gist with the old key settles the question, whatever it
/// ends with: here a rollback the user must answer.
#[gpui::test]
async fn a_sync_that_opened_the_gist_clears_the_note_whatever_it_ends_with(
    cx: &mut TestAppContext,
) {
    let (fx, cx) = unlanded_fixture(cx).await;
    cx.update(|_, cx| rekey_note(RekeyNote::Unclear, cx));
    cx.run_until_parked();
    assert!(has_note::<RekeyUnclearNote>(&fx, cx));
    // The copy on GitHub is older than this Mac has seen: opened, then refused.
    fx.world.set_remote(&remote(&[], 2));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Rollback));
    assert!(!unclear(&fx, cx), "the old key opened the gist");
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx), "and its notice");
}

/// S1 (round 2): a change that works takes an older unclear change's note away.
#[gpui::test]
async fn a_change_that_works_clears_an_older_unclear_note(cx: &mut TestAppContext) {
    let (fx, cx) = unlanded_fixture(cx).await;
    cx.update(|_, cx| rekey_note(RekeyNote::Unclear, cx));
    cx.run_until_parked();
    open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    assert!(!unclear(&fx, cx));
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx));
}

/// C2 (round 2): being off proves nothing about the key.
#[gpui::test]
async fn switching_sync_off_keeps_the_unclear_note(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    configure(cx, Some(false), None);
    cx.run_until_parked();
    assert_eq!(fx.sync.read_with(cx, |sync, _| *sync.status()), Status::Off);
    assert!(unclear(&fx, cx));
}

/// C2 (round 2): the session was reset while the change wrote (sync off); its KeyNotSaved result
/// is dropped, but the new passphrase may be in effect: the note and the notice still come.
#[gpui::test]
async fn a_dropped_unclear_result_still_sets_the_note(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    fx.world.keychain.fail_next_write();
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(fx.sync.read_with(cx, |sync, _| sync.setup_finishing()));
    configure(cx, Some(false), None);
    assert!(!unclear(&fx, cx));
    wait(cx, 10);
    assert!(unclear(&fx, cx), "the new passphrase may be in effect");
    assert!(has_note::<RekeyUnclearNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
}

/// C3 (round 2): a change that stops while the form is open closes it with a notice, not silently.
#[gpui::test]
async fn a_stop_while_the_form_is_open_says_not_changed(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.fault_next_patch(Answer::status(422), false);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::None, "the form closed");
    assert!(modal(&fx, cx).is_some(), "the dialog is still open");
    assert!(has_note::<RekeyNotChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
}

fn salt(fx: &Fx, cx: &mut VisualTestContext) -> Option<[u8; crate::SALT_LEN]> {
    fx.sync.read_with(cx, |sync, _| sync.rekey_salt())
}

/// S-a: an unclear change remembers the new copy's salt, and no more than the salt.
#[gpui::test]
async fn an_unclear_change_remembers_the_new_salt(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    let stored = fx.world.stored_envelope().header().expect("header").salt;
    assert_eq!(salt(&fx, cx), Some(stored), "the PATCH landed: its salt");
}

/// S-a: the change never reached GitHub; the next run opens the gist with the old key and says so.
#[gpui::test]
async fn a_change_that_never_landed_says_so_when_a_sync_opens_the_gist(cx: &mut TestAppContext) {
    let (fx, cx) = unlanded_fixture(cx).await;
    let old = fx.world.stored_envelope().header().expect("header").salt;
    assert!(salt(&fx, cx).is_some_and(|mine| mine != old), "a new salt");
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(!unclear(&fx, cx), "the old key opened the gist");
    assert_eq!(salt(&fx, cx), None, "settled");
    assert!(has_note::<RekeyNotChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyUnclearNote>(&fx, cx));
}

/// S-a: the change landed; the old key cannot open that copy, so a run that finds its salt says
/// the passphrase changed and the dialog keeps asking for the new one.
#[gpui::test]
async fn a_change_that_landed_says_so_when_a_sync_sees_its_salt(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.fault_next_patch(Answer::Down, true);
    fx.world.fault_get_after_patch(Answer::Down);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(salt(&fx, cx).is_some());
    fx.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    assert!(!has_note::<RekeyChangedNote>(&fx, cx), "nothing seen yet");
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Passphrase));
    assert!(has_note::<RekeyChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyNotChangedNote>(&fx, cx));
    assert_eq!(salt(&fx, cx), None, "settled");
    assert!(
        unclear(&fx, cx),
        "the new passphrase is still the one to try"
    );
}

/// S-a: the salt goes with the flag: sign-out.
#[gpui::test]
async fn sign_out_forgets_the_remembered_salt(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    assert!(salt(&fx, cx).is_some());
    click(cx, "zenith-settings-sync-sign-out");
    assert_eq!(salt(&fx, cx), None);
}

/// S-a: the salt goes with the flag: set up again.
#[gpui::test]
async fn set_up_again_forgets_the_remembered_salt(cx: &mut TestAppContext) {
    let (fx, cx) = unclear_fixture(cx).await;
    assert!(salt(&fx, cx).is_some());
    fx.sync.update(cx, |sync, cx| sync.unlink(cx));
    cx.run_until_parked();
    assert_eq!(salt(&fx, cx), None);
}

/// S-a: the salt goes with the flag: a change that works.
#[gpui::test]
async fn a_change_that_works_forgets_the_remembered_salt(cx: &mut TestAppContext) {
    let (fx, cx) = unlanded_fixture(cx).await;
    assert!(salt(&fx, cx).is_some());
    open_form(&fx, cx);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    assert_eq!(salt(&fx, cx), None);
}

/// S-a: neither notice carries a passphrase, a key or a salt.
#[test]
fn the_new_notices_hold_no_secret() {
    assert!(NOT_LANDED_NOTE.is_ascii() && NOT_LANDED_NOTE.starts_with(NOT_CHANGED_NOTE));
    assert!(!NOT_LANDED_NOTE.contains(PASS));
    assert!(CHANGED_HERE_NOTE.is_ascii() && !CHANGED_HERE_NOTE.contains(PASS));
    assert_eq!(
        CHANGED_HERE_NOTE,
        "Sync passphrase changed. Enter the new passphrase on this Mac and your other Macs."
    );
}

/// Round 4, S1: the change landed and this Mac still has the old key: the notice says to enter the
/// new passphrase here too, and the earlier "unclear" notice goes (the flag stays for the form).
#[gpui::test]
async fn a_landed_change_tells_this_mac_to_enter_the_new_passphrase(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world.fault_next_patch(Answer::Down, true);
    fx.world.fault_get_after_patch(Answer::Down);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    cx.update(|_, cx| rekey_note(RekeyNote::Unclear, cx));
    cx.run_until_parked();
    assert!(has_note::<RekeyUnclearNote>(&fx, cx));
    fx.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
    cx.run_until_parked();
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Passphrase));
    assert!(has_note::<RekeyChangedNote>(&fx, cx));
    assert!(
        !has_note::<RekeyUnclearNote>(&fx, cx),
        "answered by the new notice"
    );
    assert!(unclear(&fx, cx), "the flag stays for the form's hint");
    let said = |cx: &mut VisualTestContext, text: &str| {
        a11y_nodes(cx).iter().any(|aria| {
            aria["label"]
                .as_str()
                .is_some_and(|label| label.contains(text))
        })
    };
    assert!(said(cx, CHANGED_HERE_NOTE), "the notice on screen says it");
    assert!(!said(cx, CHANGED_NOTE));
}

/// Round 4, S2: a copy from another Mac's passphrase change (neither the old salt nor ours) that
/// the old key cannot open says nothing about our change: the salt and the flag stay.
#[gpui::test]
async fn a_copy_nobody_here_can_open_leaves_the_unclear_change_alone(cx: &mut TestAppContext) {
    let (fx, cx) = unlanded_fixture(cx).await;
    let mine = salt(&fx, cx).expect("salt");
    let other = [5u8; crate::SALT_LEN];
    assert_ne!(other, mine);
    fx.world.set_remote(&sealed_with_salt(
        "another Mac's passphrase",
        other,
        SYNC_ID,
        9,
    ));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Passphrase));
    assert!(!has_note::<RekeyNotChangedNote>(&fx, cx));
    assert!(!has_note::<RekeyChangedNote>(&fx, cx));
    assert_eq!(salt(&fx, cx), Some(mine));
    assert!(unclear(&fx, cx));
}

/// C-c: a PATCH answered 2xx with a body too big to read went through: with the confirming GET
/// lost too it is unclear, not a stop that says "not changed".
#[gpui::test]
async fn a_patch_answer_too_big_to_read_is_unclear(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world
        .fault_next_patch(Answer::json("x".repeat(2 * 1024 * 1024 + 8)), true);
    fx.world.fault_get_after_patch(Answer::Down);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(unclear(&fx, cx));
    assert!(salt(&fx, cx).is_some());
    assert!(!has_note::<RekeyNotChangedNote>(&fx, cx));
    assert!(has_note::<RekeyUnclearNote>(&fx, cx) || shown(cx, UNCLEAR_BANNER));
}

/// C-c: the confirming GET shows the copy: the change is done, as for any unclear answer.
#[gpui::test]
async fn a_patch_answer_too_big_to_read_is_confirmed_by_the_gist(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    open_form(&fx, cx);
    fx.world
        .fault_next_patch(Answer::json("x".repeat(2 * 1024 * 1024 + 8)), true);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    assert!(!unclear(&fx, cx));
}

/// A8: the palette action opens the dialog on the form with focus in its first field, sends
/// nothing, and Escape closes it.
#[gpui::test]
async fn the_palette_action_opens_the_form_with_the_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    assert!(modal(&fx, cx).is_none());
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    let dialog = modal(&fx, cx).expect("the dialog is open");
    assert!(matches!(
        setup_of(cx, &fx),
        Setup::Rekey { error: None, .. }
    ));
    assert!(shown(cx, "zenith-settings-sync-pass-second"));
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first), "focus lands in the first field");
    assert_eq!(patches(&fx), 0, "opening the form writes nothing");
    cx.simulate_keystrokes("escape");
    assert!(modal(&fx, cx).is_none());
    assert_eq!(setup_of(cx, &fx), Setup::None);
}

/// A8: with the dialog already open the action shows the form in that dialog, not a second one.
#[gpui::test]
async fn the_palette_action_opens_the_form_in_an_open_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open(&fx, cx);
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    let after = modal(&fx, cx).expect("the dialog stays open");
    assert_eq!(after.entity_id(), dialog.entity_id());
    assert!(matches!(
        setup_of(cx, &fx),
        Setup::Rekey { error: None, .. }
    ));
    let first = field_focus(cx, &dialog, 0);
    assert!(focused(cx, &first));
}

/// A8: with sync off the action opens nothing and sends no request.
#[gpui::test]
async fn the_palette_action_does_nothing_unless_sync_is_ready(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, false, World::store_everything).await;
    assert_eq!(status_of(cx, &fx), Status::Off);
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "sync is off");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(fx.world.http.count(), requests);
}

/// A8: signed out the action opens nothing and sends no request.
#[gpui::test]
async fn the_palette_action_does_nothing_when_signed_out(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::SignIn));
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "nobody is signed in");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(fx.world.http.count(), requests);
}

/// A8: while a sync runs the action opens nothing and sends no request of its own.
#[gpui::test]
async fn the_palette_action_does_nothing_while_a_sync_runs(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    fx.world.slow_next_get(Duration::from_secs(10));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "a sync runs");
    assert_eq!(setup_of(cx, &fx), Setup::None);
    assert_eq!(fx.world.http.count(), requests);
    wait(cx, 10);
}

/// A8: the palette lists the action once the workspace is open.
#[gpui::test]
async fn the_palette_lists_change_passphrase(cx: &mut TestAppContext) {
    let (_fx, cx) = ready(cx).await;
    let actions = cx.update(|window, cx| window.available_actions(cx));
    assert!(
        actions
            .iter()
            .any(|action| action.as_any().is::<ChangePassphrase>())
    );
    assert_eq!(
        gpui::Action::name(&ChangePassphrase),
        "zenith_settings_sync::ChangePassphrase"
    );
}

/// A8: a step that is already open is left as it is. After a change the Done step is open while
/// the status is Ready: the action must not replace it with the form (it would, without the
/// "no other step" rule in `open_rekey`).
#[gpui::test]
async fn the_palette_action_leaves_the_done_step_alone(cx: &mut TestAppContext) {
    let (fx, cx) = done_fixture(cx).await;
    let dialog = modal(&fx, cx).expect("the dialog is open");
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), Setup::Rekeyed);
    assert_eq!(
        modal(&fx, cx).map(|modal| modal.entity_id()),
        Some(dialog.entity_id())
    );
    assert!(shown(cx, REKEYED_DONE));
    assert_eq!(fx.world.http.count(), requests);
}

/// A8: a refused form keeps its error and its dialog; the action does not reset it.
#[gpui::test]
async fn the_palette_action_leaves_a_refused_form_alone(cx: &mut TestAppContext) {
    let (fx, cx) = ready(cx).await;
    let dialog = open_form(&fx, cx);
    fx.world.queue_other_writes(vec![remote(&[], 4)]);
    type_both(cx, PASS, PASS);
    press(cx, "enter");
    cx.run_until_parked();
    let refused = setup_of(cx, &fx);
    assert!(matches!(
        refused,
        Setup::Rekey {
            error: Some(SetupError::Changed),
            ..
        }
    ));
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), refused);
    assert_eq!(
        modal(&fx, cx).map(|modal| modal.entity_id()),
        Some(dialog.entity_id())
    );
    assert_eq!(fx.world.http.count(), requests);
}

/// A8 (a form open and no dialog for it, as another window's): the action opens no dialog and
/// leaves the form's step as it is.
#[gpui::test]
async fn the_palette_action_opens_no_dialog_for_a_form_that_is_already_open(
    cx: &mut TestAppContext,
) {
    let (fx, cx) = ready(cx).await;
    fx.sync.update(cx, |sync, cx| sync.open_rekey(cx));
    cx.run_until_parked();
    let form = setup_of(cx, &fx);
    assert!(matches!(form, Setup::Rekey { error: None, .. }));
    assert!(modal(&fx, cx).is_none());
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none(), "this call opened no dialog");
    assert_eq!(setup_of(cx, &fx), form);
    assert_eq!(fx.world.http.count(), requests);
}

/// A8: a sign-in code on screen stays as it is (no form, same dialog, no request).
#[gpui::test]
async fn the_palette_action_leaves_the_sign_in_code_alone(cx: &mut TestAppContext) {
    let (fx, cx) = fixture(cx, true, |_| {}).await;
    for body in [CODE, PENDING, PENDING, PENDING] {
        fx.world.http.queue(Answer::user(body));
    }
    fx.sync.update(cx, |sync, cx| sync.sign_in(cx));
    cx.run_until_parked();
    let dialog = open(&fx, cx);
    let code = setup_of(cx, &fx);
    assert!(matches!(code, Setup::Code { .. }));
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), code);
    assert_eq!(
        modal(&fx, cx).map(|modal| modal.entity_id()),
        Some(dialog.entity_id())
    );
    assert_eq!(fx.world.http.count(), requests);
}

/// A8: the join step (a passphrase is being asked for) stays as it is.
#[gpui::test]
async fn the_palette_action_leaves_the_join_step_alone(cx: &mut TestAppContext) {
    let (fx, cx) = join_fixture(cx).await;
    let dialog = open_join(&fx, cx);
    let join = setup_of(cx, &fx);
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert_eq!(setup_of(cx, &fx), join);
    assert_eq!(
        modal(&fx, cx).map(|modal| modal.entity_id()),
        Some(dialog.entity_id())
    );
    assert_eq!(fx.world.http.count(), requests);
}

/// A8: a prompt that waits for an answer stays shown, whichever it is, and the action sends
/// nothing (the status, not the step, keeps the form closed here).
fn prompt_stays(fx: &Fx, cx: &mut VisualTestContext, status: Status, prompt: &'static str) {
    assert_eq!(status_of(cx, fx), status);
    let dialog = open(fx, cx);
    assert!(shown(cx, prompt), "{prompt} is shown");
    let before = setup_of(cx, fx);
    let requests = fx.world.http.count();
    cx.dispatch_action(ChangePassphrase);
    cx.run_until_parked();
    assert_eq!(
        modal(fx, cx).map(|modal| modal.entity_id()),
        Some(dialog.entity_id())
    );
    assert!(shown(cx, prompt), "{prompt} is still shown");
    assert_eq!(status_of(cx, fx), status);
    assert_eq!(setup_of(cx, fx), before);
    assert_eq!(fx.world.http.count(), requests);
}

#[gpui::test]
async fn the_palette_action_leaves_the_exec_prompt_alone(cx: &mut TestAppContext) {
    let (fx, cx) = exec_fixture(cx, &exec_remote(2, &[])).await;
    prompt_stays(
        &fx,
        cx,
        Status::NeedsYou(NeedsYou::ConfirmExec),
        EXEC_NOT_NOW,
    );
}

#[gpui::test]
async fn the_palette_action_leaves_a_conflict_alone(cx: &mut TestAppContext) {
    let (fx, cx) = conflict_fixture(cx, &[MERGEABLE]).await;
    prompt_stays(&fx, cx, Status::NeedsYou(NeedsYou::Conflict), KEEP);
}

#[gpui::test]
async fn the_palette_action_leaves_a_rollback_alone(cx: &mut TestAppContext) {
    let seen_42 = STATE.replace(r#""generation_seen":3"#, r#""generation_seen":42"#);
    let (fx, cx) = fixture(cx, true, |world| {
        world.set_remote(&remote(&[(SETTINGS, ROLLBACK_TEXT)], 40));
        world.write_config(SETTINGS, ROLLBACK_TEXT);
        world.store_state(&seen_42);
        world.store_token();
        world.store_key();
    })
    .await;
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    prompt_stays(
        &fx,
        cx,
        Status::NeedsYou(NeedsYou::Rollback),
        "zenith-settings-sync-rollback-not-now",
    );
}
