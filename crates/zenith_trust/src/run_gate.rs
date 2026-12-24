//! The run gate (UI-09 9.4b): `workspace` calls it before a task is spawned and before a debug
//! session starts, so every route that runs project code (Spawn, Rerun, runnables, F4) stops
//! while the project is restricted. `run.rs` in the title bar and the scratches gate refuse
//! earlier, for their tooltip; this one is the last line behind them.

use gpui::{App, Entity, WeakEntity, Window};
use project::{Project, trusted_worktrees::TrustedWorktrees};
use workspace::{Workspace, security_modal::ZenithRunGate};

pub(crate) fn init(cx: &mut App) {
    cx.set_global(ZenithRunGate(refuse));
}

/// True when running must stop: a worktree of `project` is restricted, or there is no trust
/// store (fail closed, as in the title bar's gate). Opens the trust dialog, deferred: callers
/// can be inside a workspace update, which must not be re-entered.
pub(crate) fn refuse(
    project: &Entity<Project>,
    workspace: &WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let restricted = match TrustedWorktrees::try_get_global(cx) {
        Some(store) => store
            .read(cx)
            .has_restricted_worktrees(&project.read(cx).worktree_store(), cx),
        None => {
            log::warn!("worktree trust state is unavailable: tasks and debug sessions are refused");
            true
        }
    };
    if restricted {
        let workspace = workspace.clone();
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |workspace, cx| {
                    workspace.show_worktree_trust_security_modal(true, window, cx)
                })
                .ok();
        });
    }
    restricted
}
