//! The newest selection of one editor, as the IDE tools and `selection_changed` report it. Only a
//! selection inside one local file of the project, or one scratch, leaves: every touched buffer
//! goes through the path guard, and anything private, outside, untitled, remote, split over files
//! or huge is refused.

use crate::paths_guard::{self, PathError};
use editor::Editor;
use gpui::{App, AsyncApp, Entity, WeakEntity};
use project::{Project, ProjectPath};
use serde_json::{Value, json};
use std::path::PathBuf;
use workspace::Workspace;

/// Largest selection text sent, in bytes.
pub const MAX_TEXT: usize = 1 << 20;

/// What the editor holds, before the path guard has looked at it.
pub(crate) struct Picked {
    /// One entry per buffer the selection touches; `None` for a buffer with no local project file.
    files: Vec<Option<ProjectPath>>,
    /// Absolute path of the file (the link, not its target); set when exactly one buffer is touched.
    link: Option<PathBuf>,
    text: String,
    /// `(row, column)`, zero-based, column in UTF-16 units.
    pub(crate) start: (u32, u32),
    pub(crate) end: (u32, u32),
    too_large: bool,
    /// The one buffer the selection touches has edits that are not on disk. Not about the other
    /// excerpts of a multibuffer; `false` unless exactly one buffer is touched.
    pub(crate) dirty: bool,
    /// The one buffer's file is gone from disk.
    pub(crate) deleted: bool,
    /// The editor shows no excerpt at all, so there is no buffer to touch.
    pub(crate) no_excerpts: bool,
}

impl Picked {
    /// Exactly one buffer that has no file: a new file that was never saved.
    pub(crate) fn is_untitled(&self) -> bool {
        matches!(self.files.as_slice(), [None])
    }
}

/// Reads the newest selection only (no multi-cursor). Needs the main thread; the text is built
/// here, which the size cap keeps cheap.
pub(crate) fn pick(editor: &Editor, cx: &App) -> Picked {
    pick_with(editor, cx, true)
}

/// `pick`, building the selection text only when `want_text`.
pub(crate) fn pick_with(editor: &Editor, cx: &App, want_text: bool) -> Picked {
    let snapshot = editor.buffer().read(cx).snapshot(cx);
    let newest = editor.selections.newest_anchor();
    let parts = snapshot.range_to_buffer_ranges(newest.start..newest.end);
    let mut picked = Picked {
        files: Vec::new(),
        link: None,
        text: String::new(),
        start: (0, 0),
        end: (0, 0),
        too_large: false,
        dirty: false,
        deleted: false,
        no_excerpts: parts.is_empty(),
    };
    for (buffer, _, _) in &parts {
        let file = buffer.file().and_then(|file| {
            let local = file.as_local()?;
            let path = ProjectPath {
                worktree_id: file.worktree_id(cx),
                path: file.path().clone(),
            };
            Some((path, local.abs_path(cx)))
        });
        picked
            .files
            .push(file.as_ref().map(|(path, _)| path.clone()));
        picked.link = file.map(|(_, abs)| abs);
    }
    if picked.files.is_empty() {
        picked.files.push(None);
    }
    if let [(buffer, range, _)] = parts.as_slice() {
        let (start, end) = (range.start.0, range.end.0);
        if want_text {
            if end - start > MAX_TEXT {
                picked.too_large = true;
            } else {
                picked.text = buffer.text_for_range(start..end).collect();
            }
        }
        let (from, to) = (
            buffer.offset_to_point_utf16(start),
            buffer.offset_to_point_utf16(end),
        );
        picked.start = (from.row, from.column);
        picked.end = (to.row, to.column);
        picked.dirty = editor
            .buffer()
            .read(cx)
            .buffer(buffer.remote_id())
            .is_some_and(|buffer| buffer.read(cx).is_dirty());
        picked.deleted = buffer
            .file()
            .is_some_and(|file| file.disk_state().is_deleted());
    } else {
        picked.link = None;
    }
    picked
}

/// Whether `editor` may be reported when it holds a scratch: not while the active item
/// is another editor, since the user has moved on. An active item that is not an editor (Claude
/// Code in a terminal tab) keeps it. Fails closed without a workspace.
pub(crate) fn may_leave_project(
    editor: &WeakEntity<Editor>,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> bool {
    let Some(workspace) = workspace.upgrade() else {
        return false;
    };
    let active = workspace
        .read(cx)
        .active_item(cx)
        .and_then(|item| item.act_as::<Editor>(cx));
    active.is_none_or(|active| active.entity_id() == editor.entity_id())
}

/// `{text, filePath, fileUrl, selection}` for the editor's selection, or the reason it is not
/// sent. Every touched file must pass the path guard; private beats outside beats the rest.
pub(crate) async fn selection(
    editor: WeakEntity<Editor>,
    project: Entity<Project>,
    workspace: WeakEntity<Workspace>,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    let picked = cx.update(|cx| {
        let outside = may_leave_project(&editor, &workspace, cx);
        editor
            .upgrade()
            .map(|editor| (pick(editor.read(cx), cx), outside))
    });
    let Some((picked, outside)) = picked else {
        return Err("No selection available".into());
    };
    let link = guarded_link(&picked, &project, outside, cx).await?;
    if picked.too_large {
        return Err("selection too large".into());
    }
    let file_path = crate::mention::utf8_path(&link)?;
    let url = url::Url::from_file_path(&link)
        .map_err(|()| PathError::OutsideProject.message().to_string())?;
    let point = |(line, character): (u32, u32)| json!({"line": line, "character": character});
    Ok(json!({
        "text": picked.text,
        "filePath": file_path,
        "fileUrl": url.as_str(),
        "selection": {
            "start": point(picked.start),
            "end": point(picked.end),
            "isEmpty": picked.start == picked.end,
        },
    }))
}

/// The absolute path (the link, not its target) of the one file `picked` touches, once every
/// touched file has passed the path guard. Private beats outside beats the rest. A scratch may be
/// reported only when `outside` allows it (see [`may_leave_project`]) and it is the one file
/// selected in. Shared by `selection` and `mention`, so both refuse the same paths.
pub(crate) async fn guarded_link(
    picked: &Picked,
    project: &Entity<Project>,
    outside: bool,
    cx: &mut AsyncApp,
) -> Result<PathBuf, String> {
    let mut refusal: Option<PathError> = None;
    let wide = outside && picked.files.len() == 1;
    for file in &picked.files {
        let verdict = match file {
            Some(path) if wide => {
                paths_guard::check_selected(project.clone(), path.clone(), cx).await
            }
            Some(path) => paths_guard::check(project.clone(), path.clone(), cx)
                .await
                .map(drop),
            None => Err(PathError::OutsideProject),
        };
        match (verdict, refusal) {
            (Err(PathError::Private), _) => refusal = Some(PathError::Private),
            (Err(err), None) => refusal = Some(err),
            _ => {}
        }
    }
    if let Some(err) = refusal {
        return Err(err.message().into());
    }
    let link = picked.link.clone().filter(|_| picked.files.len() == 1);
    link.ok_or_else(|| "selection spans more than one file".to_string())
}
