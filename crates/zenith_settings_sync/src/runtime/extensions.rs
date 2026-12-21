//! The extensions of this Mac inside the session (plan UI-56 56.7b): what the store holds at the
//! start of a run, the uninstalls seen here, and the user's answers to an offer (install, put off,
//! `Don't ask`). Everything is in memory: switching sync off, signing out and `unlink` drop it,
//! a reload (`start_load`) does not, so an uninstall is not forgotten by a retry.
//!
//! The store is behind `ExtensionHost`; with none (no extension store) a run lists nothing new,
//! nothing is offered and every answer does nothing.
use std::collections::BTreeSet;

use gpui::{App, Context};
use settings::Settings as _;

use crate::{
    extensions::{
        LocalExtensions,
        host::{ExtEvent, HostStatus},
    },
    files::{MAX_EXTENSIONS, check_extension_id},
    runtime::SettingsSync,
    sync_settings::SyncSettings,
    triggers::Trigger,
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct ExtMemory {
    /// D: ids uninstalled here while sync was on.
    uninstalled: BTreeSet<String>,
    /// Ids the user put off for this session.
    snoozed: BTreeSet<String>,
    /// `Don't ask` answers the next run saves, oldest first, at most 200.
    ignore: Vec<String>,
    /// Installs the user started that the store has not finished.
    installing: BTreeSet<String>,
    /// Installs that ended with the id still not installed.
    failed: BTreeSet<String>,
    /// The last run found the store still loading its index: its next `Updated` runs once more.
    not_ready: bool,
}

impl ExtMemory {
    /// A finished run that planned the list in full used up what it sent: the ignore answers it
    /// carried, and the uninstalls it took off the list. Answers given while it ran stay.
    pub(super) fn settle(&mut self, sent_ignore: &[String], removed: &[String]) {
        self.ignore.retain(|id| !sent_ignore.contains(id));
        for id in removed {
            self.uninstalled.remove(id);
        }
    }
}

impl SettingsSync {
    /// Sync is on and the extensions kind is on.
    fn extensions_syncing(&self, cx: &App) -> bool {
        self.enabled && SyncSettings::get_global(cx).extensions
    }

    /// What this Mac knows of its extensions for the run that starts now: `None` without a store
    /// or while it still loads (the run then leaves the list alone, and the store's next
    /// `Updated` starts one more). D passed on leaves out the ids installed again or in flight.
    pub(super) fn extension_snapshot(&mut self, cx: &App) -> Option<LocalExtensions> {
        let ids = self.ext_host.as_ref().and_then(|host| host.local(cx));
        self.ext.not_ready = ids.is_none();
        let ids = ids?;
        let uninstalled = self
            .ext
            .uninstalled
            .iter()
            .filter(|id| !ids.installed.contains(*id) && !ids.other.contains(*id))
            .cloned()
            .collect();
        Some(LocalExtensions {
            installed: ids.installed,
            other: ids.other,
            uninstalled,
            snoozed: self.ext.snoozed.clone(),
            ignore: self.ext.ignore.clone(),
        })
    }

    /// An extension store event. An install or an uninstall asks for a run (through the debounce,
    /// never the echo check); an uninstall is also remembered. Does nothing while sync or its
    /// extensions kind is off.
    pub(crate) fn extension_event(&mut self, event: ExtEvent, cx: &mut Context<Self>) {
        if !self.extensions_syncing(cx) {
            return;
        }
        match event {
            ExtEvent::Uninstalled(id) => {
                if check_extension_id(&id).is_ok() {
                    self.ext.uninstalled.insert(id);
                    self.raise_extensions(cx);
                }
            }
            ExtEvent::Installed(id) => {
                if check_extension_id(&id).is_ok() {
                    // Installed again: it is no longer an uninstall to take off the list.
                    self.ext.uninstalled.remove(&id);
                    self.raise_extensions(cx);
                }
            }
            // `Updated` comes before the store ends its reload, `Ready` after: either one asks
            // for the one more run, and only once the store answers (else the run would see
            // `None` again).
            ExtEvent::Updated | ExtEvent::Ready => self.follow_up_when_ready(cx),
        }
    }

    /// The one more run a run that found the store loading is owed: raised once, and only when
    /// the store answers now. Also called when a run ends, since a reload that changed nothing
    /// sends no event.
    pub(super) fn follow_up_when_ready(&mut self, cx: &mut Context<Self>) {
        if !self.extensions_syncing(cx) {
            return;
        }
        let ready = self
            .ext_host
            .as_ref()
            .is_some_and(|host| host.local(cx).is_some());
        if self.ext.not_ready && ready {
            self.ext.not_ready = false;
            self.raise_extensions(cx);
        }
    }

    /// Asks for an extensions run after the quiet time. Without a watcher handle nothing starts on
    /// its own.
    fn raise_extensions(&mut self, cx: &mut Context<Self>) {
        if self.deps.watch.is_none() {
            return;
        }
        Trigger::Extensions.raise(&mut self.pending);
        self.start_debounce(cx);
    }

    /// The last run's offers that still need an answer: not put off, not ignored, not being
    /// installed, and not shown by the store as installed or busy now. Empty without a store, while
    /// sync or its extensions kind is off, or before a session is loaded.
    pub fn pending_extensions(&self, cx: &App) -> Vec<String> {
        let Some(host) = self.ext_host.as_ref() else {
            return Vec::new();
        };
        let Some(run) = self.last_run() else {
            return Vec::new();
        };
        if !self.extensions_syncing(cx) || self.session.state.is_none() {
            return Vec::new();
        }
        run.extension_offers
            .iter()
            .filter(|id| {
                !self.ext.snoozed.contains(*id)
                    && !self.ext.ignore.contains(*id)
                    && !self.ext.installing.contains(*id)
                    && host.status(id, cx) == HostStatus::NotInstalled
            })
            .cloned()
            .collect()
    }

    /// Installs the ids the user ticked (`chosen`) among those the dialog showed (`shown`) that are
    /// still pending, each once, all started in this call. The shown ids that are still pending
    /// and were not ticked are put off for the session. Returns how many installs were started; an
    /// id whose download could not even start is a failure at once.
    pub fn install_extensions(
        &mut self,
        shown: &[String],
        chosen: &[String],
        cx: &mut Context<Self>,
    ) -> usize {
        let Some(host) = self.ext_host.clone() else {
            return 0;
        };
        let pending = self.pending_extensions(cx);
        let pending: BTreeSet<&str> = pending.iter().map(String::as_str).collect();
        let shown_set: BTreeSet<&str> = shown.iter().map(String::as_str).collect();
        let chosen_set: BTreeSet<&str> = chosen.iter().map(String::as_str).collect();
        let mut started = 0;
        let mut seen = BTreeSet::new();
        for id in chosen {
            if !shown_set.contains(id.as_str())
                || !pending.contains(id.as_str())
                || !seen.insert(id.as_str())
            {
                continue;
            }
            self.ext.failed.remove(id);
            if host.install(id, cx) {
                self.ext.installing.insert(id.clone());
                started += 1;
            } else {
                self.ext.failed.insert(id.clone());
            }
        }
        for id in shown {
            if pending.contains(id.as_str()) && !chosen_set.contains(id.as_str()) {
                self.ext.snoozed.insert(id.clone());
            }
        }
        cx.notify();
        started
    }

    /// Hides the shown ids for the rest of the session; tells observers when one is new.
    pub fn snooze_extensions(&mut self, shown: &[String], cx: &mut Context<Self>) {
        if !self.enabled {
            return;
        }
        let mut added = false;
        for id in shown {
            if check_extension_id(id).is_ok() {
                added |= self.ext.snoozed.insert(id.clone());
            }
        }
        if added {
            cx.notify();
        }
    }

    /// `Don't ask for these`: hides the shown ids at once and asks for a run, which saves the
    /// answer in the state file. The answers kept are the newest 200.
    pub fn ignore_extensions(&mut self, shown: &[String], cx: &mut Context<Self>) {
        if !self.extensions_syncing(cx) {
            return;
        }
        for id in shown {
            if check_extension_id(id).is_ok() && !self.ext.ignore.contains(id) {
                self.ext.ignore.push(id.clone());
            }
        }
        if self.ext.ignore.len() > MAX_EXTENSIONS {
            self.ext
                .ignore
                .drain(..self.ext.ignore.len() - MAX_EXTENSIONS);
        }
        self.raise_extensions(cx);
        cx.notify();
    }

    /// The ids whose install the user started and the store has not finished.
    pub fn extensions_installing(&self) -> Vec<String> {
        self.ext.installing.iter().cloned().collect()
    }

    /// The ids whose install ended without the extension being installed.
    pub fn extension_install_failures(&self) -> Vec<String> {
        self.ext.failed.iter().cloned().collect()
    }

    /// The store changed: an install that is no longer in flight is done (installed) or failed
    /// (still not installed).
    pub(crate) fn extensions_changed(&mut self, cx: &mut Context<Self>) {
        let Some(host) = self.ext_host.clone() else {
            return;
        };
        let mut changed = false;
        for id in self.ext.installing.clone() {
            match host.status(&id, cx) {
                HostStatus::Busy => {}
                HostStatus::Installed => {
                    self.ext.installing.remove(&id);
                    changed = true;
                }
                HostStatus::NotInstalled => {
                    self.ext.installing.remove(&id);
                    self.ext.failed.insert(id);
                    changed = true;
                }
            }
        }
        if changed {
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn set_extension_host(
        &mut self,
        host: std::rc::Rc<dyn crate::extensions::host::ExtensionHost>,
    ) {
        self.ext_host = Some(host);
    }

    #[cfg(test)]
    pub(crate) fn extension_memory(&self) -> &ExtMemory {
        &self.ext
    }
}
