//! Board 15's in-app "Open Project" dialog: a path field over the folders under it. It opens
//! one folder; where it opens is then `open_choice`'s question. Shown only when
//! `use_system_path_prompts` is off. Not built yet: the ⌘↑, ⇧⌘. and → keys.

mod model;
mod view;

use std::sync::Arc;

use gpui::{Context, PathPromptOptions, Window};
use project::DirectoryLister;
use settings::Settings as _;
use workspace::{AppState, OpenPathPromptMode, Workspace, WorkspaceSettings};

use crate::open_choice;

pub use view::OpenDialog;

/// `workspace::Open`. Takes the same arguments as `open_choice::prompt_for_open_path_and_open`,
/// which still answers when the system panel is wanted (the default) and for a remote project.
pub fn open_project(
    workspace: &mut Workspace,
    app_state: Arc<AppState>,
    options: PathPromptOptions,
    mode: OpenPathPromptMode,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if WorkspaceSettings::get_global(cx).use_system_path_prompts
        || !workspace.project().read(cx).is_local()
    {
        return open_choice::prompt_for_open_path_and_open(
            workspace, app_state, options, mode, window, cx,
        );
    }
    let lister = DirectoryLister::Local(workspace.project().clone(), app_state.fs.clone());
    let weak = cx.weak_entity();
    workspace.toggle_modal(window, cx, |window, cx| {
        let fs = app_state.fs.clone();
        OpenDialog::new(lister, fs, app_state, weak, mode, window, cx)
    });
}

#[cfg(test)]
mod tests;
