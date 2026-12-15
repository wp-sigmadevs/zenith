//! The real `PrivateFs`: backups and the state file on disk (plan UI-56 56.5a-2a).
//!
//! Everything lives under one root (`data_dir()/settings_sync`). A path outside the root, or one
//! that passes through a symlink below it, is refused with `InvalidInput`; real I/O errors keep
//! their own kind. Errors carry only an `ErrorKind`, never a path.
//!
//! The settings folder itself is also read and written through this type (`local_files`, `apply`),
//! rooted at the canonical config folder (`config_root`), so a link below it is refused.
//!
//! These calls block: run them on a background thread, never on the UI thread.
//!
//! shortcut: the checks use paths, not an open directory handle, so a process that can already
//! write inside the root can race them. Only a same-user process can, and the threat model (§3)
//! puts that out of scope; upgrade to `openat` if that changes.
use std::{
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

use crate::backup::{FsError, PrivateFs};

/// `PrivateFs` over the real disk, confined to `root`.
#[derive(Debug, Clone)]
pub struct DiskPrivateFs {
    root: PathBuf,
}

fn invalid() -> FsError {
    FsError(ErrorKind::InvalidInput)
}

fn io(error: std::io::Error) -> FsError {
    FsError(error.kind())
}

fn has_dot_components(path: &Path) -> bool {
    path.components()
        .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
}

impl DiskPrivateFs {
    /// `root` must be absolute and free of `.` and `..`.
    pub fn new(root: PathBuf) -> Result<Self, FsError> {
        if cfg!(not(unix)) {
            return Err(FsError(ErrorKind::Unsupported));
        }
        if !root.is_absolute() || has_dot_components(&root) {
            return Err(invalid());
        }
        Ok(Self { root })
    }

    /// The part of `path` below the root. Absolute, no `.`/`..`, and under the root by component.
    #[cfg(unix)]
    fn below(&self, path: &Path) -> Result<PathBuf, FsError> {
        if !path.is_absolute() || has_dot_components(path) {
            return Err(invalid());
        }
        Ok(path
            .strip_prefix(&self.root)
            .map_err(|_| invalid())?
            .to_path_buf())
    }

    /// The root and every directory below it down to `rel_dir` must be real directories. Checks
    /// start at the root and never look above it.
    #[cfg(unix)]
    fn check_dirs(&self, rel_dir: &Path) -> Result<(), FsError> {
        let mut current = self.root.clone();
        real_dir(&current)?;
        for part in rel_dir.components() {
            current.push(part);
            real_dir(&current)?;
        }
        Ok(())
    }

    /// The parent directory (relative to the root) and file name of a leaf below the root.
    #[cfg(unix)]
    fn split_leaf(&self, path: &Path) -> Result<(PathBuf, std::ffi::OsString), FsError> {
        let rel = self.below(path)?;
        let name = rel.file_name().ok_or_else(invalid)?.to_os_string();
        let parent = rel.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok((parent, name))
    }
}

#[cfg(unix)]
fn real_dir(path: &Path) -> Result<(), FsError> {
    let meta = std::fs::symlink_metadata(path).map_err(io)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(unix)]
impl PrivateFs for DiskPrivateFs {
    fn create_dir_private(&self, path: &Path) -> Result<(), FsError> {
        use std::fs::{DirBuilder, Permissions};
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};

        let rel = self.below(path)?;
        let mut current = self.root.clone();
        let mut chain = vec![current.clone()];
        for part in rel.components() {
            current.push(part);
            chain.push(current.clone());
        }
        for dir in &chain {
            match std::fs::symlink_metadata(dir) {
                Ok(_) => real_dir(dir)?,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    // Not recursive: a missing parent is an error, never a silent mkdir -p.
                    DirBuilder::new().mode(0o700).create(dir).map_err(io)?;
                    real_dir(dir)?;
                }
                Err(error) => return Err(io(error)),
            }
            std::fs::set_permissions(dir, Permissions::from_mode(0o700)).map_err(io)?;
        }
        Ok(())
    }

    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        use ring::rand::{SecureRandom as _, SystemRandom};
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;

        let (parent, name) = self.split_leaf(path)?;
        self.check_dirs(&parent)?;
        let dir = self.root.join(&parent);
        let target = dir.join(&name);
        match std::fs::symlink_metadata(&target) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => return Err(invalid()),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(io(error)),
        }

        let mut random = [0u8; 8];
        SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| FsError(ErrorKind::Other))?;
        let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut temp_name = std::ffi::OsString::from(".");
        temp_name.push(&name);
        temp_name.push(format!(".{suffix}.tmp"));
        let temp = dir.join(temp_name);

        let result = (|| -> Result<(), FsError> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&temp)
                .map_err(io)?;
            file.write_all(bytes).map_err(io)?;
            std::fs::rename(&temp, &target).map_err(io)
        })();
        if result.is_err() {
            std::fs::remove_file(&temp).ok();
        }
        result
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<String>, FsError> {
        let rel = self.below(path)?;
        self.check_dirs(&rel)?;
        let mut names = Vec::new();
        for entry in std::fs::read_dir(self.root.join(&rel)).map_err(io)? {
            if let Ok(name) = entry.map_err(io)?.file_name().into_string() {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError> {
        let (parent, name) = self.split_leaf(path)?;
        match self.check_dirs(&parent) {
            Ok(()) => {}
            // Nothing to remove: idempotent, like a missing leaf.
            Err(FsError(ErrorKind::NotFound)) => return Ok(()),
            Err(error) => return Err(error),
        }
        let target = self.root.join(&parent).join(name);
        match std::fs::symlink_metadata(&target) {
            // A directory is removed with its contents (std does not follow symlinks inside).
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&target).map_err(io),
            // A symlink (the link only, never what it points to), a regular file, a FIFO or a
            // socket is unlinked and never opened, so a stray entry cannot block the prune.
            Ok(_) => std::fs::remove_file(&target).map_err(io),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io(error)),
        }
    }

    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError> {
        use std::io::Read as _;
        use std::os::unix::fs::OpenOptionsExt as _;

        let (parent, name) = self.split_leaf(path)?;
        match self.check_dirs(&parent) {
            Ok(()) => {}
            Err(FsError(ErrorKind::NotFound)) => return Ok(None),
            Err(error) => return Err(error),
        }
        // O_NOFOLLOW refuses a symlink; O_NONBLOCK keeps a FIFO from blocking the open.
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.root.join(&parent).join(name))
        {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(libc::ELOOP | libc::ENXIO | libc::EOPNOTSUPP)
                ) =>
            {
                return Err(invalid());
            }
            Err(error) => return Err(io(error)),
        };
        if !file.metadata().map_err(io)?.is_file() {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        file.take((max as u64).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(io)?;
        Ok(Some(bytes))
    }
}

#[cfg(not(unix))]
impl PrivateFs for DiskPrivateFs {
    fn create_dir_private(&self, _: &Path) -> Result<(), FsError> {
        Err(FsError(ErrorKind::Unsupported))
    }

    fn write_private(&self, _: &Path, _: &[u8]) -> Result<(), FsError> {
        Err(FsError(ErrorKind::Unsupported))
    }

    fn list_dir(&self, _: &Path) -> Result<Vec<String>, FsError> {
        Err(FsError(ErrorKind::Unsupported))
    }

    fn remove_dir_all(&self, _: &Path) -> Result<(), FsError> {
        Err(FsError(ErrorKind::Unsupported))
    }

    fn read_private(&self, _: &Path, _: usize) -> Result<Option<Vec<u8>>, FsError> {
        Err(FsError(ErrorKind::Unsupported))
    }
}

#[cfg(all(test, unix))]
mod tests;
