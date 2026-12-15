//! "PHPCBF: fix the whole file" on Alt+Enter (plan 21): a code action offered
//! where PHPCS reports something. It runs nothing itself; it dispatches
//! `FixFileWithPhpcbf`, so every guard (trusted folder, local file, saved file,
//! `.php`) stays in that action's one handler.

use crate::{Analyzer, FixFileWithPhpcbf, InspectionSettings};
use anyhow::Result;
use gpui::{App, Entity, Task, Window};
use language::Buffer;
use project::{CodeAction, LspAction, ProjectPath, ProjectTransaction};
use settings::Settings as _;
use std::ops::Range;
use text::ToPoint as _;
use workspace::MultiWorkspace;

pub const TITLE: &str = "PHPCBF: fix the whole file";

const PROVIDER_ID: &str = "zenith_inspections_phpcbf";

pub struct PhpcbfProvider;

impl PhpcbfProvider {
    /// The one action, when `range` touches a PHPCS finding. One action however
    /// many findings are on the line: it fixes the file, not a finding.
    pub fn actions(
        buffer: &Entity<Buffer>,
        range: Range<text::Anchor>,
        window: &Window,
        cx: &App,
    ) -> Vec<CodeAction> {
        // Switched off: findings left over from before are not an offer.
        if !InspectionSettings::get_global(cx).phpcs {
            return Vec::new();
        }
        if !is_active_file(buffer, window, cx) {
            return Vec::new();
        }
        let snapshot = buffer.read(cx).snapshot();
        let rows = range.start.to_point(&snapshot).row..=range.end.to_point(&snapshot).row;
        let touched = snapshot
            .diagnostic_groups(Some(Analyzer::Phpcs.server_id()))
            .into_iter()
            .flat_map(|(_, group)| group.entries)
            .find(|entry| rows.contains(&entry.range.start.to_point(&snapshot).row));
        let Some(entry) = touched else {
            return Vec::new();
        };
        vec![CodeAction {
            server_id: Analyzer::Phpcs.server_id(),
            range: entry.range,
            lsp_action: LspAction::Action(Box::new(lsp::CodeAction {
                title: TITLE.to_string(),
                kind: Some(lsp::CodeActionKind::QUICKFIX),
                data: Some(serde_json::json!({ "phpcbf": true })),
                ..lsp::CodeAction::default()
            })),
            resolved: true,
        }]
    }
}

/// Whether the workspace's active item is the file `buffer` shows, in a local
/// project. The fix runs on the active item, so an editor that is not showing it
/// must not offer it; and the fix is a local process, so a collab or remote
/// project never gets it (the handler's own guards stay as the second line).
/// Fails closed: no `MultiWorkspace` root, no active item, no file: not active.
fn is_active_file(buffer: &Entity<Buffer>, window: &Window, cx: &App) -> bool {
    let Some(Some(multi_workspace)) = window.root::<MultiWorkspace>() else {
        return false;
    };
    let Some(file) = buffer.read(cx).file() else {
        return false;
    };
    let workspace = multi_workspace.read(cx).workspace().read(cx);
    if !workspace.project().read(cx).is_local() {
        return false;
    }
    let active = workspace
        .active_item(cx)
        .and_then(|item| item.project_path(cx));
    active
        == Some(ProjectPath {
            worktree_id: file.worktree_id(cx),
            path: file.path().clone(),
        })
}

fn is_phpcbf_action(action: &CodeAction) -> bool {
    action.server_id == Analyzer::Phpcs.server_id()
        && matches!(
            &action.lsp_action,
            LspAction::Action(action)
                if action.data.as_ref().and_then(|data| data.get("phpcbf"))
                    == Some(&serde_json::Value::Bool(true))
        )
}

impl editor::CodeActionProvider for PhpcbfProvider {
    fn id(&self) -> std::sync::Arc<str> {
        PROVIDER_ID.into()
    }

    fn code_actions(
        &self,
        buffer: &Entity<Buffer>,
        range: Range<text::Anchor>,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<CodeAction>>> {
        let buffer = buffer.clone();
        // The editor asking is being updated right now and may be the active
        // item, which can't be read until that update is over.
        window.spawn(cx, async move |cx| {
            cx.update(|window, cx| Self::actions(&buffer, range, window, cx))
        })
    }

    fn apply_code_action(
        &self,
        buffer: Entity<Buffer>,
        action: CodeAction,
        _push_to_history: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<ProjectTransaction>> {
        if !is_phpcbf_action(&action) {
            return Task::ready(Err(anyhow::anyhow!("not a PHPCBF action")));
        }
        // Later, for the reason above. The menu may also have been open while
        // another file became the active one.
        window.spawn(cx, async move |cx| {
            cx.update(|window, cx| {
                anyhow::ensure!(
                    is_active_file(&buffer, window, cx),
                    "this file is no longer the active one"
                );
                // The same action as the command palette's: its handler holds the guards.
                window.dispatch_action(Box::new(FixFileWithPhpcbf), cx);
                Ok(ProjectTransaction::default())
            })?
        })
    }
}
