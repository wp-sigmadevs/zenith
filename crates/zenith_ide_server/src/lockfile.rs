//! Claude Code IDE lock file (`<ide dir>/<port>.lock`).

use rand::{Rng as _, SeedableRng as _, rngs::StdRng};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};
use util::ResultExt as _;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockContent<'a> {
    pub pid: u32,
    pub workspace_folders: Vec<String>,
    pub ide_name: &'a str,
    pub transport: &'a str,
    pub auth_token: &'a str,
}

/// Writes `<dir>/<port>.lock` (0600); see `write_private`.
pub fn write_lockfile(dir: &Path, port: u16, content: &LockContent) -> anyhow::Result<PathBuf> {
    write_private(dir, &format!("{port}.lock"), &serde_json::to_vec(content)?)
}

/// Writes `<dir>/<name>` (0600) through a `create_new` temp file and a rename.
///
/// Creates `dir` with mode 0700 when missing and tightens an existing one. Refuses a symlinked
/// `dir` or target, and a `dir` that another user owns. The token is the only authentication the
/// server has, so every failure here is an error and nothing is written outside `dir`.
///
/// shortcut: the checks use paths, not an open directory handle, so a process that can already
/// write inside `dir` can race them; upgrade to `openat` if the dir ever stops being user-only.
pub fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
    use anyhow::{Context as _, bail};
    use std::io::Write as _;

    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            bail!("{} is a symlink; refusing to write there", dir.display())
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
    if !ours(&meta) {
        bail!("{} belongs to another user", dir.display());
    }
    set_private_dir_mode(dir)?;

    let target = dir.join(name);
    if let Ok(meta) = std::fs::symlink_metadata(&target)
        && meta.file_type().is_symlink()
    {
        bail!("{} is a symlink; refusing to replace it", target.display());
    }

    let suffix = hex::encode(StdRng::from_os_rng().random::<[u8; 8]>());
    let temp = dir.join(format!("{name}.{suffix}.tmp"));
    let result = (|| -> anyhow::Result<()> {
        let mut file = create_private_file(&temp)?;
        file.write_all(bytes)?;
        std::fs::rename(&temp, &target)?;
        Ok(())
    })();
    if let Err(err) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(err).with_context(|| format!("writing {}", target.display()));
    }
    Ok(target)
}

/// Whether the file or directory belongs to the user running this process.
#[cfg(unix)]
fn ours(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    // SAFETY: `getuid` has no preconditions and cannot fail.
    meta.uid() == unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn ours(_: &std::fs::Metadata) -> bool {
    true
}

/// Removes `path` only if it is a regular file of ours (not a symlink) whose whole content is
/// `expected`, so a file someone else wrote or replaced is never deleted.
pub fn remove_private(path: &Path, expected: &[u8]) {
    use std::io::Read as _;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.file_type().is_file() || !ours(&meta) || meta.len() != expected.len() as u64 {
        return;
    }
    let mut found = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(expected.len() as u64 + 1).read_to_end(&mut found));
    if read.is_ok() && crate::token::ct_eq(&found, expected) {
        std::fs::remove_file(path).log_err();
    }
}

const MAX_LOCK_BYTES: u64 = 64 * 1024;

/// Parses `path` as JSON if it is a regular file (not a symlink) of at most 64 KiB.
fn read_lock_json(path: &Path) -> Option<serde_json::Value> {
    use std::io::Read as _;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_LOCK_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_LOCK_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_LOCK_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// Removes `path` only if it is a regular file whose `pid` and `authToken` are ours, so a
/// replaced or foreign lock file is never deleted.
pub fn remove_lockfile(path: &Path, pid: u32, token: &str) {
    let Some(json) = read_lock_json(path) else {
        return;
    };
    let ours = json["pid"].as_u64() == Some(u64::from(pid))
        && json["authToken"]
            .as_str()
            .is_some_and(|found| crate::token::ct_eq(found.as_bytes(), token.as_bytes()));
    if ours {
        let _ = std::fs::remove_file(path);
    }
}

/// Removes `*.lock` files in `dir` that Zenith wrote (`ideName` "Zenith") for a process that is
/// gone. Leaves other IDEs' files, unreadable files and symlinks alone.
pub fn sweep_stale(dir: &Path) {
    if std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension() != Some(OsStr::new("lock")) {
            continue;
        }
        let Some(json) = read_lock_json(&path) else {
            continue;
        };
        let stale = json["ideName"] == "Zenith"
            && json["pid"]
                .as_u64()
                .is_some_and(|pid| u32::try_from(pid).map_or(true, |pid| !pid_alive(pid)));
        if stale {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Whether process `pid` exists. A pid we cannot signal (EPERM) still exists.
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    #[cfg(unix)]
    {
        // SAFETY: signal 0 only checks for existence.
        let alive = unsafe { libc::kill(pid as i32, 0) } == 0;
        alive || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn claude_ide_dir() -> PathBuf {
    ide_dir_from(
        std::env::var_os("CLAUDE_CONFIG_DIR").as_deref(),
        util::paths::home_dir(),
    )
}

/// `$CLAUDE_CONFIG_DIR/ide` when set to a non-empty absolute path, else `<home>/.claude/ide`.
pub fn ide_dir_from(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    match config_dir {
        Some(dir) if !dir.is_empty() && Path::new(dir).is_absolute() => Path::new(dir).join("ide"),
        _ => home.join(".claude").join("ide"),
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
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
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn create_private_file(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}
