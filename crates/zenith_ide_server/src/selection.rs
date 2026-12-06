//! The newest selection of one editor, as the IDE tools and `selection_changed` report it. Only a
//! selection inside one real project file leaves: every touched buffer goes through the path
//! guard, and anything private, outside the project, untitled, split over files or huge is refused.

use crate::paths_guard::{self, PathError};
use editor::Editor;
use gpui::{App, AsyncApp, Entity, WeakEntity};
use project::{Project, ProjectPath};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Largest selection text sent, in bytes.
pub const MAX_TEXT: usize = 1 << 20;

/// What the editor holds, before the path guard has looked at it.
pub(crate) struct Picked {
    /// One entry per buffer the selection touches; `None` for a buffer with no local project file.
    files: Vec<Option<ProjectPath>>,
    /// Absolute path of the file (the link, not its target); set when exactly one buffer is touched.
    link: Option<PathBuf>,
    text: String,
    start: (u32, u32),
    end: (u32, u32),
    too_large: bool,
}

/// Reads the newest selection only (no multi-cursor). Needs the main thread; the text is built
/// here, which the size cap keeps cheap.
pub(crate) fn pick(editor: &Editor, cx: &App) -> Picked {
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
        if end - start > MAX_TEXT {
            picked.too_large = true;
        } else {
            picked.text = buffer.text_for_range(start..end).collect();
        }
        let (from, to) = (
            buffer.offset_to_point_utf16(start),
            buffer.offset_to_point_utf16(end),
        );
        picked.start = (from.row, from.column);
        picked.end = (to.row, to.column);
    } else {
        picked.link = None;
    }
    picked
}

/// `{text, filePath, fileUrl, selection}` for the editor's selection, or the reason it is not
/// sent. Every touched file must pass the path guard; private beats outside beats the rest.
pub(crate) async fn selection(
    editor: WeakEntity<Editor>,
    project: Entity<Project>,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    let picked = cx.update(|cx| editor.upgrade().map(|editor| pick(editor.read(cx), cx)));
    let Some(picked) = picked else {
        return Err("No selection available".into());
    };
    let mut refusal: Option<PathError> = None;
    for file in &picked.files {
        let verdict = match file {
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
    let link = picked.link.filter(|_| picked.files.len() == 1);
    let Some(link) = link else {
        return Err("selection spans more than one file".into());
    };
    if picked.too_large {
        return Err("selection too large".into());
    }
    let url = url::Url::from_file_path(&link)
        .map_err(|()| PathError::OutsideProject.message().to_string())?;
    let point = |(line, character): (u32, u32)| json!({"line": line, "character": character});
    Ok(json!({
        "text": picked.text,
        "filePath": link.to_string_lossy(),
        "fileUrl": url.as_str(),
        "selection": {
            "start": point(picked.start),
            "end": point(picked.end),
            "isEmpty": picked.start == picked.end,
        },
    }))
}
