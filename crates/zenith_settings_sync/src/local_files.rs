//! Reads the local files that sync (plan UI-56 56.5c-1).
//!
//! `config_root` canonicalises the settings folder once per run; below it nothing may be a link
//! (`DiskPrivateFs` refuses a linked folder and opens files with `O_NOFOLLOW`). A file that cannot
//! be read stays in the result as `Skipped`, never as absent, so a caller cannot mistake it for a
//! deleted file and remove its remote copy.
//!
//! These calls block: run them on a background thread, never on the UI thread.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{
    backup::{FsError, PrivateFs},
    engine::Redacted,
    files::{FileKind, MAX_FILE_BYTES, MAX_FILES, check_path},
    sync_settings::SyncSettings,
};

#[cfg(all(test, unix))]
mod tests;

/// Why one local file is not read this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LocalSkip {
    #[error("The file is larger than the limit")]
    TooLarge,
    #[error("The file is not UTF-8 text")]
    NotUtf8,
    /// A link, a folder, a FIFO or another special file, or a read error.
    #[error("The file cannot be read ({0})")]
    Unreadable(FsError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalFile {
    Text(Redacted),
    Skipped(LocalSkip),
}

/// The local files of this run. Keys are sync paths (`settings.json`, `snippets/php.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalFiles {
    pub files: BTreeMap<String, LocalFile>,
    /// Folders that could not be listed (a linked `snippets/`, say). Their files are unknown.
    pub skipped_folders: Vec<(FileKind, FsError)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LocalReadError {
    #[error("Too many files to sync")]
    TooManyFiles,
    /// The settings folder is missing or no longer a real folder: reading nothing from it would
    /// look like every file was deleted.
    #[error("The settings folder cannot be read ({0})")]
    RootGone(FsError),
}

/// The canonical settings folder: a linked folder is followed once, here.
pub fn config_root(config_dir: &Path) -> Result<PathBuf, FsError> {
    let io = |error: std::io::Error| FsError(error.kind());
    let root = std::fs::canonicalize(config_dir).map_err(io)?;
    if !std::fs::metadata(&root).map_err(io)?.is_dir() {
        return Err(FsError(ErrorKind::InvalidInput));
    }
    Ok(root)
}

/// One file under `root`: `Ok(None)` when it does not exist.
pub(crate) fn read_one(
    fs: &dyn PrivateFs,
    root: &Path,
    path: &str,
) -> Result<Option<Redacted>, LocalSkip> {
    let bytes = fs
        .read_private(&root.join(path), MAX_FILE_BYTES)
        .map_err(LocalSkip::Unreadable)?;
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    if bytes.len() > MAX_FILE_BYTES {
        return Err(LocalSkip::TooLarge);
    }
    String::from_utf8(bytes)
        .map(|text| Some(Redacted::new(text)))
        .map_err(|_| LocalSkip::NotUtf8)
}

fn read_into(files: &mut BTreeMap<String, LocalFile>, fs: &dyn PrivateFs, root: &Path, path: &str) {
    let file = match read_one(fs, root, path) {
        Ok(Some(text)) => LocalFile::Text(text),
        Ok(None) => return,
        Err(skip) => LocalFile::Skipped(skip),
    };
    files.insert(path.to_string(), file);
}

/// Reads `settings.json`, `keymap.json` and the files of `snippets/` and `themes/`, for the kinds
/// that `settings` syncs. Templates never sync. A listed name that fails `check_path` is ignored.
/// More than `MAX_FILES` files is refused before the listed ones are read. A root that is gone is
/// an error, never an empty result.
pub fn read_local(
    fs: &dyn PrivateFs,
    root: &Path,
    settings: &SyncSettings,
) -> Result<LocalFiles, LocalReadError> {
    fs.list_dir(root).map_err(LocalReadError::RootGone)?;
    let mut found = LocalFiles::default();
    for (path, kind) in [
        ("settings.json", FileKind::Settings),
        ("keymap.json", FileKind::Keymap),
    ] {
        if settings.syncs(kind) {
            read_into(&mut found.files, fs, root, path);
        }
    }
    let mut listed = Vec::new();
    for (folder, kind) in [("snippets", FileKind::Snippet), ("themes", FileKind::Theme)] {
        if !settings.syncs(kind) {
            continue;
        }
        match fs.list_dir(&root.join(folder)) {
            Ok(names) => listed.extend(
                names
                    .into_iter()
                    .map(|name| format!("{folder}/{name}"))
                    .filter(|path| check_path(path) == Ok(kind)),
            ),
            Err(FsError(ErrorKind::NotFound)) => {}
            Err(error) => found.skipped_folders.push((kind, error)),
        }
    }
    if found.files.len() + listed.len() > MAX_FILES {
        return Err(LocalReadError::TooManyFiles);
    }
    for path in &listed {
        read_into(&mut found.files, fs, root, path);
    }
    Ok(found)
}

/// Every spelling whose ASCII-lowercase form is shared with a different spelling. Paths are ASCII
/// once they pass `check_path`. The same spelling twice is not a clash.
pub fn case_clashes<'a>(paths: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let mut groups: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for path in paths {
        groups
            .entry(path.to_ascii_lowercase())
            .or_default()
            .insert(path);
    }
    groups
        .into_values()
        .filter(|spellings| spellings.len() > 1)
        .flatten()
        .map(str::to_string)
        .collect()
}
