//! Tool bodies. They run on the foreground with workspace access; connections only relay.

use gpui::App;
use project::Project;
use serde_json::{Value, json};

/// Runs one tool. `name` is already one of `rpc::TOOLS`.
pub fn call(name: &str, project: &Project, cx: &App) -> Value {
    match name {
        "getWorkspaceFolders" => workspace_folders(project, cx),
        _ => json!({"success": false, "message": "not implemented yet"}),
    }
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
