//! UI-09 9.4b: the run gate behind `workspace::tasks` and `debugger_ui::start_session`, proven
//! with a terminal that counts the tasks it is asked to start. A hang is a failure.

use std::{
    cell::Cell,
    path::Path,
    process::ExitStatus,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use editor::{Editor, EditorEvent};
use gpui::{
    App, AppContext as _, Entity, Task, TestAppContext, VisualTestContext, Window, WindowHandle,
};
use project::{
    Project, TaskSourceKind, Worktree,
    task_store::TaskSettingsLocation,
    trusted_worktrees::{PathTrust, TrustedWorktrees},
};
use serde_json::json;
use task::{
    BuildTaskDefinition, DebugScenario, SaveStrategy, SharedTaskContext, SpawnInTerminal,
    TaskContext, TaskTemplate,
};
use workspace::{
    AppState, MultiWorkspace, Workspace,
    security_modal::{SecurityModal, ZenithRunGate},
    tasks::ScheduledTaskResult,
};

#[cfg(unix)]
use std::os::unix::process::ExitStatusExt as _;
#[cfg(windows)]
use std::os::windows::process::ExitStatusExt as _;

const GLOBAL_TASKS: &str = r#"[{ "label": "build it", "command": "echo", "args": ["hi"] }]"#;

/// A terminal that only counts the tasks it is asked to start, and says each one succeeded.
struct CountSpawns(Arc<AtomicUsize>);

impl workspace::TerminalProvider for CountSpawns {
    fn spawn(
        &self,
        _: SpawnInTerminal,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Option<anyhow::Result<ExitStatus>>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Task::ready(Some(Ok(ExitStatus::from_raw(0))))
    }
}

#[derive(Clone, Copy)]
struct Setup {
    /// `zenith_trust::init` ran (the gate is registered).
    gate: bool,
    /// The worktree trust store exists.
    store: bool,
}

const GATED: Setup = Setup {
    gate: true,
    store: true,
};

fn init_zenith(setup: Setup, cx: &mut App) {
    zenith_ui::init(cx);
    if setup.gate {
        crate::init(cx);
    }
    if setup.store {
        project::trusted_worktrees::init(Default::default(), cx);
    }
}

fn init_app(setup: Setup, cx: &mut TestAppContext) -> Arc<AppState> {
    cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        project::task_store::TaskStore::init(None);
        tasks_ui::init(cx);
        init_zenith(setup, cx);
        app_state
    })
}

/// A project on `roots` (every one a folder with `a.php`), restricted until trusted, whose
/// terminal counts what it is asked to start.
async fn fixture<'a>(
    setup: Setup,
    roots: &[&str],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Project>,
    Entity<Workspace>,
    Arc<AtomicUsize>,
    &'a mut VisualTestContext,
) {
    let app_state = init_app(setup, cx);
    for dir in roots {
        app_state
            .fs
            .as_fake()
            .insert_tree(dir, json!({ "a.php": "" }))
            .await;
    }
    let project =
        Project::test_with_worktree_trust(app_state.fs.clone(), roots.iter().map(Path::new), cx)
            .await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    let spawned = Arc::new(AtomicUsize::new(0));
    workspace.update(cx, |workspace, _| {
        workspace.set_terminal_provider(CountSpawns(spawned.clone()))
    });
    cx.run_until_parked();
    (project, workspace, spawned, cx)
}

fn trust_all(project: &Entity<Project>, cx: &mut VisualTestContext) {
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let ids = project.read_with(cx, |project, cx| {
        project
            .worktrees(cx)
            .map(|worktree| PathTrust::Worktree(worktree.read(cx).id()))
            .collect()
    });
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    trusted.update(cx, |trusted, cx| trusted.trust(&store, ids, cx));
    cx.run_until_parked();
}

/// Takes trust back synchronously, as "Revoke" does (no restart), then re-restricts every
/// worktree of `project`.
fn restrict(project: &Entity<Project>, path: &str, cx: &mut App) {
    let store = project.read(cx).worktree_store();
    let ids = project
        .read(cx)
        .worktrees(cx)
        .map(|worktree| worktree.read(cx).id())
        .collect::<Vec<_>>();
    let trusted = TrustedWorktrees::try_get_global(cx).expect("trust store");
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path), cx, |_, cx| {
                cx.background_spawn(async {})
            })
            .expect("revoke");
        for id in ids {
            trusted.can_trust(&store, id, cx);
        }
    });
}

fn is_restricted(project: &Entity<Project>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
    })
}

fn modal_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<SecurityModal>(cx).is_some()
    })
}

fn spawns(spawned: &Arc<AtomicUsize>) -> usize {
    spawned.load(Ordering::SeqCst)
}

fn echo() -> TaskTemplate {
    TaskTemplate {
        label: "echo".into(),
        command: "echo".into(),
        ..Default::default()
    }
}

fn schedule_echo(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.schedule_task(
            TaskSourceKind::UserInput,
            &echo(),
            &TaskContext::default(),
            false,
            window,
            cx,
        )
    });
    cx.run_until_parked();
}

fn add_global_task(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let inventory = workspace.read_with(cx, |workspace, cx| {
        workspace
            .project()
            .read(cx)
            .task_store()
            .read(cx)
            .task_inventory()
            .cloned()
            .expect("task inventory")
    });
    inventory.update(cx, |inventory, _| {
        inventory
            .update_file_based_tasks(
                TaskSettingsLocation::Global(Path::new("/zed-config/tasks.json")),
                Some(GLOBAL_TASKS),
            )
            .expect("global tasks parse")
    });
}

fn schedule_with_completion(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Rc<Cell<Option<ScheduledTaskResult>>> {
    let result = Rc::new(Cell::new(None));
    let seen = result.clone();
    workspace.update_in(cx, |workspace, window, cx| {
        let resolved = echo()
            .resolve_task(
                &TaskSourceKind::UserInput.to_id_base(),
                &TaskContext::default(),
            )
            .expect("echo resolves");
        workspace.schedule_resolved_task_with_completion(
            TaskSourceKind::UserInput,
            resolved,
            true,
            move |outcome, _| seen.set(Some(outcome)),
            window,
            cx,
        );
    });
    cx.run_until_parked();
    result
}

#[gpui::test]
async fn schedule_task_is_refused_while_restricted(cx: &mut TestAppContext) {
    let (project, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    assert!(is_restricted(&project, cx));
    schedule_echo(&workspace, cx);
    assert_eq!(
        spawns(&spawned),
        0,
        "no task starts in a restricted project"
    );
    assert!(modal_open(&workspace, cx), "the trust dialog opens");
}

#[gpui::test]
async fn spawn_by_name_is_refused_while_restricted(cx: &mut TestAppContext) {
    let (_, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    add_global_task(&workspace, cx);
    cx.dispatch_action(tasks_ui::Spawn::ByName {
        task_name: "build it".into(),
        reveal_target: None,
    });
    cx.run_until_parked();
    assert_eq!(spawns(&spawned), 0);
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn rerun_after_the_project_turns_restricted_is_refused(cx: &mut TestAppContext) {
    let (project, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    trust_all(&project, cx);
    schedule_echo(&workspace, cx);
    assert_eq!(spawns(&spawned), 1, "a trusted project runs the task");

    cx.update(|_, cx| restrict(&project, "/proj", cx));
    assert!(is_restricted(&project, cx));
    cx.dispatch_action(tasks_ui::Rerun::default());
    cx.run_until_parked();
    assert_eq!(spawns(&spawned), 1, "the rerun does not start");
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn a_runnable_completes_as_cancelled_while_restricted(cx: &mut TestAppContext) {
    let (_, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    let result = schedule_with_completion(&workspace, cx);
    assert_eq!(result.get(), Some(ScheduledTaskResult::Cancelled));
    assert_eq!(spawns(&spawned), 0);
}

#[gpui::test]
async fn a_project_restricted_during_the_save_step_is_refused(cx: &mut TestAppContext) {
    let (project, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    trust_all(&project, cx);
    let editor = workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(
                "/proj/a.php".into(),
                workspace::OpenOptions::default(),
                window,
                cx,
            )
        })
        .await
        .expect("file opens")
        .downcast::<Editor>()
        .expect("an editor");
    editor.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));

    // The project turns restricted the moment the save step finishes: only a gate that sits
    // after `save_for_task` sees it.
    let saved = Rc::new(Cell::new(false));
    let (seen, handle) = (saved.clone(), project.clone());
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, event: &EditorEvent, cx| {
            if matches!(event, EditorEvent::Saved) {
                seen.set(true);
                restrict(&handle, "/proj", cx);
            }
        })
    });
    let task = TaskTemplate {
        save: SaveStrategy::All,
        ..echo()
    };
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.schedule_task(
            TaskSourceKind::UserInput,
            &task,
            &TaskContext::default(),
            false,
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert!(saved.get(), "the save step ran");
    assert!(is_restricted(&project, cx));
    assert_eq!(spawns(&spawned), 0, "the gate looks after the save step");
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn a_trusted_project_runs_tasks(cx: &mut TestAppContext) {
    let (project, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    trust_all(&project, cx);
    let result = schedule_with_completion(&workspace, cx);
    assert_eq!(result.get(), Some(ScheduledTaskResult::Success));
    assert_eq!(spawns(&spawned), 1);
    assert!(!modal_open(&workspace, cx));
}

#[gpui::test]
async fn no_trust_store_fails_closed(cx: &mut TestAppContext) {
    let setup = Setup {
        gate: true,
        store: false,
    };
    let (_, workspace, spawned, cx) = fixture(setup, &["/proj"], cx).await;
    schedule_echo(&workspace, cx);
    assert_eq!(spawns(&spawned), 0, "no store means refuse, not trust");
}

#[gpui::test]
async fn without_a_gate_tasks_run_as_upstream(cx: &mut TestAppContext) {
    let setup = Setup {
        gate: false,
        store: true,
    };
    let (project, workspace, spawned, cx) = fixture(setup, &["/proj"], cx).await;
    assert!(is_restricted(&project, cx));
    schedule_echo(&workspace, cx);
    assert_eq!(spawns(&spawned), 1, "upstream behaviour: nothing refuses");
    assert!(!modal_open(&workspace, cx));
}

/// An invisible directory worktree (the kind Zed makes for its own needs) outside every root.
/// A directory, not a file: a single-file worktree is auto-trusted once any folder is trusted.
/// The project holds it weakly: the caller keeps the handle for as long as it should exist.
async fn add_invisible_worktree(
    project: &Entity<Project>,
    cx: &mut VisualTestContext,
) -> Entity<Worktree> {
    let fs = project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_tree("/external", json!({ "a.php": "" }))
        .await;
    let (worktree, _) = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/external", false, cx)
        })
        .await
        .expect("invisible worktree");
    assert!(!worktree.read_with(cx, |worktree, _| worktree.is_visible()));
    cx.run_until_parked();
    worktree
}

#[gpui::test]
async fn a_partly_trusted_project_with_an_invisible_worktree_is_refused(cx: &mut TestAppContext) {
    let (project, workspace, spawned, cx) = fixture(GATED, &["/proj", "/other"], cx).await;
    let proj = project.read_with(cx, |project, cx| {
        project
            .visible_worktrees(cx)
            .find(|worktree| worktree.read(cx).abs_path().as_ref() == Path::new("/proj"))
            .map(|worktree| worktree.read(cx).id())
            .expect("/proj worktree")
    });
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let trusted = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).expect("trust store"));
    trusted.update(cx, |trusted, cx| {
        trusted.trust(
            &store,
            [PathTrust::Worktree(proj)].into_iter().collect(),
            cx,
        )
    });
    cx.run_until_parked();
    let _external = add_invisible_worktree(&project, cx).await;
    assert!(
        project.read_with(cx, |project, cx| project.worktrees(cx).count()) == 3,
        "the invisible worktree is part of the project"
    );
    assert!(is_restricted(&project, cx), "/other is still restricted");
    schedule_echo(&workspace, cx);
    assert_eq!(spawns(&spawned), 0);
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn an_invisible_worktree_does_not_block_a_trusted_project(cx: &mut TestAppContext) {
    let (project, workspace, spawned, cx) = fixture(GATED, &["/proj"], cx).await;
    trust_all(&project, cx);
    let _external = add_invisible_worktree(&project, cx).await;
    assert!(
        project.read_with(cx, |project, cx| project.worktrees(cx).count()) == 2,
        "the invisible worktree is part of the project"
    );
    assert!(!is_restricted(&project, cx));
    schedule_echo(&workspace, cx);
    assert_eq!(spawns(&spawned), 1);
}

#[gpui::test]
async fn init_registers_the_gate(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert!(cx.try_global::<ZenithRunGate>().is_none());
        crate::init(cx);
        assert!(cx.try_global::<ZenithRunGate>().is_some());
    });
}

#[gpui::test]
async fn a_loose_file_window_is_refused(cx: &mut TestAppContext) {
    let app_state = init_app(GATED, cx);
    app_state
        .fs
        .as_fake()
        .insert_tree("/dir", json!({ "test.py": "print(1)" }))
        .await;
    let project =
        Project::test_with_worktree_trust(app_state.fs.clone(), [Path::new("/dir/test.py")], cx)
            .await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    let spawned = Arc::new(AtomicUsize::new(0));
    workspace.update(cx, |workspace, _| {
        workspace.set_terminal_provider(CountSpawns(spawned.clone()))
    });
    cx.run_until_parked();
    assert!(
        is_restricted(&project, cx),
        "a file with no trusted folder is restricted"
    );
    schedule_echo(&workspace, cx);
    assert_eq!(spawns(&spawned), 0);
}

/// A restricted project on `/proj` in a window with the debug panel, whose terminal counts the
/// tasks it is asked to start.
async fn debug_fixture(
    cx: &mut TestAppContext,
) -> (
    Entity<Project>,
    WindowHandle<MultiWorkspace>,
    Entity<Workspace>,
    Arc<AtomicUsize>,
    &mut VisualTestContext,
) {
    debugger_ui::tests::init_test(cx);
    cx.update(|cx| init_zenith(GATED, cx));
    let fs = project::FakeFs::new(cx.executor());
    fs.insert_tree("/proj", json!({ "a.php": "" })).await;
    let project = Project::test_with_worktree_trust(fs, [Path::new("/proj")], cx).await;
    let window = debugger_ui::tests::init_test_workspace(&project, cx).await;
    let cx = VisualTestContext::from_window(*window, cx).into_mut();
    let workspace = window
        .read_with(cx, |multi, _| multi.workspace().clone())
        .unwrap();
    let spawned = Arc::new(AtomicUsize::new(0));
    workspace.update(cx, |workspace, _| {
        workspace.set_terminal_provider(CountSpawns(spawned.clone()))
    });
    cx.run_until_parked();
    (project, window, workspace, spawned, cx)
}

fn sessions(project: &Entity<Project>, cx: &mut VisualTestContext) -> usize {
    project.read_with(cx, |project, cx| {
        project.dap_store().read(cx).sessions().count()
    })
}

#[gpui::test]
async fn a_debug_session_does_not_start_while_restricted(cx: &mut TestAppContext) {
    let (project, window, workspace, _, cx) = debug_fixture(cx).await;
    assert!(debugger_ui::tests::start_debug_session(&window, cx, |_| {}).is_err());
    assert_eq!(sessions(&project, cx), 0);
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn a_debug_session_starts_in_a_trusted_project(cx: &mut TestAppContext) {
    let (project, window, workspace, _, cx) = debug_fixture(cx).await;
    trust_all(&project, cx);
    assert!(debugger_ui::tests::start_debug_session(&window, cx, |_| {}).is_ok());
    assert_eq!(sessions(&project, cx), 1);
    assert!(!modal_open(&workspace, cx));
}

#[gpui::test]
async fn the_debugger_rerun_action_is_refused_without_a_panic(cx: &mut TestAppContext) {
    let (project, window, workspace, _, cx) = debug_fixture(cx).await;
    trust_all(&project, cx);
    debugger_ui::tests::start_debug_session(&window, cx, |_| {}).expect("session while trusted");
    assert_eq!(sessions(&project, cx), 1);

    // `Rerun` calls `start_session` from inside a workspace update: the gate must not update
    // the workspace there.
    cx.update(|_, cx| restrict(&project, "/proj", cx));
    cx.dispatch_action(debugger_ui::Rerun);
    cx.run_until_parked();
    assert_eq!(
        sessions(&project, cx),
        1,
        "the rerun does not start a session"
    );
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn confirming_a_scenario_in_the_start_modal_is_refused(cx: &mut TestAppContext) {
    let (project, _, workspace, _, cx) = debug_fixture(cx).await;
    let inventory = project.read_with(cx, |project, cx| {
        project
            .task_store()
            .read(cx)
            .task_inventory()
            .cloned()
            .expect("inventory")
    });
    inventory.update(cx, |inventory, _| {
        inventory
            .update_file_based_scenarios(
                TaskSettingsLocation::Global(Path::new("/zed-config/debug.json")),
                Some(
                    r#"[{ "label": "scenario", "adapter": "fake-adapter", "request": "launch" }]"#,
                ),
            )
            .expect("global scenarios parse")
    });
    cx.dispatch_action(debugger_ui::Start);
    cx.run_until_parked();
    cx.dispatch_action(menu::Confirm);
    cx.run_until_parked();
    assert_eq!(sessions(&project, cx), 0);
    assert!(modal_open(&workspace, cx));
}

#[gpui::test]
async fn rerun_session_with_a_build_task_is_refused(cx: &mut TestAppContext) {
    // The build task runs in a real terminal, whose PTY thread wakes the test's executor.
    // Without this the scheduler fails the test as non-deterministic.
    cx.executor().allow_parking();
    let (project, window, workspace, _, cx) = debug_fixture(cx).await;
    add_global_task(&workspace, cx);
    trust_all(&project, cx);
    let scenario = DebugScenario {
        adapter: "fake-adapter".into(),
        label: "with build".into(),
        build: Some(BuildTaskDefinition::ByName("build it".into())),
        config: json!({ "request": "launch" }),
        tcp_connection: None,
    };
    let _subscription = project::debugger::test::intercept_debug_sessions(cx, |_| {});
    window
        .update(cx, |multi, window, cx| {
            multi.workspace().update(cx, |workspace, cx| {
                workspace.start_debug_session(
                    scenario,
                    SharedTaskContext::default(),
                    None,
                    None,
                    window,
                    cx,
                )
            })
        })
        .expect("window");
    cx.run_until_parked();
    assert_eq!(sessions(&project, cx), 1);
    let started = sessions(&project, cx);

    cx.update(|_, cx| restrict(&project, "/proj", cx));
    let session = debugger_ui::tests::active_debug_session_panel(window, cx);
    session.update_in(cx, |session, window, cx| {
        session
            .running_state()
            .update(cx, |running, cx| running.rerun_session(window, cx))
    });
    cx.run_until_parked();
    assert_eq!(sessions(&project, cx), started);
    assert!(modal_open(&workspace, cx));

    // A refusal keeps the scenario: after trusting again the rerun still rebuilds (a new
    // session), instead of falling into the plain restart of the running one.
    trust_all(&project, cx);
    session.update_in(cx, |session, window, cx| {
        session
            .running_state()
            .update(cx, |running, cx| running.rerun_session(window, cx))
    });
    cx.run_until_parked();
    assert_eq!(sessions(&project, cx), started + 1);
}
