//! Path allowlist and extension-id rules (plan UI-56 §4.3, T9).
use std::path::{Component, Path};

#[cfg(test)]
mod tests;

/// Per-file cap (256 KiB), checked before any parse.
pub const MAX_FILE_BYTES: usize = 256 * 1024;
pub const MAX_FILES: usize = 300;
pub const MAX_EXTENSIONS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Settings,
    Keymap,
    Snippet,
    Theme,
    Template,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("This file is not one of the files that sync")]
    NotAllowed,
    #[error("Invalid extension id")]
    BadExtensionId,
    #[error("Too many extensions to sync")]
    TooManyExtensions,
    #[error("The target is outside the settings folder")]
    OutsideConfigDir,
}

/// Longest file name (and extension id) the allowlist takes.
const MAX_NAME_LEN: usize = 96;
const MAX_EXTENSION_ID_LEN: usize = 64;

/// The kind of a synced file, or why its path may not be read or written. Only these paths pass:
/// `settings.json`, `keymap.json`, `snippets/<name>.json`, `themes/<name>.json` and
/// `templates/<name>`, with `<name>` in `[A-Za-z0-9._ -]{1,96}`, not starting with `.` or a
/// space and not ending in a space. No `..`, no `\`, no depth beyond one folder.
pub fn check_path(path: &str) -> Result<FileKind, PathError> {
    let kind = match path {
        "settings.json" => return Ok(FileKind::Settings),
        "keymap.json" => return Ok(FileKind::Keymap),
        _ => path.split_once('/'),
    };
    let Some((folder, name)) = kind else {
        return Err(PathError::NotAllowed);
    };
    let name_ok = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b' ' | b'-'))
        && !name.starts_with(['.', ' '])
        && !name.ends_with(' ');
    if !name_ok {
        return Err(PathError::NotAllowed);
    }
    let has_stem = |extension: &str| name.strip_suffix(extension).is_some_and(|s| !s.is_empty());
    match folder {
        "snippets" if has_stem(".json") => Ok(FileKind::Snippet),
        "themes" if has_stem(".json") => Ok(FileKind::Theme),
        "templates" => Ok(FileKind::Template),
        _ => Err(PathError::NotAllowed),
    }
}

/// `[a-z0-9_-]{1,64}`.
pub fn check_extension_id(id: &str) -> Result<(), PathError> {
    let ok = !id.is_empty()
        && id.len() <= MAX_EXTENSION_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'));
    ok.then_some(()).ok_or(PathError::BadExtensionId)
}

/// At most 200 ids, each valid.
pub fn check_extension_ids<S: AsRef<str>>(ids: &[S]) -> Result<(), PathError> {
    if ids.len() > MAX_EXTENSIONS {
        return Err(PathError::TooManyExtensions);
    }
    ids.iter()
        .try_for_each(|id| check_extension_id(id.as_ref()))
}

/// `resolved_parent` is the canonical parent of a write target (the caller canonicalizes it
/// through `Fs`, which resolves symlinks) and `config_dir` the canonical settings folder. A parent
/// that is a symlink out of the folder resolves to somewhere else and fails here. Comparison is
/// by path component, so `…/zenith-evil` is not under `…/zenith`.
pub fn ensure_within(config_dir: &Path, resolved_parent: &Path) -> Result<(), PathError> {
    let clean = resolved_parent.is_absolute()
        && resolved_parent
            .components()
            .all(|c| !matches!(c, Component::ParentDir | Component::CurDir));
    if clean && resolved_parent.starts_with(config_dir) {
        Ok(())
    } else {
        Err(PathError::OutsideConfigDir)
    }
}
