//! The steps of the Settings Sync dialog (plan UI-56 56.6b and 56.6c): the sign-in code, a failed
//! sign-in, the gist choice and the two passphrase steps. Each draws what `SettingsSync::setup()`
//! says and calls one session method. The user code is shown here and copied on request; it is
//! never logged and the modal has no `Debug`.
//!
//! The passphrase steps (Create and Join, including re-entry after a stale key) hold the typed
//! text only in their `TextField` editors. Submitting moves the text into a `Zeroizing` and hands
//! it to `create` or `join`; when the session took it, both fields are replaced with fresh ones
//! (empty text, no undo history), so the UI keeps no passphrase after it. A submit the session
//! refused (another operation runs) leaves the fields as typed. While `create` or `join` runs (the
//! session says so, `setup_running`, so a second window's dialog waits too), the primary button is
//! disabled; Esc, Cancel and a click outside still close the dialog (56.6e-1). `cancel_setup` drops
//! the task while it has not written yet (the derivation and the reads); once it writes (the gist
//! POST, the Keychain key) it finishes by itself on the existing timeouts and the step only goes
//! away, so a key or a `state.json` never lands half done and never reopens a step. Text typed
//! during the wait stays in the field, also after a wrong answer (plan O8 said the field clears:
//! it clears at submit, not at the answer).
//!
//! The Create step says "too short" only once the second field has text or the first field lost
//! focus (`PassFields::first_left`): the first keystrokes of a long passphrase are not an error.
//!
//! The fields are password inputs to a screen reader (`TextField::set_masked`), never expose their
//! value, and carry the error or hint as their description. Copy, cut and the kill ring are
//! blocked on them: masked text is still the real buffer to those actions.
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use editor::actions;
use gpui::{
    AnyElement, ClipboardItem, Context, DismissEvent, Entity, FocusHandle, Focusable, FontWeight,
    Role, Subscription, Window,
};
use ui::{CommonAnimationExt as _, ToggleState, prelude::*};
use zenith_ui::{
    AlertDialog, DialogFrame, InlineMessage, TextField, Tone, ZButton, ZCheckbox, ZRadio, tokens,
};
use zeroize::Zeroizing;

use super::{
    SettingsSyncModal, paragraph_sized,
    rekey_step::{
        CAVEAT, REKEY_BODY, REKEY_OK_HINT, REKEY_PRIMARY, REKEY_TITLE, REKEY_WAIT_HINT,
        REKEY_WORKING, UNCLEAR, rekey_cancel_hint,
    },
    section, wrap,
};
use crate::{
    Setup, SetupError, SignInFailure, check_new_passphrase, device_flow::VERIFICATION_URI,
    gist::GistSummary,
};

/// Which step the dialog draws; a change moves focus onto the new step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    /// The status dialog (no step).
    Plain,
    Code,
    Denied,
    Expired,
    Choose,
    /// A new passphrase, typed twice.
    Create,
    /// The passphrase of an existing gist, typed once (also re-entry after a stale key).
    Join,
    /// A new passphrase for the gist this Mac is linked to, typed twice (56.6e-6b).
    Rekey,
    /// The passphrase was changed.
    Rekeyed,
}

pub(super) fn step_kind(setup: &Setup) -> StepKind {
    match setup {
        Setup::None => StepKind::Plain,
        Setup::Rekey { .. } => StepKind::Rekey,
        Setup::Rekeyed => StepKind::Rekeyed,
        Setup::Create { .. } => StepKind::Create,
        Setup::Join { .. } => StepKind::Join,
        Setup::Code { .. } => StepKind::Code,
        Setup::SignInFailed(SignInFailure::Denied) => StepKind::Denied,
        Setup::SignInFailed(SignInFailure::Expired) => StepKind::Expired,
        Setup::Choose { .. } => StepKind::Choose,
    }
}

/// What the code step says about the code, fixed when the code first showed: the minutes do not
/// tick, so there is no timer to run or to announce.
#[derive(Clone, Copy)]
pub(super) struct CodeShown {
    expires_at: Instant,
    pub(super) minutes: u64,
    copied: bool,
}

/// Whole minutes left, rounded up, never below one.
pub(super) fn minutes_left(remaining: Duration) -> u64 {
    remaining.as_secs().div_ceil(60).max(1)
}

fn code_message(minutes: u64) -> String {
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    format!("Enter this code at github.com/login/device within {minutes} {unit}.")
}

/// The code as a screen reader should say it: "WDJB-MJHT" is "W D J B dash M J H T".
pub(super) fn spoken_code(code: &str) -> String {
    code.chars()
        .map(|c| {
            if c == '-' {
                "dash".to_owned()
            } else {
                c.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The code step's title, the line under the code box and the primary button.
pub(super) const CODE_TITLE: &str = "Sign in to GitHub";
pub(super) const CODE_WAITING: &str = "Waiting for you to approve on GitHub\u{2026}";
pub(super) const OPEN_GITHUB: &str = "Copy code and open GitHub";

/// The box the user code sits in: the field fill and a hairline border, so it stands out from the
/// dialog's own surface.
pub(super) fn code_box(cx: &App) -> gpui::Div {
    h_flex()
        .justify_center()
        .py(px(12.))
        .rounded(tokens::R_CARD)
        .bg(tokens::bg_field(cx))
        .border_1()
        .border_color(cx.theme().colors().border_variant)
}

/// What a screen reader says after `Copy code and open GitHub`: the code, the time, what the button does.
pub(super) fn open_hint(code: &str, minutes: u64) -> String {
    format!(
        "Your code is {}. {} Opens github.com and copies the code.",
        spoken_code(code),
        code_message(minutes)
    )
}

/// What a failed sign-in says; the first sentence is also the focused button's description.
pub(super) fn failed_message(failure: SignInFailure) -> &'static str {
    match failure {
        SignInFailure::Denied => {
            "Sign-in was cancelled on GitHub. Close this, then choose Sign in with GitHub to start again."
        }
        SignInFailure::Expired => {
            "The code expired before sign-in finished. Choose Try again for a new code."
        }
    }
}

const DENIED_HINT: &str = "Sign-in was cancelled on GitHub.";
const EXPIRED_HINT: &str = "The code expired. Asks GitHub for a new code.";

/// "Gist cafe0001, updated 15 December 2026, 10:00 UTC". GitHub's date is shown as it came when it
/// does not parse, and left out when empty.
pub(super) fn gist_label(gist: &GistSummary) -> String {
    let short: String = gist.id.chars().take(8).collect();
    if gist.updated_at.is_empty() {
        return format!("Gist {short}");
    }
    let when = DateTime::parse_from_rfc3339(&gist.updated_at).map_or_else(
        |_| gist.updated_at.clone(),
        |at| {
            at.with_timezone(&Utc)
                .format("%-d %B %Y, %H:%M UTC")
                .to_string()
        },
    );
    format!("Gist {short}, updated {when}")
}

const MISMATCH: &str = "The passphrases do not match";
pub(super) const CREATE_BODY: &str = "Your settings are encrypted with it before they leave this Mac. GitHub \
    cannot read them. You will type it once on each machine. If you forget it, the synced copy \
    cannot be recovered. It needs at least 12 characters.";
pub(super) const MIN_HINT: &str = "At least 12 characters";
const CHECKING: &str = "Checking the passphrase…";
pub(super) const JOIN_BODY: &str = "Your synced settings are encrypted. Enter the passphrase you chose \
    when you set up sync. We keep it in this Mac's Keychain.";
const SHOWN_NOTE: &str = "Passphrases are now visible";
const HIDDEN_NOTE: &str = "Passphrases are now hidden";
/// While the passphrase is checked: before the first write Cancel stops it, after it setup ends by
/// itself (the flag flips on the main thread without a `notify`, so the text covers both).
const CANCEL_WAITING_HINT: &str = "Closes this dialog; if sync is already being saved, setting up sync finishes in the background";

/// What Cancel says about itself.
pub(super) fn cancel_hint(waiting: bool) -> &'static str {
    if waiting {
        CANCEL_WAITING_HINT
    } else {
        "Closes this dialog without setting up sync"
    }
}
const WAIT_HINT: &str = "Checking the passphrase; available when it ends";

/// What the Create step's fields add up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    /// Nothing typed yet.
    Empty,
    TooShort,
    /// The first field is long enough; the second is empty.
    Unconfirmed,
    Mismatch,
    Ok,
}

impl Entry {
    /// The text shown under the fields; nothing for an untouched field.
    pub(super) fn message(self) -> Option<&'static str> {
        match self {
            Self::TooShort => Some(SetupError::TooShort.text()),
            Self::Mismatch => Some(MISMATCH),
            Self::Empty | Self::Unconfirmed | Self::Ok => None,
        }
    }

    /// What the disabled or enabled primary button says about itself.
    fn hint(self, create: bool) -> &'static str {
        match (self, create) {
            (Self::Empty, true) => "Type a passphrase of at least 12 characters",
            (Self::Empty, false) => "Type your passphrase",
            (Self::TooShort, _) => SetupError::TooShort.text(),
            (Self::Unconfirmed, _) => "Type the passphrase again to confirm it",
            (Self::Mismatch, _) => MISMATCH,
            (Self::Ok, true) => "Encrypts your settings with this passphrase and syncs them",
            (Self::Ok, false) => "Unlocks your synced settings with this passphrase",
        }
    }
}

/// The Create step's rule: both fields agree and the passphrase passes `check_new_passphrase`
/// (which counts characters, not bytes). A passphrase is judged as typed: two spellings of one
/// visible text (composed and decomposed) are a mismatch here.
pub(super) fn create_entry(first: &str, second: &str) -> Entry {
    if first.is_empty() {
        Entry::Empty
    } else if check_new_passphrase(first).is_err() {
        Entry::TooShort
    } else if second.is_empty() {
        Entry::Unconfirmed
    } else if first != second {
        Entry::Mismatch
    } else {
        Entry::Ok
    }
}

/// The Join step's rule: anything typed. Whether it is the right one only the gist says.
pub(super) fn join_entry(first: &str) -> Entry {
    if first.is_empty() {
        Entry::Empty
    } else {
        Entry::Ok
    }
}

/// The error a passphrase step carries from the session.
fn step_error(setup: &Setup) -> Option<SetupError> {
    match setup {
        Setup::Create { error, .. } | Setup::Join { error, .. } | Setup::Rekey { error, .. } => {
            *error
        }
        _ => None,
    }
}

/// The passphrase fields of the Create and Join steps.
pub(super) struct PassFields {
    /// A Create step has two fields, a Join step one.
    create: bool,
    first: Entity<TextField>,
    second: Option<Entity<TextField>>,
    /// The editors' focus handles, in Tab order.
    pub(super) focus: Vec<FocusHandle>,
    /// The first field has lost focus once since these fields were made: its "too short" shows.
    first_left: bool,
    /// Redraw when the text changes (the match and length checks follow it).
    _edits: Vec<Subscription>,
}

impl PassFields {
    fn new(create: bool, window: &mut Window, cx: &mut Context<SettingsSyncModal>) -> Self {
        let this = cx.entity().downgrade();
        let mut edits = Vec::new();
        let mut make = |index: isize, label: &'static str, window: &mut Window| {
            let field = cx.new(|cx| TextField::new(window, cx, "").label(label).tab_index(index));
            field.update(cx, |field, cx| field.set_masked(true, window, cx));
            let editor = field.read(cx).editor().clone();
            let this = this.clone();
            edits.push(editor.subscribe(
                Box::new(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.sync_descriptions(cx);
                        cx.notify();
                    })
                    .ok();
                }),
                window,
                cx,
            ));
            field
        };
        let first = make(
            1,
            if create {
                "New passphrase"
            } else {
                "Passphrase"
            },
            window,
        );
        let second = create.then(|| make(2, "Confirm passphrase", window));
        let focus: Vec<FocusHandle> = std::iter::once(&first)
            .chain(second.as_ref())
            .map(|field| field.focus_handle(cx))
            .collect();
        // Moving on from the first field (Tab, a click, Show) is when "too short" may show.
        edits.push(cx.on_focus_out(&focus[0], window, |this, _, _, cx| {
            if let Some(pass) = this.pass.as_mut() {
                pass.first_left = true;
            }
            this.sync_descriptions(cx);
            cx.notify();
        }));
        Self {
            create,
            first,
            second,
            focus,
            first_left: false,
            _edits: edits,
        }
    }

    /// The entry as the UI says it: a too-short first field stays quiet (no message, no error
    /// description) until the second field has text or the first field was left.
    fn spoken_entry(&self, cx: &App) -> Entry {
        let entry = self.entry(cx);
        let second_typed = self
            .second
            .as_ref()
            .is_some_and(|second| !second.read(cx).text(cx).is_empty());
        if entry == Entry::TooShort && !(self.first_left || second_typed) {
            Entry::Empty
        } else {
            entry
        }
    }

    /// The fields as typed, in `Zeroizing` at once.
    pub(super) fn texts(&self, cx: &App) -> (Zeroizing<String>, Zeroizing<String>) {
        let read = |field: &Entity<TextField>| Zeroizing::new(field.read(cx).text(cx));
        (
            read(&self.first),
            self.second.as_ref().map(read).unwrap_or_default(),
        )
    }

    pub(super) fn entry(&self, cx: &App) -> Entry {
        let (first, second) = self.texts(cx);
        if self.create {
            create_entry(&first, &second)
        } else {
            join_entry(&first)
        }
    }

    fn set_masked(&self, masked: bool, window: &mut Window, cx: &mut App) {
        for field in std::iter::once(&self.first).chain(self.second.as_ref()) {
            field.update(cx, |field, cx| field.set_masked(masked, window, cx));
        }
    }

    /// Whether each field is masked.
    #[cfg(test)]
    pub(super) fn masked(&self, cx: &App) -> Vec<bool> {
        std::iter::once(&self.first)
            .chain(self.second.as_ref())
            .map(|field| field.read(cx).is_masked())
            .collect()
    }

    /// What each field tells a screen reader after its label.
    #[cfg(test)]
    pub(super) fn descriptions(&self, cx: &App) -> Vec<Option<String>> {
        std::iter::once(&self.first)
            .chain(self.second.as_ref())
            .map(|field| field.read(cx).description().map(|text| text.to_string()))
            .collect()
    }

    fn describe(&self, first: Option<SharedString>, second: Option<&'static str>, cx: &mut App) {
        self.first
            .update(cx, |field, cx| field.set_aria_description(first, cx));
        if let Some(field) = &self.second {
            field.update(cx, |field, cx| {
                field.set_aria_description(second.map(Into::into), cx)
            });
        }
    }
}

impl SettingsSyncModal {
    /// Puts text in the second field without moving focus (what typing there would also do).
    #[cfg(test)]
    pub(super) fn set_second_text(&self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(second) = self.pass.as_ref().and_then(|pass| pass.second.as_ref()) {
            second.update(cx, |field, cx| field.set_text(text, window, cx));
        }
    }

    /// Replaces the passphrase fields with fresh ones for the step on show (none for any other
    /// step), masked again. A fresh editor has no text and no undo history, so nothing typed before
    /// can come back with Cmd-Z.
    pub(super) fn reset_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show = false;
        self.show_note = None;
        self.pass = match self.step {
            StepKind::Create | StepKind::Rekey => Some(PassFields::new(true, window, cx)),
            StepKind::Join => Some(PassFields::new(false, window, cx)),
            _ => None,
        };
        self.sync_descriptions(cx);
    }

    /// The session is deriving and sending a passphrase (`create` or `join`, from any window): the
    /// step shows `Create` or `Join` and the task slot holds that task.
    pub(super) fn waiting_on_session(&self, cx: &App) -> bool {
        let sync = self.sync.read(cx);
        sync.setup_running()
            && matches!(
                sync.setup(),
                Setup::Create { .. } | Setup::Join { .. } | Setup::Rekey { .. }
            )
    }

    /// What each field tells a screen reader after its label: the error on the field it belongs to
    /// (too short and a session error on the first, a mismatch on the second), the wait while the
    /// session checks, the length rule otherwise. Set when the text or the session changes, not
    /// when drawing.
    pub(super) fn sync_descriptions(&self, cx: &mut Context<Self>) {
        let Some(pass) = &self.pass else {
            return;
        };
        let waiting = self.waiting_on_session(cx);
        let session_error = step_error(self.sync.read(cx).setup()).map(SetupError::text);
        let rekey = matches!(self.sync.read(cx).setup(), Setup::Rekey { .. });
        // The last passphrase change may be in effect: the Join field says which one to try.
        let unclear = !pass.create && self.sync.read(cx).rekey_unclear();
        let (first, second): (Option<SharedString>, _) = if waiting {
            let hint = if rekey { REKEY_WAIT_HINT } else { WAIT_HINT };
            (Some(hint.into()), None)
        } else {
            match pass.spoken_entry(cx) {
                Entry::TooShort => (Some(SetupError::TooShort.text().into()), None),
                Entry::Mismatch => (
                    Some(session_error.unwrap_or(MIN_HINT).into()),
                    Some(MISMATCH),
                ),
                _ if unclear => (
                    Some(match session_error {
                        Some(error) => format!("{error}. {UNCLEAR}").into(),
                        None => UNCLEAR.into(),
                    }),
                    None,
                ),
                _ => (
                    session_error
                        .or(pass.create.then_some(MIN_HINT))
                        .map(Into::into),
                    None,
                ),
            }
        };
        pass.describe(first, second, cx);
    }

    pub(super) fn set_show(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show = show;
        self.show_note = Some(if show { SHOWN_NOTE } else { HIDDEN_NOTE });
        if let Some(pass) = &self.pass {
            pass.set_masked(!show, window, cx);
        }
        cx.notify();
    }

    /// Enter in a field and the primary button. Hands the text to `create` or `join`; when the
    /// session took it (`setup_running`), the fields are replaced at once with empty ones. Does
    /// nothing while one is running or the entry is not valid. A call the session refused (another
    /// operation runs) leaves the typed text where it is, so nothing is lost and nothing locks.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting_on_session(cx) {
            return;
        }
        // A change the session cannot take now (a sync runs): the primary says so, Enter waits.
        if matches!(self.sync.read(cx).setup(), Setup::Rekey { .. })
            && self.rekey_blocked(cx).is_some()
        {
            return;
        }
        let create = match self.sync.read(cx).setup() {
            Setup::Create { .. } | Setup::Rekey { .. } => true,
            Setup::Join { .. } => false,
            _ => return,
        };
        let rekey = matches!(self.sync.read(cx).setup(), Setup::Rekey { .. });
        let Some(pass) = self.pass.as_ref().filter(|pass| pass.create == create) else {
            return;
        };
        if pass.entry(cx) != Entry::Ok {
            return;
        }
        let (passphrase, _) = pass.texts(cx);
        self.sync.update(cx, |sync, cx| {
            if rekey {
                sync.change_passphrase(passphrase, cx)
            } else if create {
                sync.create(passphrase, cx)
            } else {
                sync.join(passphrase, cx)
            }
        });
        if !self.sync.read(cx).setup_running() {
            // Refused (the session is busy, or it checked the length itself): the fields keep
            // what was typed.
            return;
        }
        self.reset_fields(window, cx);
        // When the session answers, focus is set again (see `follow`).
        self.submitted = Some(self.sync.read(cx).setup().clone());
        self.focus_first_field(window, cx);
        cx.notify();
    }

    /// Focus on the first passphrase field, where the user types.
    pub(super) fn focus_first_field(&self, window: &mut Window, cx: &mut App) {
        if let Some(handle) = self.pass.as_ref().and_then(|pass| pass.focus.first()) {
            handle.focus(window, cx);
        }
    }

    /// The Create, Join and Rekey steps, in the dialog frame: a lock tile with the step's title and
    /// "@login", the body, the field or fields, `Show`, the error (an alert), `Cancel` and the
    /// primary button. The primary is disabled until the entry is valid and while the session
    /// works on the last one.
    pub(super) fn passphrase_step(
        &mut self,
        setup: &Setup,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (login, create) = match setup {
            Setup::Create { login, .. } | Setup::Rekey { login, .. } => (login, true),
            Setup::Join { login, .. } => (login, false),
            _ => return wrap(div(), cx),
        };
        let rekey = matches!(setup, Setup::Rekey { .. });
        let Some(pass) = self.pass.as_ref().filter(|pass| pass.create == create) else {
            // The fields come with the step change, which the next notification delivers.
            return wrap(div(), cx);
        };
        let waiting = self.waiting_on_session(cx);
        let entry = pass.spoken_entry(cx);
        // The line under the fields: the wait while the session checks, else the error. (The same
        // texts are the fields' descriptions; see `sync_descriptions`.)
        let blocked = if rekey { self.rekey_blocked(cx) } else { None };
        let line = if waiting {
            let text = if rekey { REKEY_WORKING } else { CHECKING };
            Some((Tone::Info, text, "zenith-settings-sync-pass-checking"))
        } else if let Some(hint) = blocked {
            Some((Tone::Info, hint, "zenith-settings-sync-rekey-blocked"))
        } else {
            entry
                .message()
                .or(step_error(setup).map(SetupError::text))
                .map(|text| (Tone::Error, text, "zenith-settings-sync-pass-error"))
                .or(self
                    .show_note
                    .map(|note| (Tone::Info, note, "zenith-settings-sync-pass-note")))
        };
        // The last passphrase change may be in effect: this is where the user types which one.
        let unclear = !create && self.sync.read(cx).rekey_unclear();
        let show = self.show;
        let colors = cx.theme().colors();
        let boxed = |id: &'static str, field: &Entity<TextField>| {
            div().debug_selector(|| id.into()).child(field.clone())
        };
        // Copy, cut and the kill ring read the real buffer, masked or not: they stop here, before
        // the editor sees them. Paste is left alone.
        let fields = v_flex()
            .gap(px(8.))
            .capture_action(|_: &actions::Copy, _, cx| cx.stop_propagation())
            .capture_action(|_: &actions::Cut, _, cx| cx.stop_propagation())
            .capture_action(|_: &actions::CopyAndTrim, _, cx| cx.stop_propagation())
            .capture_action(|_: &actions::KillRingCut, _, cx| cx.stop_propagation())
            .capture_action(|_: &actions::CutToEndOfLine, _, cx| cx.stop_propagation())
            .capture_action(|_: &actions::CopyHighlightJson, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|this, _: &menu::Confirm, window, cx| this.submit(window, cx)))
            .child(boxed("zenith-settings-sync-pass-first", &pass.first))
            .children(
                pass.second
                    .as_ref()
                    .map(|second| boxed("zenith-settings-sync-pass-second", second)),
            );
        let show_index = if create { 3 } else { 2 };
        let toggle = div()
            .debug_selector(|| "zenith-settings-sync-pass-show".into())
            .child(
                ZCheckbox::new(
                    "zenith-settings-sync-pass-show",
                    if show {
                        ToggleState::Selected
                    } else {
                        ToggleState::Unselected
                    },
                )
                .label(if create {
                    "Show passphrases"
                } else {
                    "Show passphrase"
                })
                .tab_index(show_index)
                .on_click(cx.listener(|this, state: &ToggleState, window, cx| {
                    this.set_show(*state == ToggleState::Selected, window, cx)
                })),
            );
        let enabled = entry == Entry::Ok && !waiting && blocked.is_none();
        let hint = if waiting {
            if rekey { REKEY_WAIT_HINT } else { WAIT_HINT }
        } else if let Some(blocked) = blocked {
            blocked
        } else if rekey && entry == Entry::Ok {
            REKEY_OK_HINT
        } else {
            entry.hint(create)
        };
        let (title, body, primary) = if rekey {
            (
                REKEY_TITLE,
                format!("{REKEY_BODY}\n\n{CAVEAT}"),
                REKEY_PRIMARY,
            )
        } else if create {
            (
                "Choose a sync passphrase",
                CREATE_BODY.to_owned(),
                "Encrypt and sync",
            )
        } else {
            (
                "Enter your sync passphrase",
                JOIN_BODY.to_owned(),
                "Unlock and sync",
            )
        };
        let this = cx.entity().downgrade();
        let account = div()
            .debug_selector(|| "zenith-settings-sync-pass-account".into())
            .id("zenith-settings-sync-pass-account")
            .role(Role::Label)
            .aria_label(format!("Signed in to GitHub as @{login}"))
            .text_size(tokens::FS_SMALL)
            .text_color(tokens::readable_on(colors.text_muted, colors.background))
            .child(format!("@{login}"));
        let heading = div()
            .debug_selector(|| "zenith-settings-sync-pass-title".into())
            .id("zenith-settings-sync-pass-title")
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(title)
            .text_size(tokens::FS_HEAD)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child(title);
        let header = h_flex()
            .items_center()
            .gap(px(12.))
            .child(section::tile(
                IconName::Lock,
                44.,
                24.,
                "zenith-settings-sync-pass",
                window,
                cx,
            ))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap(px(2.))
                    .child(heading)
                    .child(account),
            );
        // Plain text, not a node of its own: the dialog's description says it.
        let intro = div()
            .debug_selector(|| "zenith-settings-sync-pass-body".into())
            .text_size(tokens::FS_BASE)
            .text_color(tokens::readable_on(colors.text_muted, colors.background))
            .child(body.clone());
        let dialog = DialogFrame::new(
            "zenith-settings-sync-pass-step",
            "Settings Sync",
            &self.focus_handle,
        )
        .narrow()
        .aria_description(body)
        .on_close(move |_, cx| {
            this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
        })
        .child(header)
        .child(intro)
        .child(fields)
        .child(toggle)
        .when_some(line, |d, (tone, text, id)| {
            d.child(
                div()
                    .debug_selector(|| id.into())
                    .child(InlineMessage::new(tone, text)),
            )
        })
        .when(unclear, |d| {
            d.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-rekey-unclear".into())
                    .child(InlineMessage::new(Tone::Warn, UNCLEAR)),
            )
        })
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-cancel".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-cancel", "Cancel")
                        .medium()
                        .aria_description(if rekey {
                            rekey_cancel_hint(waiting)
                        } else {
                            cancel_hint(waiting)
                        })
                        .tab_index(show_index + 1)
                        .track_focus(&self.cancel_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-submit".into())
                .child(
                    ZButton::primary("zenith-settings-sync-submit", primary)
                        .medium()
                        .disabled(!enabled)
                        .aria_description(hint)
                        .tab_index(show_index + 2)
                        .track_focus(&self.submit_focus)
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                ),
        );
        wrap(dialog, cx)
    }

    /// Where focus lands when a step opens: the button that answers it, or the selected radio.
    pub(super) fn step_landing(&self, step: StepKind) -> Option<&FocusHandle> {
        match step {
            StepKind::Plain => None,
            StepKind::Create | StepKind::Join | StepKind::Rekey => {
                self.pass.as_ref().and_then(|pass| pass.focus.first())
            }
            StepKind::Rekeyed => Some(&self.close_focus),
            StepKind::Code => Some(&self.open_github_focus),
            StepKind::Denied => Some(&self.close_focus),
            StepKind::Expired => Some(&self.try_again_focus),
            StepKind::Choose => Some(
                self.radio_focus
                    .get(self.choice)
                    .unwrap_or(&self.continue_focus),
            ),
        }
    }

    /// One focus handle per radio of the gist choice.
    pub(super) fn ensure_radios(&mut self, count: usize, cx: &mut Context<Self>) {
        while self.radio_focus.len() < count {
            self.radio_focus.push(cx.focus_handle());
        }
    }

    fn copy_code(&mut self, code: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(code.to_owned()));
        self.copied_code = Some(code.to_owned());
        if let Some(shown) = &mut self.code {
            shown.copied = true;
        }
        cx.notify();
    }

    /// The code step ended: a code still on the clipboard goes; anything else copied since stays.
    pub(super) fn clear_copied_code(&mut self, cx: &mut Context<Self>) {
        let Some(code) = self.copied_code.take() else {
            return;
        };
        let on_clipboard = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text == code);
        if on_clipboard {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    }

    /// The code step, in the dialog frame like the passphrase steps: a GitHub tile with the title,
    /// what to do, the user code in a box, a waiting line, and `Cancel`, `Copy` and `Copy code and
    /// open GitHub` (opens the page and copies the code). The close button and Esc end the sign-in
    /// as `Cancel` does.
    pub(super) fn code_step(
        &mut self,
        user_code: String,
        expires_at: Instant,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = match self.code {
            Some(shown) if shown.expires_at == expires_at => shown,
            _ => {
                let remaining =
                    expires_at.saturating_duration_since(cx.background_executor().now());
                let shown = CodeShown {
                    expires_at,
                    minutes: minutes_left(remaining),
                    copied: false,
                };
                self.code = Some(shown);
                shown
            }
        };
        let colors = cx.theme().colors();
        let muted = tokens::readable_on(colors.text_muted, colors.background);
        let body = code_message(shown.minutes);
        let code = div()
            .debug_selector(|| "zenith-settings-sync-code".into())
            .child(
                code_box(cx).child(
                    div()
                        .id("zenith-settings-sync-code")
                        .role(Role::Label)
                        .aria_label(format!("Your code is {}", spoken_code(&user_code)))
                        .font_buffer(cx)
                        .text_size(tokens::FS_DISPLAY)
                        .text_color(colors.text)
                        .child(user_code.clone()),
                ),
            );
        // Not a live region: the dialog's description already says what to do, and a status node
        // would be read out on top of it. A screen reader reaches this line like any paragraph.
        let waiting = h_flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .debug_selector(|| "zenith-settings-sync-code-spinner".into())
                    .child(
                        Icon::new(IconName::ArrowCircle)
                            .size(IconSize::Small)
                            .color(Color::Muted)
                            .with_rotate_animation(2),
                    ),
            )
            .child(paragraph_sized(
                "zenith-settings-sync-code-waiting",
                CODE_WAITING,
                tokens::FS_SMALL,
                muted,
            ));
        let heading = div()
            .debug_selector(|| "zenith-settings-sync-code-title".into())
            .id("zenith-settings-sync-code-title")
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(CODE_TITLE)
            .text_size(tokens::FS_HEAD)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child(CODE_TITLE);
        let header = h_flex()
            .items_center()
            .gap(px(12.))
            .child(section::tile(
                IconName::Github,
                44.,
                24.,
                "zenith-settings-sync-code",
                window,
                cx,
            ))
            .child(v_flex().min_w_0().flex_1().child(heading));
        // Plain text, not a node of its own: the dialog's description says it.
        let intro = div()
            .debug_selector(|| "zenith-settings-sync-code-body".into())
            .text_size(tokens::FS_BASE)
            .text_color(muted)
            .child(body.clone());
        let open_hint = open_hint(&user_code, shown.minutes);
        let (copy_code, open_code) = (user_code.clone(), user_code);
        let this = cx.entity().downgrade();
        let dialog = DialogFrame::new(
            "zenith-settings-sync-code-step",
            "Settings Sync",
            &self.focus_handle,
        )
        .narrow()
        // One read, no live region: what to do, then that Zenith is waiting.
        .aria_description(format!("{body} {CODE_WAITING}"))
        .on_close(move |_, cx| {
            this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
        })
        .child(header)
        .child(intro)
        .child(code)
        .child(waiting)
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-cancel".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-cancel", "Cancel")
                        .medium()
                        .tab_index(1)
                        .track_focus(&self.cancel_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-copy".into())
                .child(
                    ZButton::secondary(
                        "zenith-settings-sync-copy",
                        if shown.copied { "Copied" } else { "Copy" },
                    )
                    .medium()
                    .aria_description(if shown.copied {
                        "Code copied to the clipboard"
                    } else {
                        "Copies the code"
                    })
                    .tab_index(2)
                    .track_focus(&self.copy_focus)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_code(&copy_code, cx))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-open-github".into())
                .child(
                    ZButton::primary("zenith-settings-sync-open-github", OPEN_GITHUB)
                        .medium()
                        .aria_description(open_hint)
                        .tab_index(3)
                        .track_focus(&self.open_github_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.open_url(VERIFICATION_URI);
                            this.copy_code(&open_code, cx);
                        })),
                ),
        );
        wrap(dialog, cx)
    }

    /// A sign-in that ended without a token: a denied code can only be closed, an expired one
    /// can be asked for again.
    pub(super) fn failed_step(&self, failure: SignInFailure, cx: &mut Context<Self>) -> AnyElement {
        let mut dialog = AlertDialog::new(
            "zenith-settings-sync-failed-step",
            Tone::Warn,
            "Sign in to GitHub",
            &self.focus_handle,
        )
        .message(failed_message(failure))
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-close".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-close", "Close")
                        .medium()
                        .aria_description(if failure == SignInFailure::Denied {
                            DENIED_HINT
                        } else {
                            "Closes this dialog"
                        })
                        .tab_index(1)
                        .track_focus(&self.close_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        );
        if failure == SignInFailure::Expired {
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-try-again".into())
                    .child(
                        ZButton::primary("zenith-settings-sync-try-again", "Try again")
                            .medium()
                            .aria_description(EXPIRED_HINT)
                            .tab_index(2)
                            .track_focus(&self.try_again_focus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync.update(cx, |sync, cx| sync.sign_in(cx))
                            })),
                    ),
            );
        }
        wrap(dialog, cx)
    }

    /// Several sync gists on the account: one radio each, the first selected, `Continue` joins
    /// the picked one.
    pub(super) fn choose_step(
        &self,
        login: &str,
        gists: &[GistSummary],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = gists.len();
        let selected = self.choice.min(count.saturating_sub(1));
        let picked = gists.get(selected).map(|gist| gist.id.clone());
        let uses = gists
            .get(selected)
            .map(|gist| format!("Uses {}", gist_label(gist)));
        let this = cx.entity().downgrade();
        let handles: Vec<FocusHandle> = self.radio_focus.iter().take(count).cloned().collect();
        let radios = gists.iter().enumerate().map(|(index, gist)| {
            let this = this.clone();
            let radio = ZRadio::new(
                ("zenith-settings-sync-gist", index),
                gist_label(gist),
                index == selected,
            )
            // The group is one Tab stop, the selected radio; arrows move inside it.
            .tab_index(1)
            .tab_stop(index == selected)
            .on_select(move |_, cx| {
                this.update(cx, |this, cx| {
                    this.choice = index;
                    cx.notify();
                })
                .ok();
            });
            let radio = match handles.get(index) {
                Some(handle) => radio.track_focus(handle),
                None => radio,
            };
            div()
                .debug_selector(move || format!("zenith-settings-sync-gist-{index}"))
                .child(radio)
        });
        let arrow_handles = handles.clone();
        let arrows = cx.entity().downgrade();
        let dialog = AlertDialog::new(
            "zenith-settings-sync-choose-step",
            Tone::Info,
            "Choose a sync gist",
            &self.focus_handle,
        )
        .icon(IconName::Github)
        .message(format!(
            "@{login} has more than one Zenith sync gist. Pick the one this Mac should use."
        ))
        .child(
            v_flex()
                .id("zenith-settings-sync-gists")
                .role(Role::RadioGroup)
                .aria_label("Sync gists")
                .pt(px(8.))
                .gap(px(8.))
                .on_key_down(move |event, window, cx| {
                    let next = match event.keystroke.key.as_str() {
                        _ if count == 0 => return,
                        "down" | "right" => (selected + 1) % count,
                        "up" | "left" => (selected + count - 1) % count,
                        _ => return,
                    };
                    if let Some(handle) = arrow_handles.get(next) {
                        handle.focus(window, cx);
                    }
                    arrows
                        .update(cx, |this, cx| {
                            this.choice = next;
                            cx.notify();
                        })
                        .ok();
                    cx.stop_propagation();
                })
                .children(radios),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-cancel".into())
                .child(
                    ZButton::secondary("zenith-settings-sync-cancel", "Cancel")
                        .medium()
                        .tab_index(2)
                        .track_focus(&self.cancel_focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-continue".into())
                .child(
                    ZButton::primary("zenith-settings-sync-continue", "Continue")
                        .medium()
                        .disabled(picked.is_none())
                        .aria_description(uses.unwrap_or_default())
                        .tab_index(3)
                        .track_focus(&self.continue_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(id) = &picked {
                                this.sync.update(cx, |sync, cx| sync.choose(id, cx));
                            }
                        })),
                ),
        );
        wrap(dialog, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_round_up_and_never_reach_zero() {
        for (secs, minutes) in [(900, 15), (899, 15), (841, 15), (840, 14), (61, 2), (60, 1)] {
            assert_eq!(minutes_left(Duration::from_secs(secs)), minutes, "{secs}");
        }
        assert_eq!(minutes_left(Duration::from_secs(1)), 1);
        assert_eq!(minutes_left(Duration::ZERO), 1);
        assert_eq!(
            code_message(15),
            "Enter this code at github.com/login/device within 15 minutes."
        );
        assert!(code_message(1).ends_with("within 1 minute."));
    }

    #[test]
    fn gist_label_names_the_gist_by_eight_characters() {
        let gist = |id: &str, updated_at: &str| GistSummary {
            id: id.to_owned(),
            updated_at: updated_at.to_owned(),
        };
        assert_eq!(
            gist_label(&gist("aa5a315d61ae9438b18d", "2026-12-15T10:00:00Z")),
            "Gist aa5a315d, updated 15 December 2026, 10:00 UTC"
        );
        // An offset is converted to UTC; a date that does not parse is shown as it came.
        assert_eq!(
            gist_label(&gist("cafe0001", "2026-12-05T10:00:00+02:00")),
            "Gist cafe0001, updated 5 December 2026, 08:00 UTC"
        );
        assert_eq!(
            gist_label(&gist("cafe0001", "last Tuesday")),
            "Gist cafe0001, updated last Tuesday"
        );
        assert_eq!(gist_label(&gist("cafe", "")), "Gist cafe");
    }

    #[test]
    fn the_code_is_spoken_letter_by_letter() {
        assert_eq!(spoken_code("WDJB-MJHT"), "W D J B dash M J H T");
        assert_eq!(spoken_code(""), "");
    }

    #[test]
    fn the_focused_buttons_carry_their_step_text() {
        assert_eq!(
            open_hint("WDJB-MJHT", 15),
            "Your code is W D J B dash M J H T. Enter this code at github.com/login/device \
             within 15 minutes. Opens github.com and copies the code."
        );
        assert_eq!(DENIED_HINT, "Sign-in was cancelled on GitHub.");
        assert_eq!(
            EXPIRED_HINT,
            "The code expired. Asks GitHub for a new code."
        );
    }

    #[test]
    fn a_failed_sign_in_says_what_to_do_next() {
        assert_eq!(
            failed_message(SignInFailure::Denied),
            "Sign-in was cancelled on GitHub. Close this, then choose Sign in with GitHub to start again."
        );
        assert_eq!(
            failed_message(SignInFailure::Expired),
            "The code expired before sign-in finished. Choose Try again for a new code."
        );
    }
}
