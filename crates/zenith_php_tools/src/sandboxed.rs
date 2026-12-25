//! Runs a PHP program that a project may have put there, or that loads project code: on
//! macOS in the `sandbox` crate's sandbox. It may read, but not use the network, and may
//! write only what the caller lists.

use anyhow::Result;
use std::{ffi::OsString, path::Path, process::Output};

#[cfg(target_os = "macos")]
pub async fn output(
    program: &Path,
    args: Vec<OsString>,
    env: Vec<(String, String)>,
    current_dir: &Path,
    writable_paths: Vec<sandbox::HostFilesystemLocation>,
) -> Result<Output> {
    use sandbox::{CommandAndArgs, Sandbox, SandboxFsPolicy, SandboxNetPolicy, SandboxPolicy};
    use util::command::Stdio;
    let text = |text: OsString| {
        text.into_string()
            .map_err(|text| anyhow::anyhow!("{text:?} is not valid UTF-8"))
    };
    let mut sandbox = Sandbox::new(SandboxPolicy {
        fs: SandboxFsPolicy::Restricted {
            writable_paths,
            protected_paths: Vec::new(),
            protected_file_names: Vec::new(),
            paths_disallowing_reads: Vec::new(),
            paths_allowing_reads: Vec::new(),
        },
        network: SandboxNetPolicy::Blocked,
        allowed_unix_sockets: Vec::new(),
    })?;
    let command = sandbox
        .wrap(&CommandAndArgs {
            program: text(program.into())?,
            args: args.into_iter().map(text).collect::<Result<_>>()?,
            env: env.into_iter().collect(),
            cwd: Some(current_dir.to_path_buf()),
        })
        .await?;
    // In a session of its own, so without the app's terminal: the sandbox lets a program
    // type into the terminal it was started from.
    let child = util::command::new_command(&command.program)
        .args(&command.args)
        .envs(&command.env)
        .current_dir(current_dir)
        .new_session(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let group = child.id() as libc::pid_t;
    let output = std::pin::pin!(child.output());
    // Declared after `output`, so dropped before it: the id is still the program's then.
    let mut group = KillOnDrop(Some(group));
    let output = output.await?;
    group.0 = None;
    // `sandbox` owns the policy file, so it stays until the command has ended.
    drop(sandbox);
    Ok(output)
}

/// Kills the program and what it started when the run is dropped before it ended.
#[cfg(target_os = "macos")]
struct KillOnDrop(Option<libc::pid_t>);

#[cfg(target_os = "macos")]
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            // SAFETY: only sends a signal.
            unsafe { libc::killpg(group, libc::SIGKILL) };
        }
    }
}

// ponytail: no sandbox off macOS, the only system Zenith ships for. A Linux build needs
// a `bwrap` that works, or a way to tell the user that the tools can't run.
#[cfg(not(target_os = "macos"))]
pub async fn output(
    program: &Path,
    args: Vec<OsString>,
    env: Vec<(String, String)>,
    current_dir: &Path,
    _writable_paths: Vec<sandbox::HostFilesystemLocation>,
) -> Result<Output> {
    Ok(util::command::new_command(program)
        .args(args)
        .envs(env)
        .current_dir(current_dir)
        .kill_on_drop(true)
        .output()
        .await?)
}
