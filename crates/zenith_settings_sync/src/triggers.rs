//! What starts a sync run (plan UI-56 56.5d): the pure parts. The watcher, the debounce and the
//! queue live in `runtime.rs`, which owns the session.
//!
//! Our own writes fire the watcher too. A change event is dropped when every path it names still
//! holds the bytes the last run read or wrote (`unchanged`); `Sync now`, a rescan and a rerun
//! never take that shortcut. All file reads here block: run them in `background_spawn`.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use crate::{
    backup::PrivateFs,
    files::check_path,
    local_files::{config_root, read_one},
    private_fs::DiskPrivateFs,
    state::sha256_hex,
    sync_settings::SyncSettings,
};

#[cfg(test)]
mod tests;

/// How long the file system batches events (as the settings file watcher does).
pub(crate) const WATCH_LATENCY: Duration = Duration::from_millis(100);

/// Why a run starts. Two triggers waiting in one slot keep the higher rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// A synced file changed; the only one that goes through the echo check.
    Change,
    /// The watcher lost track, or the settings folder itself changed.
    Rescan,
    /// The load finished.
    Startup,
    /// The user asked (`sync_now`).
    Now,
    /// The run before it wrote local files.
    AfterWrites,
    /// An extension was installed or uninstalled here, or the store finished loading; never goes
    /// through the echo check.
    Extensions,
}

impl Trigger {
    fn rank(self) -> u8 {
        match self {
            Self::Change => 0,
            Self::Rescan | Self::Startup | Self::AfterWrites | Self::Extensions => 1,
            Self::Now => 2,
        }
    }

    /// Puts `self` in the slot unless a trigger of a higher rank is already there.
    pub(crate) fn raise(self, slot: &mut Option<Self>) {
        if slot.is_none_or(|waiting| waiting.rank() < self.rank()) {
            *slot = Some(self);
        }
    }

    /// The higher of the two (the first one on a tie).
    pub(crate) fn higher(self, other: Self) -> Self {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }
}

/// Path -> SHA-256 of its exact bytes, as the last run left it. `None` = present but unreadable;
/// a missing key = no file. Never printed.
pub(crate) type Seen = BTreeMap<String, Option<String>>;

/// The sync path of an event below one of the roots, if that file takes part in sync.
pub(crate) fn synced_path(
    event: &Path,
    roots: &[&Path],
    settings: &SyncSettings,
) -> Option<String> {
    let rest = roots
        .iter()
        .find_map(|root| event.strip_prefix(root).ok())?;
    let path = rest
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<Vec<_>>>()?
        .join("/");
    let kind = check_path(&path).ok()?;
    settings.syncs(kind).then_some(path)
}

/// Whether every path still holds what `seen` says (an empty set is unchanged). Anything that
/// cannot be read, a link, or a file the run never saw counts as changed.
pub(crate) fn unchanged(
    fs: &dyn PrivateFs,
    root: &Path,
    paths: &BTreeSet<String>,
    seen: &Seen,
) -> bool {
    paths
        .iter()
        .all(|path| match (read_one(fs, root, path), seen.get(path)) {
            (Ok(None), None) => true,
            (Ok(Some(text)), Some(Some(hash))) => sha256_hex(text.as_str()) == *hash,
            _ => false,
        })
}

/// The echo check on disk: the settings folder is resolved once, any error counts as changed.
pub(crate) fn echo_unchanged(config_dir: &Path, paths: &BTreeSet<String>, seen: &Seen) -> bool {
    let Ok(root) = config_root(config_dir) else {
        return false;
    };
    let Ok(fs) = DiskPrivateFs::new(root.clone()) else {
        return false;
    };
    unchanged(&fs, &root, paths, seen)
}
