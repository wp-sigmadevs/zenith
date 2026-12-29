//! Zenith: cmd-shift-t in a terminal reopens the last closed terminal tab (plan: terminal close and
//! reopen, B). The tab comes back with its name, folder and old text, and starts a new shell; the
//! program it ran is not restarted.
//!
//! What a closed tab showed stays in memory only. One-line hooks call in here: `init` from the
//! crate's `init`, `reopen_closed_terminal` from `TerminalView::render` and `reopen_in` from
//! `TerminalPanel::render`.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
};

use futures::{FutureExt as _, future::Shared};
use gpui::{App, AppContext as _, Context, Entity, Global, Task, TaskExt as _, WeakEntity, Window};
use terminal::clean_saved_text;
use workspace::{Pane, ReopenClosedItem, Workspace, item::ItemHandle, pane};

use crate::{
    TerminalView, default_working_directory, terminal_panel::TerminalPanel,
    zenith_agent_tab::is_shell, zenith_restore, zenith_restore_text,
};

/// For the whole app; the oldest is dropped.
const MAX_TABS: usize = 20;
const MAX_ROWS: usize = 1000;
const MAX_BYTES: usize = 512 * 1024;

#[derive(Default)]
struct Closed {
    /// The newest is last.
    tabs: VecDeque<ClosedTab>,
    /// Counts "Clear saved terminal text", so that a tab being reopened drops its text too.
    clears: u64,
}

impl Global for Closed {}

struct ClosedTab {
    workspace: WeakEntity<Workspace>,
    pane: WeakEntity<Pane>,
    in_panel: bool,
    folder: Option<PathBuf>,
    title: Option<String>,
    /// Read away from the main thread. Dropping it drops a read that has not finished.
    text: Option<Shared<Task<Arc<str>>>>,
}

pub(crate) fn init(cx: &mut App) {
    cx.observe_new(|_: &mut Pane, _, cx| {
        let pane = cx.entity();
        // Not `subscribe_self`: the handler reads panes, also this one.
        App::subscribe(
            cx,
            &pane,
            |pane: Entity<Pane>, event: &pane::Event, cx: &mut App| {
                if let pane::Event::RemovedItem { item } = event {
                    remember(&pane, &**item, cx);
                }
            },
        )
        .detach();
    })
    .detach();
    // What its terminals showed goes with the workspace.
    cx.observe_new(|_: &mut Workspace, _, cx| {
        let workspace = cx.weak_entity();
        cx.on_release(move |_, cx| {
            cx.default_global::<Closed>()
                .tabs
                .retain(|tab| tab.workspace != workspace);
        })
        .detach();
    })
    .detach();
}

/// Keeps what is needed to reopen the tab that left `pane`, if it was closed.
fn remember(pane: &Entity<Pane>, item: &dyn ItemHandle, cx: &mut App) {
    let Some(view) = item.downcast::<TerminalView>() else {
        return;
    };
    let id = item.item_id();
    let terminal_view = view.read(cx);
    if !terminal_view.shows_workspace_actions() || terminal_view.is_read_only() {
        return;
    }
    let Some(workspace) = terminal_view.workspace.upgrade() else {
        return;
    };
    let title = terminal_view.custom_title().map(str::to_string);
    let terminal = terminal_view.terminal.read(cx);
    if terminal.task().is_some() {
        return;
    }
    // Reopening would start a shell on the server instead.
    let project = workspace.read(cx).project().read(cx);
    if project.is_via_remote_server() && terminal.has_local_shell() {
        return;
    }
    let folder = terminal
        .working_directory()
        .filter(|folder| !folder.as_os_str().is_empty());
    let reader = terminal.closed_text_reader(MAX_ROWS, MAX_BYTES, is_shell);

    let state = workspace.read(cx);
    let panel_panes: Vec<Entity<Pane>> = state
        .panel::<TerminalPanel>(cx)
        .map(|panel| panel.read(cx).center.panes().into_iter().cloned().collect())
        .unwrap_or_default();
    let in_panel = panel_panes.contains(pane);
    if !in_panel && !state.panes().contains(pane) {
        return;
    }
    // A moved tab leaves its pane too, but another one holds it by now.
    let held = state
        .panes()
        .iter()
        .chain(&panel_panes)
        .any(|pane| pane.read(cx).items().any(|item| item.item_id() == id));
    if held {
        return;
    }

    let folder = folder.or_else(|| zenith_restore::pending_folder(id, cx));
    let (paused, above) = zenith_restore_text::closed(id, cx);
    let text: Option<Task<Arc<str>>> = match reader {
        _ if paused => None,
        Some(read) => Some(cx.background_spawn(async move { Arc::<str>::from(read()) })),
        // A tab whose shell never started still holds its old text.
        None => above.map(|above| Task::ready(Arc::<str>::from(within_limits(&above)))),
    };
    keep(
        ClosedTab {
            workspace: workspace.downgrade(),
            pane: pane.downgrade(),
            in_panel,
            folder,
            title,
            text: text.map(|text| text.shared()),
        },
        cx,
    );
}

fn keep(tab: ClosedTab, cx: &mut App) {
    let closed = cx.default_global::<Closed>();
    closed.tabs.push_back(tab);
    if closed.tabs.len() > MAX_TABS {
        closed.tabs.pop_front();
    }
}

/// The end of `text`: at most `MAX_ROWS` lines and `MAX_BYTES`, from a line start.
fn within_limits(text: &str) -> &str {
    let kept = text
        .split_inclusive('\n')
        .rev()
        .take(MAX_ROWS)
        .scan(0_usize, |bytes, line| {
            *bytes += line.len();
            Some(*bytes)
        })
        .take_while(|&bytes| bytes <= MAX_BYTES)
        .last()
        .unwrap_or(0);
    &text[text.len() - kept..]
}

/// "Clear saved terminal text" also drops what is kept of closed tabs.
pub(crate) fn forget_text(cx: &mut App) {
    let closed = cx.default_global::<Closed>();
    closed.clears += 1;
    for tab in &mut closed.tabs {
        tab.text = None;
    }
}

impl TerminalView {
    pub(crate) fn reopen_closed_terminal(
        &mut self,
        _: &ReopenClosedItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A terminal in the agent panel leaves the action to the workspace.
        if self.shows_workspace_actions() {
            reopen_in(&self.workspace, window, cx);
        } else {
            cx.propagate();
        }
    }
}

/// Reopens the newest closed terminal of `workspace`, if there is one.
pub(crate) fn reopen_in(workspace: &WeakEntity<Workspace>, window: &mut Window, cx: &mut App) {
    if let Some(workspace) = workspace.upgrade() {
        // Later: adding the tab reads the view or panel that handles the action now.
        window.defer(cx, move |window, cx| reopen(&workspace, window, cx));
    }
}

fn reopen(workspace: &Entity<Workspace>, window: &mut Window, cx: &mut App) {
    let weak = workspace.downgrade();
    let closed = cx.default_global::<Closed>();
    let Some(index) = closed.tabs.iter().rposition(|tab| tab.workspace == weak) else {
        return;
    };
    let Some(tab) = closed.tabs.remove(index) else {
        return;
    };
    let clears = closed.clears;
    // A remote folder cannot be checked here.
    let local = workspace.read(cx).project().read(cx).is_local();
    window
        .spawn(cx, async move |cx| {
            let folder = tab.folder.clone();
            let folder_exists = cx
                .background_spawn(async move {
                    folder
                        .filter(|_| local)
                        .is_none_or(|folder| folder.is_dir())
                })
                .await;
            let text = match tab.text.clone() {
                Some(text) => Some(text.await),
                None => None,
            };
            cx.update(|window, cx| show(tab, folder_exists, text, clears, window, cx))
        })
        .detach_and_log_err(cx);
}

/// A folder path, safe to write into a terminal.
fn shown(folder: &Path) -> String {
    clean_saved_text(&folder.display().to_string())
}

/// Adds the tab to its old pane, or the active one. The shell starts when it is focused.
fn show(
    tab: ClosedTab,
    folder_exists: bool,
    text: Option<Arc<str>>,
    clears: u64,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(workspace) = tab.workspace.upgrade() else {
        return;
    };
    let text = text.filter(|_| cx.default_global::<Closed>().clears == clears);
    let project = workspace.read(cx).project().clone();
    let database_id = workspace.read(cx).database_id();
    let original = tab.pane.upgrade();
    let panel = workspace
        .read(cx)
        .panel::<TerminalPanel>(cx)
        .filter(|_| tab.in_panel);
    let pane = match &panel {
        Some(panel) => {
            let panel = panel.read(cx);
            let panes = panel.center.panes();
            original
                .filter(|original| panes.contains(&original))
                .or_else(|| {
                    panes
                        .iter()
                        .any(|pane| **pane == panel.active_pane)
                        .then(|| panel.active_pane.clone())
                })
                .unwrap_or_else(|| panel.center.first_pane())
        }
        None => {
            let workspace = workspace.read(cx);
            original
                .filter(|original| workspace.panes().contains(original))
                .unwrap_or_else(|| workspace.active_pane().clone())
        }
    };

    let mut folder = tab.folder;
    let mut note = None;
    if let Some(gone) = folder.as_deref().filter(|_| !folder_exists) {
        let fallback = default_working_directory(workspace.read(cx), cx);
        note = Some(format!(
            "\x1b[2mThe folder {} no longer exists. This shell started in {}.\x1b[0m",
            shown(gone),
            fallback
                .as_deref()
                .map_or_else(|| "home".to_string(), shown),
        ));
        folder = fallback;
    }
    let folder = folder.or_else(|| default_working_directory(workspace.read(cx), cx));

    let view = zenith_restore::placeholder(
        &project,
        workspace.downgrade(),
        database_id,
        folder,
        window,
        cx,
    );
    view.update(cx, |view, cx| {
        view.set_custom_title(tab.title, cx);
        zenith_restore::show_reopened_text(view, text.as_deref(), note.as_deref(), cx);
    });
    pane.update(cx, |pane, cx| {
        pane.add_item(Box::new(view), true, true, None, window, cx)
    });
    if let Some(panel) = panel {
        // Before the panel is shown: one with an empty active pane starts a shell of its own.
        panel.update(cx, |panel, _| panel.active_pane = pane);
        workspace.update(cx, |workspace, cx| {
            workspace.reveal_panel::<TerminalPanel>(window, cx)
        });
    }
}

/// How many closed tabs are kept.
#[cfg(test)]
pub(crate) fn kept(cx: &mut App) -> usize {
    cx.default_global::<Closed>().tabs.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn only_the_newest_twenty_tabs_are_kept(cx: &mut TestAppContext) {
        cx.update(|cx| {
            for number in 0..21 {
                let tab = ClosedTab {
                    workspace: WeakEntity::new_invalid(),
                    pane: WeakEntity::new_invalid(),
                    in_panel: true,
                    folder: None,
                    title: Some(number.to_string()),
                    text: None,
                };
                keep(tab, cx);
            }
            assert_eq!(kept(cx), 20);
            let oldest = cx.default_global::<Closed>().tabs.front();
            assert_eq!(oldest.and_then(|tab| tab.title.as_deref()), Some("1"));
        });
    }

    #[test]
    fn kept_text_is_cut_to_the_limits_at_a_line_start() {
        // 600 lines of 1 KiB each.
        let large: String = (0..600)
            .map(|line| format!("{line:03}{}\n", "x".repeat(1020)))
            .collect();
        let cut = within_limits(&large);
        assert_eq!(cut.len(), 524_288);
        assert!(cut.starts_with("088x"), "{:?}", &cut[..8]);

        let long: String = (0..1500).map(|line| format!("{line}\n")).collect();
        let cut = within_limits(&long);
        assert_eq!(cut.lines().count(), 1000);
        assert!(cut.starts_with("500\n"), "{:?}", &cut[..8]);

        assert_eq!(within_limits("one\ntwo"), "one\ntwo");
    }
}
