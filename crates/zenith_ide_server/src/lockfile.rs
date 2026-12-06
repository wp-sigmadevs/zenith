//! Claude Code IDE lock file (`<ide dir>/<port>.lock`).

use rand::{Rng as _, SeedableRng as _, rngs::StdRng};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockContent<'a> {
    pub pid: u32,
    pub workspace_folders: Vec<String>,
    pub ide_name: &'a str,
    pub transport: &'a str,
    pub auth_token: &'a str,
}

/// Writes `<dir>/<port>.lock` (0600) through a `create_new` temp file and a rename.
///
/// Creates `dir` with mode 0700 when missing and tightens an existing one. Refuses a symlinked
/// `dir` or target. The token is the only authentication the server has, so every failure here
/// is an error and nothing is written outside `dir`.
///
/// shortcut: the checks use paths, not an open directory handle, so a process that can already
/// write inside `dir` can race them; upgrade to `openat` if the dir ever stops being user-only.
pub fn write_lockfile(dir: &Path, port: u16, content: &LockContent) -> anyhow::Result<PathBuf> {
    use anyhow::{Context as _, bail};
    use std::io::Write as _;

    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            bail!("{} is a symlink; refusing to write a lock file there", dir.display())
        }
        Ok(meta) if !meta.is_dir() => bail!("{} is not a directory", dir.display()),
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => create_private_dir(dir)?,
        Err(err) => return Err(err).with_context(|| format!("checking {}", dir.display())),
    }
    // Re-check after creation, and tighten a directory someone else made loosely.
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        bail!("{} is not a plain directory", dir.display());
    }
    set_private_dir_mode(dir)?;

    let target = dir.join(format!("{port}.lock"));
    if let Ok(meta) = std::fs::symlink_metadata(&target)
        && meta.file_type().is_symlink()
    {
        bail!("{} is a symlink; refusing to replace it", target.display());
    }

    let suffix = hex::encode(StdRng::from_os_rng().random::<[u8; 8]>());
    let temp = dir.join(format!("{port}.lock.{suffix}.tmp"));
    let result = (|| -> anyhow::Result<()> {
        let mut file = create_private_file(&temp)?;
        file.write_all(&serde_json::to_vec(content)?)?;
        file.sync_all()?;
        std::fs::rename(&temp, &target)?;
        Ok(())
    })();
    if let Err(err) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(err).with_context(|| format!("writing {}", target.display()));
    }
    Ok(target)
}

/// Removes `path` only if it is a regular file, never a symlink or anything else.
pub fn remove_lockfile(path: &Path) {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file()) {
        let _ = std::fs::remove_file(path);
    }
}

pub fn claude_ide_dir() -> PathBuf {
    ide_dir_from(std::env::var_os("CLAUDE_CONFIG_DIR").as_deref(), util::paths::home_dir())
}

/// `$CLAUDE_CONFIG_DIR/ide` when set and non-empty, else `<home>/.claude/ide`.
pub fn ide_dir_from(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    match config_dir {
        Some(dir) if !dir.is_empty() => Path::new(dir).join("ide"),
        _ => home.join(".claude").join("ide"),
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(unix)]
fn set_private_dir_mode(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_private_dir_mode(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn create_private_file(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

#[cfg(not(unix))]
fn create_private_file(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}
