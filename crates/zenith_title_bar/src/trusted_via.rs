//! UI-09 9.3b (ii, iii): withdrawing the saved trust that covers an open project, then
//! restarting. The title-bar chip and popover (`restricted.rs`) call it through
//! `RevokeTrustedVia`. Nothing here trusts a folder.

use std::path::Path;

use gpui::{App, Entity, PromptLevel, WeakEntity, Window, actions};
use project::project_settings::ProjectSettings;
use project::worktree_store::WorktreeStore;
use project::{Project, trusted_worktrees::TrustSource, trusted_worktrees::TrustedWorktrees};
use settings::Settings as _;
use util::paths::PathExt as _;
use workspace::{Toast, Workspace, notifications::NotificationId, security_modal};

actions!(
    zenith_title_bar,
    [
        /// Revoke the saved trust of the folder that covers this project, then restart.
        RevokeTrustedVia
    ]
);

const REVOKE: &str = "Revoke and Restart";
const CANCEL: &str = "Cancel";

/// Marks the "could not save" toast.
pub(crate) struct RevokeFailed;

/// Marks the "nothing was revoked" toast (the store refused: trust-all is on).
pub(crate) struct RevokeRefused;

/// The saved trust covering this project, read live from the trust store on every call.
/// `None` for a remote project (its trust is kept on the host), or when nothing above a visible
/// folder grants trust.
pub(crate) fn source(project: &Entity<Project>, cx: &App) -> Option<TrustSource> {
    let project = project.read(cx);
    if !project.is_local() {
        return None;
    }
    let trusted_worktrees = TrustedWorktrees::try_get_global(cx)?.read(cx);
    let store = project.worktree_store();
    project
        .visible_worktrees(cx)
        .find_map(|worktree| trusted_worktrees.trusted_via(&store, worktree.read(cx).id(), cx))
}

/// The folder as the user knows it: `~/Sites/shop`.
pub(crate) fn via_label(path: &Path) -> String {
    path.compact().display().to_string()
}

pub(crate) fn prompt_message(path: &Path) -> String {
    format!("Revoke trust for {}?", via_label(path))
}

pub(crate) const PROMPT_DETAIL: &str = "Projects in this folder, including ones you trusted one by one, open in Restricted Mode. Zenith restarts to turn their project features off. If you cancel the restart, project features stay on until Zenith restarts.";

pub(crate) fn failure_message(path: &Path) -> String {
    format!(
        "Could not save the revoke for {}, so Zenith did not restart. Projects in it are restricted for now but may be trusted again after a restart.",
        via_label(path)
    )
}

pub(crate) const REFUSED_MESSAGE: &str =
    "Trust is set to all projects, so nothing was revoked and Zenith did not restart.";

/// Asks, then revokes `source` and saves it before restarting. A cancelled prompt does nothing;
/// a revoke that was refused or not saved shows a toast and does not restart.
pub(crate) fn revoke(
    workspace: WeakEntity<Workspace>,
    store: Entity<WorktreeStore>,
    source: TrustSource,
    window: &mut Window,
    cx: &mut App,
) {
    let answer = window.prompt(
        PromptLevel::Warning,
        &prompt_message(source.path()),
        Some(PROMPT_DETAIL),
        &[REVOKE, CANCEL],
        cx,
    );
    window
        .spawn(cx, async move |cx| {
            if !matches!(answer.await, Ok(0)) {
                return;
            }
            let Ok(saved) =
                cx.update(|_, cx| security_modal::zenith_revoke_trust(&store, source.path(), cx))
            else {
                return;
            };
            match saved.await {
                Ok(()) => {
                    cx.update(|_, cx| workspace::reload(cx)).ok();
                }
                Err(error) => {
                    log::warn!("could not revoke trust for {:?}: {error:#}", source.path());
                    // The store refuses a revoke only while trust-all is on (the fork flow always
                    // passes a local store and an absolute path); everything else is a save that
                    // did not happen.
                    let refused = cx
                        .update(|_, cx| ProjectSettings::get_global(cx).session.trust_all_worktrees)
                        .unwrap_or(false);
                    let toast = if refused {
                        Toast::new(NotificationId::unique::<RevokeRefused>(), REFUSED_MESSAGE)
                    } else {
                        Toast::new(
                            NotificationId::unique::<RevokeFailed>(),
                            failure_message(source.path()),
                        )
                    };
                    // The slot may flip from the chip to the badge: keep keyboard focus out of a
                    // title-bar control that is about to disappear.
                    workspace
                        .update_in(cx, |workspace, window, cx| {
                            workspace.show_toast(toast, cx);
                            workspace.focus_center_pane(window, cx);
                        })
                        .ok();
                }
            }
        })
        .detach();
}
