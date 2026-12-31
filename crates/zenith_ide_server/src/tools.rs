//! Tool bodies. They run on the foreground with workspace access; connections only relay.

use crate::{
    diagnostics, open_diff, open_file, paths_guard, selection::selection, server::IdeServer,
    waits::Outcome,
};
use editor::Editor;
use futures::future::{Either, select};
use gpui::{AnyWindowHandle, App, AsyncApp, BackgroundExecutor, Entity, WeakEntity};
use language::Buffer;
use project::{Project, ProjectPath};
use serde_json::{Value, json};
use std::{future::Future, path::PathBuf, pin::pin, sync::Arc, time::Duration};
use workspace::Workspace;

/// How long one `getDiagnostics` or `openFile` call may run; the pump serves one call at a time.
pub(crate) const DEADLINE: Duration = Duration::from_secs(10);

/// What the tools need from the server, taken in one foreground turn.
struct Context {
    project: Entity<Project>,
    active: Option<Entity<Editor>>,
    latest: Option<WeakEntity<Editor>>,
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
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

pub(crate) fn failure(message: &str) -> Value {
    json!({"success": false, "message": message})
}

/// Who is calling: the client's name, its connection, and the revocation generation it was
/// allowed under.
pub(crate) struct Caller {
    pub client: Arc<str>,
    pub conn: u64,
    pub generation: u64,
}

/// A tool's answer and, for the call log, the project-relative path it was asked about.
pub(crate) type Answer = (Value, Option<String>);

/// Test hook: while set, `getDiagnostics` and `openFile` wait forever inside their bodies, so a
/// test can see the deadline around them fire.
#[cfg(test)]
pub(crate) struct Stall;

#[cfg(test)]
impl gpui::Global for Stall {}

#[cfg(test)]
pub(crate) async fn stalled(cx: &mut AsyncApp) {
    if cx.update(|cx| cx.has_global::<Stall>()) {
        std::future::pending::<()>().await;
    }
}

/// Runs `body`, or answers "timed out" after [`DEADLINE`] and drops it (which cancels its work).
pub(crate) async fn with_deadline(
    executor: &BackgroundExecutor,
    body: impl Future<Output = Answer>,
) -> Answer {
    match select(pin!(body), executor.timer(DEADLINE)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => (failure("timed out"), None),
    }
}

/// Runs one tool, which may answer now or hand back a wait for the user. `name` is already one
/// of `rpc::TOOLS`.
pub(crate) async fn run(
    server: WeakEntity<IdeServer>,
    caller: &Caller,
    name: &str,
    args: &Value,
    cx: &mut AsyncApp,
) -> Outcome {
    #[cfg(test)]
    if name == crate::waits::TEST_WAIT || name == crate::waits::TEST_GATED {
        let gated = name == crate::waits::TEST_GATED;
        return crate::waits::test_wait(server, caller.generation, gated, cx).await;
    }
    match name {
        "openDiff" => open_diff::open(server, caller, args, cx).await,
        "close_tab" => Outcome::Done(open_diff::close_tab(server, caller, args, cx)),
        "closeAllDiffTabs" => Outcome::Done(open_diff::close_all(server, caller, cx)),
        _ => Outcome::Done(call(server, name, args, cx).await),
    }
}

/// Runs one tool that answers at once.
async fn call(
    server: WeakEntity<IdeServer>,
    name: &str,
    args: &Value,
    cx: &mut AsyncApp,
) -> Answer {
    let context = server.update(cx, |server, cx| Context {
        project: server.project.clone(),
        active: server.active_editor(cx),
        latest: server.last_editor.clone(),
        workspace: server.workspace.clone(),
        window: server.window,
    });
    let Ok(Context {
        project,
        active,
        latest,
        workspace,
        window,
    }) = context
    else {
        return (failure("the server has stopped"), None);
    };
    let answer = match name {
        "getWorkspaceFolders" => cx.update(|cx| workspace_folders(project.read(cx), cx)),
        "getCurrentSelection" => match active {
            Some(editor) => {
                report(selection(editor.downgrade(), project, server.clone(), cx).await)
            }
            None => failure("No active editor found"),
        },
        "getLatestSelection" => match latest {
            Some(editor) => report(selection(editor, project, server.clone(), cx).await),
            None => failure("No selection available"),
        },
        "getOpenEditors" => {
            let tabs = server
                .update(cx, |server, cx| open_tabs(server, cx))
                .unwrap_or_default();
            open_editors(project, tabs, cx).await
        }
        "getDiagnostics" => {
            let executor = cx.background_executor().clone();
            return with_deadline(&executor, diagnostics::run(project, args, cx)).await;
        }
        "openFile" => {
            let executor = cx.background_executor().clone();
            let body = open_file::run(project, workspace, window, args, cx);
            return with_deadline(&executor, body).await;
        }
        _ => failure("unknown tool"),
    };
    (answer, None)
}

/// The tool shape of a selection: no `fileUrl`, a `success` flag.
fn report(result: Result<(Value, bool), String>) -> Value {
    match result {
        Ok((mut found, _)) => {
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
                language: language_id(buffer),
                active: Some(item.item_id()) == active,
                dirty: buffer.is_dirty(),
            })
        })
        .collect()
}

/// The language id clients expect: the lower-cased language name, `plaintext` without one.
pub(crate) fn language_id(buffer: &Buffer) -> String {
    buffer.language().map_or_else(
        || "plaintext".into(),
        |lang| lang.name().to_string().to_lowercase(),
    )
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
