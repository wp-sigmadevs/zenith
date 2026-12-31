//! "Send to Claude Code": the active editor's selection as an `at_mentioned` notification, the
//! file and the line range only, never the text. The path goes through the same guard as
//! `selection_changed`, so a private, untitled or split selection is refused the same way.

use crate::paths_guard::PathError;
use crate::selection::{self, guarded_link};
use crate::server::{IdeServer, MENTION_NO_EDITOR};
use editor::Editor;
use gpui::{App, AsyncApp, Entity, WeakEntity};
use project::Project;
use serde_json::{Value, json};
use std::path::Path;
use workspace::Workspace;

/// Added to a zero-based row to give the line Claude Code expects. NOT verified against the real
/// CLI yet (the wire probe decides): `0` sends rows as the editor counts them.
pub(crate) const LINE_BASE: u32 = 0;

/// What an empty selection (a bare cursor) mentions. NOT verified against the real CLI yet.
pub(crate) const EMPTY_SELECTION: EmptySelection = EmptySelection::WholeFile;

/// What a mention carries when nothing is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmptySelection {
    /// The file only, no lines.
    WholeFile,
    /// The cursor's line. Unused until the wire probe picks it.
    #[allow(dead_code)]
    CurrentLine,
}

/// The notification's parameters. `start` and `end` are `(row, column)`, zero-based. The end line
/// is inclusive; a selection that ends in column 0 of a later row does not include that row.
pub(crate) fn mention_params(
    path: &str,
    start: (u32, u32),
    end: (u32, u32),
    line_base: u32,
    empty: EmptySelection,
) -> Value {
    if start == end {
        return match empty {
            EmptySelection::WholeFile => json!({ "filePath": path }),
            EmptySelection::CurrentLine => json!({
                "filePath": path,
                "lineStart": start.0 + line_base,
                "lineEnd": start.0 + line_base,
            }),
        };
    }
    let last = if end.1 == 0 && end.0 > start.0 {
        end.0 - 1
    } else {
        end.0
    };
    json!({
        "filePath": path,
        "lineStart": start.0 + line_base,
        "lineEnd": last + line_base,
    })
}

/// A mention that may be sent.
pub(crate) struct Mention {
    pub(crate) params: Value,
    /// The buffer has edits that are not on disk: Claude Code reads the file from disk.
    pub(crate) unsaved: bool,
}

/// The mention for the editor's newest selection, or why there is none. No size cap: no text is
/// built, so a huge selection is as cheap as a small one.
pub(crate) async fn mention(
    editor: WeakEntity<Editor>,
    project: Entity<Project>,
    server: WeakEntity<IdeServer>,
    cx: &mut AsyncApp,
) -> Result<Mention, String> {
    let picked = cx.update(|cx| {
        let outside = selection::may_leave_project(&editor, &server, cx);
        let editor = editor.upgrade()?;
        Some((selection::pick_with(editor.read(cx), cx, false), outside))
    });
    let Some((picked, outside)) = picked else {
        return Err("No selection available".into());
    };
    if picked.no_excerpts {
        return Err(MENTION_NO_EDITOR.into());
    }
    if picked.is_untitled() {
        return Err("Save the file first.".into());
    }
    let link = match guarded_link(&picked, &project, outside, cx).await {
        // The guard cannot place a file that is gone and calls it outside; the user needs the
        // real reason. A private path keeps its own refusal.
        Err(refusal) if picked.deleted && refusal == PathError::OutsideProject.message() => {
            return Err(MENTION_DELETED.into());
        }
        found => found?,
    };
    if picked.deleted {
        return Err(MENTION_DELETED.into());
    }
    selection::recheck_scratch(&picked, &editor, &project, &server, cx)?;
    let params = mention_params(
        utf8_path(&link)?,
        picked.start,
        picked.end,
        LINE_BASE,
        EMPTY_SELECTION,
    );
    Ok(Mention {
        params,
        unsaved: picked.dirty,
    })
}

/// Shown when the picked file was deleted from disk after it was opened.
pub(crate) const MENTION_DELETED: &str = "File no longer exists on disk.";

/// The path as text. A path that is not valid UTF-8 is refused: a lossy copy would name another
/// file.
pub(crate) fn utf8_path(link: &Path) -> Result<&str, String> {
    link.to_str()
        .ok_or_else(|| "path is not valid UTF-8".to_string())
}

/// The editor a mention is taken from: the active item when it is an editor, else the editor whose
/// selection changed last, when it is still open in this workspace (Claude Code may run in a tab
/// that is not an editor). Takes the workspace itself: the action handler holds it leased.
pub(crate) fn mention_editor(
    workspace: &Workspace,
    last: Option<WeakEntity<Editor>>,
    cx: &App,
) -> Option<WeakEntity<Editor>> {
    let active = workspace
        .active_item(cx)
        .and_then(|item| item.act_as::<Editor>(cx))
        .map(|editor| editor.downgrade());
    active.or_else(|| {
        let last = last?;
        workspace
            .items_of_type::<Editor>(cx)
            .find(|editor| editor.entity_id() == last.entity_id())
            .map(|editor| editor.downgrade())
    })
}
