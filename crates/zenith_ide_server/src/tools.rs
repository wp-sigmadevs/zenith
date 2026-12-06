//! Tool bodies. They run on the foreground with workspace access; connections only relay.

use crate::{paths_guard, selection::selection, server::IdeServer};
use editor::Editor;
use gpui::{App, AsyncApp, Entity, WeakEntity};
use project::{Project, ProjectPath};
use serde_json::{Value, json};
use std::path::PathBuf;

/// What the tools need from the server, taken in one foreground turn.
struct Context {
    project: Entity<Project>,
    active: Option<Entity<Editor>>,
    latest: Option<WeakEntity<Editor>>,
}

/// An open editor tab, before the path guard has looked at it.
struct Tab {
    path: ProjectPath,
    link: PathBuf,
    label: String,
    language: String,
    active: bool,
    dirty: bool,
}

fn failure(message: &str) -> Value {
    json!({"success": false, "message": message})
}

/// Runs one tool. `name` is already one of `rpc::TOOLS`.
pub(crate) async fn call(server: WeakEntity<IdeServer>, name: &str, cx: &mut AsyncApp) -> Value {
    let context = server.update(cx, |server, cx| Context {
        project: server.project.clone(),
        active: server.active_editor(cx),
        latest: server.last_editor.clone(),
    });
    let Ok(Context {
        project,
        active,
        latest,
    }) = context
    else {
        return failure("the server has stopped");
    };
    match name {
        "getWorkspaceFolders" => cx.update(|cx| workspace_folders(project.read(cx), cx)),
        "getCurrentSelection" => match active {
            Some(editor) => report(selection(editor.downgrade(), project, cx).await),
            None => failure("No active editor found"),
        },
        "getLatestSelection" => match latest {
            Some(editor) => report(selection(editor, project, cx).await),
            None => failure("No selection available"),
        },
        "getOpenEditors" => {
            let tabs = server
                .update(cx, |server, cx| open_tabs(server, cx))
                .unwrap_or_default();
            open_editors(project, tabs, cx).await
        }
        _ => failure("unknown tool"),
    }
}

/// The tool shape of a selection: no `fileUrl`, a `success` flag.
fn report(result: Result<Value, String>) -> Value {
    match result {
        Ok(mut found) => {
            if let Some(fields) = found.as_object_mut() {
                fields.remove("fileUrl");
                fields.insert("success".into(), true.into());
            }
            found
        }
        Err(message) => failure(&message),
    }
}

fn open_tabs(server: &IdeServer, cx: &App) -> Vec<Tab> {
    let Some(workspace) = server.workspace.upgrade() else {
        return Vec::new();
    };
    let workspace = workspace.read(cx);
    let active = workspace.active_item(cx).map(|item| item.item_id());
    workspace
        .items(cx)
        .filter_map(|item| {
            let editor = item.act_as::<Editor>(cx)?;
            let buffer = editor.read(cx).buffer().read(cx).as_singleton()?;
            let buffer = buffer.read(cx);
            let file = buffer.file()?;
            let link = file.as_local()?.abs_path(cx);
            Some(Tab {
                path: ProjectPath {
                    worktree_id: file.worktree_id(cx),
                    path: file.path().clone(),
                },
                label: link.file_name()?.to_string_lossy().into_owned(),
                link,
                language: buffer.language().map_or_else(
                    || "plaintext".into(),
                    |lang| lang.name().to_string().to_lowercase(),
                ),
                active: Some(item.item_id()) == active,
                dirty: buffer.is_dirty(),
            })
        })
        .collect()
}

/// Only tabs of real project files that pass the path guard are listed.
async fn open_editors(project: Entity<Project>, tabs: Vec<Tab>, cx: &mut AsyncApp) -> Value {
    let mut listed = Vec::new();
    for tab in tabs {
        if paths_guard::check(project.clone(), tab.path, cx)
            .await
            .is_err()
        {
            continue;
        }
        let Ok(uri) = url::Url::from_file_path(&tab.link) else {
            continue;
        };
        listed.push(json!({
            "uri": uri.as_str(),
            "isActive": tab.active,
            "label": tab.label,
            "languageId": tab.language,
            "isDirty": tab.dirty,
        }));
    }
    json!({"tabs": listed})
}

fn workspace_folders(project: &Project, cx: &App) -> Value {
    let folders: Vec<Value> = project
        .visible_worktrees(cx)
        .map(|worktree| {
            let path = worktree.read(cx).abs_path();
            let name = path.file_name().map(|name| name.to_string_lossy());
            let uri = url::Url::from_file_path(&path).map(String::from).ok();
            json!({"name": name, "uri": uri, "path": path.to_string_lossy()})
        })
        .collect();
    let root = folders.first().map(|folder| folder["path"].clone());
    json!({"success": true, "folders": folders, "rootPath": root})
}
