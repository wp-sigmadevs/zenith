//! Finds running agent commands from the sandbox they carry, which covers detached children too.

use anyhow::{Context as _, Result};
use std::{
    ffi::{CStr, CString, c_char, c_int},
    os::unix::ffi::OsStrExt as _,
    path::Path,
    ptr,
};

/// Marks a process as an agent command: its profile allows this name, which no service has, and
/// not the other one. Profiles of other programs treat both names alike.
pub(crate) const MARKER_RULE: &str = r#"
; Lets the app find commands that are still running
(allow mach-lookup (global-name "dev.zenith.agent-command"))
"#;
const MARKER: &CStr = c"dev.zenith.agent-command";
const NOT_MARKER: &CStr = c"dev.zenith.agent-command.other";

const FILTER_PATH: c_int = 1;
const FILTER_GLOBAL_NAME: c_int = 2;
const NO_REPORT: c_int = 0x4000_0000;

unsafe extern "C" {
    /// Not in the SDK headers, but exported by libSystem (Chromium uses it too). 0 is allowed.
    fn sandbox_check(pid: libc::pid_t, operation: *const c_char, filter: c_int, ...) -> c_int;
}

fn allowed(pid: libc::pid_t, operation: &CStr, filter: c_int, value: &CStr) -> bool {
    // SAFETY: both strings are NUL-terminated and outlive the call, and each of the filters used
    // here takes exactly one C string.
    unsafe { sandbox_check(pid, operation.as_ptr(), filter | NO_REPORT, value.as_ptr()) == 0 }
}

/// Whether an agent command that is still running may write to one of these existing paths.
pub fn zenith_agent_can_write(paths: &[&Path]) -> Result<bool> {
    let paths = paths
        .iter()
        .map(|path| CString::new(path.as_os_str().as_bytes()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(process_ids()?.into_iter().any(|pid| {
        allowed(pid, c"mach-lookup", FILTER_GLOBAL_NAME, MARKER)
            && !allowed(pid, c"mach-lookup", FILTER_GLOBAL_NAME, NOT_MARKER)
            && paths
                .iter()
                .any(|path| allowed(pid, c"file-write-data", FILTER_PATH, path))
    }))
}

fn process_ids() -> Result<Vec<libc::pid_t>> {
    // SAFETY: with no buffer the call only returns the number of processes.
    let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
    let count = usize::try_from(count).context("counting the running processes")?;
    // Room for processes that start in between.
    let mut ids = vec![0 as libc::pid_t; count + 1024];
    let size = c_int::try_from(std::mem::size_of_val(ids.as_slice()))?;
    // SAFETY: the buffer is valid for `size` bytes.
    let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), size) };
    let count = usize::try_from(count).context("listing the running processes")?;
    anyhow::ensure!(count > 0, "could not list the running processes");
    ids.truncate(count);
    ids.retain(|id| *id > 0);
    Ok(ids)
}
