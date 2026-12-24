//! The Settings Sync dialog (plan UI-56 56.6a): one modal that shows the session's status and the
//! buttons that fit it. It draws what `SettingsSync` says and calls its methods; nothing here
//! decides what sync does.
//!
//! What it holds: turn sync on (off), sign in with GitHub (signed out), sign out (signed in), the
//! status row (the screen reader's way to the status; it takes focus when the status needs the
//! user), and `Sync now`, `Try again` and `Set up again`. The sign-in code, the failed sign-in and
//! the gist choice (56.6b) and the passphrase steps (56.6c) are in `steps`. After a sign-in
//! the dialog calls `finish_setup` itself, once for each time the status turns into
//! `FinishSetup` or `Passphrase` while it is open. Esc, the close button and a click outside all
//! end in `on_before_dismiss`, which closes the open setup step and always lets the dialog close
//! (a passphrase check before its first write is dropped, one that writes finishes by itself; see
//! `steps`).
use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    Rems, Role, SharedString, Subscription, Window,
};
use settings::{SettingsStore, update_settings_file};
use ui::{CommonAnimationExt as _, prelude::*};
use workspace::{
    DismissDecision, ModalView, Workspace,
    notifications::{
        NotificationId, dismiss_app_notification, show_app_notification,
        simple_message_notification::MessageNotification,
    },
};
use zenith_ui::{DialogFrame, FocusRingExt as _, StatusDot, Tone, ZBanner, ZButton, tokens};

use crate::{
    Failure, GlobalSettingsSync, NeedsYou, SettingsSync, Setup, Status, keychain::SIGNED_OUT_TEXT,
    status_item::look,
};
use conflicts::ConflictQueue;
use exec_step::ExecView;
use rekey_step::{REKEY_CONTINUES, REKEY_FINISHING_HINT, UNCLEAR, can_change_passphrase};
use rollback::RollbackModel;
use steps::{CodeShown, PassFields, StepKind, step_kind};
use sync_kinds::Kind;

mod card;
mod conflicts;
mod exec;
mod exec_full;
mod exec_step;
mod rekey_step;
mod rollback;
mod rollback_step;
mod section;
mod steps;
mod sync_kinds;
#[cfg(test)]
mod tests;

const SIGN_IN_HINT: &str = "Sync is on; this Mac is not signed in yet. Opens github.com. Zenith \
    only touches the one gist it creates.";
const OFF_HINT: &str = "Turn on to sync your settings. If this Mac was signed in before, sync starts \
    with that account.";
const SYNCING_HINT: &str = "A sync is running; available when it ends";
const NEVER_SYNCED: &str = "Not synced: API keys, tokens and passwords Zenith recognises; MCP and \
    agent server env and headers; language server, debugger, Node and PHP binary paths; open \
    windows, recent projects and the trusted-folder list.";
/// What the signed-in view draws for the never-synced line, clamped to two lines; the `Details`
/// toggle opens `NEVER_SYNCED`, the screen reader always has it.
const NEVER_SHORT: &str = "Never synced: API keys, tokens, server env and binary paths.";
const TURN_ON: &str = "Turn on";
const SET_UP_AGAIN_HINT: &str = "Forgets this Mac's link; you will enter your passphrase again";

/// Shows the dialog in this workspace unless it is already open.
pub(crate) fn open(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(sync) = cx.try_global::<GlobalSettingsSync>().map(|g| g.0.clone()) else {
        return;
    };
    // `toggle_modal` of the type that is open would hide it.
    if workspace.active_modal::<SettingsSyncModal>(cx).is_some() {
        return;
    }
    workspace.toggle_modal(window, cx, move |window, cx| {
        SettingsSyncModal::new(sync, window, cx)
    });
}

/// The `ChangePassphrase` action (the palette): opens the Change passphrase form, with the dialog
/// around it. The session decides whether the form may open (signed in, sync on, ready or
/// synced, nothing else running); when it may not nothing happens, no dialog opens and nothing
/// is sent. The step is opened first so a dialog made now already starts on the form; a dialog
/// that is open follows the session and moves focus to it. Only a step this call opened counts:
/// a form that is already open (maybe in another window, maybe changing the passphrase right
/// now) is left to its own dialog and this call opens none.
pub(crate) fn open_change_passphrase(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(sync) = cx.try_global::<GlobalSettingsSync>().map(|g| g.0.clone()) else {
        return;
    };
    let shown = sync.update(cx, |sync, cx| {
        let was_none = matches!(sync.setup(), Setup::None);
        sync.open_rekey(cx);
        was_none && matches!(sync.setup(), Setup::Rekey { .. })
    });
    if shown {
        open(workspace, window, cx);
    }
}

/// Which buttons a status gets.
#[derive(Debug, Default, PartialEq, Eq)]
struct Buttons {
    turn_on: bool,
    sign_in: bool,
    sign_out: bool,
    set_up_again: bool,
    try_again: bool,
    sync_now: bool,
}

fn buttons(status: &Status, signed_in: bool) -> Buttons {
    let mut buttons = Buttons {
        sign_out: signed_in,
        ..Buttons::default()
    };
    match status {
        Status::Off => buttons.turn_on = true,
        Status::Ready | Status::Synced(_) | Status::Syncing => buttons.sync_now = true,
        Status::RateLimited(_) => buttons.try_again = true,
        Status::Failed(failure) => {
            buttons.try_again = true;
            buttons.set_up_again = *failure == Failure::StateUnreadable;
        }
        Status::NeedsYou(need) => match need {
            NeedsYou::SignIn | NeedsYou::SignInAgain => buttons.sign_in = true,
            NeedsYou::OtherAccount => {
                buttons.sign_in = true;
                buttons.set_up_again = true;
            }
            NeedsYou::StateDamaged | NeedsYou::GistGone | NeedsYou::Passphrase => {
                buttons.set_up_again = true
            }
            NeedsYou::KeychainNoAnswer | NeedsYou::UpdateZenith | NeedsYou::TooManyFiles => {
                buttons.try_again = true
            }
            // FinishSetup is started by `finish_when_waiting`; the others come with 56.6c-e.
            NeedsYou::FinishSetup
            | NeedsYou::Conflict
            | NeedsYou::ConfirmExec
            | NeedsYou::Rollback => {}
        },
    }
    buttons
}

/// The status row's role and spoken text: an alert for a failure, a status for everything else.
/// `None` while sync is off.
fn status_row(status: &Status) -> Option<(Role, String)> {
    let role = if matches!(status, Status::Failed(_)) {
        Role::Alert
    } else {
        Role::Status
    };
    look(status).map(|look| (role, look.label))
}

/// The status asks something of the user, so the dialog opens on the status row.
fn needs_attention(status: &Status) -> bool {
    matches!(
        status,
        Status::NeedsYou(_) | Status::Failed(_) | Status::RateLimited(_)
    )
}

/// The id of the toast that says a closed setup keeps going.
pub(crate) struct SetupContinues;

/// The setup task ended (any way): the toast that said it goes on has done its job.
pub(crate) fn dismiss_setup_continues(cx: &mut App) {
    dismiss_app_notification(&NotificationId::unique::<SetupContinues>(), cx);
}

/// The id of the toast that says what a sign-out removed (it replaces the notice the dialog drew).
pub(crate) struct SignedOutNote;

/// The toast's title and message: `SIGNED_OUT_TEXT` split after its first sentence.
fn signed_out_toast_parts() -> (&'static str, &'static str) {
    SIGNED_OUT_TEXT
        .split_once(". ")
        .unwrap_or((SIGNED_OUT_TEXT, ""))
}

/// Shows the sign-out toast. The status stop of the signed-out view carries the same text for a
/// screen reader: toasts are not spoken when they arrive.
fn show_signed_out_note(cx: &mut App) {
    let (title, message) = signed_out_toast_parts();
    show_app_notification(NotificationId::unique::<SignedOutNote>(), cx, move |cx| {
        cx.new(|cx| {
            MessageNotification::zenith(
                title,
                Some(message.into()),
                IconName::Info,
                Color::Muted,
                cx,
            )
            .show_suppress_button(false)
        })
    });
}

/// A sign-in starts: the toast of the last sign-out has done its job.
pub(crate) fn dismiss_signed_out_note(cx: &mut App) {
    dismiss_app_notification(&NotificationId::unique::<SignedOutNote>(), cx);
}

const SETUP_CONTINUES: &str = "Setting up sync continues in the background";
pub(crate) use rekey_step::{RekeyNote, dismiss_rekey_notes, dismiss_unclear_note, rekey_note};

/// What the toast says about a closed step that goes on: a setup or a passphrase change.
fn continues_text(rekey: bool) -> &'static str {
    if rekey {
        REKEY_CONTINUES
    } else {
        SETUP_CONTINUES
    }
}

const SETUP_FINISHING_HINT: &str = "Setup is finishing";

pub(crate) struct SettingsSyncModal {
    sync: Entity<SettingsSync>,
    focus_handle: FocusHandle,
    /// Set until the first time the dialog itself takes focus: that moves focus on, to the status
    /// row (or to `Turn on` while sync is off).
    focus_first: bool,
    /// The status and whether an account is signed in, as the buttons last followed them.
    last: (Status, bool),
    /// The sign-out notice this dialog took from the session: it shows as a toast, and the
    /// status stop of the signed-out view describes it for a screen reader.
    notice: Option<&'static str>,
    /// The signed-out view shows no pill (this Mac never synced): the `Sign in with GitHub` button
    /// is the status stop. Kept as `follow` last saw the session, for `landing`.
    no_pill: bool,
    /// The step the dialog last drew; a change moves focus onto the new one.
    step: StepKind,
    /// The code step's fixed text (minutes, "Copied"); cleared when the step ends.
    code: Option<CodeShown>,
    /// The radio picked on the gist choice.
    choice: usize,
    /// One focus handle per radio of the gist choice (the selected one is the Tab stop).
    radio_focus: Vec<FocusHandle>,
    /// The code this dialog put on the clipboard; it is taken off again when the step ends, if
    /// it is still the clipboard's text.
    copied_code: Option<String>,
    /// The status `finish_setup` was last started for; `None` while the status is something else.
    finish_for: Option<Status>,
    /// The passphrase fields of the Create and Join steps; `None` for any other step.
    pass: Option<PassFields>,
    /// `Show` is on: the passphrase fields are not masked.
    show: bool,
    /// What the last `Show` toggle said, shown as a status line until the step changes.
    show_note: Option<&'static str>,
    /// A passphrase was sent from this dialog and the session has not answered yet; the answer
    /// moves focus back into the field. (Whether one is running is the session's to say:
    /// `waiting_on_session`.)
    submitted: Option<Setup>,
    /// The conflict queue (56.6e-3): built when the status is a conflict, dropped with the dialog.
    queue: Option<ConflictQueue>,
    /// The exec confirm (56.6e-4): built when the status asks for one, dropped with the dialog.
    exec: Option<ExecView>,
    /// The step was rebuilt after a change behind the dialog and nothing is left to confirm: the
    /// status view says nothing was applied.
    exec_stale: bool,
    /// The rollback step (56.6e-5b): built when the status is a rollback, dropped with the dialog.
    rollback: Option<RollbackModel>,
    /// Focus inside the kind checkboxes' group (not a Tab stop): the dialog moves it when they go.
    kinds_focus: FocusHandle,
    /// The "Never synced" line shows all of its text (the Details toggle).
    never_open: bool,
    pub(crate) details_focus: FocusHandle,
    pub(crate) status_focus: FocusHandle,
    pub(crate) submit_focus: FocusHandle,
    pub(crate) cancel_focus: FocusHandle,
    pub(crate) copy_focus: FocusHandle,
    pub(crate) open_github_focus: FocusHandle,
    pub(crate) close_focus: FocusHandle,
    pub(crate) continue_focus: FocusHandle,
    pub(crate) turn_on_focus: FocusHandle,
    pub(crate) sign_in_focus: FocusHandle,
    pub(crate) sign_out_focus: FocusHandle,
    pub(crate) set_up_again_focus: FocusHandle,
    pub(crate) try_again_focus: FocusHandle,
    pub(crate) sync_now_focus: FocusHandle,
    pub(crate) change_passphrase_focus: FocusHandle,
    pub(crate) keep_local_focus: FocusHandle,
    pub(crate) use_remote_focus: FocusHandle,
    pub(crate) merge_focus: FocusHandle,
    _observe: Subscription,
    /// The kind checkboxes show settings: they redraw when the settings change (56.6e-5c).
    _settings: Subscription,
    _focus: Subscription,
}

impl SettingsSyncModal {
    fn new(sync: Entity<SettingsSync>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        // The layer that shows this focuses the root; the first time, focus moves on.
        let focus = cx.on_focus(&focus_handle, window, |this, window, cx| {
            if std::mem::take(&mut this.focus_first) {
                let status = this.last.0;
                this.landing(&status).focus(window, cx);
            }
        });
        let observe = cx.observe_in(&sync, window, |this, _, window, cx| {
            this.follow(window, cx);
            cx.notify();
        });
        let settings = cx.observe_global::<SettingsStore>(|_, cx| cx.notify());
        let (status, signed_in, notice, step) = sync.update(cx, |sync, _| {
            (
                *sync.status(),
                sync.login().is_some(),
                sync.take_notice(),
                step_kind(sync.setup()),
            )
        });
        if notice.is_some() {
            show_signed_out_note(cx);
        }
        let mut this = Self {
            sync,
            focus_handle,
            focus_first: needs_attention(&status)
                || status == Status::Off
                || step != StepKind::Plain,
            last: (status, signed_in),
            notice,
            no_pill: false,
            step,
            code: None,
            choice: 0,
            radio_focus: Vec::new(),
            copied_code: None,
            finish_for: None,
            pass: None,
            show: false,
            show_note: None,
            submitted: None,
            queue: None,
            exec: None,
            exec_stale: false,
            rollback: None,
            kinds_focus: cx.focus_handle(),
            never_open: false,
            details_focus: cx.focus_handle(),
            keep_local_focus: cx.focus_handle(),
            use_remote_focus: cx.focus_handle(),
            merge_focus: cx.focus_handle(),
            submit_focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle(),
            copy_focus: cx.focus_handle(),
            open_github_focus: cx.focus_handle(),
            close_focus: cx.focus_handle(),
            continue_focus: cx.focus_handle(),
            status_focus: cx.focus_handle().tab_stop(true).tab_index(1),
            turn_on_focus: cx.focus_handle(),
            sign_in_focus: cx.focus_handle(),
            sign_out_focus: cx.focus_handle(),
            set_up_again_focus: cx.focus_handle(),
            try_again_focus: cx.focus_handle(),
            sync_now_focus: cx.focus_handle(),
            change_passphrase_focus: cx.focus_handle(),
            _observe: observe,
            _settings: settings,
            _focus: focus,
        };
        this.no_pill = this.signed_out_without_pill(&status, cx);
        this.ensure_listed_radios(cx);
        this.reset_fields(window, cx);
        this.finish_when_waiting(&status, cx);
        if matches!(this.sync.read(cx).setup(), Setup::None) {
            this.refresh_queue(&status, cx);
            this.refresh_exec(&status, cx);
            this.refresh_rollback(&status, cx);
        }
        this
    }

    /// Makes a focus handle for each gist the open choice step lists.
    fn ensure_listed_radios(&mut self, cx: &mut Context<Self>) {
        let listed = match self.sync.read(cx).setup() {
            Setup::Choose { gists, .. } => gists.len(),
            _ => 0,
        };
        self.ensure_radios(listed, cx);
    }

    /// Starts `finish_setup` once for each time the status turns into `FinishSetup` or
    /// `Passphrase` while the dialog is open (or when it opens on one). A step the user cancels
    /// closes the dialog, and a notify alone never starts one again. It does not start while a
    /// step is open (another window's): `finish_setup` would close that step.
    fn finish_when_waiting(&mut self, status: &Status, cx: &mut Context<Self>) {
        let waiting = matches!(
            status,
            Status::NeedsYou(NeedsYou::FinishSetup | NeedsYou::Passphrase)
        );
        let wanted = waiting.then_some(*status);
        if wanted.is_some()
            && wanted != self.finish_for
            && matches!(self.sync.read(cx).setup(), Setup::None)
        {
            self.sync.update(cx, |sync, cx| sync.finish_setup(cx));
        }
        self.finish_for = wanted;
    }

    /// Where focus rests when the dialog opens and when the control it was on goes away: the
    /// button that answers the open step, else the status row (its text is what changed), or
    /// `Turn on` while sync is off (no status row).
    fn landing(&self, status: &Status) -> &FocusHandle {
        if let Some(handle) = self.step_landing(self.step) {
            handle
        } else if let Some(view) = self.exec.as_ref() {
            // A run goes: the buttons are off and focus rests on the dialog (Esc still closes it).
            // Else Not now, the default (Back in the full-value view): Apply is never where focus
            // lands.
            if *status == Status::Syncing {
                &self.focus_handle
            } else if view.full.is_some() {
                &view.back_focus
            } else {
                &self.cancel_focus
            }
        } else if let Some(model) = self.rollback.as_ref() {
            // Not now, the default; Keep, Use it anyway and Open gist are never where focus
            // lands. A run goes: the buttons are off, so focus rests on the dialog itself (Esc
            // still closes it).
            if *status == Status::Syncing {
                &self.focus_handle
            } else {
                self.focus_of(model.default_button())
            }
        } else if self.queue.is_some() {
            // A run goes: the buttons are off, so focus rests on the dialog itself (Esc still
            // reaches the queue and closes it).
            if *status == Status::Syncing {
                &self.focus_handle
            } else if self.shrinks() {
                // A file that shrinks the synced copy rests on Not now, never on an upload.
                &self.cancel_focus
            } else {
                &self.keep_local_focus
            }
        } else if *status == Status::Off {
            &self.turn_on_focus
        } else if self.no_pill {
            // No pill to rest on: the button that answers the status.
            &self.sign_in_focus
        } else {
            &self.status_focus
        }
    }

    /// The signed-out pill ("Sync paused") says something only when this Mac synced before: a
    /// sign-out this dialog holds the notice of, a rejected token (`SignInAgain`), an unclear
    /// passphrase change, or a session that knows an earlier link (`had_account`: a sign-out in
    /// this run, or the state file of an earlier one). A first-time user who just turned sync on
    /// is not "paused".
    fn pill_wanted(&self, status: &Status, cx: &App) -> bool {
        *status == Status::NeedsYou(NeedsYou::SignInAgain)
            || self.notice.is_some()
            || self.rekey_unclear_shown(status, cx)
            || self.sync.read(cx).had_account()
    }

    /// The signed-out view is up and has no pill.
    fn signed_out_without_pill(&self, status: &Status, cx: &App) -> bool {
        section::is_signed_out(status, self.account(cx).as_deref()) && !self.pill_wanted(status, cx)
    }

    /// The session changed. Takes the sign-out notice; starts `finish_setup` when the status
    /// turned into a waiting one; when the step changed, moves focus onto the new step (or back to
    /// the status row when it ended); and when the status or the account moved while focus sat on
    /// the dialog itself or on a button that is gone now (or disabled), moves focus to `landing`,
    /// so a screen reader reads the new status instead of a vanished control.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (status, signed_in, notice, step) = self.sync.update(cx, |sync, _| {
            (
                *sync.status(),
                sync.login().is_some(),
                sync.take_notice(),
                step_kind(sync.setup()),
            )
        });
        if notice.is_some() {
            show_signed_out_note(cx);
        }
        self.notice = notice.or(self.notice);
        if self.sync.read(cx).signing_in() {
            // A sign-in started: the sign-out it follows is old news, whether or not it reaches
            // the code.
            self.notice = None;
        }
        self.no_pill = self.signed_out_without_pill(&status, cx);
        self.finish_when_waiting(&status, cx);
        // A new status is a new run's answer: the queue follows it (fresh ids), see `refresh_queue`.
        if self.last.0 != status && matches!(self.sync.read(cx).setup(), Setup::None) {
            let had_queue = self.queue.is_some() || self.exec.is_some() || self.rollback.is_some();
            self.refresh_queue(&status, cx);
            self.refresh_exec(&status, cx);
            self.refresh_rollback(&status, cx);
            // The queue came, went or was rebuilt behind the user's focus (a background run
            // ended, or switched sync off): focus goes where `landing` says, not where it was.
            if had_queue || self.queue.is_some() || self.exec.is_some() || self.rollback.is_some() {
                self.landing(&status).clone().focus(window, cx);
            }
        }
        // The rollback it was built for is not the one the session holds any more.
        if matches!(self.sync.read(cx).setup(), Setup::None) {
            self.rollback_follow(&status, window, cx);
        }
        // The session answered a passphrase: it shows another step now (a wrong passphrase, or the
        // step ended).
        let answered = self.submitted.is_some() && !self.waiting_on_session(cx);
        if answered {
            self.submitted = None;
        }
        if step != self.step {
            self.step = step;
            self.reset_fields(window, cx);
            self.last = (status, signed_in);
            self.choice = 0;
            self.ensure_listed_radios(cx);
            if step != StepKind::Code {
                self.code = None;
                self.clear_copied_code(cx);
            } else {
                // A sign-in is under way: the sign-out it follows is old news.
                self.notice = None;
            }
            self.landing(&status).clone().focus(window, cx);
            return;
        }
        // A wrong passphrase leaves the step open and focus goes back to the field, where the user
        // types. It goes through the dialog first, so the focus change is seen and the field is
        // read again (with its new description).
        self.sync_descriptions(cx);
        if answered {
            self.focus_handle.focus(window, cx);
            cx.on_next_frame(window, |this, window, cx| {
                this.focus_first_field(window, cx)
            });
        }
        // The kind checkboxes or the gist link went away under focus (sync switched off, a
        // sign-out, a rejected token): focus would be left on nothing, so it goes where `landing`
        // says. Checked before the early return: the status may not have changed for the dialog.
        if step == StepKind::Plain
            && self.queue.is_none()
            && self.exec.is_none()
            && self.rollback.is_none()
        {
            let kinds_gone = !self.kinds_shown(cx) && self.kinds_focus.contains_focused(window, cx);
            let link_gone =
                self.gist_link_target(cx).is_none() && self.open_github_focus.is_focused(window);
            // The Details toggle goes with the account line it belongs to (a sign-out).
            let details_gone = self.account(cx).is_none() && self.details_focus.is_focused(window);
            if kinds_gone || link_gone || details_gone {
                self.landing(&status).clone().focus(window, cx);
            }
        }
        // No account, no Details: the next sign-in starts with it closed.
        if self.account(cx).is_none() {
            self.never_open = false;
        }
        if self.last == (status, signed_in) {
            return;
        }
        self.last = (status, signed_in);
        let wanted = buttons(&status, signed_in);
        let gone = [
            (&self.turn_on_focus, wanted.turn_on),
            (&self.sign_in_focus, wanted.sign_in),
            (&self.sign_out_focus, wanted.sign_out),
            (&self.set_up_again_focus, wanted.set_up_again),
            (&self.try_again_focus, wanted.try_again),
            (
                &self.sync_now_focus,
                wanted.sync_now && status != Status::Syncing,
            ),
            (
                &self.change_passphrase_focus,
                can_change_passphrase(&status, self.sync.read(cx).linked())
                    && self.change_passphrase_enabled(&status, cx),
            ),
        ]
        .into_iter()
        .any(|(handle, shown)| !shown && handle.is_focused(window));
        // No pill: the status row that held focus (Syncing, a moment ago) is gone too.
        let row_gone = self.no_pill && self.status_focus.is_focused(window);
        if gone || row_gone || self.focus_handle.is_focused(window) {
            self.landing(&status).clone().focus(window, cx);
        }
    }

    /// Writes `zenith.sync.enabled`; the session follows the setting.
    fn turn_on(&mut self, cx: &mut Context<Self>) {
        update_settings_file(<dyn fs::Fs>::global(cx), cx, |content, _| {
            content
                .zenith
                .get_or_insert_default()
                .sync
                .get_or_insert_default()
                .enabled = Some(true);
        });
    }

    /// The status asks something of the user and the last passphrase change may be in effect.
    fn rekey_unclear_shown(&self, status: &Status, cx: &App) -> bool {
        self.sync.read(cx).rekey_unclear() && needs_attention(status)
    }

    /// The login of the account this Mac is signed in to. A run holds the GitHub client (`login`
    /// is `None` then), the link does not change.
    fn account(&self, cx: &App) -> Option<String> {
        let sync = self.sync.read(cx);
        sync.login()
            .or_else(|| sync.signed_in_login())
            .map(str::to_owned)
    }

    fn status_row_element(&self, status: &Status, cx: &App) -> Option<impl IntoElement + use<>> {
        let look = look(status)?;
        let (role, _) = status_row(status)?;
        let colors = cx.theme().colors();
        let icon = if matches!(status, Status::Ready | Status::Synced(_)) {
            // A dot and the words: the state is never colour alone.
            div()
                .debug_selector(|| "zenith-settings-sync-status-dot".into())
                .child(StatusDot::new("zenith-settings-sync-status-dot", Tone::Ok))
                .into_any_element()
        } else {
            let icon = Icon::from_path(look.icon.clone())
                .size(IconSize::Small)
                .color(look.color);
            if look.spin {
                icon.with_rotate_animation(2).into_any_element()
            } else {
                icon.into_any_element()
            }
        };
        Some(
            div()
                .debug_selector(|| "zenith-settings-sync-status-row".into())
                .child(
                    h_flex()
                        .id("zenith-settings-sync-status-row")
                        .track_focus(&self.status_focus)
                        .role(role)
                        .aria_label(look.label.clone())
                        .when(self.rekey_unclear_shown(status, cx), |row| {
                            row.aria_description(UNCLEAR)
                        })
                        .items_center()
                        .gap(px(6.))
                        .px(px(4.))
                        .py(px(2.))
                        .rounded(tokens::R_CARD)
                        .focus_ring_inset(cx)
                        .child(icon)
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .text_size(tokens::FS_SMALL)
                                .text_color(colors.text)
                                .child(look.label),
                        ),
                ),
        )
    }
}

impl ModalView for SettingsSyncModal {
    /// Esc, the close button and a click outside all end here: a step still open (a sign-in
    /// waiting for the code, a form) is closed with the dialog and never reopens by itself.
    fn on_before_dismiss(&mut self, _: &mut Window, cx: &mut Context<Self>) -> DismissDecision {
        // Always closes, also while a passphrase is checked: `cancel_setup` drops that task before
        // its first write, and after it lets the task finish by itself (a late Keychain prompt or
        // state file is then the task's, never a half-written one).
        // A setup that already writes is not cancelled (`cancel_setup`): say so, once.
        if self.sync.read(cx).setup_finishing() {
            let text = continues_text(self.sync.read(cx).rekey_running());
            show_app_notification(NotificationId::unique::<SetupContinues>(), cx, move |cx| {
                cx.new(|cx| {
                    MessageNotification::zenith(text, None, IconName::Info, Color::Muted, cx)
                        .show_suppress_button(false)
                })
            });
        }
        // What was typed and not sent goes with the dialog (`cancel_setup` ends the step, and the
        // step change drops the fields).
        self.clear_copied_code(cx);
        self.sync.update(cx, |sync, cx| sync.cancel_setup(cx));
        DismissDecision::Dismiss(true)
    }

    fn fade_out_background(&self) -> bool {
        true
    }

    fn vertically_centered(&self) -> bool {
        true
    }
}

impl EventEmitter<DismissEvent> for SettingsSyncModal {}

impl Focusable for SettingsSyncModal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// A paragraph the screen reader can reach (a plain `Label` is not in the accessibility tree).
fn paragraph(id: &'static str, text: impl Into<SharedString>, color: Hsla) -> impl IntoElement {
    let text = text.into();
    div()
        .debug_selector(|| id.into())
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .text_size(tokens::FS_BASE)
        .text_color(color)
        .child(text)
}

/// `paragraph` at another size (the welcome's rows and hint are 12 px).
fn paragraph_sized(
    id: &'static str,
    text: impl Into<SharedString>,
    size: Rems,
    color: Hsla,
) -> impl IntoElement {
    let text = text.into();
    div()
        .debug_selector(|| id.into())
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .text_size(size)
        .text_color(color)
        .child(text)
}

/// The root every view of the dialog sits in: Esc dismisses (which cancels the open step).
fn wrap(dialog: impl IntoElement, cx: &mut Context<SettingsSyncModal>) -> AnyElement {
    div()
        .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
        .child(dialog)
        .into_any_element()
}

impl Render for SettingsSyncModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (status, login, setup) = {
            let sync = self.sync.read(cx);
            (
                *sync.status(),
                sync.login().map(str::to_owned),
                sync.setup().clone(),
            )
        };
        match setup {
            Setup::Code {
                user_code,
                expires_at,
            } => return self.code_step(user_code, expires_at, window, cx),
            Setup::SignInFailed(failure) => return self.failed_step(failure, cx),
            Setup::Choose { login, gists } => {
                self.ensure_radios(gists.len(), cx);
                return self.choose_step(&login, &gists, cx);
            }
            Setup::Create { .. } | Setup::Join { .. } | Setup::Rekey { .. } => {
                return self.passphrase_step(&setup, window, cx);
            }
            Setup::Rekeyed => return self.rekeyed_step(cx),
            Setup::None => {}
        }
        if self.queue.is_some() {
            return self.conflict_step(cx);
        }
        if self.exec.is_some() {
            return self.exec_step(window, cx);
        }
        if self.rollback.is_some() {
            return self.rollback_step(cx);
        }
        let (notice, exec_stale) = (self.notice, self.exec_stale);
        let wanted = buttons(&status, login.is_some());
        let colors = cx.theme().colors();
        let muted = colors.text_muted;
        let this = cx.entity().downgrade();

        let mut dialog =
            DialogFrame::new("zenith-settings-sync", "Settings Sync", &self.focus_handle)
                .narrow()
                .on_close(move |_, cx| {
                    this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                });

        // The account line and the kind checkboxes need it, and so does the pill: a run holds
        // the GitHub client (`login` is `None` then), the link does not change.
        let account = login.or_else(|| self.account(cx));
        let hero = status == Status::Off || wanted.sign_in;
        // Tab order: the close button (0), the status row (1), the gist link (2) when it shows,
        // the kind checkboxes, the Details toggle, then the buttons left to right.
        let mut index = 1;
        let mut next = move || {
            index += 1;
            index
        };
        let signed_out = section::is_signed_out(&status, account.as_deref());
        if signed_out {
            // The pill is the status stop; the status row would repeat the Sign in button. It
            // describes the unclear passphrase change, else the sign-out the toast told about.
            let pill = self.pill_wanted(&status, cx).then(|| {
                if self.rekey_unclear_shown(&status, cx) {
                    Some(UNCLEAR)
                } else {
                    notice
                }
            });
            dialog = dialog.child(section::hero(self, status == Status::Off, pill, window, cx));
        } else {
            let link_tab = self.gist_link_target(cx).is_some().then(&mut next);
            // The hero has the tile when it shows.
            let card = self.account_card(&status, account.as_deref(), !hero, link_tab, window, cx);
            dialog = dialog.children(card);
        }
        // The last passphrase change may be in effect although this Mac has no key for it: right
        // under the status, where the user reads what went wrong.
        if self.rekey_unclear_shown(&status, cx) {
            dialog = dialog.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-rekey-unclear".into())
                    .child(ZBanner::new(Tone::Warn, UNCLEAR)),
            );
        }
        // The hint says what `Turn on` does; the sign-in state has the third row for it.
        if hero && !signed_out {
            dialog = dialog.child(section::hero(self, wanted.turn_on, None, window, cx));
        }
        if self.kinds_shown(cx) {
            let first = next();
            for _ in 1..Kind::ALL.len() {
                next();
            }
            dialog = dialog.child(self.kind_checkboxes(first, cx));
        }
        // The dialog is centred, so a line that came and went with a run would move everything.
        if account.is_some() {
            dialog = dialog.child(self.never_synced(next(), muted, cx));
        }
        if exec_stale {
            dialog = dialog.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-exec-stale-note".into())
                    .child(ZBanner::new(Tone::Warn, exec_step::STALE_NOTE)),
            );
        }

        if wanted.sign_out {
            // A setup that is writing ends first (`setup_finishing`); sign-out would cut it off.
            let finishing = self.sync.read(cx).setup_finishing();
            let mut button =
                ZButton::ghost("zenith-settings-sync-sign-out", "Sign out")
                    .medium()
                    .disabled(finishing)
                    .tab_index(next())
                    .track_focus(&self.sign_out_focus)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sync.update(cx, |sync, cx| sync.sign_out(cx))
                    }));
            if finishing {
                button = button.aria_description(if self.sync.read(cx).rekey_running() {
                    REKEY_FINISHING_HINT
                } else {
                    SETUP_FINISHING_HINT
                });
            }
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-sign-out".into())
                    // The one button on the left; the rest sit on the right, the main one last.
                    .mr_auto()
                    .child(button),
            );
        }
        if wanted.set_up_again {
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-set-up-again".into())
                    .child(
                        ZButton::secondary("zenith-settings-sync-set-up-again", "Set up again")
                            .medium()
                            .aria_description(SET_UP_AGAIN_HINT)
                            .tab_index(next())
                            .track_focus(&self.set_up_again_focus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync.update(cx, |sync, cx| sync.unlink(cx))
                            })),
                    ),
            );
        }
        if let Some(button) = self.change_passphrase_button(&status, next(), cx) {
            dialog = dialog.footer(button);
        }
        if wanted.try_again {
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-try-again".into())
                    .child(
                        ZButton::primary("zenith-settings-sync-try-again", "Try again")
                            .medium()
                            .tab_index(next())
                            .track_focus(&self.try_again_focus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx))
                            })),
                    ),
            );
        }
        if wanted.sync_now {
            let syncing = status == Status::Syncing;
            let mut button =
                ZButton::primary("zenith-settings-sync-sync-now", "Sync now")
                    .medium()
                    .disabled(syncing)
                    .tab_index(next())
                    .track_focus(&self.sync_now_focus)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sync.update(cx, |sync, cx| sync.sync_now(cx))
                    }));
            if syncing {
                button = button.aria_description(SYNCING_HINT);
            }
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-sync-now".into())
                    .child(button),
            );
        }
        if signed_out {
            let c = cx.theme().colors();
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-sign-in-note".into())
                    // Just left of the button (the footer packs to the end). Not an a11y node:
                    // the button's description says it.
                    .self_center()
                    .text_size(tokens::FS_SMALL)
                    .text_color(tokens::readable_on(c.text_muted, c.border))
                    .child(section::SIGN_IN_NOTE),
            );
        }
        if wanted.sign_in {
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-sign-in".into())
                    .child(
                        ZButton::primary("zenith-settings-sync-sign-in", "Sign in with GitHub")
                            .medium()
                            .icon(IconName::Github)
                            .aria_description(SIGN_IN_HINT)
                            .tab_index(next())
                            .track_focus(&self.sign_in_focus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync.update(cx, |sync, cx| sync.sign_in(cx))
                            })),
                    ),
            );
        }
        if wanted.turn_on {
            dialog = dialog.footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-turn-on".into())
                    .child(
                        ZButton::primary("zenith-settings-sync-turn-on", TURN_ON)
                            .medium()
                            .icon(IconName::Github)
                            .aria_description(OFF_HINT)
                            .tab_index(next())
                            .track_focus(&self.turn_on_focus)
                            .on_click(cx.listener(|this, _, _, cx| this.turn_on(cx))),
                    ),
            );
        }
        wrap(dialog, cx)
    }
}
