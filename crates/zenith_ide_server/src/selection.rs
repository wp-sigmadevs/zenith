//! The newest selection of one editor, as the IDE tools and `selection_changed` report it. Only a
//! selection inside one local file of the project, or one scratch, leaves: every touched buffer
//! goes through the path guard, and anything private, outside, untitled, remote, split over files
//! or huge is refused.

use crate::paths_guard::{self, PathError};
use crate::server::IdeServer;
use editor::Editor;
use gpui::{App, AsyncApp, Entity, WeakEntity};
use project::{Project, ProjectPath};
use serde_json::{Value, json};
use std::path::PathBuf;
use workspace::ItemHandle;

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

    /// Whether the one file selected in lies outside the project's folders, from where only a
    /// scratch passes the guard. A worktree that has gone counts as outside.
    fn outside_project(&self, project: &Project, cx: &App) -> bool {
        matches!(self.files.as_slice(), [Some(path)] if project
            .worktree_for_id(path.worktree_id, cx)
            .is_none_or(|tree| !tree.read(cx).is_visible()))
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

/// Whether `item` is a terminal tab, told by the kind it is saved as, so that this crate does
/// not depend on the terminal view.
pub(crate) fn is_terminal(item: &dyn ItemHandle, cx: &App) -> bool {
    item.to_serializable_item_handle(cx)
        .is_some_and(|item| item.serialized_item_kind() == "Terminal")
}

/// Whether `editor` may be reported when it holds a scratch: only while it is the last item that
/// was active, terminals aside. Any other item becoming active means the user has left it; a
/// terminal does not, since that is where Claude Code is asked. Fails closed without a server.
pub(crate) fn may_leave_project(
    editor: &WeakEntity<Editor>,
    server: &WeakEntity<IdeServer>,
    cx: &App,
) -> bool {
    server
        .upgrade()
        .is_some_and(|server| server.read(cx).held_editor == Some(editor.entity_id()))
}

/// Run once [`guarded_link`] has passed: its checks take time. Returns whether the file is a
/// scratch, and refuses one the user has left meanwhile.
pub(crate) fn recheck_scratch(
    picked: &Picked,
    editor: &WeakEntity<Editor>,
    project: &Entity<Project>,
    server: &WeakEntity<IdeServer>,
    cx: &mut AsyncApp,
) -> Result<bool, String> {
    cx.update(|cx| {
        let scratch = picked.outside_project(project.read(cx), cx);
        if scratch && !may_leave_project(editor, server, cx) {
            return Err(PathError::OutsideProject.message().to_string());
        }
        Ok(scratch)
    })
}

/// The empty selection that takes back `params`, a selection pushed before: same file, no text.
pub(crate) fn withdrawal(params: &Value) -> Value {
    let start = &params["selection"]["start"];
    json!({
        "text": "",
        "filePath": params["filePath"],
        "fileUrl": params["fileUrl"],
        "selection": {"start": start, "end": start, "isEmpty": true},
    })
}

/// `{text, filePath, fileUrl, selection}` for the editor's selection and whether its file is a
/// scratch, or the reason it is not sent. Every touched file must pass the path guard; private
/// beats outside beats the rest.
pub(crate) async fn selection(
    editor: WeakEntity<Editor>,
    project: Entity<Project>,
    server: WeakEntity<IdeServer>,
    cx: &mut AsyncApp,
) -> Result<(Value, bool), String> {
    let picked = cx.update(|cx| {
        let outside = may_leave_project(&editor, &server, cx);
        editor
            .upgrade()
            .map(|editor| (pick(editor.read(cx), cx), outside))
    });
    let Some((picked, outside)) = picked else {
        return Err("No selection available".into());
    };
    let link = guarded_link(&picked, &project, outside, cx).await?;
    let scratch = recheck_scratch(&picked, &editor, &project, &server, cx)?;
    if picked.too_large {
        return Err("selection too large".into());
    }
    let file_path = crate::mention::utf8_path(&link)?;
    let url = url::Url::from_file_path(&link)
        .map_err(|()| PathError::OutsideProject.message().to_string())?;
    let point = |(line, character): (u32, u32)| json!({"line": line, "character": character});
    let params = json!({
        "text": picked.text,
        "filePath": file_path,
        "fileUrl": url.as_str(),
        "selection": {
            "start": point(picked.start),
            "end": point(picked.end),
            "isEmpty": picked.start == picked.end,
        },
    });
    Ok((params, scratch))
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
