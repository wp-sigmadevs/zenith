//! Zenith: terminal restore modes (`zenith.terminal.restore`, plan 38 "Restore").
//!
//! Zed restores every saved terminal at launch, so every shell starts at once even with the
//! terminal panel closed. Zenith defaults to `when_opened`: the tabs and splits come back at
//! once, the shell of the tab each pane shows starts at launch, and the other shells start only
//! when their tab is first focused or first drawn; `off` restores nothing; `at_startup` is Zed's
//! behaviour. One-line hooks call in here: `restore_panel` from
//! `TerminalPanel::restore_serialized_state`, `deserialize` from `TerminalView::deserialize`,
//! `start_visible_tabs` from `TerminalPanel::finish_restoration`, and `start_when_visible` at the
//! top of `TerminalView::render`, which starts the shell of a placeholder that is drawn (a tab
//! you switch to) even though focus is elsewhere.

use std::{collections::HashMap, path::PathBuf};

use anyhow::anyhow;
use gpui::{
    App, AppContext as _, Entity, EntityId, Global, Task, TaskExt as _, WeakEntity, Window,
};
use project::{Project, trusted_worktrees::TrustedWorktrees};
use settings::{Settings, SettingsStore, ZenithTerminalRestore};
use terminal::{TerminalBuilder, clean_saved_text, terminal_settings::TerminalSettings};
use util::ResultExt;
use workspace::{Pane, Workspace, WorkspaceId};

use crate::{
    TerminalView, default_working_directory, persistence::TerminalDb, zenith_restore_text,
};

/// The configured mode. Unset means `WhenOpened` (since 2026-12-08), except under tests (own or
/// `test-support` of a dependent crate), where it is `AtStartup` so Zed's restore tests run
/// unchanged.
pub(crate) fn mode_or(
    setting: Option<ZenithTerminalRestore>,
    is_test: bool,
) -> ZenithTerminalRestore {
    setting.unwrap_or(if is_test {
        ZenithTerminalRestore::AtStartup
    } else {
        ZenithTerminalRestore::WhenOpened
    })
}

fn restore_mode(cx: &App) -> ZenithTerminalRestore {
    let setting = cx
        .global::<SettingsStore>()
        .merged_settings()
        .zenith
        .as_ref()
        .and_then(|zenith| zenith.terminal.as_ref()?.restore);
    mode_or(setting, cfg!(any(test, feature = "test-support")))
}

/// Whether the saved panel layout is read and restored at all.
pub(crate) fn restore_panel(cx: &App) -> bool {
    restore_mode(cx) != ZenithTerminalRestore::Off
}

/// `None` leaves `TerminalView::deserialize` to Zed's code (`at_startup`).
pub(crate) fn deserialize(
    project: &Entity<Project>,
    workspace: &WeakEntity<Workspace>,
    workspace_id: WorkspaceId,
    item_id: workspace::ItemId,
    window: &mut Window,
    cx: &mut App,
) -> Option<Task<anyhow::Result<Entity<TerminalView>>>> {
    match restore_mode(cx) {
        ZenithTerminalRestore::AtStartup => None,
        ZenithTerminalRestore::Off => Some(Task::ready(Err(anyhow!(
            "terminal restore is off (zenith.terminal.restore)"
        )))),
        ZenithTerminalRestore::WhenOpened => {
            let (project, workspace) = (project.clone(), workspace.clone());
            Some(window.spawn(cx, async move |cx| {
                let db = cx.update(|_window, cx| TerminalDb::global(cx))?;
                let (saved_cwd, custom_title) = cx
                    .background_spawn({
                        let db = db.clone();
                        async move {
                            let cwd = db
                                .get_working_directory(item_id, workspace_id)
                                .log_err()
                                .flatten()
                                .filter(|cwd| !cwd.as_os_str().is_empty());
                            let title = db
                                .get_custom_title(item_id, workspace_id)
                                .log_err()
                                .flatten()
                                .filter(|title| !title.trim().is_empty());
                            (cwd, title)
                        }
                    })
                    .await;
                let (text, session) = cx
                    .update(|_window, cx| {
                        zenith_restore_text::load(&workspace, workspace_id, item_id, cx)
                    })?
                    .await;
                cx.update(|window, cx| {
                    let cwd = saved_cwd.or_else(|| {
                        workspace
                            .upgrade()
                            .and_then(|workspace| default_working_directory(workspace.read(cx), cx))
                    });
                    let view = placeholder(
                        &project,
                        workspace,
                        Some(workspace_id),
                        cwd.clone(),
                        window,
                        cx,
                    );
                    // Persist under the new item id, so a tab never opened keeps its folder
                    // and title across the next restart (Zed's cleanup drops the old row).
                    let new_id = view.entity_id().as_u64();
                    view.update(cx, |view, cx| {
                        view.custom_title = custom_title.clone();
                        if let Some(text) = text {
                            show_old_text(view, item_id, text, cx);
                        }
                        if let Some(session) = session {
                            zenith_restore_text::offer_session(view, item_id, session, cx);
                        }
                    });
                    cx.background_spawn(async move {
                        if let Some(cwd) = cwd {
                            db.save_working_directory(new_id, workspace_id, cwd).await?;
                        }
                        db.save_custom_title(new_id, workspace_id, custom_title)
                            .await
                    })
                    .detach_and_log_err(cx);
                    view
                })
            }))
        }
    }
}

/// Placeholders whose shell has not started yet, by view, with the folder it will start in.
/// Whoever takes the entry first (first focus, or first draw) starts the one shell.
#[derive(Default)]
struct PendingShells(HashMap<EntityId, Option<PathBuf>>);

impl Global for PendingShells {}

/// The folder each placeholder was made for. Kept once its shell was asked for: that shell may
/// fail to start, or be closed before its folder is known.
#[derive(Default)]
struct StartFolders(HashMap<EntityId, PathBuf>);

impl Global for StartFolders {}

/// The folder a restored or reopened tab started in, or will start in.
pub(crate) fn start_folder(id: EntityId, cx: &App) -> Option<PathBuf> {
    cx.try_global::<StartFolders>()?.0.get(&id).cloned()
}

/// Called from `TerminalView::render`, which only runs while the view is shown: the active tab
/// of an open panel or editor pane. Hidden tabs and a closed panel are not drawn, so they wait.
pub(crate) fn start_when_visible(window: &mut Window, cx: &mut gpui::Context<TerminalView>) {
    let id = cx.entity_id();
    if !cx
        .try_global::<PendingShells>()
        .is_some_and(|pending| pending.0.contains_key(&id))
    {
        return;
    }
    // Not started inside the draw: the spawn updates other entities.
    cx.defer_in(window, move |view, window, cx| {
        if let Some(cwd) = cx.default_global::<PendingShells>().0.remove(&id) {
            view.start_shell(cwd, window, cx);
        }
    });
}

/// Called once the panel's layout is back, also when the panel is closed: starts the shell of the
/// tab each pane would show, so it is ready when the panel opens. The other tabs wait, and so do
/// all tabs of a project with a folder that is not trusted: a shell there can run the folder's code.
pub(crate) fn start_visible_tabs(panes: &[&Entity<Pane>], window: &mut Window, cx: &mut App) {
    for pane in panes {
        let active = pane.read(cx).active_item();
        let Some(view) = active.and_then(|item| item.downcast::<TerminalView>()) else {
            continue;
        };
        if !is_trusted(&view, cx) {
            continue;
        }
        if let Some(cwd) = cx
            .default_global::<PendingShells>()
            .0
            .remove(&view.entity_id())
        {
            view.update(cx, |view, cx| view.start_shell(cwd, window, cx));
        }
    }
}

/// Asks about each folder: the list of restricted ones may not be filled yet at launch.
fn is_trusted(view: &Entity<TerminalView>, cx: &mut App) -> bool {
    let Some(project) = view.read(cx).project.upgrade() else {
        return false;
    };
    let Some(trusted) = TrustedWorktrees::try_get_global(cx) else {
        return true;
    };
    let store = project.read(cx).worktree_store();
    let folders: Vec<_> = store.read(cx).worktrees().collect();
    trusted.update(cx, |trusted, cx| {
        folders
            .iter()
            .all(|folder| trusted.can_trust(&store, folder.read(cx).id(), cx))
    })
}

/// A display-only terminal showing one dim line; the shell starts on the first focus or the
/// first time the tab is drawn.
pub(crate) fn placeholder(
    project: &Entity<Project>,
    workspace: WeakEntity<Workspace>,
    workspace_id: Option<WorkspaceId>,
    cwd: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TerminalView> {
    let settings = TerminalSettings::get_global(cx).clone();
    let path_style = project.read(cx).path_style(cx);
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            settings.cursor_shape,
            settings.alternate_scroll,
            settings.max_scroll_history_lines,
            0,
            cx.background_executor(),
            path_style,
        )
        .subscribe(cx)
    });
    let folder = cwd.as_ref().map_or_else(
        || "home".to_string(),
        |cwd| clean_saved_text(&cwd.display().to_string()),
    );
    terminal.update(cx, |terminal, cx| {
        let line =
            format!("\x1b[2mRestored · shell starts when you open this tab · {folder}\x1b[0m");
        terminal.write_output(line.as_bytes(), cx);
    });
    cx.new(|cx| {
        let view = TerminalView::new(
            terminal,
            workspace,
            workspace_id,
            project.downgrade(),
            window,
            cx,
        );
        // Taken by the first focus or draw, so a second one starts nothing.
        let id = cx.entity_id();
        if let Some(cwd) = cwd.clone() {
            cx.default_global::<StartFolders>().0.insert(id, cwd);
        }
        cx.default_global::<PendingShells>().0.insert(id, cwd);
        cx.on_release(move |_, cx| {
            cx.default_global::<PendingShells>().0.remove(&id);
            cx.default_global::<StartFolders>().0.remove(&id);
        })
        .detach();
        cx.on_focus_in(&view.focus_handle, window, move |view, window, cx| {
            if let Some(cwd) = cx.default_global::<PendingShells>().0.remove(&id) {
                view.start_shell(cwd, window, cx);
            }
        })
        .detach();
        view
    })
}

/// The tab's old text, the "Restored" line and "Starting shell…" (mockup 36b, tab 2).
fn show_old_text(
    view: &TerminalView,
    item_id: workspace::ItemId,
    text: String,
    cx: &mut gpui::Context<TerminalView>,
) {
    let above = zenith_restore_text::restored(view, item_id, text, cx);
    show_starting(view, &above, cx);
}

/// The old text of a reopened tab, and `note`, until its shell is there.
pub(crate) fn show_reopened_text(
    view: &TerminalView,
    text: Option<&str>,
    note: Option<&str>,
    cx: &mut gpui::Context<TerminalView>,
) {
    if let Some(above) = zenith_restore_text::reopened(view, text, note, cx) {
        show_starting(view, &above, cx);
    }
}

fn show_starting(view: &TerminalView, above: &str, cx: &mut gpui::Context<TerminalView>) {
    view.terminal.update(cx, |terminal, cx| {
        // Without a cursor: nothing can be typed yet.
        let output = format!("{above}\n\x1b[2mStarting shell…\x1b[0m\x1b[?25l");
        terminal
            .replace_display_output(output.as_bytes(), cx)
            .log_err();
    });
}

impl TerminalView {
    /// Replaces the placeholder's terminal with a live shell (the task-rerun pattern), or
    /// writes the error into the placeholder. Closing the tab drops the weak handle, so a
    /// late-finishing spawn is discarded with its terminal.
    pub(crate) fn start_shell(
        &mut self,
        cwd: Option<PathBuf>,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(project) = self.project.upgrade() else {
            return;
        };
        let spawn = project.update(cx, |project, cx| project.create_terminal_shell(cwd, cx));
        cx.spawn_in(window, async move |this, cx| match spawn.await {
            Ok(terminal) => {
                this.update_in(cx, |view, window, cx| {
                    view.set_terminal(terminal, window, cx);
                    zenith_restore_text::show_above(view, cx);
                    // Focus may have moved on while the shell was starting.
                    if view.focus_handle.is_focused(window) {
                        view.focus_in(window, cx);
                    }
                    view.mark_needs_serialize(cx);
                    cx.notify();
                })
                // An error here means the tab was closed first, which is fine.
                .ok();
            }
            Err(error) => {
                this.update(cx, |view, cx| {
                    let line = format!("\n\x1b[31mCould not start the shell: {error}\x1b[0m");
                    view.terminal.update(cx, |terminal, cx| {
                        terminal.write_output(line.as_bytes(), cx)
                    });
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::{future::Future, path::Path, time::Duration};

    use super::*;
    use crate::persistence::{
        SerializedAxis, SerializedItems, SerializedPane, SerializedPaneGroup,
        SerializedTerminalPanel,
    };
    use crate::terminal_panel::TerminalPanel;
    use db::kvp::KeyValueStore;
    use gpui::{
        AppContext, Focusable as _, TestAppContext, UpdateGlobal as _, VisualTestContext,
        WindowHandle,
    };
    use project::FakeFs;
    use settings::ZenithTerminalSettingsContent;
    use workspace::{MultiWorkspace, item::SerializableItem as _};

    #[test]
    fn unset_setting_is_when_opened_in_production_and_at_startup_in_tests() {
        assert_eq!(mode_or(None, false), ZenithTerminalRestore::WhenOpened);
        assert_eq!(mode_or(None, true), ZenithTerminalRestore::AtStartup);
    }

    #[test]
    fn a_set_value_wins_over_the_fallback() {
        for mode in [
            ZenithTerminalRestore::Off,
            ZenithTerminalRestore::WhenOpened,
            ZenithTerminalRestore::AtStartup,
        ] {
            assert_eq!(mode_or(Some(mode), false), mode);
            assert_eq!(mode_or(Some(mode), true), mode);
        }
    }

    fn set_mode(cx: &mut TestAppContext, mode: Option<ZenithTerminalRestore>) {
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.zenith.get_or_insert_default().terminal =
                        Some(ZenithTerminalSettingsContent {
                            restore: mode,
                            ..Default::default()
                        });
                });
            });
        });
    }

    /// A workspace with a database id, so the panel layout can be saved and restored.
    async fn setup(
        cx: &mut TestAppContext,
        mode: Option<ZenithTerminalRestore>,
    ) -> (WindowHandle<MultiWorkspace>, Entity<Workspace>, WorkspaceId) {
        init(cx, mode);
        let project = Project::test(FakeFs::new(cx.executor()), [], cx).await;
        open_window(cx, project)
    }

    fn init(cx: &mut TestAppContext, mode: Option<ZenithTerminalRestore>) {
        // Its own database: tests that run at the same time lock each other out of the shared one.
        cx.update(|cx| cx.set_global(db::AppDatabase::test_new()));
        cx.executor().allow_parking();
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            crate::init(cx);
        });
        set_mode(cx, mode);
    }

    fn open_window(
        cx: &mut TestAppContext,
        project: Entity<Project>,
    ) -> (WindowHandle<MultiWorkspace>, Entity<Workspace>, WorkspaceId) {
        let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let (workspace, id) = window
            .update(cx, |multi_workspace, _, cx| {
                let workspace = multi_workspace.workspace().clone();
                let id = workspace.update(cx, |workspace, _| {
                    workspace.set_random_database_id();
                    workspace.database_id().unwrap()
                });
                (workspace, id)
            })
            .unwrap();
        (window, workspace, id)
    }

    /// Saves a layout with two terminals, runs `TerminalPanel::load`, waits, and counts the
    /// restored terminals and those with a running shell.
    async fn restored_terminals(
        cx: &mut TestAppContext,
        mode: Option<ZenithTerminalRestore>,
    ) -> (usize, usize) {
        let (window, workspace, id) = setup(cx, mode).await;
        let layout = SerializedTerminalPanel {
            items: SerializedItems::WithSplits(SerializedPaneGroup::Pane(SerializedPane {
                active: true,
                children: vec![101, 102],
                active_item: Some(101),
                pinned_count: 0,
            })),
            active_item_id: None,
        };
        // Same key format as `TerminalPanel::serialization_key`.
        let key = format!("{:?}-{:?}", "TerminalPanel", i64::from(id).to_string());
        cx.update(|cx| KeyValueStore::global(cx))
            .write_kvp(key, serde_json::to_string(&layout).unwrap())
            .await
            .unwrap();
        let panel = window
            .update(cx, |_, window, cx| {
                let workspace = workspace.downgrade();
                window.spawn(cx, async move |cx| {
                    TerminalPanel::load(workspace, cx.clone()).await
                })
            })
            .unwrap()
            .await
            .unwrap();
        let count = |cx: &mut TestAppContext| {
            panel.read_with(cx, |panel, cx| {
                panel
                    .center
                    .panes()
                    .iter()
                    .map(|pane| pane.read(cx).items_len())
                    .sum::<usize>()
            })
        };
        // Polled rather than awaited: `restoring` is private to the panel. The shells of the
        // `at_startup` control arrive within a few polls.
        for _ in 0..20 {
            cx.background_executor
                .timer(Duration::from_millis(50))
                .await;
            cx.run_until_parked();
            if count(cx) > 0 {
                break;
            }
        }
        let shells = panel.read_with(cx, |panel, cx| {
            panel
                .center
                .panes()
                .iter()
                .flat_map(|pane| pane.read(cx).items().collect::<Vec<_>>())
                .filter_map(|item| item.downcast::<TerminalView>())
                .filter(|view| view.read(cx).terminal().read(cx).pid().is_some())
                .count()
        });
        (count(cx), shells)
    }

    #[gpui::test]
    async fn off_restores_no_terminals(cx: &mut TestAppContext) {
        assert_eq!(
            restored_terminals(cx, Some(ZenithTerminalRestore::Off)).await,
            (0, 0)
        );
    }

    #[gpui::test]
    async fn at_startup_restores_the_saved_terminals(cx: &mut TestAppContext) {
        // Control for the test above: the same saved layout does come back.
        assert_eq!(
            restored_terminals(cx, Some(ZenithTerminalRestore::AtStartup)).await,
            (2, 2)
        );
    }

    #[gpui::test]
    async fn when_opened_restores_both_tabs_and_starts_only_the_active_one(
        cx: &mut TestAppContext,
    ) {
        assert_eq!(
            restored_terminals(cx, Some(ZenithTerminalRestore::WhenOpened)).await,
            (2, 1)
        );
    }

    #[gpui::test]
    async fn unset_setting_restores_in_tests(cx: &mut TestAppContext) {
        assert_eq!(restored_terminals(cx, None).await, (2, 2));
    }

    fn save_layout(
        cx: &mut TestAppContext,
        id: WorkspaceId,
        tabs: &[u64],
    ) -> impl Future<Output = ()> + use<> {
        let layout = SerializedTerminalPanel {
            items: SerializedItems::WithSplits(SerializedPaneGroup::Pane(SerializedPane {
                active: true,
                children: tabs.to_vec(),
                active_item: tabs.first().copied(),
                pinned_count: 0,
            })),
            active_item_id: None,
        };
        let key = format!("{:?}-{:?}", "TerminalPanel", i64::from(id).to_string());
        let kvp = cx.update(|cx| KeyValueStore::global(cx));
        async move {
            kvp.write_kvp(key, serde_json::to_string(&layout).unwrap())
                .await
                .unwrap()
        }
    }

    /// `(tabs, tabs with a running shell)` in the panel.
    fn panel_counts(panel: &Entity<TerminalPanel>, cx: &mut TestAppContext) -> (usize, usize) {
        panel.read_with(cx, |panel, cx| {
            let items = panel
                .center
                .panes()
                .iter()
                .flat_map(|pane| pane.read(cx).items().collect::<Vec<_>>())
                .collect::<Vec<_>>();
            let shells = items
                .iter()
                .filter_map(|item| item.downcast::<TerminalView>())
                .filter(|view| view.read(cx).terminal().read(cx).pid().is_some())
                .count();
            (items.len(), shells)
        })
    }

    /// When the dock opens the panel (`set_active(true)`) relative to the restore: `Early` is a
    /// panel shown at launch, `Late` one opened later, `Never` one that stays closed.
    #[derive(Clone, Copy)]
    enum Activate {
        Early,
        Late,
        Never,
    }

    async fn settle(cx: &mut TestAppContext) {
        for _ in 0..20 {
            cx.background_executor
                .timer(Duration::from_millis(50))
                .await;
            cx.run_until_parked();
        }
    }

    /// Loads the panel over a saved layout of `saved` tabs (none: no layout) through the real
    /// dock path (`add_panel`, then `toggle_panel_focus`) and lets everything settle.
    async fn loaded_panel(
        cx: &mut TestAppContext,
        mode: Option<ZenithTerminalRestore>,
        saved: &[u64],
        activate: Activate,
    ) -> Entity<TerminalPanel> {
        let (window, workspace, id) = setup(cx, mode).await;
        if !saved.is_empty() {
            save_layout(cx, id, saved).await;
        }
        let panel = window
            .update(cx, |_, window, cx| {
                let workspace = workspace.downgrade();
                window.spawn(cx, async move |cx| {
                    TerminalPanel::load(workspace, cx.clone()).await
                })
            })
            .unwrap()
            .await
            .unwrap();
        let open = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| {
                        workspace.add_panel(panel.clone(), window, cx);
                        workspace.toggle_panel_focus::<TerminalPanel>(window, cx);
                    })
                })
                .unwrap()
        };
        if matches!(activate, Activate::Early) {
            open(cx);
        }
        settle(cx).await;
        if matches!(activate, Activate::Late) {
            open(cx);
            settle(cx).await;
        }
        panel
    }

    /// The panel ends with exactly one live terminal and no spinner: a stuck "Starting
    /// terminal" state would leave no tab at all.
    #[gpui::test]
    async fn off_open_panel_ends_with_one_live_shell(cx: &mut TestAppContext) {
        for (saved, activate) in [
            (&[][..], Activate::Early),
            (&[][..], Activate::Late),
            (&[101, 102][..], Activate::Early),
            (&[101, 102][..], Activate::Late),
        ] {
            let panel = loaded_panel(cx, Some(ZenithTerminalRestore::Off), saved, activate).await;
            assert_eq!(panel_counts(&panel, cx), (1, 1), "{saved:?}");
        }
    }

    #[gpui::test]
    async fn off_closed_panel_stays_empty(cx: &mut TestAppContext) {
        let panel = loaded_panel(
            cx,
            Some(ZenithTerminalRestore::Off),
            &[101, 102],
            Activate::Never,
        )
        .await;
        assert_eq!(panel_counts(&panel, cx), (0, 0));
    }

    #[gpui::test]
    async fn when_opened_panel_opened_at_launch_starts_only_the_active_tab(
        cx: &mut TestAppContext,
    ) {
        let created = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = created.clone();
        std::mem::forget(cx.update(|cx| {
            cx.observe_new(move |_: &mut terminal::Terminal, _, _| counter.set(counter.get() + 1))
        }));
        let panel = loaded_panel(
            cx,
            Some(ZenithTerminalRestore::WhenOpened),
            &[101, 102],
            Activate::Early,
        )
        .await;
        assert_eq!(panel_counts(&panel, cx), (2, 1));
        // Two placeholders and one shell: the draw, the focus and the launch start it once.
        assert_eq!(created.get(), 3);
    }

    #[gpui::test]
    async fn when_opened_panel_opened_later_keeps_tabs_and_starts_only_the_active_tab(
        cx: &mut TestAppContext,
    ) {
        // Closed at quit with three terminals, opened after the restore finished.
        let panel = loaded_panel(
            cx,
            Some(ZenithTerminalRestore::WhenOpened),
            &[101, 102, 103],
            Activate::Late,
        )
        .await;
        assert_eq!(panel_counts(&panel, cx), (3, 1));
    }

    /// Which tabs of the panel's first pane have a running shell, in tab order.
    fn tab_shells(panel: &Entity<TerminalPanel>, cx: &mut TestAppContext) -> Vec<bool> {
        panel.read_with(cx, |panel, cx| {
            let pane = panel.center.panes()[0].read(cx);
            pane.items()
                .filter_map(|item| item.downcast::<TerminalView>())
                .map(|view| view.read(cx).terminal().read(cx).pid().is_some())
                .collect()
        })
    }

    fn active_tab(panel: &Entity<TerminalPanel>, cx: &mut TestAppContext) -> usize {
        panel.read_with(cx, |panel, cx| {
            panel.center.panes()[0].read(cx).active_item_index()
        })
    }

    /// `len` tabs where only `started` has a shell.
    fn only(len: usize, started: &[usize]) -> Vec<bool> {
        (0..len).map(|ix| started.contains(&ix)).collect()
    }

    struct Shown {
        window: WindowHandle<MultiWorkspace>,
        workspace: Entity<Workspace>,
        panel: Entity<TerminalPanel>,
        /// Terminals created since the panel was loaded: one per started shell.
        created: std::rc::Rc<std::cell::Cell<usize>>,
    }

    /// Loads the panel over `saved` tabs, adds it to a closed dock, then opens it WITHOUT focus
    /// and keeps focus in the editor area, as when the panel is open at launch.
    async fn shown_without_focus(
        cx: &mut TestAppContext,
        saved: &[u64],
        focus_panel: bool,
    ) -> Shown {
        let (window, workspace, id) = setup(cx, Some(ZenithTerminalRestore::WhenOpened)).await;
        save_layout(cx, id, saved).await;
        let panel = window
            .update(cx, |_, window, cx| {
                let workspace = workspace.downgrade();
                window.spawn(cx, async move |cx| {
                    TerminalPanel::load(workspace, cx.clone()).await
                })
            })
            .unwrap()
            .await
            .unwrap();
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.add_panel(panel.clone(), window, cx)
                })
            })
            .unwrap();
        settle(cx).await;
        // Its shell is ready before the panel is opened.
        let active = active_tab(&panel, cx);
        assert_eq!(tab_shells(&panel, cx), only(saved.len(), &[active]));
        let created = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = created.clone();
        std::mem::forget(cx.update(|cx| {
            cx.observe_new(move |_: &mut terminal::Terminal, _, _| counter.set(counter.get() + 1))
        }));
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.open_panel::<TerminalPanel>(window, cx);
                    if focus_panel {
                        workspace.focus_panel::<TerminalPanel>(window, cx);
                    } else {
                        let pane = workspace.active_pane().clone();
                        pane.update(cx, |pane, cx| window.focus(&pane.focus_handle(cx), cx));
                    }
                })
            })
            .unwrap();
        Shown {
            window,
            workspace,
            panel,
            created,
        }
    }

    fn panel_has_focus(shown: &Shown, cx: &mut TestAppContext) -> bool {
        shown
            .window
            .update(cx, |_, window, cx| {
                shown
                    .panel
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            })
            .unwrap()
    }

    #[gpui::test]
    async fn when_opened_showing_the_panel_starts_no_second_shell(cx: &mut TestAppContext) {
        let shown = shown_without_focus(cx, &[101, 102, 103], false).await;
        settle(cx).await;
        assert!(!panel_has_focus(&shown, cx), "focus stays in the editor");
        let active = active_tab(&shown.panel, cx);
        assert_eq!(tab_shells(&shown.panel, cx), only(3, &[active]));
        assert_eq!(shown.created.get(), 0);
    }

    #[gpui::test]
    async fn when_opened_switching_to_a_placeholder_tab_starts_it_without_focus(
        cx: &mut TestAppContext,
    ) {
        let shown = shown_without_focus(cx, &[101, 102, 103], false).await;
        settle(cx).await;
        let first = active_tab(&shown.panel, cx);
        assert_eq!(tab_shells(&shown.panel, cx), only(3, &[first]));
        let next = (first + 1) % 3;
        shown
            .window
            .update(cx, |_, window, cx| {
                let pane = shown.panel.read(cx).center.panes()[0].clone();
                pane.update(cx, |pane, cx| {
                    pane.activate_item(next, true, false, window, cx)
                });
            })
            .unwrap();
        settle(cx).await;
        assert!(!panel_has_focus(&shown, cx));
        assert_eq!(tab_shells(&shown.panel, cx), only(3, &[first, next]));
        assert_eq!(shown.created.get(), 1);
    }

    #[gpui::test]
    async fn when_opened_inactive_tabs_and_a_closed_panel_stay_unstarted(cx: &mut TestAppContext) {
        let shown = shown_without_focus(cx, &[101, 102, 103], false).await;
        settle(cx).await;
        let active = active_tab(&shown.panel, cx);
        assert_eq!(
            tab_shells(&shown.panel, cx),
            only(3, &[active]),
            "inactive tabs wait"
        );
        let other = (active + 1) % 3;
        // Close the panel and switch tabs behind it: nothing is drawn, nothing starts.
        shown
            .window
            .update(cx, |_, window, cx| {
                shown.workspace.update(cx, |workspace, cx| {
                    workspace.close_panel::<TerminalPanel>(window, cx)
                });
                let pane = shown.panel.read(cx).center.panes()[0].clone();
                pane.update(cx, |pane, cx| {
                    pane.activate_item(other, true, false, window, cx)
                });
            })
            .unwrap();
        settle(cx).await;
        assert_eq!(tab_shells(&shown.panel, cx), only(3, &[active]));
        assert_eq!(shown.created.get(), 0);
    }

    #[gpui::test]
    async fn when_opened_focus_plus_visibility_start_exactly_one_shell(cx: &mut TestAppContext) {
        let shown = shown_without_focus(cx, &[101, 102], true).await;
        settle(cx).await;
        assert!(panel_has_focus(&shown, cx));
        let first = active_tab(&shown.panel, cx);
        let next = (first + 1) % 2;
        shown
            .window
            .update(cx, |_, window, cx| {
                let pane = shown.panel.read(cx).center.panes()[0].clone();
                pane.update(cx, |pane, cx| {
                    pane.activate_item(next, true, true, window, cx)
                });
            })
            .unwrap();
        settle(cx).await;
        assert_eq!(tab_shells(&shown.panel, cx), only(2, &[first, next]));
        assert_eq!(shown.created.get(), 1, "focus and draw share one start");
        // Focus away and back, more draws: still the one shell.
        shown
            .window
            .update(cx, |_, window, cx| {
                shown.workspace.update(cx, |workspace, cx| {
                    workspace.focus_center_pane(window, cx);
                    workspace.focus_panel::<TerminalPanel>(window, cx);
                })
            })
            .unwrap();
        settle(cx).await;
        assert_eq!(shown.created.get(), 1);
    }

    #[gpui::test]
    async fn when_opened_closed_panel_starts_only_the_active_tab(cx: &mut TestAppContext) {
        let panel = loaded_panel(
            cx,
            Some(ZenithTerminalRestore::WhenOpened),
            &[101, 102, 103],
            Activate::Never,
        )
        .await;
        assert_eq!(panel_counts(&panel, cx), (3, 1));
    }

    #[gpui::test]
    async fn when_opened_closed_panel_starts_no_shell_in_an_untrusted_folder(
        cx: &mut TestAppContext,
    ) {
        init(cx, Some(ZenithTerminalRestore::WhenOpened));
        cx.update(|cx| project::trusted_worktrees::init(Default::default(), cx));
        // A folder that also exists on the disk: the shell is a real one.
        let root = std::path::Path::new("/usr");
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree(root, serde_json::json!({ "a.txt": "" }))
            .await;
        for trust in [false, true] {
            let project = Project::test_with_worktree_trust(fs.clone(), [root], cx).await;
            if trust {
                cx.update(|cx| {
                    let store = project.read(cx).worktree_store();
                    let id = store.read(cx).worktrees().next().unwrap().read(cx).id();
                    let paths = [project::trusted_worktrees::PathTrust::Worktree(id)];
                    TrustedWorktrees::try_get_global(cx)
                        .unwrap()
                        .update(cx, |trusted, cx| {
                            trusted.trust(&store, paths.into_iter().collect(), cx)
                        });
                });
            }
            let (window, workspace, id) = open_window(cx, project);
            save_layout(cx, id, &[101, 102]).await;
            let panel = window
                .update(cx, |_, window, cx| {
                    let workspace = workspace.downgrade();
                    window.spawn(cx, async move |cx| {
                        TerminalPanel::load(workspace, cx.clone()).await
                    })
                })
                .unwrap()
                .await
                .unwrap();
            settle(cx).await;
            assert_eq!(panel_counts(&panel, cx), (2, usize::from(trust)));
        }
    }

    #[gpui::test]
    async fn when_opened_closed_panel_starts_the_shown_tab_of_each_split(cx: &mut TestAppContext) {
        let (window, workspace, id) = setup(cx, Some(ZenithTerminalRestore::WhenOpened)).await;
        let pane = |active, active_item, children: Vec<u64>| {
            SerializedPaneGroup::Pane(SerializedPane {
                active,
                active_item: Some(active_item),
                children,
                pinned_count: 0,
            })
        };
        let layout = SerializedTerminalPanel {
            items: SerializedItems::WithSplits(SerializedPaneGroup::Group {
                axis: SerializedAxis(gpui::Axis::Horizontal),
                flexes: None,
                children: vec![
                    pane(true, 101, vec![101, 102]),
                    pane(false, 104, vec![103, 104, 105]),
                ],
            }),
            active_item_id: None,
        };
        let key = format!("{:?}-{:?}", "TerminalPanel", i64::from(id).to_string());
        cx.update(|cx| KeyValueStore::global(cx))
            .write_kvp(key, serde_json::to_string(&layout).unwrap())
            .await
            .unwrap();
        let panel = window
            .update(cx, |_, window, cx| {
                let workspace = workspace.downgrade();
                window.spawn(cx, async move |cx| {
                    TerminalPanel::load(workspace, cx.clone()).await
                })
            })
            .unwrap()
            .await
            .unwrap();
        settle(cx).await;
        let shells: Vec<Vec<bool>> = panel.read_with(cx, |panel, cx| {
            let panes = panel.center.panes().into_iter();
            panes
                .map(|pane| {
                    let items = pane.read(cx).items();
                    items
                        .filter_map(|item| item.downcast::<TerminalView>())
                        .map(|view| view.read(cx).terminal().read(cx).pid().is_some())
                        .collect()
                })
                .collect()
        });
        // The tab that was active, not the last one.
        assert_eq!(shells, [only(2, &[0]), only(3, &[1])]);
    }

    #[gpui::test]
    async fn when_opened_open_panel_without_a_layout_starts_one_shell(cx: &mut TestAppContext) {
        for activate in [Activate::Early, Activate::Late] {
            let panel =
                loaded_panel(cx, Some(ZenithTerminalRestore::WhenOpened), &[], activate).await;
            assert_eq!(panel_counts(&panel, cx), (1, 1));
        }
    }

    #[gpui::test]
    async fn unset_setting_in_tests_still_restores_every_shell(cx: &mut TestAppContext) {
        let panel = loaded_panel(cx, None, &[101, 102], Activate::Early).await;
        assert_eq!(panel_counts(&panel, cx), (2, 2));
    }

    /// Runs `TerminalView::deserialize` (what a tab restore calls) for one saved item.
    async fn restore_item(
        window: WindowHandle<MultiWorkspace>,
        id: WorkspaceId,
        item: u64,
        cx: &mut TestAppContext,
    ) -> anyhow::Result<Entity<TerminalView>> {
        window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let project = workspace.read(cx).project().clone();
                TerminalView::deserialize(project, workspace.downgrade(), id, item, window, cx)
            })
            .unwrap()
            .await
    }

    fn content(view: &Entity<TerminalView>, cx: &mut impl AppContext) -> String {
        view.read_with(cx, |view, cx| view.terminal().read(cx).get_content())
    }

    fn has_shell(view: &Entity<TerminalView>, cx: &mut impl AppContext) -> bool {
        view.read_with(cx, |view, cx| view.terminal().read(cx).pid().is_some())
    }

    /// Adds the view to the centre pane and focuses it, as a click on its tab does.
    fn open_tab(
        workspace: &Entity<Workspace>,
        view: &Entity<TerminalView>,
        cx: &mut VisualTestContext,
    ) {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.active_pane().update(cx, |pane, cx| {
                pane.add_item(Box::new(view.clone()), true, true, None, window, cx)
            });
        });
        cx.run_until_parked();
    }

    async fn wait_until(
        cx: &mut VisualTestContext,
        mut done: impl FnMut(&mut VisualTestContext) -> bool,
    ) -> bool {
        for _ in 0..40 {
            cx.background_executor
                .timer(Duration::from_millis(50))
                .await;
            cx.run_until_parked();
            if done(cx) {
                return true;
            }
        }
        false
    }

    #[gpui::test]
    async fn off_editor_area_terminal_deserialize_errors(cx: &mut TestAppContext) {
        let (window, _workspace, id) = setup(cx, Some(ZenithTerminalRestore::Off)).await;
        assert!(restore_item(window, id, 101, cx).await.is_err());
    }

    #[gpui::test]
    async fn at_startup_editor_area_terminal_deserialize_starts_a_shell(cx: &mut TestAppContext) {
        let (window, _workspace, id) = setup(cx, Some(ZenithTerminalRestore::AtStartup)).await;
        let view = restore_item(window, id, 101, cx).await.unwrap();
        assert!(has_shell(&view, cx));
    }

    #[gpui::test]
    async fn when_opened_placeholder_has_no_shell_and_one_focus_starts_one(
        cx: &mut TestAppContext,
    ) {
        let (window, workspace, id) = setup(cx, Some(ZenithTerminalRestore::WhenOpened)).await;
        let view = restore_item(window, id, 101, cx).await.unwrap();
        assert!(!has_shell(&view, cx), "no shell before the tab is opened");
        assert!(content(&view, cx).contains("shell starts when you open this tab"));

        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        open_tab(&workspace, &view, cx);
        assert!(
            wait_until(cx, |cx| has_shell(&view, cx)).await,
            "first focus starts the shell"
        );
        let first = view.read_with(cx, |view, _| view.terminal().clone());

        // Focus away and back: the pending state is gone, so no second shell replaces it.
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_center_pane(window, cx)
        });
        window.update(cx, |_, window, cx| window.blur(cx)).unwrap();
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            window.focus(&view.focus_handle(cx), cx)
        });
        wait_until(cx, |_| false).await;
        let second = view.read_with(cx, |view, _| view.terminal().clone());
        assert_eq!(first, second, "a second focus must not start another shell");
    }

    #[gpui::test]
    async fn when_opened_failed_spawn_writes_the_error_into_the_tab(cx: &mut TestAppContext) {
        let (window, workspace, id) = setup(cx, Some(ZenithTerminalRestore::WhenOpened)).await;
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.terminal.get_or_insert_default().project.shell =
                        Some(settings::Shell::Program("__nonexistent_shell__".to_owned()));
                });
            });
        });
        let view = restore_item(window, id, 101, cx).await.unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        open_tab(&workspace, &view, cx);
        assert!(
            wait_until(cx, |cx| content(&view, cx)
                .contains("Could not start the shell"))
            .await,
            "the placeholder shows why no shell started"
        );
        assert!(!has_shell(&view, cx));
    }

    #[gpui::test]
    async fn when_opened_tab_keeps_its_folder_and_title_across_a_restart(cx: &mut TestAppContext) {
        let (window, _workspace, _) = setup(cx, Some(ZenithTerminalRestore::WhenOpened)).await;
        // The terminals table has a foreign key to a saved workspace row.
        let id = cx
            .update(|cx| workspace::WorkspaceDb::global(cx))
            .next_id()
            .await
            .unwrap();
        let folder = PathBuf::from("/saved/folder");
        let db = cx.update(|cx| TerminalDb::global(cx));
        db.save_working_directory(101, id, folder.clone())
            .await
            .unwrap();
        db.save_custom_title(101, id, Some("build".into()))
            .await
            .unwrap();

        // First restart: the placeholder shows the folder and keeps the title ...
        let first = restore_item(window, id, 101, cx).await.unwrap();
        cx.run_until_parked();
        assert!(content(&first, cx).contains("/saved/folder"));
        assert_eq!(
            first.read_with(cx, |view, _| view.custom_title().map(str::to_string)),
            Some("build".into())
        );
        // ... and saves both under its own item id, never having opened a shell.
        let new_id = first.entity_id().as_u64();
        assert_eq!(db.get_working_directory(new_id, id).unwrap(), Some(folder));
        assert_eq!(
            db.get_custom_title(new_id, id).unwrap(),
            Some("build".into())
        );

        // Second restart, from the new id: still the same folder and title.
        let second = restore_item(window, id, new_id, cx).await.unwrap();
        assert!(content(&second, cx).contains("/saved/folder"));
        assert_eq!(
            second.read_with(cx, |view, _| view.custom_title().map(str::to_string)),
            Some("build".into())
        );
    }

    /// The panel over two saved tabs with old text, in a folder of its own: 101 is active, 102 is
    /// not. Returns the views in that order.
    async fn with_old_text(
        cx: &mut TestAppContext,
        mode: ZenithTerminalRestore,
    ) -> (
        tempfile::TempDir,
        WindowHandle<MultiWorkspace>,
        Vec<Entity<TerminalView>>,
    ) {
        let (window, workspace, id) = setup(cx, Some(mode)).await;
        set_restore_text(cx, Some(true));
        if cx.update(|cx| cx.has_global::<PlainShell>()) {
            cx.update(|cx| {
                SettingsStore::update_global(cx, |store, cx| {
                    store.update_user_settings(cx, |settings| {
                        settings.terminal.get_or_insert_default().project.shell =
                            Some(settings::Shell::Program("/bin/sh".into()));
                    });
                });
            });
        }
        let dir = tempfile::tempdir().unwrap();
        let text_dir = dir.path().join("text");
        std::fs::create_dir(&text_dir).unwrap();
        for (tab, text) in [(101, "first old\n\x1b[31mred\x1b[0m"), (102, "second old")] {
            let file = text_dir.join(format!("{}-{tab}.txt", i64::from(id)));
            std::fs::write(file, text).unwrap();
        }
        if let Some(session) = cx.update(|cx| cx.try_global::<OldSession>().map(|old| old.0)) {
            // These tests resume: the shell must not find the real Claude Code.
            cx.update(|cx| {
                SettingsStore::update_global(cx, |store, cx| {
                    store.update_user_settings(cx, |settings| {
                        let terminal = settings.terminal.get_or_insert_default();
                        terminal.project.shell = Some(settings::Shell::WithArguments {
                            program: "/bin/sh".into(),
                            args: vec!["-c".into(), "PATH=/nowhere exec /bin/sh".into()],
                            title_override: None,
                        });
                    });
                });
            });
            for tab in [101, 102] {
                let file = text_dir.join(format!("{}-{tab}.session", i64::from(id)));
                std::fs::write(file, session).unwrap();
            }
        }
        cx.update(|cx| zenith_restore_text::init_in(text_dir, cx));
        save_layout(cx, id, &[101, 102]).await;
        let panel = window
            .update(cx, |_, window, cx| {
                let weak = workspace.downgrade();
                window.spawn(cx, async move |cx| {
                    TerminalPanel::load(weak, cx.clone()).await
                })
            })
            .unwrap()
            .await
            .unwrap();
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.add_panel(panel.clone(), window, cx)
                })
            })
            .unwrap();
        settle(cx).await;
        let views = panel.read_with(cx, |panel, cx| {
            let pane = panel.center.panes()[0].read(cx);
            pane.items()
                .filter_map(|item| item.downcast::<TerminalView>())
                .collect()
        });
        (dir, window, views)
    }

    fn set_restore_text(cx: &mut TestAppContext, on: Option<bool>) {
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    let zenith = settings.zenith.get_or_insert_default();
                    zenith.terminal.get_or_insert_default().restore_text = on;
                });
            });
        });
    }

    fn shown_text(view: &Entity<TerminalView>, cx: &mut TestAppContext) -> String {
        view.read_with(cx, |view, cx| view.terminal().read(cx).get_content())
    }

    /// File contents by tab, for the tabs that have a file.
    fn files(dir: &tempfile::TempDir) -> HashMap<String, String> {
        std::fs::read_dir(dir.path().join("text"))
            .unwrap()
            .map(|entry| entry.unwrap())
            .map(|entry| {
                let name = entry.file_name().into_string().unwrap();
                (name, std::fs::read_to_string(entry.path()).unwrap())
            })
            .collect()
    }

    fn saved_for(view: &Entity<TerminalView>, dir: &tempfile::TempDir) -> Option<String> {
        let end = format!("-{}.txt", view.entity_id().as_u64());
        let mut found = files(dir)
            .into_iter()
            .filter(|(name, _)| name.ends_with(&end));
        found.next().map(|(_, text)| text)
    }

    /// Types a command and waits for its output.
    async fn type_command(view: &Entity<TerminalView>, cx: &mut TestAppContext) {
        let terminal = view.read_with(cx, |view, _| view.terminal().clone());
        terminal.update(cx, |terminal, _| terminal.input(&b"echo n''ew\r"[..]));
        for _ in 0..100 {
            settle(cx).await;
            if shown_text(view, cx).contains("new") {
                return;
            }
        }
        panic!("no output: {:?}", shown_text(view, cx));
    }

    #[gpui::test]
    async fn old_text_comes_back_above_the_shell_and_is_saved_again(cx: &mut TestAppContext) {
        for mode in [
            ZenithTerminalRestore::WhenOpened,
            ZenithTerminalRestore::AtStartup,
        ] {
            let (dir, _window, views) = with_old_text(cx, mode).await;
            let active = shown_text(&views[0], cx);
            assert!(
                active.starts_with("first old\nred\nR\u{2063}estored · "),
                "{active:?}"
            );
            assert!(!active.contains("Starting shell"), "{active:?}");
            let waiting = shown_text(&views[1], cx);
            assert!(
                waiting.starts_with("second old\nR\u{2063}estored · "),
                "{waiting:?}"
            );
            assert_eq!(
                waiting.contains("Starting shell…"),
                mode == ZenithTerminalRestore::WhenOpened
            );
            // Under the new ids, without the "Restored" line, and nothing left of the old files.
            assert_eq!(files(&dir).len(), 2);
            assert_eq!(
                saved_for(&views[0], &dir).as_deref(),
                Some("first old\n\x1b[31mred\x1b[0m")
            );
            assert_eq!(saved_for(&views[1], &dir).as_deref(), Some("second old"));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                for entry in std::fs::read_dir(dir.path().join("text")).unwrap() {
                    let mode = entry.unwrap().metadata().unwrap().permissions().mode();
                    assert_eq!(mode & 0o777, 0o600);
                }
            }
        }
    }

    #[gpui::test]
    async fn quitting_saves_only_a_tab_that_was_used(cx: &mut TestAppContext) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(
            saved_for(&views[0], &dir).as_deref(),
            Some("first old\n\x1b[31mred\x1b[0m")
        );
        type_command(&views[0], cx).await;
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        let saved = saved_for(&views[0], &dir).unwrap();
        assert!(saved.starts_with("first old\n"), "{saved:?}");
        assert!(saved.contains("estored · "), "{saved:?}");
        assert!(saved.contains("new"), "{saved:?}");
        // The prompt under the output is left out. Its text depends on the user's own shell setup,
        // so compare with what the tab shows.
        let shown = shown_text(&views[0], cx);
        let prompt = shown.trim_end().lines().last().unwrap().trim();
        assert_ne!(prompt, "new");
        assert!(!saved.trim_end().ends_with(prompt), "{saved:?}");
        assert!(saved.lines().last().unwrap().contains("new"), "{saved:?}");
        assert_eq!(saved_for(&views[1], &dir).as_deref(), Some("second old"));
    }

    #[gpui::test]
    async fn clearing_a_tab_deletes_its_saved_text(cx: &mut TestAppContext) {
        let (dir, window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        window
            .update(cx, |_, window, cx| {
                views[0].update(cx, |view, cx| view.clear(&crate::Clear, window, cx))
            })
            .unwrap();
        settle(cx).await;
        assert_eq!(saved_for(&views[0], &dir), None);
        assert_eq!(saved_for(&views[1], &dir).as_deref(), Some("second old"));
    }

    #[gpui::test]
    async fn clear_in_settings_deletes_everything_and_open_tabs_stay_out(cx: &mut TestAppContext) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        cx.update(|cx| cx.dispatch_action(&zed_actions::zenith_terminal::ClearSavedText));
        settle(cx).await;
        assert_eq!(files(&dir), HashMap::new());
        type_command(&views[0], cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(files(&dir), HashMap::new());
    }

    #[gpui::test]
    async fn turning_the_setting_off_deletes_everything_and_stops_saving(cx: &mut TestAppContext) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        set_restore_text(cx, Some(false));
        settle(cx).await;
        assert_eq!(files(&dir), HashMap::new());
        type_command(&views[0], cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(files(&dir), HashMap::new());
    }

    #[gpui::test]
    async fn closing_a_tab_deletes_its_text_and_closing_the_window_keeps_it(
        cx: &mut TestAppContext,
    ) {
        let (dir, window, mut views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let (kept, closed) = (views[0].downgrade(), views.remove(1));
        let kept_id = kept.entity_id().as_u64();
        window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let panel = workspace.read(cx).panel::<TerminalPanel>(cx).unwrap();
                let pane = panel.read(cx).center.panes()[0].clone();
                pane.update(cx, |pane, cx| {
                    pane.remove_item(closed.entity_id(), false, false, window, cx)
                });
            })
            .unwrap();
        drop(closed);
        settle(cx).await;
        settle(cx).await;
        assert_eq!(files(&dir).len(), 1);

        drop(views);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        settle(cx).await;
        settle(cx).await;
        assert!(kept.upgrade().is_none());
        let names: Vec<_> = files(&dir).into_keys().collect();
        assert_eq!(names.len(), 1);
        assert!(names[0].ends_with(&format!("-{kept_id}.txt")), "{names:?}");
    }

    /// Closes the tab the way its close button does.
    fn close_tab(
        window: &WindowHandle<MultiWorkspace>,
        view: Entity<TerminalView>,
        cx: &mut TestAppContext,
    ) {
        window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let panel = workspace.read(cx).panel::<TerminalPanel>(cx).unwrap();
                let pane = panel.read(cx).center.panes()[0].clone();
                pane.update(cx, |pane, cx| {
                    pane.remove_item(view.entity_id(), false, false, window, cx)
                });
            })
            .unwrap();
        drop(view);
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn quitting_right_after_closing_a_tab_still_deletes_its_text(cx: &mut TestAppContext) {
        let (dir, window, mut views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let closed = views.remove(1);
        let id = closed.entity_id();
        close_tab(&window, closed, cx);
        cx.update(zenith_restore_text::finish).await;
        let names: Vec<_> = files(&dir).into_keys().collect();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(
            !names[0].ends_with(&format!("-{}.txt", id.as_u64())),
            "{names:?}"
        );
    }

    #[gpui::test]
    async fn closing_the_window_saves_what_changed(cx: &mut TestAppContext) {
        let (dir, window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let id = views[0].entity_id().as_u64();
        type_command(&views[0], cx).await;
        drop(views);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        cx.update(zenith_restore_text::finish).await;
        let files = files(&dir);
        let (_, text) = files
            .iter()
            .find(|(name, _)| name.ends_with(&format!("-{id}.txt")))
            .unwrap();
        assert!(text.contains("new"), "{text:?}");
    }

    #[gpui::test]
    async fn text_of_a_full_screen_program_is_not_saved(cx: &mut TestAppContext) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        type_command(&views[0], cx).await;
        cx.update(zenith_restore_text::finish).await;
        let before = saved_for(&views[0], &dir).unwrap();
        let terminal = views[0].read_with(cx, |view, _| view.terminal().clone());
        terminal.update(cx, |terminal, _| {
            terminal.input(&b"printf '\\033[?1049hfull''screen'; sleep 60\r"[..])
        });
        for _ in 0..100 {
            settle(cx).await;
            if shown_text(&views[0], cx).contains("fullscreen") {
                break;
            }
        }
        assert!(shown_text(&views[0], cx).contains("fullscreen"));
        cx.update(zenith_restore_text::finish).await;
        let after = saved_for(&views[0], &dir).unwrap();
        assert!(!after.contains("fullscreen"), "{after:?}");
        assert!(after.starts_with(&before), "{before:?} {after:?}");
    }

    #[gpui::test]
    async fn an_agent_panel_terminal_is_not_saved(cx: &mut TestAppContext) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        cx.update(|cx| cx.dispatch_action(&zed_actions::zenith_terminal::ClearSavedText));
        views[0].update(cx, |view, cx| {
            zenith_restore_text::cleared(view, cx);
            view.show_workspace_actions = Some(false);
        });
        type_command(&views[0], cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(files(&dir), HashMap::new());
        // The same tab in the terminal panel is saved, so the check above means something.
        views[0].update(cx, |view, _| view.show_workspace_actions = None);
        type_command(&views[0], cx).await;
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(files(&dir).len(), 1);
    }

    #[gpui::test]
    async fn moving_a_tab_keeps_its_text(cx: &mut TestAppContext) {
        let (dir, window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let panel = workspace.read(cx).panel::<TerminalPanel>(cx).unwrap();
                let from = panel.read(cx).center.panes()[0].clone();
                let to = workspace.read(cx).active_pane().clone();
                workspace::move_item(&from, &to, views[1].entity_id(), 0, true, window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(saved_for(&views[1], &dir).as_deref(), Some("second old"));
    }

    #[gpui::test]
    async fn the_prompt_is_left_out_although_the_shell_is_gone_when_the_text_is_read(
        cx: &mut TestAppContext,
    ) {
        let (_dir, window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        type_command(&views[0], cx).await;
        settle(cx).await;
        let read = views[0].read_with(cx, |view, cx| {
            let terminal = view.terminal().read(cx);
            terminal
                .saved_text_reader(1000, crate::zenith_agent_tab::is_shell)
                .unwrap()
        });
        drop(views);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        settle(cx).await;
        settle(cx).await;
        let text = read().unwrap();
        assert!(text.lines().last().unwrap().contains("new"), "{text:?}");
    }

    #[gpui::test]
    async fn moving_text_to_a_new_id_respects_clear_and_a_failed_write(cx: &mut TestAppContext) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let id = views[1].read_with(cx, |view, _| i64::from(view.workspace_id.unwrap()));
        let old = dir.path().join("text").join(format!("{id}-900.prev"));
        let restored = |cx: &mut TestAppContext| {
            views[1].update(cx, |view, cx| {
                zenith_restore_text::restored(view, 900, "secret".into(), cx);
            })
        };

        std::fs::write(&old, "secret").unwrap();
        cx.update(|cx| cx.dispatch_action(&zed_actions::zenith_terminal::ClearSavedText));
        restored(cx);
        cx.run_until_parked();
        assert_eq!(files(&dir), HashMap::new());

        // A folder in the place of the new file makes the write fail.
        std::fs::write(&old, "secret").unwrap();
        let new = format!("{id}-{}.txt", views[1].entity_id().as_u64());
        std::fs::create_dir(dir.path().join("text").join(new)).unwrap();
        restored(cx);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "secret");
    }

    /// Saved for both tabs by `with_old_text`.
    struct OldSession(&'static str);
    impl gpui::Global for OldSession {}

    const SESSION: &str = r#"{"id":"3f2a91c4-0b1d-4e2f-8a3b-5c6d7e8f9a0b","name":"orders-n+1"}"#;

    fn offered(view: &Entity<TerminalView>, cx: &mut TestAppContext) -> Option<String> {
        cx.update(|cx| {
            zenith_restore_text::session(view.entity_id(), cx).map(|session| session.tab_label())
        })
    }

    fn sessions(dir: &tempfile::TempDir) -> Vec<String> {
        let files = files(dir).into_iter();
        files
            .filter(|(name, _)| name.contains(".session"))
            .map(|(_, text)| text)
            .collect()
    }

    #[gpui::test]
    async fn restarts_leave_one_restored_line_and_nothing_when_no_command_ran(
        cx: &mut TestAppContext,
    ) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let terminal = views[0].read_with(cx, |view, _| view.terminal().clone());
        for _ in 0..2 {
            terminal.update(cx, |terminal, _| terminal.input(&b"\r"[..]));
            settle(cx).await;
        }
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(
            saved_for(&views[0], &dir).as_deref(),
            Some("first old\n\x1b[31mred\x1b[0m")
        );

        type_command(&views[0], cx).await;
        cx.update(zenith_restore_text::finish).await;
        let saved = saved_for(&views[0], &dir).unwrap();
        let lines = |text: &str| text.matches("\u{2063}estored").count();
        assert_eq!(lines(&saved), 1, "{saved:?}");
        // The next restart.
        let above = views[0].update(cx, |view, cx| {
            zenith_restore_text::restored(view, 900, saved, cx)
        });
        assert_eq!(lines(&above), 1, "{above:?}");
        assert!(
            above.contains("first old") && above.contains("new"),
            "{above:?}"
        );
        assert!(above.lines().last().unwrap().contains("estored · "));
    }

    #[gpui::test]
    async fn a_claude_session_in_front_is_saved_and_forgotten_when_it_ends(
        cx: &mut TestAppContext,
    ) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let config = tempfile::tempdir().unwrap();
        std::fs::create_dir(config.path().join("sessions")).unwrap();
        let path = config.path().to_path_buf();
        cx.update(|cx| cx.set_global(crate::zenith_resume::TestConfigDir(path)));
        let terminal = views[0].read_with(cx, |view, _| view.terminal().clone());
        let front =
            |cx: &mut TestAppContext| terminal.read_with(cx, |terminal, _| terminal.pid().unwrap());
        let shell = front(cx);
        let id = "3f2a91c4-0b1d-4e2f-8a3b-5c6d7e8f9a0b";
        let write_record = |pid, more: &str| {
            let record = format!(r#"{{"pid":{pid},"sessionId":"{id}","name":"orders-n+1"{more}}}"#);
            let file = config.path().join("sessions").join(format!("{pid}.json"));
            std::fs::write(file, record).unwrap();
        };
        // Left over from a crash, and the shell got the same number.
        write_record(shell, "");
        type_command(&views[0], cx).await;
        assert_eq!(front(cx), shell);
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(sessions(&dir), Vec::<String>::new());

        // Stands in for Claude Code: what counts is its name and its record.
        let claude = config.path().join("claude");
        std::os::unix::fs::symlink("/bin/sleep", &claude).unwrap();
        let command = format!("{} 60\r", claude.display());
        terminal.update(cx, |terminal, _| terminal.input(command.into_bytes()));
        for _ in 0..100 {
            settle(cx).await;
            if front(cx) != shell {
                break;
            }
        }
        let pid = front(cx);
        assert_ne!(pid, shell);
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(sessions(&dir), Vec::<String>::new());

        write_record(pid, "");
        // Nothing was asked yet: Claude Code could not resume it.
        let conversations = config.path().join("projects/demo");
        std::fs::create_dir_all(&conversations).unwrap();
        terminal.update(cx, |terminal, _| terminal.input(&b"x"[..]));
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(sessions(&dir), Vec::<String>::new());
        // Asked, by Claude Code's own record.
        write_record(pid, r#","promptedAt":1"#);
        terminal.update(cx, |terminal, _| terminal.input(&b"x"[..]));
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(sessions(&dir), [SESSION]);
        // Asked, by its conversation file.
        write_record(pid, "");
        std::fs::write(conversations.join(format!("{id}.jsonl")), "{}").unwrap();
        terminal.update(cx, |terminal, _| terminal.input(&b"x"[..]));
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(sessions(&dir), [SESSION]);

        terminal.update(cx, |terminal, _| terminal.input(&b"\x03"[..]));
        for _ in 0..100 {
            settle(cx).await;
            if front(cx) == shell {
                break;
            }
        }
        assert_eq!(front(cx), shell);
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(sessions(&dir), Vec::<String>::new());
    }

    #[gpui::test]
    async fn a_saved_session_is_offered_until_it_is_answered(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(OldSession(SESSION)));
        for mode in [
            ZenithTerminalRestore::WhenOpened,
            ZenithTerminalRestore::AtStartup,
        ] {
            let (dir, window, mut views) = with_old_text(cx, mode).await;
            assert_eq!(
                offered(&views[0], cx).as_deref(),
                Some("claude · orders-n+1")
            );
            assert!(offered(&views[1], cx).is_some());
            // Not answered: still there for the next restart, also when Enter was pressed on the
            // empty prompt.
            let press = |key: &'static str, cx: &mut TestAppContext| {
                let key = gpui::Keystroke::parse(key).unwrap();
                views[0].update(cx, |view, cx| view.process_keystroke(&key, cx));
            };
            for _ in 0..3 {
                press("enter", cx);
                settle(cx).await;
            }
            cx.update(zenith_restore_text::finish).await;
            assert!(offered(&views[0], cx).is_some());
            assert_eq!(sessions(&dir), [SESSION, SESSION]);

            if mode == ZenithTerminalRestore::WhenOpened {
                type_command(&views[0], cx).await;
            } else {
                window
                    .update(cx, |_, window, cx| {
                        views[0].update(cx, |view, cx| {
                            crate::zenith_resume::resume(view, window, cx)
                        });
                    })
                    .unwrap();
                let terminal = views[0].read_with(cx, |view, _| view.terminal().clone());
                let sent = terminal.update(cx, |terminal, _| terminal.take_pty_write_log());
                let sent = String::from_utf8(sent.concat()).unwrap();
                let id = "3f2a91c4-0b1d-4e2f-8a3b-5c6d7e8f9a0b";
                assert!(
                    sent.ends_with(&format!("\x05\x15claude --resume {id}\r")),
                    "{sent:?}"
                );
            }
            assert_eq!(offered(&views[0], cx), None);
            settle(cx).await;
            assert_eq!(sessions(&dir), [SESSION]);
            if mode == ZenithTerminalRestore::WhenOpened {
                // Released, as in the app.
                close_tab(&window, views.remove(1), cx);
            } else {
                set_restore_text(cx, Some(false));
                assert_eq!(offered(&views[1], cx), None);
            }
            settle(cx).await;
            assert_eq!(sessions(&dir), Vec::<String>::new());
        }
    }

    #[gpui::test]
    async fn an_offer_outlives_a_failed_write_and_none_comes_with_the_setting_off(
        cx: &mut TestAppContext,
    ) {
        let (dir, _window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let id = views[1].read_with(cx, |view, _| i64::from(view.workspace_id.unwrap()));
        let text = dir.path().join("text");
        let old = text.join(format!("{id}-900.session-prev"));
        let offer = |cx: &mut TestAppContext| {
            let session = crate::zenith_resume::Session::from_json(SESSION).unwrap();
            views[1].update(cx, |view, cx| {
                zenith_restore_text::offer_session(view, 900, session, cx);
            })
        };
        let tab_updates = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = tab_updates.clone();
        cx.update(|cx| {
            cx.subscribe(
                &views[1],
                move |_, event: &workspace::item::ItemEvent, _| {
                    if matches!(event, workspace::item::ItemEvent::UpdateTab) {
                        count.set(count.get() + 1);
                    }
                },
            )
            .detach();
        });
        std::fs::write(&old, SESSION).unwrap();
        // A folder in the place of the new file makes the write fail.
        let new = text.join(format!("{id}-{}.session", views[1].entity_id().as_u64()));
        std::fs::create_dir(&new).unwrap();
        offer(cx);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), SESSION);
        assert_eq!(tab_updates.get(), 1);

        std::fs::remove_dir(&new).unwrap();
        offer(cx);
        cx.run_until_parked();
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(&new).unwrap(), SESSION);

        set_restore_text(cx, Some(false));
        offer(cx);
        assert_eq!(offered(&views[1], cx), None);
    }

    #[gpui::test]
    async fn the_bar_is_drawn_and_each_way_to_answer_it_works(cx: &mut TestAppContext) {
        use workspace::item::ItemEvent;

        cx.update(|cx| cx.set_global(OldSession(SESSION)));
        let tab = |view: &Entity<TerminalView>, cx: &mut TestAppContext| {
            view.read_with(cx, |view, cx| {
                let (icon, color) = (ui::IconName::Terminal, ui::Color::Muted);
                crate::zenith_agent_tab::label(view, "zsh".into(), icon, color, cx).0
            })
        };
        for way in ["close button", "resume button", "dismiss command"] {
            let (_dir, window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
            window
                .update(cx, |multi_workspace, window, cx| {
                    let workspace = multi_workspace.workspace().clone();
                    workspace.update(cx, |workspace, cx| {
                        workspace.focus_panel::<TerminalPanel>(window, cx)
                    });
                })
                .unwrap();
            settle(cx).await;
            assert_eq!(tab(&views[0], cx), "claude · orders-n+1");
            let tab_updates = std::rc::Rc::new(std::cell::Cell::new(0));
            let count = tab_updates.clone();
            cx.update(|cx| {
                cx.subscribe(&views[1], move |_, event: &ItemEvent, _| {
                    if matches!(event, ItemEvent::UpdateTab) {
                        count.set(count.get() + 1);
                    }
                })
                .detach();
            });
            let terminal = views[0].read_with(cx, |view, _| view.terminal().clone());
            terminal.update(cx, |terminal, _| terminal.take_pty_write_log());

            let mut visual = VisualTestContext::from_window(window.into(), cx);
            visual.run_until_parked();
            let bar = visual.debug_bounds("terminal-resume-bar").unwrap();
            assert_eq!(bar.size.height, gpui::px(44.));
            // From the edge: 10 px, the close button of 24 px, 10 px, the resume button.
            let from_edge = |x| gpui::point(bar.right() - gpui::px(x), bar.center().y);
            match way {
                "close button" => visual.simulate_click(from_edge(22.), Default::default()),
                "resume button" => visual.simulate_click(from_edge(70.), Default::default()),
                _ => visual.dispatch_action(zed_actions::zenith_terminal::DismissSession),
            }
            assert!(
                visual.debug_bounds("terminal-resume-bar").is_none(),
                "{way}"
            );
            let sent = terminal.update(cx, |terminal, _| terminal.take_pty_write_log());
            let sent = String::from_utf8(sent.concat()).unwrap();
            assert_eq!(sent.contains("claude --resume"), way == "resume button");
            assert_eq!(offered(&views[0], cx), None, "{way}");
            assert_eq!(tab(&views[0], cx), "zsh");
            assert!(offered(&views[1], cx).is_some());

            if way == "resume button" {
                for _ in 0..20 {
                    settle(cx).await;
                    if shown_text(&views[0], cx).contains("not found") {
                        break;
                    }
                }
                let text = shown_text(&views[0], cx);
                assert!(text.contains("not found"), "ran the real one? {text:?}");
            }

            // The tab behind it is not redrawn by anything else.
            assert_eq!(tab_updates.get(), 0);
            views[1].update(cx, |view, cx| {
                zenith_restore_text::take_session(view, cx);
            });
            assert_eq!(tab_updates.get(), 1);
        }
    }

    /// `/bin/sh` for the tabs of `with_old_text`, so no test depends on the user's shell setup.
    struct PlainShell;
    impl gpui::Global for PlainShell {}

    /// Two tabs in the panel: "first old" with a live shell, "second old" not started yet.
    async fn two_tabs(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        WindowHandle<MultiWorkspace>,
        Entity<Workspace>,
        Entity<TerminalPanel>,
        Vec<Entity<TerminalView>>,
    ) {
        cx.update(|cx| cx.set_global(PlainShell));
        let (dir, window, views) = with_old_text(cx, ZenithTerminalRestore::WhenOpened).await;
        let workspace = window
            .read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone())
            .unwrap();
        let panel = workspace.read_with(cx, |workspace, cx| {
            workspace.panel::<TerminalPanel>(cx).unwrap()
        });
        (dir, window, workspace, panel, views)
    }

    fn panel_views(
        panel: &Entity<TerminalPanel>,
        cx: &mut TestAppContext,
    ) -> Vec<Entity<TerminalView>> {
        panel.read_with(cx, |panel, cx| {
            let panes = panel.center.panes().into_iter();
            panes
                .flat_map(|pane| pane.read(cx).items())
                .filter_map(|item| item.downcast::<TerminalView>())
                .collect()
        })
    }

    async fn focus_terminals(
        window: &WindowHandle<MultiWorkspace>,
        workspace: &Entity<Workspace>,
        cx: &mut TestAppContext,
    ) {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.focus_panel::<TerminalPanel>(window, cx);
                })
            })
            .unwrap();
        settle(cx).await;
    }

    /// cmd-shift-t, wherever the focus is.
    async fn press(window: &WindowHandle<MultiWorkspace>, cx: &mut TestAppContext) {
        cx.dispatch_action((*window).into(), workspace::ReopenClosedItem);
        settle(cx).await;
    }

    async fn wait_for(cx: &mut TestAppContext, mut done: impl FnMut(&mut TestAppContext) -> bool) {
        for _ in 0..100 {
            if done(cx) {
                return;
            }
            settle(cx).await;
        }
        panic!("gave up waiting");
    }

    /// A terminal without a shell in the editor area, focused.
    fn editor_terminal(
        window: &WindowHandle<MultiWorkspace>,
        workspace: &Entity<Workspace>,
        cx: &mut TestAppContext,
    ) -> Entity<TerminalView> {
        let project = workspace.read_with(cx, |workspace, _| workspace.project().clone());
        let (_, _, view) =
            crate::tests::add_display_only_terminal(&project, *window, true, false, cx);
        cx.run_until_parked();
        view
    }

    /// Opens a file in the editor area and closes it again, so there is a file to reopen.
    async fn close_a_file(
        window: &WindowHandle<MultiWorkspace>,
        workspace: &Entity<Workspace>,
        cx: &mut TestAppContext,
    ) {
        let project = workspace.read_with(cx, |workspace, _| workspace.project().clone());
        let fs = project.read_with(cx, |project, _| project.fs().as_fake());
        fs.insert_tree("/root", serde_json::json!({ "a.txt": "" }))
            .await;
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree("/root", true, cx)
            })
            .await
            .unwrap();
        cx.run_until_parked();
        let path = project.read_with(cx, |project, cx| {
            let worktree = project.worktrees(cx).next().unwrap();
            let file = util::rel_path::RelPath::new(
                std::path::Path::new("a.txt"),
                util::paths::PathStyle::local(),
            )
            .unwrap();
            project::ProjectPath {
                worktree_id: worktree.read(cx).id(),
                path: file.as_ref().into(),
            }
        });
        let item = window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.open_path(path, None, true, window, cx)
                })
            })
            .unwrap()
            .await
            .unwrap();
        window
            .update(cx, |_, window, cx| {
                let pane = workspace.read(cx).active_pane().clone();
                pane.update(cx, |pane, cx| {
                    let intent = workspace::SaveIntent::Close;
                    pane.close_item_by_id(item.item_id(), intent, window, cx)
                })
            })
            .unwrap()
            .await
            .unwrap();
        settle(cx).await;
    }

    /// The names of the open files in the editor area.
    fn open_files(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Vec<String> {
        workspace.read_with(cx, |workspace, cx| {
            let panes = workspace.panes().iter();
            panes
                .flat_map(|pane| pane.read(cx).items())
                .filter_map(|item| item.project_path(cx))
                .filter_map(|path| path.path.file_name().map(str::to_string))
                .collect()
        })
    }

    fn folder_of(view: &Entity<TerminalView>, cx: &mut TestAppContext) -> Option<PathBuf> {
        view.read_with(cx, |view, cx| {
            let folder = view.terminal().read(cx).working_directory()?;
            std::fs::canonicalize(folder).ok()
        })
    }

    fn set_folder(view: &Entity<TerminalView>, folder: PathBuf, cx: &mut TestAppContext) {
        let id = view.entity_id();
        cx.update(|cx| {
            cx.default_global::<StartFolders>()
                .0
                .insert(id, folder.clone());
            cx.default_global::<PendingShells>()
                .0
                .insert(id, Some(folder));
        });
    }

    fn title_of(view: &Entity<TerminalView>, cx: &mut TestAppContext) -> Option<String> {
        view.read_with(cx, |view, _| view.custom_title().map(str::to_string))
    }

    /// Drops the window, and with it the shells.
    async fn end(window: WindowHandle<MultiWorkspace>, cx: &mut TestAppContext) {
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        settle(cx).await;
    }

    // Row 3a.
    #[gpui::test]
    async fn a_closed_tab_reopens_with_its_name_folder_and_text(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        let folder = tempfile::tempdir().unwrap();
        set_folder(&views[1], folder.path().to_path_buf(), cx);
        views[1].update(cx, |view, cx| {
            view.set_custom_title(Some("build".into()), cx)
        });
        close_tab(&window, views.remove(1), cx);
        focus_terminals(&window, &workspace, cx).await;
        let created = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = created.clone();
        std::mem::forget(cx.update(|cx| {
            cx.observe_new(move |_: &mut terminal::Terminal, _, _| counter.set(counter.get() + 1))
        }));

        press(&window, cx).await;
        let now = panel_views(&panel, cx);
        assert_eq!(now.len(), 2);
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.center.panes().len()),
            1
        );
        assert_eq!(title_of(&now[1], cx).as_deref(), Some("build"));
        wait_for(cx, |cx| {
            folder_of(&now[1], cx) == std::fs::canonicalize(folder.path()).ok()
        })
        .await;
        let text = shown_text(&now[1], cx);
        assert!(
            text.starts_with("second old\nR\u{2063}estored · "),
            "{text:?}"
        );
        // The placeholder and one shell.
        assert_eq!(created.get(), 2);
        drop((views, now));
        end(window, cx).await;
    }

    // Row 3b, and the action on the panel rather than on a terminal.
    #[gpui::test]
    async fn closed_tabs_reopen_newest_first(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        views[0].update(cx, |view, cx| {
            view.set_custom_title(Some("first".into()), cx)
        });
        views[1].update(cx, |view, cx| {
            view.set_custom_title(Some("second".into()), cx)
        });
        close_tab(&window, views.remove(0), cx);
        close_tab(&window, views.remove(0), cx);
        editor_terminal(&window, &workspace, cx);

        press(&window, cx).await;
        let now = panel_views(&panel, cx);
        assert_eq!(now.len(), 1);
        assert_eq!(title_of(&now[0], cx).as_deref(), Some("second"));

        // Something else in the panel has the focus, as the pane does from the tab menu.
        window
            .update(cx, |_, window, cx| {
                let pane = panel.read(cx).center.panes()[0].clone();
                let other = cx.new(workspace::item::test::TestItem::new);
                pane.update(cx, |pane, cx| {
                    pane.add_item(Box::new(other), true, true, None, window, cx)
                });
            })
            .unwrap();
        settle(cx).await;
        press(&window, cx).await;
        let titles: Vec<_> = panel_views(&panel, cx)
            .iter()
            .map(|view| title_of(view, cx))
            .collect();
        assert_eq!(titles.len(), 2);
        assert!(titles.contains(&Some("first".to_string())), "{titles:?}");
        drop((views, now));
        end(window, cx).await;
    }

    // Row 3c.
    #[gpui::test]
    async fn a_terminal_never_reopens_a_file(cx: &mut TestAppContext) {
        let (_dir, window, workspace, _panel, views) = two_tabs(cx).await;
        close_a_file(&window, &workspace, cx).await;
        focus_terminals(&window, &workspace, cx).await;
        press(&window, cx).await;
        assert_eq!(open_files(&workspace, cx), Vec::<String>::new());
        drop(views);
        end(window, cx).await;
    }

    // Row 3d.
    #[gpui::test]
    async fn the_editor_still_reopens_the_file(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        close_tab(&window, views.remove(1), cx);
        close_a_file(&window, &workspace, cx).await;
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| workspace.focus_center_pane(window, cx))
            })
            .unwrap();
        settle(cx).await;
        press(&window, cx).await;
        assert_eq!(open_files(&workspace, cx), ["a.txt"]);
        assert_eq!(panel_views(&panel, cx).len(), 1);
        drop(views);
        end(window, cx).await;
    }

    // Row 3e.
    #[gpui::test]
    async fn a_tab_of_a_gone_split_reopens_in_the_active_pane(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        let closed = views.remove(1);
        window
            .update(cx, |_, window, cx| {
                let pane = panel.read(cx).center.panes()[0].clone();
                pane.update(cx, |pane, cx| {
                    pane.activate_item(1, true, true, window, cx);
                    cx.emit(workspace::pane::Event::Split {
                        direction: workspace::SplitDirection::Right,
                        mode: workspace::pane::SplitMode::MovePane,
                    });
                });
            })
            .unwrap();
        settle(cx).await;
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.center.panes().len()),
            2
        );
        window
            .update(cx, |_, window, cx| {
                let split = panel.read(cx).center.panes().into_iter().find(|pane| {
                    pane.read(cx)
                        .items()
                        .any(|item| item.item_id() == closed.entity_id())
                });
                split.unwrap().clone().update(cx, |pane, cx| {
                    pane.remove_item(closed.entity_id(), false, true, window, cx)
                });
            })
            .unwrap();
        drop(closed);
        settle(cx).await;
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.center.panes().len()),
            1
        );
        focus_terminals(&window, &workspace, cx).await;
        press(&window, cx).await;
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.center.panes().len()),
            1
        );
        assert_eq!(panel_views(&panel, cx).len(), 2);
        drop(views);
        end(window, cx).await;
    }

    // Row 3f.
    #[gpui::test]
    async fn a_moved_tab_is_not_a_closed_one(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, views) = two_tabs(cx).await;
        window
            .update(cx, |_, window, cx| {
                let from = panel.read(cx).center.panes()[0].clone();
                let to = workspace.read(cx).active_pane().clone();
                workspace::move_item(&from, &to, views[1].entity_id(), 0, true, window, cx);
            })
            .unwrap();
        settle(cx).await;
        assert_eq!(cx.update(crate::zenith_reopen::kept), 0);
        focus_terminals(&window, &workspace, cx).await;
        press(&window, cx).await;
        assert_eq!(panel_views(&panel, cx).len(), 1);
        drop(views);
        end(window, cx).await;
    }

    // Row 3g.
    #[gpui::test]
    async fn closed_text_is_written_only_once_the_tab_is_back(cx: &mut TestAppContext) {
        let (dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        close_tab(&window, views.remove(1), cx);
        settle(cx).await;
        cx.update(zenith_restore_text::finish).await;
        assert_eq!(files(&dir).len(), 1);
        focus_terminals(&window, &workspace, cx).await;
        press(&window, cx).await;
        cx.update(zenith_restore_text::finish).await;
        let now = panel_views(&panel, cx);
        assert_eq!(saved_for(&now[1], &dir).as_deref(), Some("second old"));
        drop((views, now));
        end(window, cx).await;
    }

    // Row 3h.
    #[gpui::test]
    async fn cleared_saved_text_does_not_come_back(cx: &mut TestAppContext) {
        // Tab 0 has a live shell, tab 1 does not; clear after closing, or before.
        for (tab, clear_first) in [(0, false), (1, false), (0, true), (1, true)] {
            let (dir, window, workspace, panel, mut views) = two_tabs(cx).await;
            let clear = |cx: &mut TestAppContext| {
                cx.update(|cx| cx.dispatch_action(&zed_actions::zenith_terminal::ClearSavedText));
                cx.run_until_parked();
            };
            if clear_first {
                clear(cx);
            }
            close_tab(&window, views.remove(tab), cx);
            if !clear_first {
                clear(cx);
            }
            focus_terminals(&window, &workspace, cx).await;
            press(&window, cx).await;
            let now = panel_views(&panel, cx);
            assert_eq!(now.len(), 2);
            wait_for(cx, |cx| has_live_shell(&now[1], cx)).await;
            let text = shown_text(&now[1], cx);
            assert!(!text.contains(" old"), "{tab} {clear_first} {text:?}");
            assert!(!text.contains("estored"), "{tab} {clear_first} {text:?}");
            assert_eq!(saved_for(&now[1], &dir), None);
            drop((views, now));
            end(window, cx).await;
        }
    }

    fn has_live_shell(view: &Entity<TerminalView>, cx: &mut TestAppContext) -> bool {
        view.read_with(cx, |view, cx| view.terminal().read(cx).pid().is_some())
    }

    // Row 3i.
    #[gpui::test]
    async fn a_deleted_folder_is_said_and_the_shell_starts_elsewhere(cx: &mut TestAppContext) {
        let (dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        let folder = dir.path().join("gone");
        set_folder(&views[1], folder, cx);
        close_tab(&window, views.remove(1), cx);
        focus_terminals(&window, &workspace, cx).await;
        press(&window, cx).await;
        let now = panel_views(&panel, cx);
        let home = dirs::home_dir().and_then(|home| std::fs::canonicalize(home).ok());
        wait_for(cx, |cx| folder_of(&now[1], cx) == home).await;
        let text = shown_text(&now[1], cx).replace('\n', "");
        assert!(text.contains("gone no longer exists."), "{text:?}");
        assert!(text.contains("This shell started in "), "{text:?}");
        drop((views, now));
        end(window, cx).await;
    }

    // Row 3k.
    #[gpui::test]
    async fn a_tab_closed_in_one_project_stays_closed_in_another(cx: &mut TestAppContext) {
        let (_dir, window, _workspace, panel, mut views) = two_tabs(cx).await;
        close_tab(&window, views.remove(1), cx);
        let project = Project::test(FakeFs::new(cx.executor()), [], cx).await;
        let (other_window, other, _) = open_window(cx, project);
        editor_terminal(&other_window, &other, cx);
        press(&other_window, cx).await;
        assert_eq!(panel_views(&panel, cx).len(), 1);
        let items = other.read_with(cx, |other, cx| other.active_pane().read(cx).items_len());
        assert_eq!(items, 1);
        assert_eq!(cx.update(crate::zenith_reopen::kept), 1);
        drop(views);
        end(other_window, cx).await;
        end(window, cx).await;
    }

    #[gpui::test]
    async fn closed_tabs_are_forgotten_with_their_workspace(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        close_tab(&window, views.remove(1), cx);
        assert_eq!(cx.update(crate::zenith_reopen::kept), 1);
        let gone = workspace.downgrade();
        drop((workspace, panel, views));
        end(window, cx).await;
        assert!(gone.upgrade().is_none());
        assert_eq!(cx.update(crate::zenith_reopen::kept), 0);
    }

    // Row 3l.
    #[gpui::test]
    async fn tasks_are_forgotten_and_agent_terminals_reopen_files(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        let project = workspace.read_with(cx, |workspace, _| workspace.project().clone());
        let spawn = task::SpawnInTerminal {
            label: "sleep".into(),
            command: Some("sleep".into()),
            args: vec!["60".into()],
            ..Default::default()
        };
        let terminal = project
            .update(cx, |project, cx| project.create_terminal_task(spawn, cx))
            .await
            .unwrap();
        let task_view = window
            .update(cx, |_, window, cx| {
                let pane = panel.read(cx).center.panes()[0].clone();
                let view = cx.new(|cx| {
                    let weak = workspace.downgrade();
                    TerminalView::new(terminal, weak, None, project.downgrade(), window, cx)
                });
                pane.update(cx, |pane, cx| {
                    pane.add_item(Box::new(view.clone()), true, false, None, window, cx)
                });
                view
            })
            .unwrap();
        close_tab(&window, task_view, cx);
        assert_eq!(cx.update(crate::zenith_reopen::kept), 0);

        close_tab(&window, views.remove(1), cx);
        close_a_file(&window, &workspace, cx).await;
        let agent = editor_terminal(&window, &workspace, cx);
        agent.update(cx, |view, cx| view.set_show_workspace_actions(false, cx));
        settle(cx).await;
        press(&window, cx).await;
        assert_eq!(open_files(&workspace, cx), ["a.txt"]);
        assert_eq!(panel_views(&panel, cx).len(), 1);
        drop((views, agent));
        end(window, cx).await;
    }

    // Row 3m, and the text of a tab whose shell was live.
    #[gpui::test]
    async fn a_tab_closed_by_exit_reopens(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        focus_terminals(&window, &workspace, cx).await;
        type_command(&views[0], cx).await;
        let folder = tempfile::tempdir().unwrap();
        change_folder(&views[0], folder.path(), cx).await;
        let terminal = views[0].read_with(cx, |view, _| view.terminal().clone());
        terminal.update(cx, |terminal, _| terminal.input(&b"exit\r"[..]));
        drop(terminal);
        views.remove(0);
        wait_for(cx, |cx| panel_views(&panel, cx).len() == 1).await;
        focus_terminals(&window, &workspace, cx).await;
        press(&window, cx).await;
        let now = panel_views(&panel, cx);
        assert_eq!(now.len(), 2);
        wait_for(cx, |cx| has_live_shell(&now[1], cx)).await;
        let text = shown_text(&now[1], cx);
        assert!(text.starts_with("first old\n"), "{text:?}");
        assert!(text.contains("new"), "{text:?}");
        let folder = std::fs::canonicalize(folder.path()).ok();
        wait_for(cx, |cx| folder_of(&now[1], cx) == folder).await;
        drop((views, now));
        end(window, cx).await;
    }

    async fn change_folder(view: &Entity<TerminalView>, folder: &Path, cx: &mut TestAppContext) {
        let terminal = view.read_with(cx, |view, _| view.terminal().clone());
        let line = format!("cd '{}'\n", folder.display());
        terminal.update(cx, |terminal, _| terminal.paste(&line));
        let folder = std::fs::canonicalize(folder).ok();
        wait_for(cx, |cx| folder_of(view, cx) == folder).await;
    }

    #[gpui::test]
    async fn a_tab_whose_shell_did_not_start_reopens_in_its_folder(cx: &mut TestAppContext) {
        let (_dir, window, workspace, panel, mut views) = two_tabs(cx).await;
        let set_shell = |shell: &str, cx: &mut TestAppContext| {
            let shell = settings::Shell::Program(shell.to_owned());
            cx.update(|cx| {
                SettingsStore::update_global(cx, |store, cx| {
                    store.update_user_settings(cx, |settings| {
                        settings.terminal.get_or_insert_default().project.shell = Some(shell);
                    });
                });
            });
        };
        let folder = tempfile::tempdir().unwrap();
        set_folder(&views[1], folder.path().to_path_buf(), cx);
        close_tab(&window, views.remove(1), cx);
        focus_terminals(&window, &workspace, cx).await;
        set_shell("__nonexistent_shell__", cx);
        press(&window, cx).await;
        let failed = panel_views(&panel, cx).remove(1);
        wait_for(cx, |cx| {
            shown_text(&failed, cx).contains("Could not start the shell")
        })
        .await;

        set_shell("/bin/sh", cx);
        close_tab(&window, failed, cx);
        press(&window, cx).await;
        let now = panel_views(&panel, cx);
        assert_eq!(now.len(), 2);
        let folder = std::fs::canonicalize(folder.path()).ok();
        wait_for(cx, |cx| folder_of(&now[1], cx) == folder).await;
        drop((views, now));
        end(window, cx).await;
    }
}
