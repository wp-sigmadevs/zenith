//! The rollback step of the dialog (56.6e-5b): what it shows, which buttons it has, and that
//! only the first click of `Use it anyway` accepts, once, for the copy that was shown.
use super::*;
use crate::{Rollback, run::CopyId};

const OLD: &str = r#"{"theme":"A"}"#;
const DATE: &str = "2026-12-15T10:00:00Z";
const WARNING_TEXT: &str = "zenith-settings-sync-rollback-warning";
const RUNNING: &str = "zenith-settings-sync-rollback-running";
const OPEN_GIST: &str = "zenith-settings-sync-rollback-open-gist";
const NOT_NOW_BUTTON: &str = "zenith-settings-sync-rollback-not-now";
const USE_ANYWAY: &str = "zenith-settings-sync-rollback-use-anyway";
const NOTE: &str = "zenith-settings-sync-rollback-note";
const GIST_PAGE: &str = "https://gist.github.com/aa5a315d61ae9438b18d";
const SHOWN: Rollback = Rollback {
    remote: 40,
    seen: 42,
};

fn seen_42() -> String {
    STATE.replace(r#""generation_seen":3"#, r#""generation_seen":42"#)
}

/// A session that ran once and found the copy on GitHub (version 40) older than what this Mac
/// has seen (42).
async fn rollback_fixture(cx: &mut TestAppContext) -> (Fx, &mut VisualTestContext) {
    let (fx, cx) = fixture(cx, true, |world| {
        world.set_remote(&remote(&[(SETTINGS, OLD)], 40));
        world.write_config(SETTINGS, OLD);
        world.store_state(&seen_42());
        world.store_token();
        world.store_key();
    })
    .await;
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(
        status_of(cx, &fx),
        Status::NeedsYou(NeedsYou::Rollback),
        "{:?}",
        fx.world.events()
    );
    (fx, cx)
}

fn count(fx: &Fx, event: &str) -> usize {
    fx.world.events().iter().filter(|e| *e == event).count()
}

fn accepted(cx: &mut VisualTestContext, fx: &Fx) -> Option<Rollback> {
    fx.sync
        .read_with(cx, |sync, _| sync.answers().accept_rollback)
}

/// A copy of the gist that is not the one the session holds (the nonce is fresh for each seal).
fn other_copy() -> CopyId {
    CopyId::of(&remote(&[(SETTINGS, OLD)], 40))
}

fn replace_model(
    cx: &mut VisualTestContext,
    dialog: &Entity<SettingsSyncModal>,
    model: RollbackModel,
) {
    dialog.update(cx, |dialog, cx| dialog.rollback_replace(model, cx));
    cx.run_until_parked();
}

fn press_use_anyway(cx: &mut VisualTestContext, dialog: &Entity<SettingsSyncModal>) {
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.rollback_call_use_anyway(window, cx)
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn the_step_names_the_versions_and_has_only_its_buttons(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    let headline = dialog.read_with(cx, |dialog, _| {
        dialog.rollback_model().expect("the step").headline()
    });
    assert_eq!(
        headline,
        format!(
            "The copy on GitHub is version 40, saved {DATE}. This Mac has already seen version 42."
        )
    );
    for id in [WARNING_TEXT, OPEN_GIST, NOT_NOW_BUTTON, USE_ANYWAY] {
        assert!(shown(cx, id), "{id} is shown");
    }
    assert!(!shown(cx, NOTE), "nothing is out of date");
    for id in [
        "zenith-settings-sync-sign-out",
        "zenith-settings-sync-set-up-again",
        "zenith-settings-sync-sync-now",
        "zenith-settings-sync-try-again",
        "zenith-settings-sync-sign-in",
        "zenith-settings-sync-status-row",
    ] {
        assert!(!shown(cx, id), "{id} is not part of the rollback step");
    }
}

#[gpui::test]
async fn the_step_opens_on_not_now_and_tab_cycles(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    let [link, not_now, use_anyway] = [
        |d: &SettingsSyncModal| d.open_github_focus.clone(),
        |d: &SettingsSyncModal| d.cancel_focus.clone(),
        |d: &SettingsSyncModal| d.submit_focus.clone(),
    ]
    .map(|pick| dialog.read_with(cx, |dialog, _| pick(dialog)));
    assert!(focused(cx, &not_now), "the dialog opens on Not now");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &use_anyway), "Use it anyway follows Not now");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &link), "and round to Open gist");
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &not_now));
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx, &link), "backwards too");
    assert_eq!(accepted(cx, &fx), None);
}

#[gpui::test]
async fn enter_and_escape_close_the_dialog_and_send_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let events = fx.world.events();
    let check = |cx: &mut VisualTestContext| {
        assert_eq!(accepted(cx, &fx), None, "nothing is accepted");
        assert_eq!(fx.world.events(), events, "nothing is sent");
        assert_eq!(
            status_of(cx, &fx),
            Status::NeedsYou(NeedsYou::Rollback),
            "sync asks again"
        );
        assert!(modal(&fx, cx).is_none(), "the dialog closed");
    };
    // Enter on Not now, where focus lands.
    let dialog = open(&fx, cx);
    assert!(focused(
        cx,
        &dialog.read_with(cx, |d, _| d.cancel_focus.clone())
    ));
    enter(cx);
    check(cx);
    // Enter with focus on the dialog itself.
    let dialog = open(&fx, cx);
    let root = dialog.read_with(cx, |dialog, _| dialog.focus_handle.clone());
    cx.update(|window, cx| root.focus(window, cx));
    cx.run_until_parked();
    assert!(focused(cx, &root));
    enter(cx);
    check(cx);
    // Esc.
    open(&fx, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    check(cx);
    // The Not now button.
    open(&fx, cx);
    click(cx, NOT_NOW_BUTTON);
    check(cx);
}

#[gpui::test]
async fn the_first_click_accepts_once_and_syncs_once(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    let patches = count(&fx, P);
    let fetches = count(&fx, G);
    // Hold the run on its PATCH: the step stays up with its buttons off.
    fx.world.slow_next_patch(Duration::from_secs(10));
    click(cx, USE_ANYWAY);
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    assert_eq!(
        accepted(cx, &fx),
        Some(SHOWN),
        "recorded for what was shown"
    );
    assert!(shown(cx, USE_ANYWAY), "the step stays on show");
    assert!(shown(cx, RUNNING), "the step says what goes on");
    assert!(
        focused(cx, &dialog.read_with(cx, |d, _| d.focus_handle.clone())),
        "focus rests on the dialog while its buttons are off"
    );
    // Not now is off while the run goes: a click on it closes nothing.
    click(cx, NOT_NOW_BUTTON);
    assert!(modal(&fx, cx).is_some());

    // Second click, Enter on the dialog, the model's own call: none starts anything.
    click(cx, USE_ANYWAY);
    press_use_anyway(cx, &dialog);
    enter(cx);
    assert!(
        modal(&fx, cx).is_some(),
        "Enter closes nothing while a run goes"
    );
    assert_eq!(
        (count(&fx, G), count(&fx, P)),
        (fetches + 2, patches + 1),
        "one run: two fetches (as every run) and its PATCH"
    );
    let run_events = fx.world.events();

    wait(cx, 11);
    assert_eq!(
        fx.world.events(),
        run_events,
        "the extra clicks started nothing"
    );
    assert_eq!(fx.world.stored_envelope().generation, 43);
    assert_eq!(
        status_of(cx, &fx),
        Status::Synced(crate::status::ClockTime::new(12, 29)),
        "the older copy was republished"
    );
    assert!(!shown(cx, USE_ANYWAY), "the step is gone with the rollback");
    assert!(!shown(cx, RUNNING));
    assert!(
        focused(cx, &dialog.read_with(cx, |d, _| d.status_focus.clone())),
        "focus moves to the status row, which names the result"
    );
    assert_eq!(accepted(cx, &fx), None, "the answer was used up");
}

#[gpui::test]
async fn one_event_with_click_count_two_accepts_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    open(&fx, cx);
    let events = fx.world.events();
    let spot = cx.debug_bounds(USE_ANYWAY).expect("shown").center();
    click_counted(cx, spot, 2);
    assert_eq!(accepted(cx, &fx), None);
    assert_eq!(fx.world.events(), events);
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Rollback));
}

#[gpui::test]
async fn a_dialog_out_of_date_says_so_and_accepts_nothing(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let events = fx.world.events();
    let held_copy = fx
        .sync
        .read_with(cx, |sync, _| sync.rollback_held().expect("held").copy);
    let models = [
        // Another copy of the gist at the same versions.
        RollbackModel::new(SHOWN, Some(DATE), Some(GIST_ID)).with_copy(other_copy()),
        // Other versions of the same copy.
        RollbackModel::new(
            Rollback {
                remote: 39,
                seen: 42,
            },
            Some(DATE),
            Some(GIST_ID),
        )
        .with_copy(held_copy),
    ];
    for model in models {
        let dialog = open(&fx, cx);
        replace_model(cx, &dialog, model);
        // Focus is on the button that is about to be pressed.
        let use_anyway = dialog.read_with(cx, |d, _| d.submit_focus.clone());
        cx.update(|window, cx| use_anyway.focus(window, cx));
        click(cx, USE_ANYWAY);
        assert!(shown(cx, NOTE), "the note shows");
        assert!(
            focused(cx, &dialog.read_with(cx, |d, _| d.cancel_focus.clone())),
            "focus goes to Not now"
        );
        assert_eq!(accepted(cx, &fx), None, "nothing is accepted");
        assert_eq!(fx.world.events(), events, "nothing is sent");
        // Once out of date, always: another click does nothing either.
        click(cx, USE_ANYWAY);
        press_use_anyway(cx, &dialog);
        assert_eq!(accepted(cx, &fx), None);
        assert_eq!(fx.world.events(), events);
        assert!(modal(&fx, cx).is_some());
        // Esc closes it.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(modal(&fx, cx).is_none());
    }
}

#[gpui::test]
async fn open_gist_opens_the_page_and_keeps_the_dialog(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let events = fx.world.events();
    assert_eq!(cx.opened_url(), None);
    let dialog = open(&fx, cx);
    click(cx, OPEN_GIST);
    assert_eq!(cx.opened_url().as_deref(), Some(GIST_PAGE));
    assert!(modal(&fx, cx).is_some());
    assert_eq!(accepted(cx, &fx), None);
    assert_eq!(fx.world.events(), events);

    // The keyboard: Enter on the link opens it and Not now does not answer.
    drop(dialog);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let dialog = open(&fx, cx);
    let link = dialog.read_with(cx, |d, _| d.open_github_focus.clone());
    cx.update(|window, cx| link.focus(window, cx));
    cx.update(|_, cx| cx.open_url("about:blank"));
    enter(cx);
    assert_eq!(cx.opened_url().as_deref(), Some(GIST_PAGE));
    assert!(modal(&fx, cx).is_some(), "Enter on the link closes nothing");
}

#[gpui::test]
async fn without_a_gist_id_there_is_no_link(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    let held_copy = fx
        .sync
        .read_with(cx, |sync, _| sync.rollback_held().expect("held").copy);
    replace_model(
        cx,
        &dialog,
        RollbackModel::new(SHOWN, Some(DATE), None).with_copy(held_copy),
    );
    assert!(!shown(cx, OPEN_GIST));
    assert!(shown(cx, NOT_NOW_BUTTON) && shown(cx, USE_ANYWAY));
    let [not_now, use_anyway] = [
        |d: &SettingsSyncModal| d.cancel_focus.clone(),
        |d: &SettingsSyncModal| d.submit_focus.clone(),
    ]
    .map(|pick| dialog.read_with(cx, |dialog, _| pick(dialog)));
    cx.update(|window, cx| not_now.focus(window, cx));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &use_anyway));
    cx.simulate_keystrokes("tab");
    assert!(focused(cx, &not_now), "two stops only");
}

#[gpui::test]
async fn a_new_refusal_replaces_the_step(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    // The gist now holds an even older copy: the next run refuses that one.
    fx.world.set_remote(&remote(&[(SETTINGS, OLD)], 39));
    fx.sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert_eq!(status_of(cx, &fx), Status::NeedsYou(NeedsYou::Rollback));
    let model = dialog.read_with(cx, |d, _| d.rollback_model().map(|m| (m.shown(), m.note())));
    assert_eq!(
        model,
        Some((
            Rollback {
                remote: 39,
                seen: 42
            },
            None
        )),
        "a fresh step for the new copy, not an out-of-date one"
    );
    assert!(focused(
        cx,
        &dialog.read_with(cx, |d, _| d.cancel_focus.clone())
    ));
    // Accepting it works for what is shown now.
    click(cx, USE_ANYWAY);
    assert_eq!(fx.world.stored_envelope().generation, 43);
}

#[gpui::test]
async fn a_click_then_a_second_click_accepts_once_and_runs_once(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    open(&fx, cx);
    let patches = count(&fx, P);
    fx.world.slow_next_patch(Duration::from_secs(10));
    let spot = cx.debug_bounds(USE_ANYWAY).expect("shown").center();
    // The two clicks of a double click, as the platform sends them.
    click_counted(cx, spot, 1);
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    let run_events = fx.world.events();
    click_counted(cx, spot, 2);
    assert_eq!(
        fx.world.events(),
        run_events,
        "the second click started nothing"
    );
    assert_eq!(accepted(cx, &fx), Some(SHOWN));
    wait(cx, 11);
    assert_eq!(fx.world.events(), run_events, "no second run followed");
    assert_eq!(count(&fx, P), patches + 1, "one run, one PATCH");
    assert_eq!(fx.world.stored_envelope().generation, 43);
}

#[gpui::test]
async fn enter_on_the_dialog_does_nothing_while_a_run_goes(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    click(cx, USE_ANYWAY);
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    let root = dialog.read_with(cx, |d, _| d.focus_handle.clone());
    cx.update(|window, cx| root.focus(window, cx));
    cx.run_until_parked();
    enter(cx);
    assert!(
        modal(&fx, cx).is_some(),
        "Enter closes nothing during a run"
    );
    assert_eq!(status_of(cx, &fx), Status::Syncing);
    // Esc still closes it; the run goes on.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(modal(&fx, cx).is_none());
    wait(cx, 11);
    assert_eq!(fx.world.stored_envelope().generation, 43);
}

#[gpui::test]
async fn the_model_that_was_clicked_stays_while_the_run_goes(cx: &mut TestAppContext) {
    let (fx, cx) = rollback_fixture(cx).await;
    let dialog = open(&fx, cx);
    fx.world.slow_next_patch(Duration::from_secs(10));
    click(cx, USE_ANYWAY);
    let enabled = dialog.read_with(cx, |d, _| {
        d.rollback_model()
            .map(|m| m.enabled(super::super::rollback::Button::UseAnyway))
    });
    assert_eq!(enabled, Some(false), "the clicked model, not a rebuilt one");
    // Even a rebuild asked for by the same refusal would not click again: the call is ignored.
    let events = fx.world.events();
    press_use_anyway(cx, &dialog);
    assert_eq!(fx.world.events(), events);
}

#[test]
fn not_now_says_the_note_the_run_or_what_it_does() {
    use super::super::{rollback::STALE_NOTE, rollback_step::not_now_hint};
    let plain = not_now_hint(false, None);
    assert!(plain.starts_with("Changes nothing"), "{plain}");
    let stale = not_now_hint(false, Some(STALE_NOTE));
    assert_eq!(stale, format!("{STALE_NOTE} {plain}"));
    assert_eq!(not_now_hint(true, Some(STALE_NOTE)), SYNCING_HINT);
    assert_eq!(not_now_hint(true, None), SYNCING_HINT);
}
