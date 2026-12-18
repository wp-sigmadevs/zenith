//! The model of the rollback prompt (plan UI-56 56.6e-5): what the dialog says when the copy on
//! GitHub is older than the highest version this Mac has seen (`SettingsSync::rollback`), which
//! buttons it has, and what each does. No drawing here; the view reads this and calls it.
//!
//! The remote copy is untrusted, so the text shows only two things taken from it: the version
//! numbers (integers) and the date it was saved, and the date only when it is printable ASCII
//! (see `printable_ascii`); anything else drops the date. The `Open gist` link is made by
//! `github::gist_page`, which accepts only a gist id as the sync state holds it.
//!
//! `Not now` is the default button (Enter and Esc); `Use it anyway` is the dangerous one, and
//! `Keep this Mac's copy` publishes this Mac's files instead of the older copy. The dialog takes
//! one answer: once any of the three is pressed, no other is accepted. Only the first click acts:
//! it calls the accept closure (the view passes `SettingsSync::accept_rollback_copy`, or
//! `keep_local_copy` for Keep) with exactly the versions and the copy of the gist shown
//! (`CopyId`, CWE-345), and the view calls `sync_now` once when the answer is
//! [`Answer::Accepted`]. A refused accept means the dialog is stale: it says so and
//! `Use it anyway` stays off.
use crate::{engine::Rollback, github::gist_page, payload::printable_ascii, run::CopyId};

pub(super) const TITLE: &str = "The settings on GitHub are older";
pub(super) const WARNING: &str = "Use it anyway publishes the older copy as the newest one, \
and your other Macs will follow it.";
pub(super) const STALE_NOTE: &str =
    "This changed while the window was open. Close it and look again.";
pub(super) const KEEP_WARNING: &str = "Keep this Mac's copy publishes this Mac's settings as \
the newest copy, and your other Macs will follow it. Snippets and themes that are not on this Mac \
are removed from the gist and from your other Macs at their next sync (each Mac keeps a backup). \
File types this Mac doesn't sync keep the older copy.";
pub(super) const KEEP_ARIA: &str =
    "Keep this Mac's copy, publish this Mac's settings as the newest";
/// The files the note may name; anything else the runtime lists still turns Keep off.
const KEEP_NAMED: [&str; 2] = ["settings.json", "keymap.json"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Button {
    OpenGist,
    NotNow,
    KeepLocal,
    UseAnyway,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Link,
    Primary,
    Secondary,
    Danger,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenGist => "Open gist",
            Self::NotNow => "Not now",
            Self::KeepLocal => "Keep this Mac's copy",
            Self::UseAnyway => "Use it anyway",
        }
    }

    pub fn role(self) -> Role {
        match self {
            Self::OpenGist => Role::Link,
            Self::NotNow => Role::Primary,
            Self::KeepLocal => Role::Secondary,
            Self::UseAnyway => Role::Danger,
        }
    }
}

/// What the view does after `Use it anyway` or `Keep this Mac's copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Recorded: call `sync_now` once.
    Accepted,
    /// Not recorded, the versions changed: the note shows, focus goes to `Not now`.
    Stale,
    /// Not the first click, or already stale: nothing happens.
    Ignored,
}

pub(super) struct RollbackModel {
    shown: Rollback,
    /// The copy of the gist the numbers and the date are of; without it nothing can be accepted.
    copy: Option<CopyId>,
    saved_at: Option<String>,
    link: Option<String>,
    /// The one answer this dialog took; no other is accepted after it.
    pressed: Option<Button>,
    /// The paths the runtime says `Keep this Mac's copy` would get wrong; any turns Keep off.
    keep_blocked: Vec<String>,
    stale: bool,
}

impl RollbackModel {
    /// `saved_at` is `SettingsSync::rollback_saved_at`, `gist_id` is `SettingsSync::gist_id`;
    /// both are checked again here.
    pub fn new(shown: Rollback, saved_at: Option<&str>, gist_id: Option<&str>) -> Self {
        Self {
            shown,
            copy: None,
            saved_at: saved_at.and_then(printable_ascii),
            link: gist_id.and_then(gist_page),
            pressed: None,
            keep_blocked: Vec::new(),
            stale: false,
        }
    }

    /// Binds the model to the copy of the gist the user is shown (`SettingsSync::rollback_held`).
    pub fn with_copy(mut self, copy: CopyId) -> Self {
        self.copy = Some(copy);
        self
    }

    /// `RollbackHeld::keep_blocked`: while it lists a path, `Keep this Mac's copy` is off.
    pub fn with_keep_blocked(mut self, blocked: &[String]) -> Self {
        self.keep_blocked = blocked.to_vec();
        self
    }

    /// The answer this dialog took, if any.
    pub fn pressed(&self) -> Option<Button> {
        self.pressed
    }

    /// The versions the user is shown; the accept takes exactly these.
    pub fn shown(&self) -> Rollback {
        self.shown
    }

    /// The versions, and the date the copy on GitHub was saved when it is known.
    pub fn headline(&self) -> String {
        let Rollback { remote, seen } = self.shown;
        let saved = self
            .saved_at
            .as_deref()
            .map(|date| format!(", saved {date}"))
            .unwrap_or_default();
        format!(
            "The copy on GitHub is version {remote}{saved}. This Mac has already seen version \
{seen}."
        )
    }

    /// The gist page for `Open gist`; `None` hides the button.
    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    /// The buttons in order; `Open gist` only with a link.
    pub fn buttons(&self) -> Vec<Button> {
        let link = self.link.is_some().then_some(Button::OpenGist);
        link.into_iter()
            .chain([Button::NotNow, Button::KeepLocal, Button::UseAnyway])
            .collect()
    }

    /// The button Enter and Esc press and the one focus starts on (and returns to when stale).
    pub fn default_button(&self) -> Button {
        Button::NotNow
    }

    /// Whether the button can be pressed: the two answers act once (one of them, once), and not
    /// when stale; `Keep this Mac's copy` is also off while the runtime blocks it.
    pub fn enabled(&self, button: Button) -> bool {
        match button {
            Button::UseAnyway => self.open(),
            Button::KeepLocal => self.open() && self.keep_blocked.is_empty(),
            _ => true,
        }
    }

    fn open(&self) -> bool {
        self.pressed.is_none() && !self.stale
    }

    /// Why `Keep this Mac's copy` is off, when it is: names the settings and keymap files the
    /// runtime listed (never any other text from it).
    pub fn keep_note(&self) -> Option<String> {
        if self.keep_blocked.is_empty() {
            return None;
        }
        let named: Vec<&str> = KEEP_NAMED
            .into_iter()
            .filter(|name| self.keep_blocked.iter().any(|path| path == name))
            .collect();
        let why = if named.is_empty() {
            "Some files can't safely replace the older copy.".to_owned()
        } else {
            format!(
                "{} here can't safely replace the older copy.",
                named.join(" and ")
            )
        };
        Some(format!("Keep this Mac's copy is off: {why}"))
    }

    /// `Not now` is an answer too: nothing else is accepted after it.
    pub fn not_now(&mut self) {
        self.pressed.get_or_insert(Button::NotNow);
    }

    /// The note under the text, if any.
    pub fn note(&self) -> Option<&'static str> {
        self.stale.then_some(STALE_NOTE)
    }

    /// Compares with what `SettingsSync::rollback` says now (call when the status changes):
    /// anything but the versions shown makes the dialog stale. Returns whether it is stale.
    pub fn check(&mut self, current: Option<Rollback>) -> bool {
        self.stale |= current != Some(self.shown);
        self.stale
    }

    /// Like [`check`](Self::check), for what `SettingsSync::rollback_held` says now: another copy
    /// of the gist at the same versions makes the dialog stale too.
    pub fn check_held(&mut self, current: Option<(Rollback, &CopyId)>) -> bool {
        let same_copy = current.is_some_and(|(_, copy)| self.copy.as_ref() == Some(copy));
        self.stale |= !same_copy;
        self.check(current.map(|(rollback, _)| rollback))
    }

    /// The answer `button` gives: its first press, while the dialog is open and the button is on,
    /// gives `accept` the versions shown. Any later press, and any press once stale, does nothing
    /// and does not call it.
    fn press(&mut self, button: Button, accept: impl FnOnce(Rollback) -> bool) -> Answer {
        if !self.enabled(button) {
            return Answer::Ignored;
        }
        self.pressed = Some(button);
        if accept(self.shown) {
            Answer::Accepted
        } else {
            self.stale = true;
            Answer::Stale
        }
    }

    /// `Use it anyway`: the first click gives `accept` the versions shown. Later clicks, and any
    /// click once stale, do nothing and do not call it.
    pub fn use_it_anyway(&mut self, accept: impl FnOnce(Rollback) -> bool) -> Answer {
        self.press(Button::UseAnyway, accept)
    }

    /// `use_it_anyway` with the copy of the gist the model is bound to: `accept` gets the versions
    /// and the copy shown. A model without a copy refuses (stale).
    pub fn use_it_anyway_copy(&mut self, accept: impl FnOnce(Rollback, &CopyId) -> bool) -> Answer {
        let copy = self.copy.clone();
        self.use_it_anyway(|shown| copy.is_some_and(|copy| accept(shown, &copy)))
    }

    /// `Keep this Mac's copy`: like `use_it_anyway_copy`, and not at all while Keep is blocked.
    pub fn keep_this_mac(&mut self, keep: impl FnOnce(Rollback, &CopyId) -> bool) -> Answer {
        let copy = self.copy.clone();
        self.press(Button::KeepLocal, |shown| {
            copy.is_some_and(|copy| keep(shown, &copy))
        })
    }
}

#[cfg(test)]
mod tests;
