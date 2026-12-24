//! Writes pulled files to the settings folder, after a backup (plan UI-56 56.5c-1).
//!
//! Order: check every path, re-read each file and leave alone any that changed since the run read
//! it, back up the current bytes of the rest in one run, then write or delete. A backup error
//! stops the run before anything is written.
//!
//! These calls block: run them on a background thread, never on the UI thread.
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::{
    backup::{BackupError, FsError, PrivateFs, backup_files, next_stamp},
    engine::Redacted,
    files::{FileKind, PathError, check_path},
    local_files::read_one,
};

#[cfg(all(test, unix))]
mod tests;

#[derive(Debug, Clone, Copy)]
pub enum LocalOp<'a> {
    Write(&'a Redacted),
    Delete,
    /// Keep the local file, but copy it into the backup run (a conflict resolved for the remote).
    BackupOnly,
}

#[derive(Debug, Clone, Copy)]
pub struct LocalChange<'a> {
    pub path: &'a str,
    /// What `read_local` read this run; `None` = the file was absent.
    pub expected: Option<&'a Redacted>,
    pub op: LocalOp<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub backup_dir: Option<PathBuf>,
    /// Paths written, deleted or backed up.
    pub done: Vec<String>,
    /// Paths that differed from `expected` on disk: left alone.
    pub changed: Vec<String>,
}

/// Display texts show only paths that passed `check_path` and error kinds.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Path(#[from] PathError),
    #[error(transparent)]
    Backup(#[from] BackupError),
    #[error("Could not update {path} ({error})")]
    Write {
        path: String,
        /// Paths already updated before the failure.
        done: Vec<String>,
        /// The backup run made before the first write, if any.
        backup_dir: Option<PathBuf>,
        error: FsError,
    },
}

pub fn apply_local(
    config: &dyn PrivateFs,
    config_root: &Path,
    backups: &dyn PrivateFs,
    backups_root: &Path,
    now: DateTime<Utc>,
    changes: &[LocalChange<'_>],
) -> Result<Applied, ApplyError> {
    for change in changes {
        // Templates never sync, so nothing may write or delete one.
        if check_path(change.path)? == FileKind::Template {
            return Err(PathError::NotAllowed.into());
        }
    }

    // Keep a change only if the file still is what the run read.
    let mut kept = Vec::new();
    let mut changed = Vec::new();
    for change in changes {
        match read_one(config, config_root, change.path) {
            Ok(current) if current.as_ref() == change.expected => kept.push((change, current)),
            _ => changed.push(change.path.to_string()),
        }
    }

    let to_back_up: Vec<(&str, &[u8])> = kept
        .iter()
        .filter_map(|(change, current)| Some((change.path, current.as_ref()?.as_str().as_bytes())))
        .collect();
    let backup_dir = if to_back_up.is_empty() {
        None
    } else {
        let existing = match backups.list_dir(backups_root) {
            Ok(names) => names,
            Err(FsError(std::io::ErrorKind::NotFound)) => Vec::new(),
            Err(error) => return Err(BackupError::Fs(error).into()),
        };
        let stamp = next_stamp(now, &existing).ok_or(BackupError::BadStamp)?;
        Some(backup_files(backups, backups_root, &stamp, &to_back_up)?)
    };

    let mut done = Vec::new();
    for (change, _) in &kept {
        let target = config_root.join(change.path);
        let result = match change.op {
            LocalOp::Write(text) => write_file(config, &target, text),
            LocalOp::Delete => config.remove_dir_all(&target),
            LocalOp::BackupOnly => Ok(()),
        };
        match result {
            Ok(()) => done.push(change.path.to_string()),
            Err(error) => {
                return Err(ApplyError::Write {
                    path: change.path.to_string(),
                    done,
                    backup_dir,
                    error,
                });
            }
        }
    }
    Ok(Applied {
        backup_dir,
        done,
        changed,
    })
}

/// A missing folder is made once (0700) and the write tried again; existing folders keep their
/// mode.
fn write_file(config: &dyn PrivateFs, target: &Path, text: &Redacted) -> Result<(), FsError> {
    let bytes = text.as_str().as_bytes();
    match config.write_private(target, bytes) {
        Err(FsError(std::io::ErrorKind::NotFound)) => {
            if let Some(parent) = target.parent() {
                config.create_dir_private(parent)?;
            }
            config.write_private(target, bytes)
        }
        result => result,
    }
}
