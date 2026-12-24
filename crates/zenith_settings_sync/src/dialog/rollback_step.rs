//! The rollback step of the Settings Sync dialog (plan UI-56 56.6e-5b): shown while the status is
//! `NeedsYou(Rollback)`, when the copy on GitHub is older than the highest version this Mac has
//! seen. It draws [`RollbackModel`] (the texts, the buttons and what each does) and calls
//! `SettingsSync::accept_rollback_copy` and `sync_now`; nothing else is decided here.
//!
//! The step is built when the status turns into `NeedsYou(Rollback)` (the dialog opening on it
//! counts), from one read of `SettingsSync::rollback_held`, so the numbers, the date and the copy
//! of the gist are of the same run. It is kept while a run goes (its buttons are off) and dropped
//! for any other status. Sign out, Set up again and the kind checkboxes are not part of it.
//!
//! `Not now` is the default and the landing of focus: Enter and Esc both close the dialog and
//! answer nothing. While a run goes its buttons are off, focus rests on the dialog, Enter does
//! nothing and Esc closes the dialog (the run goes on).
//!
//! `Keep this Mac's copy` goes the same way with `SettingsSync::keep_local_copy`; the dialog takes
//! one answer, and Keep is off with a reason while the runtime lists blocked paths.
//!
//! `Use it anyway` acts on its first click only: the model is compared with the
//! session first (a dialog that is out of date shows a note and never accepts), then the accept is
//! recorded for the versions and the copy shown, then exactly one `sync_now` runs.
use gpui::{AnyElement, ClickEvent, Context, DismissEvent, FocusHandle, Role, Window};
use ui::prelude::*;
use zenith_ui::{AlertDialog, FocusRingExt as _, InlineMessage, Tone, ZButton, tokens};

use super::{
    SYNCING_HINT, SettingsSyncModal,
    conflicts::first_click,
    rollback::{
        Answer, Button, KEEP_ARIA, KEEP_WARNING, Role as ButtonRole, RollbackModel, TITLE, WARNING,
    },
};
use crate::{NeedsYou, Status};

const NOT_NOW_HINT: &str = "Changes nothing; sync asks again at the next sync";
const OPEN_GIST_HINT: &str = "Opens the gist in your browser";
const PUBLISHING: &str = "Publishing the older copy\u{2026}";
const PUBLISHING_KEEP: &str = "Publishing this Mac's copy\u{2026}";

/// What Not now says besides its name: why it is off while a run goes, else the note about an
/// out-of-date dialog (when there is one) and what it does.
pub(super) fn not_now_hint(syncing: bool, note: Option<&str>) -> String {
    match (syncing, note) {
        (true, _) => SYNCING_HINT.to_owned(),
        (false, Some(note)) => format!("{note} {NOT_NOW_HINT}"),
        (false, None) => NOT_NOW_HINT.to_owned(),
    }
}

impl SettingsSyncModal {
    /// Builds the step when the status is a rollback (and no sign-in step is open), keeps it while
    /// a run goes, and drops it for any other status.
    pub(super) fn refresh_rollback(&mut self, status: &Status, cx: &mut Context<Self>) {
        if *status == Status::NeedsYou(NeedsYou::Rollback) {
            let sync = self.sync.read(cx);
            self.rollback = sync.rollback_held().map(|held| {
                RollbackModel::new(held.rollback, held.saved_at, sync.gist_id())
                    .with_copy(held.copy)
                    .with_keep_blocked(held.keep_blocked)
            });
        } else if *status != Status::Syncing {
            self.rollback = None;
        }
    }

    /// Compares the step with the session, and when it just became out of date, moves focus to
    /// `Not now` (the button `Use it anyway` is off now). True when the model is out of date.
    fn rollback_out_of_date(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let held = self.sync.read(cx).rollback_held();
        let Some(model) = self.rollback.as_mut() else {
            return false;
        };
        let was = model.note().is_some();
        let stale = model.check_held(held.as_ref().map(|held| (held.rollback, &held.copy)));
        if stale && !was {
            self.focus_of(Button::NotNow).clone().focus(window, cx);
            cx.notify();
        }
        stale
    }

    /// The session changed while the step is open: a rollback that is not the one shown makes it
    /// out of date. Nothing is compared once the status is another one (the step goes with it).
    pub(super) fn rollback_follow(
        &mut self,
        status: &Status,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *status == Status::NeedsYou(NeedsYou::Rollback) && self.rollback.is_some() {
            self.rollback_out_of_date(window, cx);
        }
    }

    /// The focus handle of a button of the step.
    pub(super) fn focus_of(&self, button: Button) -> &FocusHandle {
        match button {
            Button::OpenGist => &self.open_github_focus,
            Button::NotNow => &self.cancel_focus,
            Button::KeepLocal => &self.keep_local_focus,
            Button::UseAnyway => &self.submit_focus,
        }
    }

    /// Not now (Enter, Esc, the button): nothing is answered and the dialog closes.
    pub(super) fn rollback_not_now(&mut self, cx: &mut Context<Self>) {
        if let Some(model) = self.rollback.as_mut() {
            model.not_now();
        }
        cx.emit(DismissEvent);
    }

    /// Open gist: the page of the gist this Mac is linked to (the link was made from its id).
    fn rollback_open_gist(&mut self, cx: &mut Context<Self>) {
        let link = self
            .rollback
            .as_ref()
            .and_then(|model| model.link().map(str::to_owned));
        if let Some(link) = link {
            cx.open_url(&link);
        }
    }

    /// Use it anyway and Keep this Mac's copy: compared with the session first, then recorded for
    /// the versions and the copy shown, then exactly one `sync_now`. A refused answer shows the
    /// note and focus rests on Not now. Only the first answer of the dialog acts (the model); a
    /// run that goes ignores the rest.
    fn rollback_answer(&mut self, button: Button, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing(cx) || self.rollback_out_of_date(window, cx) {
            return;
        }
        let Some(model) = self.rollback.as_mut() else {
            return;
        };
        let sync = self.sync.clone();
        let answer = match button {
            Button::KeepLocal => model.keep_this_mac(|shown, copy| {
                sync.update(cx, |sync, _| sync.keep_local_copy(shown, copy))
            }),
            Button::UseAnyway => model.use_it_anyway_copy(|shown, copy| {
                sync.update(cx, |sync, _| sync.accept_rollback_copy(shown, copy))
            }),
            // Not now and Open gist answer nothing here.
            Button::NotNow | Button::OpenGist => return,
        };
        match answer {
            Answer::Accepted => {
                self.sync.update(cx, |sync, cx| sync.sync_now(cx));
                // The run is under way: the buttons are off and focus rests on the dialog. The
                // model stays: it is the one that was clicked (a rebuilt one could click again).
                self.focus_handle.clone().focus(window, cx);
            }
            Answer::Stale => self.focus_of(Button::NotNow).clone().focus(window, cx),
            Answer::Ignored => {}
        }
        cx.notify();
    }

    /// The root of the step: Esc and Enter are Not now. While a run goes Enter answers nothing and
    /// Esc closes the dialog (Not now is off then).
    fn rollback_wrap(&self, dialog: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .on_action(cx.listener(|this, _: &menu::Cancel, _, cx| {
                this.rollback_not_now(cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &menu::Confirm, _, cx| {
                if !this.syncing(cx) {
                    this.rollback_not_now(cx);
                }
            }))
            .child(dialog)
            .into_any_element()
    }

    /// The link look of `Open gist`: a real link for a screen reader, a Tab stop, and Enter opens.
    fn open_gist_link(&self, tab: isize, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors();
        // The accent text must read on the dialog's own surface, as it does in a `ZButton` link.
        let accent = tokens::readable_on(colors.text_accent, colors.background);
        div()
            .debug_selector(|| "zenith-settings-sync-rollback-open-gist".into())
            .child(
                div()
                    .id("zenith-settings-sync-rollback-open-gist")
                    .role(Role::Link)
                    .aria_label(Button::OpenGist.label())
                    .aria_description(OPEN_GIST_HINT)
                    // gpui applies the div's tab settings only to a handle it made itself.
                    .track_focus(&self.open_github_focus.clone().tab_index(tab).tab_stop(true))
                    .tab_index(tab)
                    .focus_ring(tokens::R_CTL, cx)
                    .cursor_pointer()
                    .px(px(10.))
                    .py(px(6.))
                    // Enter also dispatches the base keymap's menu::Confirm; handled here, as
                    // `ZButton` does, so the dialog's Not now does not answer it.
                    .on_action(
                        cx.listener(|this, _: &menu::Confirm, _, cx| this.rollback_open_gist(cx)),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.rollback_open_gist(cx)))
                    .child(
                        div()
                            .text_size(tokens::FS_BASE)
                            .text_color(accent)
                            .underline()
                            .child(Button::OpenGist.label()),
                    ),
            )
            .into_any_element()
    }

    /// The rollback step.
    pub(super) fn rollback_step(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let syncing = self.syncing(cx);
        let Some(model) = self.rollback.as_ref() else {
            return self.rollback_wrap(div(), cx);
        };
        let headline = SharedString::from(model.headline());
        let (note, buttons, remote) = (model.note(), model.buttons(), model.shown().remote);
        let keep_note = model.keep_note();
        let publishing = match model.pressed() {
            Some(Button::KeepLocal) => PUBLISHING_KEEP,
            _ => PUBLISHING,
        };
        let colors = cx.theme().colors();
        let (text, muted) = (colors.text, colors.text_muted);

        let mut body = v_flex().pt(px(8.)).gap(px(8.)).child(super::paragraph(
            "zenith-settings-sync-rollback-warning",
            WARNING,
            muted,
        ));
        // Under the warning, above the buttons: what Keep does, or why it is off.
        body = body.child(super::paragraph(
            "zenith-settings-sync-rollback-keep-warning",
            keep_note.clone().unwrap_or_else(|| KEEP_WARNING.to_owned()),
            muted,
        ));
        if syncing {
            body = body.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-rollback-running".into())
                    .id("zenith-settings-sync-rollback-running")
                    .role(Role::Status)
                    .aria_label(publishing)
                    .text_size(tokens::FS_BASE)
                    .text_color(text)
                    .child(publishing),
            );
        }
        if let Some(note) = note {
            body = body.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-rollback-note".into())
                    .child(InlineMessage::new(Tone::Warn, note)),
            );
        }
        let mut dialog = AlertDialog::new(
            "zenith-settings-sync-rollback-step",
            Tone::Warn,
            TITLE,
            &self.focus_handle,
        )
        .icon(IconName::Warning)
        .message(headline)
        .child(body);

        // Tab order follows the buttons left to right.
        for (ix, button) in buttons.into_iter().enumerate() {
            let tab = ix as isize + 1;
            let enabled = self
                .rollback
                .as_ref()
                .is_some_and(|model| model.enabled(button));
            let element = match button.role() {
                ButtonRole::Link => self.open_gist_link(tab, cx),
                ButtonRole::Primary => div()
                    .debug_selector(|| "zenith-settings-sync-rollback-not-now".into())
                    .child(
                        ZButton::primary("zenith-settings-sync-rollback-not-now", button.label())
                            .medium()
                            .disabled(syncing)
                            .aria_description(not_now_hint(syncing, note))
                            .tab_index(tab)
                            .track_focus(self.focus_of(button))
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                                // A double click answers once.
                                if first_click(event) {
                                    this.rollback_not_now(cx)
                                }
                            })),
                    )
                    .into_any_element(),
                ButtonRole::Secondary => div()
                    .debug_selector(|| "zenith-settings-sync-rollback-keep-local".into())
                    .child(
                        ZButton::secondary(
                            "zenith-settings-sync-rollback-keep-local",
                            button.label(),
                        )
                        .medium()
                        .disabled(syncing || !enabled)
                        .aria_label(KEEP_ARIA)
                        .aria_description(if syncing {
                            SYNCING_HINT.to_owned()
                        } else {
                            note.map(str::to_owned)
                                .or_else(|| keep_note.clone())
                                .unwrap_or_else(|| KEEP_WARNING.to_owned())
                        })
                        .tab_index(tab)
                        .track_focus(self.focus_of(button))
                        .on_click(cx.listener(
                            |this, event: &ClickEvent, window, cx| {
                                // A double click is one answer, not two.
                                if first_click(event) {
                                    this.rollback_answer(Button::KeepLocal, window, cx)
                                }
                            },
                        )),
                    )
                    .into_any_element(),
                ButtonRole::Danger => div()
                    .debug_selector(|| "zenith-settings-sync-rollback-use-anyway".into())
                    .child(
                        ZButton::danger("zenith-settings-sync-rollback-use-anyway", button.label())
                            .medium()
                            .disabled(syncing || !enabled)
                            .aria_label(format!(
                                "Use it anyway, publish the version {remote} copy as the newest"
                            ))
                            .aria_description(if syncing {
                                SYNCING_HINT
                            } else {
                                note.unwrap_or(WARNING)
                            })
                            .tab_index(tab)
                            .track_focus(self.focus_of(button))
                            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                                // A double click is one answer, not two.
                                if first_click(event) {
                                    this.rollback_answer(Button::UseAnyway, window, cx)
                                }
                            })),
                    )
                    .into_any_element(),
            };
            dialog = dialog.footer(element);
        }
        self.rollback_wrap(dialog, cx)
    }
}

#[cfg(test)]
impl SettingsSyncModal {
    /// The step's model, as drawn.
    pub(super) fn rollback_model(&self) -> Option<&RollbackModel> {
        self.rollback.as_ref()
    }

    /// `Use it anyway` as the button calls it, for a state the button cannot be pressed in.
    pub(super) fn rollback_call_use_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rollback_answer(Button::UseAnyway, window, cx)
    }

    /// The shared press path for any button, as a test calls it.
    pub(super) fn rollback_call(
        &mut self,
        button: Button,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rollback_answer(button, window, cx)
    }

    /// `Keep this Mac's copy` as the button calls it, for a state the button cannot be pressed in.
    pub(super) fn rollback_call_keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rollback_answer(Button::KeepLocal, window, cx)
    }

    /// Replaces the step's model by one the session does not hold (a dialog that is out of date).
    pub(super) fn rollback_replace(&mut self, model: RollbackModel, cx: &mut Context<Self>) {
        self.rollback = Some(model);
        cx.notify();
    }
}
