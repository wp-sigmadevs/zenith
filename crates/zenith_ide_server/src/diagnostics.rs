//! The `getDiagnostics` tool: language server diagnostics of project files, read from the buffers
//! the project already holds. Every file goes through the path guard first; no tab is opened.

use crate::{
    paths_guard::{self, PathError},
    tools::{Answer, failure},
};
use gpui::{AsyncApp, Entity};
use language::{Buffer, PointUtf16};
use project::{Project, ProjectPath};
use serde_json::{Value, json};

/// Files reported when no `uri` is given.
const MAX_FILES: usize = 100;
/// Diagnostics reported in one answer, over all files.
const MAX_ENTRIES: usize = 500;
/// Characters of one diagnostic message.
const MAX_MESSAGE: usize = 1000;
/// Largest file opened for its diagnostics, in bytes.
const MAX_FILE_BYTES: u64 = 16 << 20;

/// LSP numbers 1 to 4; anything else is a hint.
fn severity_name(severity: impl serde::Serialize) -> &'static str {
    match serde_json::to_value(severity).ok().and_then(|n| n.as_i64()) {
        Some(1) => "Error",
        Some(2) => "Warning",
        Some(3) => "Information",
        _ => "Hint",
    }
}

/// The `file://` URI of the link path of `path`, as `getOpenEditors` reports it.
fn link_uri(project: &Project, path: &ProjectPath, cx: &gpui::App) -> Option<String> {
    let worktree = project.worktree_for_id(path.worktree_id, cx)?;
    let root = worktree.read(cx).abs_path();
    let link = if path.path.is_empty() {
        root.to_path_buf()
    } else {
        root.join(path.path.as_std_path())
    };
    url::Url::from_file_path(link).ok().map(String::from)
}

/// The path guard, then the file itself: a directory, pipe or huge file is not opened.
async fn guard(
    project: &Entity<Project>,
    path: &ProjectPath,
    cx: &mut AsyncApp,
) -> Result<(), &'static str> {
    let canonical = paths_guard::check(project.clone(), path.clone(), cx)
        .await
        .map_err(|err| err.message())?;
    let fs = cx.update(|cx| project.read(cx).fs().clone());
    match fs.metadata(&canonical).await {
        Ok(Some(meta)) if meta.is_dir || meta.is_fifo => Err("path is not a file"),
        Ok(Some(meta)) if meta.len > MAX_FILE_BYTES => Err("file is too large"),
        Ok(Some(_)) => Ok(()),
        _ => Err("could not open file"),
    }
}

/// `{uri, diagnostics}` of one guarded file; takes at most `budget` entries from it.
async fn file_entry(
    project: &Entity<Project>,
    path: ProjectPath,
    budget: &mut usize,
    cx: &mut AsyncApp,
) -> Result<Value, &'static str> {
    guard(project, &path, cx).await?;
    let opened = project.update(cx, |project, cx| project.open_buffer(path.clone(), cx));
    let buffer: Entity<Buffer> = opened.await.map_err(|_| "could not open file")?;
    cx.update(|cx| {
        let uri = link_uri(project.read(cx), &path, cx).ok_or(PathError::OutsideProject.message())?;
        let snapshot = buffer.read(cx).snapshot();
        let mut found = Vec::new();
        for entry in snapshot.diagnostics_in_range::<_, PointUtf16>(0..snapshot.len(), false) {
            if *budget == 0 {
                break;
            }
            if !entry.diagnostic.is_primary {
                continue;
            }
            *budget -= 1;
            let point = |p: PointUtf16| json!({"line": p.row, "character": p.column});
            found.push(json!({
                "message": entry.diagnostic.message.as_str().chars().take(MAX_MESSAGE).collect::<String>(),
                "severity": severity_name(entry.diagnostic.severity),
                "range": {"start": point(entry.range.start), "end": point(entry.range.end)},
                "source": entry.diagnostic.source.as_deref().map(|s| s.chars().take(MAX_MESSAGE).collect::<String>()),
            }));
        }
        Ok(json!({"uri": uri, "diagnostics": found}))
    })
}

/// Runs the tool. The second part of the answer is the project-relative path asked about, set once
/// the path guard has accepted the `uri`.
pub(crate) async fn run(project: Entity<Project>, args: &Value, cx: &mut AsyncApp) -> Answer {
    let uri = match args {
        Value::Null => None,
        Value::Object(fields) => match fields.get("uri") {
            None | Some(Value::Null) => None,
            Some(Value::String(uri)) => Some(uri.as_str()),
            Some(_) => return (failure("invalid arguments"), None),
        },
        _ => return (failure("invalid arguments"), None),
    };
    let mut budget = MAX_ENTRIES;
    if let Some(uri) = uri {
        let Some(raw) = paths_guard::uri_path(uri) else {
            return (failure(PathError::OutsideProject.message()), None);
        };
        let path = match paths_guard::resolve(project.clone(), &raw, cx).await {
            Ok(path) => path,
            Err(err) => return (failure(err.message()), None),
        };
        let arg = path.path.as_unix_str().to_owned();
        let answer = match file_entry(&project, path, &mut budget, cx).await {
            Ok(entry) => json!([entry]),
            Err(message) => failure(message),
        };
        return (answer, Some(arg));
    }
    let mut paths: Vec<ProjectPath> = cx.update(|cx| {
        project
            .read(cx)
            .diagnostic_summaries(false, cx)
            .map(|(path, _, _)| path)
            .collect()
    });
    paths.sort();
    paths.dedup();
    paths.truncate(MAX_FILES);
    let mut files = Vec::new();
    for path in paths {
        if budget == 0 {
            break;
        }
        // A file the guard refuses is left out without a word: it may be private.
        if let Ok(entry) = file_entry(&project, path, &mut budget, cx).await
            && entry["diagnostics"]
                .as_array()
                .is_some_and(|d| !d.is_empty())
        {
            files.push(entry);
        }
    }
    (Value::Array(files), None)
}
