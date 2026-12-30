//! Starts PHPCS, PHPStan and PHPCBF. They come from the project's `vendor/bin` and
//! load its rulesets, so what runs is project code: on macOS it runs in the `sandbox`
//! crate's sandbox. It may read, but not use the network, and may write only its own
//! scratch folder and, for PHPCBF, the file being fixed.

use anyhow::{Context as _, Result};
use std::{
    ffi::OsString,
    hash::{Hash as _, Hasher as _},
    path::{Path, PathBuf},
    process::Output,
    time::Duration,
};
use util::ResultExt as _;

/// The project's folder for these tools, in Zenith's cache. The tools can't write
/// here, only in its [`scratch_dir`].
fn tools_dir(root: &Path) -> PathBuf {
    #[cfg(test)]
    let caches = std::env::temp_dir().join("zenith-inspections-tests");
    #[cfg(not(test))]
    let caches = paths::temp_dir().join("php-tools");
    let mut hasher = std::hash::DefaultHasher::new();
    root.hash(&mut hasher);
    caches.join(format!("{:016x}", hasher.finish()))
}

/// The tools' `TMPDIR`. Kept between runs, since PHPStan's cache is in it; one per
/// project, so one project's code can't change what another project's tools load.
pub(crate) fn scratch_dir(root: &Path) -> PathBuf {
    tools_dir(root).join("tmp")
}

/// Makes the scratch folder. A tool can replace the folder itself with a symlink,
/// which the next run must not follow.
fn create_scratch_dir(root: &Path) -> std::io::Result<PathBuf> {
    let tools = tools_dir(root);
    std::fs::create_dir_all(&tools)?;
    // The real path of the part no tool can write, so nothing below it is resolved.
    let scratch = std::fs::canonicalize(&tools)?.join("tmp");
    match std::fs::symlink_metadata(&scratch) {
        Ok(metadata) if metadata.is_dir() => return Ok(scratch),
        Ok(_) => std::fs::remove_file(&scratch)?,
        Err(_) => {}
    }
    match std::fs::create_dir(&scratch) {
        // Another run made it first.
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(scratch),
    }
}

/// A PHPStan config that includes the project's `config` and moves the cache to the
/// scratch folder: a project's own `tmpDir` is often in the project, where the
/// sandbox stops PHPStan with an error.
pub(crate) fn phpstan_config(root: &Path, config: &Path) -> Result<PathBuf> {
    let tools = tools_dir(root);
    std::fs::create_dir_all(&tools)?;
    // Neon's double-quoted strings take JSON escapes.
    let text = format!(
        "includes:\n    - {}\nparameters:\n    tmpDir: {}\n",
        serde_json::to_string(config)?,
        serde_json::to_string(&scratch_dir(root).join("phpstan"))?,
    );
    let path = tools.join("phpstan.neon");
    // PHPStan's cache depends on this path, so it stays the same; the rename keeps a
    // run beside this one from reading half a file.
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        let mut file = tempfile::NamedTempFile::new_in(&tools)?;
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        file.persist(&path)?;
    }
    Ok(path)
}

/// Removes the copy folders a crash or a quit left, a day old or more. Links are
/// neither followed nor removed.
fn remove_stale_copies(tools: &Path) -> std::io::Result<()> {
    const STALE: Duration = Duration::from_secs(24 * 60 * 60);
    for entry in std::fs::read_dir(tools)?.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("fix-") {
            continue;
        }
        // The entry's own metadata, not that of what a link points to.
        let stale = entry.metadata().is_ok_and(|metadata| {
            metadata.is_dir()
                && metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.elapsed().ok())
                    .is_some_and(|age| age > STALE)
        });
        if stale {
            std::fs::remove_dir_all(entry.path()).log_err();
        }
    }
    Ok(())
}

/// A new folder for the copy a fix works on. The tools can write the copy but not the
/// folder, so they can't put a link in the place of one.
pub(crate) fn copy_dir(root: &Path) -> std::io::Result<tempfile::TempDir> {
    let tools = tools_dir(root);
    std::fs::create_dir_all(&tools)?;
    remove_stale_copies(&tools)?;
    tempfile::Builder::new()
        .prefix("fix-")
        .tempdir_in(std::fs::canonicalize(&tools)?)
}

/// `file`'s real path, if it is the file its name says. A project's code could make
/// `a.php` a symlink to any file, and writing to it would then change that one.
pub(crate) fn unlinked(root: &Path, file: &Path) -> Result<PathBuf> {
    let name = file
        .strip_prefix(root)
        .context("the file is outside the project folder")?;
    let expected = std::fs::canonicalize(root)?.join(name);
    anyhow::ensure!(
        std::fs::canonicalize(file)? == expected,
        "the file is a symlink or in a linked folder; open the original file instead"
    );
    Ok(expected)
}

/// Runs `program` in `root` to its end. `writable` is the one project file it may change.
pub(crate) async fn output(
    program: &Path,
    args: Vec<OsString>,
    root: &Path,
    writable: Option<&Path>,
) -> Result<Output> {
    output_in(program, args, root, root, writable).await
}

/// [`output`], with the `writable` file under `base` instead of under `root`.
#[cfg(target_os = "macos")]
pub(crate) async fn output_in(
    program: &Path,
    args: Vec<OsString>,
    root: &Path,
    base: &Path,
    writable: Option<&Path>,
) -> Result<Output> {
    use sandbox::HostFilesystemLocation;
    let scratch = create_scratch_dir(root).context("making the tools' scratch folder")?;
    // `reopen` takes these paths as they are: what a tool put in their place since is
    // not followed, and the sandbox then denies the write.
    let mut writable_paths = vec![HostFilesystemLocation::reopen(&scratch, &scratch)?];
    if let Some(file) = writable {
        writable_paths.push(HostFilesystemLocation::reopen(file, unlinked(base, file)?)?);
    }
    let scratch = scratch
        .into_os_string()
        .into_string()
        .map_err(|scratch| anyhow::anyhow!("{scratch:?} is not valid UTF-8"))?;
    let env = vec![("TMPDIR".to_string(), scratch)];
    zenith_php_tools::sandboxed::output(program, args, env, root, writable_paths).await
}

// ponytail: no sandbox off macOS, the only system Zenith ships for. A Linux build needs
// a `bwrap` that works, or a way to tell the user that the tools can't run.
#[cfg(not(target_os = "macos"))]
pub(crate) async fn output_in(
    program: &Path,
    args: Vec<OsString>,
    root: &Path,
    _base: &Path,
    _writable: Option<&Path>,
) -> Result<Output> {
    let scratch = create_scratch_dir(root).context("making the tools' scratch folder")?;
    Ok(util::command::new_command(program)
        .args(args)
        .env("TMPDIR", scratch)
        .current_dir(root)
        .kill_on_drop(true)
        .output()
        .await?)
}
