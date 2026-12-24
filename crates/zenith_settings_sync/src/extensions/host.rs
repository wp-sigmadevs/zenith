//! The extension store as sync sees it (plan UI-56 56.7b). A small trait, so the runtime's rows
//! run against a fake: no test creates a store (`ExtensionStore::try_global` is `None` in every
//! test world). `StoreHost` is the real one and is the ONLY place that calls
//! `install_latest_extension`; the id shape is checked before the store sees an id.
//!
//! `StoreHost` itself has no test, only the pure functions below it; it needs a check in the app.
use std::{collections::BTreeSet, rc::Rc, sync::Arc};

use extension::ExtensionEvents;
use extension_host::{Event, ExtensionOperation, ExtensionStatus, ExtensionStore};
use gpui::{App, Context, Entity, Subscription};

use crate::{files::check_extension_id, runtime::SettingsSync};

#[cfg(test)]
mod tests;

/// The ids the store holds, sorted the way the planner wants them (`LocalExtensions`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HostIds {
    /// L: installed, not a dev extension, a valid shape, no install or remove in flight.
    pub installed: BTreeSet<String>,
    /// O: dev extensions, ids of a shape that is not allowed, and ids being installed or removed.
    pub other: BTreeSet<String>,
}

/// What the store says about one id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostStatus {
    NotInstalled,
    /// Installing, upgrading or removing.
    Busy,
    Installed,
}

/// The store events sync cares about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExtEvent {
    Installed(String),
    Uninstalled(String),
    /// The index changed. The store sends it BEFORE it ends the reload, so the store may still
    /// answer `local` with `None`.
    Updated,
    /// The store finished a reload (`ExtensionsInstalledChanged`, sent after the reload ended).
    Ready,
}

pub(crate) trait ExtensionHost {
    /// The ids of the store; `None` while it still loads its index.
    fn local(&self, cx: &App) -> Option<HostIds>;
    fn status(&self, id: &str, cx: &App) -> HostStatus;
    /// Starts installing the latest version of `id`. `false` when nothing was started (the id is
    /// not a valid shape, or the download address could not be built).
    fn install(&self, id: &str, cx: &mut App) -> bool;
}

/// Sorts the store's index and its operations into L and O. An id being upgraded stays in L.
pub(crate) fn sort_ids<'a>(
    index: impl IntoIterator<Item = (&'a str, bool)>,
    operations: impl IntoIterator<Item = (&'a str, ExtensionOperation)>,
) -> HostIds {
    let mut ids = HostIds::default();
    for (id, dev) in index {
        if dev || check_extension_id(id).is_err() {
            ids.other.insert(id.to_string());
        } else {
            ids.installed.insert(id.to_string());
        }
    }
    for (id, operation) in operations {
        if matches!(
            operation,
            ExtensionOperation::Install | ExtensionOperation::Remove
        ) {
            ids.installed.remove(id);
            ids.other.insert(id.to_string());
        }
    }
    ids
}

pub(crate) fn map_status(status: &ExtensionStatus) -> HostStatus {
    match status {
        ExtensionStatus::NotInstalled => HostStatus::NotInstalled,
        ExtensionStatus::Installing | ExtensionStatus::Upgrading | ExtensionStatus::Removing => {
            HostStatus::Busy
        }
        ExtensionStatus::Installed(_) => HostStatus::Installed,
    }
}

pub(crate) fn map_event(event: &Event) -> Option<ExtEvent> {
    match event {
        Event::ExtensionInstalled(id) => Some(ExtEvent::Installed(id.to_string())),
        Event::ExtensionUninstalled(id) => Some(ExtEvent::Uninstalled(id.to_string())),
        Event::ExtensionsUpdated => Some(ExtEvent::Updated),
        Event::StartedReloading | Event::ExtensionFailedToLoad(_) => None,
    }
}

/// The one `extension::Event` that says the store is ready again.
pub(crate) fn map_ready(event: &extension::Event) -> Option<ExtEvent> {
    match event {
        extension::Event::ExtensionsInstalledChanged => Some(ExtEvent::Ready),
        _ => None,
    }
}

/// The id as the store wants it, or `None` when its shape is not allowed (it goes into a URL path
/// and a folder name).
pub(crate) fn installable(id: &str) -> Option<Arc<str>> {
    check_extension_id(id).ok().map(|()| Arc::from(id))
}

pub(crate) struct StoreHost(pub Entity<ExtensionStore>);

impl ExtensionHost for StoreHost {
    fn local(&self, cx: &App) -> Option<HostIds> {
        let store = self.0.read(cx);
        // `reload()` queues a sender and the end of the reload clears them: not empty = loading.
        if !store.reload_complete_senders.is_empty() {
            return None;
        }
        Some(sort_ids(
            store
                .installed_extensions()
                .iter()
                .map(|(id, entry)| (&**id, entry.dev)),
            store
                .outstanding_operations()
                .iter()
                .map(|(id, operation)| (&**id, *operation)),
        ))
    }

    fn status(&self, id: &str, cx: &App) -> HostStatus {
        map_status(&self.0.read(cx).extension_status(id))
    }

    fn install(&self, id: &str, cx: &mut App) -> bool {
        let Some(id) = installable(id) else {
            return false;
        };
        self.0.update(cx, |store, cx| {
            store.install_latest_extension(id.clone(), cx);
        });
        // The store adds its operation at once; no operation and not installed means the
        // download address could not be built.
        self.status(&id, cx) != HostStatus::NotInstalled
    }
}

/// The store of the running app, with its two feeds: its events and its changes. `None` when the
/// app has no extension store (every test world).
pub(crate) fn connect(
    cx: &mut Context<SettingsSync>,
) -> Option<(Rc<dyn ExtensionHost>, Vec<Subscription>)> {
    let store = ExtensionStore::try_global(cx)?;
    let events = cx.subscribe(&store, |this, _store, event: &Event, cx| {
        if let Some(event) = map_event(event) {
            this.extension_event(event, cx);
        }
    });
    let changes = cx.observe(&store, |this, _store, cx| this.extensions_changed(cx));
    let mut watch = vec![events, changes];
    if let Some(bus) = ExtensionEvents::try_global(cx) {
        watch.push(
            cx.subscribe(&bus, |this, _bus, event: &extension::Event, cx| {
                if let Some(event) = map_ready(event) {
                    this.extension_event(event, cx);
                }
            }),
        );
    }
    let host: Rc<dyn ExtensionHost> = Rc::new(StoreHost(store));
    Some((host, watch))
}
