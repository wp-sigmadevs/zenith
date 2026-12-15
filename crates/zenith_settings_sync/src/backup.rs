//! Backups of local files before a pull changes or deletes them (plan UI-56 T10, S6, 56.3).
//!
//! `data_dir()/settings_sync/backups/<utc-stamp>/<path>`; the last 20 runs are kept. Backups hold
//! secrets, so directories are 0700 and files 0600. The file system is a trait so this stays
//! pure; the runtime implements it over `std::fs` in `private_fs.rs` (`DiskPrivateFs`).
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};

use crate::files::{PathError, check_path};

#[cfg(test)]
pub(crate) mod tests;

pub const KEEP_RUNS: usize = 20;

/// A failed file operation. Only the kind is kept: the message of an `io::Error` can carry paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("File operation failed ({0:?})")]
pub struct FsError(pub std::io::ErrorKind);

/// What backups and the state file need from a file system.
///
/// Contract for implementations (the runtime, 56.5), because backups and state hold secrets:
/// - `write_private` creates the file with mode 0600 at open time (never write, then `chmod`),
///   replaces atomically, and does not follow a symlink at the target.
/// - `create_dir_private` makes every missing directory 0700; an existing directory is tightened
///   to 0700, not left as it was.
/// - `remove_dir_all` must not traverse symlinks (remove the link, not what it points to).
/// - Errors carry only an `ErrorKind` (`FsError`), never a path or file text.
pub trait PrivateFs {
    /// Creates the directory and its parents with mode 0700.
    fn create_dir_private(&self, path: &Path) -> Result<(), FsError>;
    /// Writes the file (replacing it) with mode 0600.
    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError>;
    /// Names of the entries directly inside the directory.
    fn list_dir(&self, path: &Path) -> Result<Vec<String>, FsError>;
    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError>;
    /// At most `max + 1` bytes of a regular file; `Ok(None)` if missing. Never follows a symlink,
    /// never blocks on a FIFO.
    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError>;
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupError {
    #[error("Invalid backup name")]
    BadStamp,
    #[error("A backup with this name already exists")]
    StampInUse,
    #[error(transparent)]
    Path(#[from] PathError),
    #[error(transparent)]
    Fs(#[from] FsError),
}

/// `YYYYMMDDTHHMMSSZ`; sorts oldest first.
pub fn is_stamp(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 16
        && bytes.iter().enumerate().all(|(i, b)| match i {
            8 => *b == b'T',
            15 => *b == b'Z',
            _ => b.is_ascii_digit(),
        })
}

/// The moment a stamp names, or `None` for a name that is not a stamp or not a real date and time.
fn parse_stamp(name: &str) -> Option<DateTime<Utc>> {
    if !is_stamp(name) {
        return None;
    }
    let part = |from: usize, to: usize| -> Option<u32> { name.get(from..to)?.parse().ok() };
    let date = NaiveDate::from_ymd_opt(i32::try_from(part(0, 4)?).ok()?, part(4, 6)?, part(6, 8)?)?;
    Some(
        date.and_hms_opt(part(9, 11)?, part(11, 13)?, part(13, 15)?)?
            .and_utc(),
    )
}

/// The stamp for a new run: `now` cut to whole seconds, moved to one second after the newest
/// existing stamp when that is not earlier, so a run never meets `StampInUse` and stamps keep
/// sorting oldest first. `None` if the result is not a stamp (the year would pass 9999).
pub fn next_stamp(now: DateTime<Utc>, existing: &[String]) -> Option<String> {
    let now = DateTime::from_timestamp(now.timestamp(), 0)?;
    let after_newest = existing
        .iter()
        .filter_map(|name| parse_stamp(name))
        .max()
        .and_then(|newest| newest.checked_add_signed(TimeDelta::seconds(1)));
    let stamp = after_newest.map_or(now, |later| later.max(now));
    let text = stamp.format("%Y%m%dT%H%M%SZ").to_string();
    is_stamp(&text).then_some(text)
}

/// Copies `files` (relative path, old bytes) to `root/<stamp>/<path>`, then removes the oldest
/// runs beyond `KEEP_RUNS`. Only entries named like a stamp are ever removed. Call it before the
/// first write of a run. Returns the run directory.
pub fn backup_files(
    fs: &dyn PrivateFs,
    root: &Path,
    stamp: &str,
    files: &[(&str, &[u8])],
) -> Result<PathBuf, BackupError> {
    if !is_stamp(stamp) {
        return Err(BackupError::BadStamp);
    }
    for (path, _) in files {
        check_path(path)?;
    }
    fs.create_dir_private(root)?;
    if fs.list_dir(root)?.iter().any(|name| name == stamp) {
        return Err(BackupError::StampInUse);
    }
    let run = root.join(stamp);
    fs.create_dir_private(&run)?;
    for (path, bytes) in files {
        let target = run.join(path);
        if let Some(parent) = target.parent() {
            fs.create_dir_private(parent)?;
        }
        fs.write_private(&target, bytes)?;
    }
    let mut runs: Vec<String> = fs
        .list_dir(root)?
        .into_iter()
        .filter(|name| is_stamp(name) && name != stamp)
        .collect();
    runs.sort();
    let excess = (runs.len() + 1).saturating_sub(KEEP_RUNS);
    for old in runs.iter().take(excess) {
        fs.remove_dir_all(&root.join(old))?;
    }
    Ok(run)
}
