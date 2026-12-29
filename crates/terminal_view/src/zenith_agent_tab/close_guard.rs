//! Zenith: ask before closing a tab whose terminal is busy (plan: terminal close and reopen, A).
//!
//! Registered as the app's `workspace::ZenithTabCloseGuard` by `init`; `Pane::close_items` runs it
//! for every close. Window, quit and project closing are `quit_guard`.

use std::collections::HashMap;

use futures::{
    FutureExt as _,
    channel::oneshot,
    future::{Either, Shared, select},
};
use gpui::{AnyWindowHandle, App, AsyncApp, EntityId, Global, PromptLevel, Task, Window, WindowId};
use terminal::{RunningProgram, Terminal};
use workspace::{ZenithTabCloseGuard, item::ItemHandle};

#[cfg(test)]
use super::TestForeground;
use super::{
    AgentKind, command_is, is_shell,
    quit_guard::{IGNORE, MAX_NAME_CHARS, agent_name, setting_on},
    runs_claude, sanitize, snapshot,
};
use crate::TerminalView;

/// The first button is the one Enter presses; only the second closes.
const BUTTONS: [&str; 2] = ["Cancel", "Close"];

/// The open question of each window.
#[derive(Default)]
struct Questions(HashMap<WindowId, Question>);

impl Global for Questions {}

struct Question {
    /// The busy tabs, with their names made safe to show.
    programs: Vec<(EntityId, Option<String>)>,
    answer: Shared<Task<bool>>,
    /// The dialog is on screen: its text can take no more tabs.
    asked: bool,
    /// Dropped with the entry when the window closes, which ends the wait for an answer.
    _window_open: oneshot::Sender<()>,
}

pub(super) fn init(cx: &mut App) {
    cx.set_global(ZenithTabCloseGuard(check));
    cx.on_window_closed(|cx, window_id| {
        cx.default_global::<Questions>().0.remove(&window_id);
    })
    .detach();
}

/// Called from the pane's close task, outside any pane update. It only reads the tabs.
/// `None` when there is nothing to ask. Requests made before the dialog shows (one per pane) share
/// one question; a request made while it is open is turned down.
fn check(items: &[Box<dyn ItemHandle>], window: &mut Window, cx: &mut App) -> Option<Task<bool>> {
    if !setting_on(cx) {
        return None;
    }
    let busy: Vec<(EntityId, Option<String>)> = items
        .iter()
        .filter_map(|item| {
            let view = item.downcast::<TerminalView>()?;
            let program = busy_program(view.read(cx), cx)?;
            Some((item.item_id(), program.name))
        })
        .collect();
    if busy.is_empty() {
        return None;
    }
    let handle = window.window_handle();
    let window_id = handle.window_id();
    if let Some(question) = cx.default_global::<Questions>().0.get_mut(&window_id) {
        if question.asked {
            return Some(Task::ready(false));
        }
        for (item_id, name) in busy {
            if !question.programs.iter().any(|(asked, _)| *asked == item_id) {
                question.programs.push((item_id, name));
            }
        }
        let answer = question.answer.clone();
        return Some(cx.spawn(async move |_| answer.await));
    }
    let (window_open, window_closed) = oneshot::channel();
    // Spawned, so it runs after the close requests already queued have joined.
    let answer = cx
        .spawn(async move |cx| ask(handle, window_closed, cx).await)
        .shared();
    cx.default_global::<Questions>().0.insert(
        window_id,
        Question {
            programs: busy,
            answer: answer.clone(),
            asked: false,
            _window_open: window_open,
        },
    );
    Some(cx.spawn(async move |_| answer.await))
}

async fn ask(
    handle: AnyWindowHandle,
    window_closed: oneshot::Receiver<()>,
    cx: &mut AsyncApp,
) -> bool {
    let window_id = handle.window_id();
    let prompt = handle.update(cx, |_, window, cx| -> Option<oneshot::Receiver<usize>> {
        let question = cx.default_global::<Questions>().0.get_mut(&window_id)?;
        question.asked = true;
        let text = {
            let names: Vec<Option<&str>> = question
                .programs
                .iter()
                .map(|(_, name)| name.as_deref())
                .collect();
            message(&names)?
        };
        Some(window.prompt(PromptLevel::Warning, &text, None, &BUTTONS, cx))
    });
    // A closed window, a replaced dialog and Esc all mean no.
    let close = match prompt {
        Ok(Some(answer)) => match select(answer, window_closed).await {
            Either::Left((answer, _)) => matches!(answer, Ok(1)),
            Either::Right(_) => false,
        },
        Ok(None) | Err(_) => false,
    };
    cx.update(|cx| {
        cx.default_global::<Questions>().0.remove(&window_id);
    });
    close
}

/// What a busy terminal runs, for the two questions.
pub(super) struct BusyProgram {
    /// `Unknown` for a task and for every program that is not an agent.
    pub(super) agent: AgentKind,
    /// Safe to show; `None` when it cannot be told.
    pub(super) name: Option<String>,
}

/// `Some` for a busy terminal, read now. An idle agent counts: only its title says that it is idle.
pub(super) fn busy_program(view: &TerminalView, cx: &App) -> Option<BusyProgram> {
    let terminal = view.terminal().read(cx);
    let task = terminal.task().is_some();
    let local = view
        .project
        .upgrade()
        .is_some_and(|project| project.read(cx).is_local());
    // In a remote project the foreground process is the local ssh; a task's status is still known.
    if !task && !local {
        return None;
    }
    let program = running(terminal, cx)?;
    let ignored = !task
        && program
            .name
            .as_deref()
            .is_some_and(|name| command_is(name, IGNORE));
    (!ignored).then(|| shown_program(view, &program, task, cx))
}

fn running(terminal: &Terminal, cx: &App) -> Option<RunningProgram> {
    #[cfg(test)]
    if let Some(TestForeground(command)) = cx.try_global::<TestForeground>()
        && terminal.task().is_none()
    {
        let command = command.clone().filter(|command| !is_shell(command))?;
        return Some(RunningProgram {
            name: Some(super::command_name(&command).to_string()),
            argv: vec![command],
        });
    }
    let _ = cx;
    terminal.running_program(is_shell)
}

fn shown_program(
    view: &TerminalView,
    program: &RunningProgram,
    task: bool,
    cx: &App,
) -> BusyProgram {
    if !task {
        let name = program.name.as_deref().unwrap_or_default();
        // Claude Code also runs as `node` or as a binary named by its version.
        let version = name.contains(|character: char| character.is_ascii_digit())
            && name
                .chars()
                .all(|character| character.is_ascii_digit() || character == '.');
        let kind = match AgentKind::detect(name, &program.argv) {
            AgentKind::Unknown
                if version || (runs_claude(name) && snapshot(view, cx).is_some()) =>
            {
                AgentKind::Claude
            }
            kind => kind,
        };
        if let Some(agent) = agent_name(kind) {
            return BusyProgram {
                agent: kind,
                name: Some(agent.to_string()),
            };
        }
    }
    let clean: String = sanitize(program.name.as_deref().unwrap_or_default())
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    BusyProgram {
        agent: AgentKind::Unknown,
        name: (!clean.is_empty()).then_some(clean),
    }
}

/// The question for the busy tabs, one name each; `None` without any.
fn message(names: &[Option<&str>]) -> Option<String> {
    let count = names.len();
    if count == 0 {
        return None;
    }
    let mut known: Vec<&str> = Vec::new();
    let mut unknown = 0;
    for name in names {
        match name {
            Some(name) if !known.contains(name) => known.push(name),
            Some(_) => {}
            None => unknown += 1,
        }
    }
    let stop = if count == 1 {
        "Close and stop it?"
    } else {
        "Close and stop them?"
    };
    let sentence = match known.as_slice() {
        [] if count == 1 => "A program is still running.".to_string(),
        [] => format!("{count} programs are still running."),
        [name] if count == 1 => format!("{name} is still running."),
        [name] if unknown == 0 => format!("{name} is still running in {count} tabs."),
        _ => {
            let mut list = known.iter().take(3).copied().collect::<Vec<_>>().join(", ");
            // Tabs of a program that is not in the list, and tabs without a name.
            let more = names
                .iter()
                .filter(|name| !name.is_some_and(|name| known.iter().take(3).any(|k| *k == name)))
                .count();
            if more > 0 {
                list = format!("{list} and {more} more");
            }
            format!("{count} programs are still running: {list}.")
        }
    };
    Some(format!("{sentence} {stop}"))
}

#[cfg(test)]
pub(in crate::zenith_agent_tab) mod tests {
    use std::time::{Duration, Instant};

    use gpui::{
        AppContext as _, Entity, TaskExt as _, TestAppContext, UpdateGlobal as _,
        VisualTestContext, WindowHandle,
    };
    use project::Project;
    use settings::{SettingsStore, ZenithTerminalSettingsContent};
    use task::SpawnInTerminal;
    use util::paths::PathStyle;
    use workspace::{
        AppState, CloseAllItems, CloseAllItemsAndPanes, CloseItemsToTheLeft, CloseItemsToTheRight,
        CloseOtherItems, MultiWorkspace, Pane, SaveIntent, SplitDirection, Workspace,
    };

    use super::super::quit_guard::tests::{Env, add, env, title};
    use super::*;

    const NPM: &str = "npm is still running. Close and stop it?";

    fn pane_of(env: &Env, in_panel: bool, cx: &mut TestAppContext) -> Entity<Pane> {
        env.window
            .update(cx, |multi, _, cx| {
                if in_panel {
                    env.panel.read(cx).panes()[0].clone()
                } else {
                    multi.workspace().read(cx).active_pane().clone()
                }
            })
            .unwrap()
    }

    fn ids(pane: &Entity<Pane>, cx: &mut TestAppContext) -> Vec<EntityId> {
        pane.read_with(cx, |pane, _| {
            pane.items().map(|item| item.item_id()).collect()
        })
    }

    fn in_window<R>(
        env: &Env,
        cx: &mut TestAppContext,
        update: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> R {
        let result = env
            .window
            .update(cx, |_, window, cx| update(window, cx))
            .unwrap();
        cx.run_until_parked();
        result
    }

    fn close_tab(
        env: &Env,
        pane: &Entity<Pane>,
        item_id: EntityId,
        intent: SaveIntent,
        cx: &mut TestAppContext,
    ) {
        in_window(env, cx, |window, cx| {
            pane.update(cx, |pane, cx| {
                pane.close_item_by_id(item_id, intent, window, cx)
                    .detach_and_log_err(cx);
            })
        });
    }

    fn close_all(env: &Env, pane: &Entity<Pane>, cx: &mut TestAppContext) {
        in_window(env, cx, |window, cx| {
            pane.update(cx, |pane, cx| {
                pane.close_all_items(&CloseAllItems::default(), window, cx)
                    .detach_and_log_err(cx);
            })
        });
    }

    fn asked(cx: &mut TestAppContext) -> Option<String> {
        cx.pending_prompt().map(|prompt| prompt.0)
    }

    fn answer(button: &str, cx: &mut TestAppContext) {
        cx.simulate_prompt_answer(button);
        cx.run_until_parked();
    }

    #[test]
    fn message_table() {
        let cases: [(&[Option<&str>], Option<&str>); 10] = [
            (&[], None),
            (&[Some("npm")], Some(NPM)),
            (
                &[Some("npm"), Some("npm")],
                Some("npm is still running in 2 tabs. Close and stop them?"),
            ),
            (
                &[Some("npm"), Some("vim"), Some("Claude")],
                Some("3 programs are still running: npm, vim, Claude. Close and stop them?"),
            ),
            (
                &[Some("npm"), Some("vim"), Some("php"), Some("a"), Some("b")],
                Some(
                    "5 programs are still running: npm, vim, php and 2 more. Close and stop them?",
                ),
            ),
            (
                &[
                    Some("npm"),
                    Some("npm"),
                    Some("npm"),
                    Some("vim"),
                    Some("php"),
                    Some("node"),
                ],
                Some(
                    "6 programs are still running: npm, vim, php and 1 more. Close and stop them?",
                ),
            ),
            (
                &[None],
                Some("A program is still running. Close and stop it?"),
            ),
            (
                &[None, None],
                Some("2 programs are still running. Close and stop them?"),
            ),
            (
                &[Some("npm"), None],
                Some("2 programs are still running: npm and 1 more. Close and stop them?"),
            ),
            (
                &[Some("npm"), Some("npm"), Some("vim")],
                Some("3 programs are still running: npm, vim. Close and stop them?"),
            ),
        ];
        for (names, expected) in cases {
            assert_eq!(message(names).as_deref(), expected, "{names:?}");
        }
    }

    #[test]
    fn enter_cancels() {
        assert_eq!(BUTTONS, ["Cancel", "Close"]);
    }

    #[gpui::test]
    async fn a_busy_tab_asks_in_the_panel_and_the_center(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        for in_panel in [true, false] {
            let (_, view) = add(&env, in_panel, cx);
            let pane = pane_of(&env, in_panel, cx);
            let item_id = view.entity_id();
            close_tab(&env, &pane, item_id, SaveIntent::Close, cx);
            assert_eq!(asked(cx).as_deref(), Some(NPM), "panel: {in_panel}");
            answer("Cancel", cx);
            assert!(ids(&pane, cx).contains(&item_id));
            close_tab(&env, &pane, item_id, SaveIntent::Close, cx);
            answer("Close", cx);
            assert!(!ids(&pane, cx).contains(&item_id));
        }
    }

    #[gpui::test]
    async fn closing_several_tabs_asks_once(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        let pane = pane_of(&env, false, cx);
        for (request, count) in [("all", 4), ("others", 3), ("left", 3), ("right", 3)] {
            let tabs: Vec<EntityId> = (0..4).map(|_| add(&env, false, cx).1.entity_id()).collect();
            in_window(&env, cx, |window, cx| {
                pane.update(cx, |pane, cx| {
                    let task = match request {
                        "all" => pane.close_all_items(&CloseAllItems::default(), window, cx),
                        "others" => {
                            pane.close_other_items(&CloseOtherItems::default(), None, window, cx)
                        }
                        "left" => pane.close_items_to_the_left_by_id(
                            Some(tabs[3]),
                            &CloseItemsToTheLeft::default(),
                            window,
                            cx,
                        ),
                        _ => pane.close_items_to_the_right_by_id(
                            Some(tabs[0]),
                            &CloseItemsToTheRight::default(),
                            window,
                            cx,
                        ),
                    };
                    task.detach_and_log_err(cx);
                })
            });
            let expected = format!("npm is still running in {count} tabs. Close and stop them?");
            assert_eq!(asked(cx), Some(expected), "{request}");
            answer("Cancel", cx);
            assert!(!cx.has_pending_prompt(), "{request}");
            assert_eq!(ids(&pane, cx), tabs, "{request}");
            in_window(&env, cx, |window, cx| {
                pane.update(cx, |pane, cx| {
                    for tab in &tabs {
                        pane.remove_item(*tab, false, false, window, cx);
                    }
                })
            });
        }
    }

    #[gpui::test]
    async fn two_running_tasks_are_asked_about_once(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        let pane = pane_of(&env, false, cx);
        for _ in 0..2 {
            let spawn = SpawnInTerminal {
                label: "sleep".into(),
                command: Some("sleep".into()),
                args: vec!["60".into()],
                ..Default::default()
            };
            let terminal = env
                .project
                .update(cx, |project, cx| project.create_terminal_task(spawn, cx))
                .await
                .unwrap();
            add_terminal(&env, terminal, cx);
        }
        close_all(&env, &pane, cx);
        assert_eq!(
            asked(cx).as_deref(),
            Some("sleep is still running in 2 tabs. Close and stop them?")
        );
        answer("Close", cx);
        assert_eq!(asked(cx), None, "no question about saving");
        assert_eq!(ids(&pane, cx), Vec::<EntityId>::new());
    }

    pub(in crate::zenith_agent_tab) fn add_terminal(
        env: &Env,
        terminal: Entity<Terminal>,
        cx: &mut TestAppContext,
    ) -> Entity<TerminalView> {
        let project = env.project.downgrade();
        env.window
            .update(cx, |multi, window, cx| {
                let workspace = multi.workspace().clone();
                let pane = workspace.read(cx).active_pane().clone();
                let view = cx.new(|cx| {
                    TerminalView::new(terminal, workspace.downgrade(), None, project, window, cx)
                });
                pane.update(cx, |pane, cx| {
                    pane.add_item(Box::new(view.clone()), true, false, None, window, cx)
                });
                view
            })
            .unwrap()
    }

    #[gpui::test]
    async fn requests_of_two_panes_are_one_question(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        let (_, first) = add(&env, false, cx);
        let (_, second) = add(&env, false, cx);
        let source = pane_of(&env, false, cx);
        let workspace = env
            .window
            .read_with(cx, |multi, _| multi.workspace().clone())
            .unwrap();
        let destination = in_window(&env, cx, |window, cx| {
            let destination = workspace.update(cx, |workspace, cx| {
                workspace.split_pane(source.clone(), SplitDirection::Right, window, cx)
            });
            workspace::move_item(
                &source,
                &destination,
                second.entity_id(),
                0,
                true,
                window,
                cx,
            );
            destination
        });
        assert_eq!(ids(&source, cx), vec![first.entity_id()]);
        assert_eq!(ids(&destination, cx), vec![second.entity_id()]);
        in_window(&env, cx, |window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.close_all_items_and_panes(&CloseAllItemsAndPanes::default(), window, cx)
            })
        });
        assert_eq!(
            asked(cx).as_deref(),
            Some("npm is still running in 2 tabs. Close and stop them?")
        );
        answer("Close", cx);
        assert!(!cx.has_pending_prompt());
        assert_eq!(ids(&source, cx), Vec::<EntityId>::new());
        assert_eq!(ids(&destination, cx), Vec::<EntityId>::new());
    }

    #[gpui::test]
    async fn a_request_while_asked_is_turned_down(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        let (_, first) = add(&env, false, cx);
        let (_, second) = add(&env, false, cx);
        let pane = pane_of(&env, false, cx);
        close_tab(&env, &pane, first.entity_id(), SaveIntent::Close, cx);
        close_tab(&env, &pane, first.entity_id(), SaveIntent::Close, cx);
        close_all(&env, &pane, cx);
        assert_eq!(asked(cx).as_deref(), Some(NPM));
        answer("Close", cx);
        assert!(!cx.has_pending_prompt());
        assert_eq!(ids(&pane, cx), vec![second.entity_id()]);
    }

    #[gpui::test]
    async fn a_tab_that_ended_while_asked_is_left_alone(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        let (_, first) = add(&env, false, cx);
        let (_, second) = add(&env, false, cx);
        let pane = pane_of(&env, false, cx);
        close_tab(&env, &pane, first.entity_id(), SaveIntent::Close, cx);
        assert!(cx.has_pending_prompt());
        in_window(&env, cx, |window, cx| {
            pane.update(cx, |pane, cx| {
                pane.remove_item(first.entity_id(), false, false, window, cx)
            })
        });
        answer("Close", cx);
        assert_eq!(ids(&pane, cx), vec![second.entity_id()]);
    }

    #[gpui::test]
    async fn closing_the_window_answers_no(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        add(&env, false, cx);
        let pane = pane_of(&env, false, cx);
        let items: Vec<Box<dyn ItemHandle>> = pane.read_with(cx, |pane, _| {
            pane.items().map(|item| item.boxed_clone()).collect()
        });
        let first = in_window(&env, cx, |window, cx| check(&items, window, cx));
        assert!(cx.has_pending_prompt());
        in_window(&env, cx, |window, _| window.remove_window());
        assert!(!first.expect("a question").await);
        cx.update(|cx| assert!(cx.default_global::<Questions>().0.is_empty()));
    }

    #[gpui::test]
    async fn programs_are_named_for_the_question(cx: &mut TestAppContext) {
        let env = env(cx, "node").await;
        let (terminal, view) = add(&env, false, cx);
        // The window becomes active and focuses the tab, and the emulator then repeats its own
        // title: none here, which would wipe a title set before that.
        cx.run_until_parked();
        let pane = pane_of(&env, false, cx);
        let long = "x".repeat(40);
        let cut = format!("{} is still running. Close and stop it?", "x".repeat(32));
        let claude = "Claude is still running. Close and stop it?";
        for (command, shown_title, expected) in [
            // An idle agent: its title names it, although the program is `node`.
            ("node", "✳ Fix login", claude),
            ("node", "", "node is still running. Close and stop it?"),
            // A title left over from another computer does not name the local ssh.
            (
                "ssh",
                "✳ Fix login",
                "ssh is still running. Close and stop it?",
            ),
            ("2.1.34", "", claude),
            ("codex", "", "Codex is still running. Close and stop it?"),
            (long.as_str(), "", cut.as_str()),
        ] {
            cx.update(|cx| cx.set_global(TestForeground(Some(command.into()))));
            title(cx, &terminal, shown_title);
            close_tab(&env, &pane, view.entity_id(), SaveIntent::Close, cx);
            assert_eq!(asked(cx).as_deref(), Some(expected), "{command}");
            answer("Cancel", cx);
        }
    }

    #[gpui::test]
    async fn left_tools_and_forced_closes_never_ask(cx: &mut TestAppContext) {
        let env = env(cx, "tmux").await;
        let pane = pane_of(&env, false, cx);
        let (_, view) = add(&env, false, cx);
        close_tab(&env, &pane, view.entity_id(), SaveIntent::Close, cx);
        assert_eq!(asked(cx), None, "tmux");
        assert_eq!(ids(&pane, cx), Vec::<EntityId>::new());

        cx.update(|cx| cx.set_global(TestForeground(Some("npm".into()))));
        let (_, view) = add(&env, false, cx);
        close_tab(&env, &pane, view.entity_id(), SaveIntent::Skip, cx);
        assert_eq!(asked(cx), None, "forced");
        assert_eq!(ids(&pane, cx), Vec::<EntityId>::new());

        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.zenith.get_or_insert_default().terminal =
                        Some(ZenithTerminalSettingsContent {
                            confirm_quit_with_running: Some(false),
                            ..Default::default()
                        });
                });
            });
        });
        let (_, view) = add(&env, false, cx);
        close_tab(&env, &pane, view.entity_id(), SaveIntent::Close, cx);
        assert_eq!(asked(cx), None, "setting off");
        assert_eq!(ids(&pane, cx), Vec::<EntityId>::new());
    }

    /// A window on a project of a mock server.
    async fn remote_window(
        cx: &mut TestAppContext,
        server_cx: &mut TestAppContext,
    ) -> (WindowHandle<MultiWorkspace>, Entity<Project>) {
        cx.update(|cx| release_channel::init(semver::Version::new(0, 0, 0), cx));
        server_cx.update(|cx| release_channel::init(semver::Version::new(0, 0, 0), cx));
        let params = cx.update(AppState::test);
        let (options, server_session, connect_guard) =
            remote::RemoteClient::fake_server(cx, server_cx);
        let ping_handler = server_cx.new(|_| ());
        server_session.add_request_handler::<rpc::proto::Ping, _, _, _>(
            ping_handler.downgrade(),
            |_entity, _envelope, _cx| async { Ok(rpc::proto::Ack {}) },
        );
        drop(connect_guard);
        let remote_client = remote::RemoteClient::connect_mock(options, cx).await;
        cx.update(|cx| {
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            super::super::init(cx);
            cx.set_global(TestForeground(Some("ssh".into())));
        });
        let project = cx.update(|cx| {
            Project::remote(
                remote_client,
                params.client.clone(),
                params.managed_resources.clone(),
                params.user_store.clone(),
                params.languages.clone(),
                params.fs.clone(),
                false,
                cx,
            )
        });
        let window = cx.add_window({
            let params = params.clone();
            let project = project.clone();
            move |window, cx| {
                let workspace = cx.new(|cx| Workspace::new(None, project, params, window, cx));
                MultiWorkspace::new(workspace, window, cx)
            }
        });
        (window, project)
    }

    #[gpui::test]
    async fn a_remote_shell_never_asks(cx: &mut TestAppContext, server_cx: &mut TestAppContext) {
        let (window, project) = remote_window(cx, server_cx).await;
        let terminal = cx.new(|cx| {
            terminal::TerminalBuilder::new_display_only(
                Default::default(),
                terminal::terminal_settings::AlternateScroll::On,
                None,
                0,
                cx.background_executor(),
                PathStyle::local(),
            )
            .subscribe(cx)
        });
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        let workspace = window
            .read_with(cx, |multi, _| multi.workspace().clone())
            .unwrap();
        let pane = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
        cx.update(|window, cx| {
            let view = cx.new(|cx| {
                TerminalView::new(
                    terminal,
                    workspace.downgrade(),
                    None,
                    project.downgrade(),
                    window,
                    cx,
                )
            });
            pane.update(cx, |pane, cx| {
                pane.add_item(Box::new(view), true, false, None, window, cx);
                pane.close_all_items(&CloseAllItems::default(), window, cx)
                    .detach_and_log_err(cx);
            });
        });
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        pane.read_with(cx, |pane, _| assert_eq!(pane.items_len(), 0));
    }

    /// Reopened, a local shell would come back as a shell on the server.
    #[cfg(unix)]
    #[gpui::test]
    async fn a_local_shell_in_a_remote_project_is_not_reopened(
        cx: &mut TestAppContext,
        server_cx: &mut TestAppContext,
    ) {
        cx.executor().allow_parking();
        let (window, project) = remote_window(cx, server_cx).await;
        cx.update(crate::zenith_reopen::init);
        use_plain_shell(cx);
        let workspace = window
            .read_with(cx, |multi, _| multi.workspace().clone())
            .unwrap();
        // Zenith's `init` came after the first pane, so this one is watched.
        let pane = window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    let pane = workspace.active_pane().clone();
                    workspace.split_pane(pane, workspace::SplitDirection::Right, window, cx)
                })
            })
            .unwrap();
        let local = project
            .update(cx, |project, cx| project.create_local_terminal(cx))
            .await
            .unwrap();
        // A tab whose shell has not started; it will start on the server.
        let waiting = cx.new(|cx| {
            terminal::TerminalBuilder::new_display_only(
                Default::default(),
                terminal::terminal_settings::AlternateScroll::On,
                None,
                0,
                cx.background_executor(),
                PathStyle::local(),
            )
            .subscribe(cx)
        });
        for (terminal, kept) in [(local, 0), (waiting, 1)] {
            window
                .update(cx, |_, window, cx| {
                    let view = cx.new(|cx| {
                        let workspace = workspace.downgrade();
                        TerminalView::new(
                            terminal,
                            workspace,
                            None,
                            project.downgrade(),
                            window,
                            cx,
                        )
                    });
                    let id = view.entity_id();
                    pane.update(cx, |pane, cx| {
                        pane.add_item(Box::new(view), true, false, None, window, cx);
                        pane.remove_item(id, false, false, window, cx);
                    });
                })
                .unwrap();
            cx.run_until_parked();
            assert_eq!(cx.update(crate::zenith_reopen::kept), kept);
        }
    }

    #[cfg(unix)]
    fn use_plain_shell(cx: &mut TestAppContext) {
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.terminal.get_or_insert_default().project.shell =
                        Some(settings::Shell::WithArguments {
                            program: "/bin/sh".into(),
                            args: vec!["-i".into()],
                            title_override: None,
                        });
                });
            });
        });
    }

    /// A tab with a real `/bin/sh -i` in the center pane.
    #[cfg(unix)]
    pub(in crate::zenith_agent_tab) async fn add_shell(
        env: &Env,
        cx: &mut TestAppContext,
    ) -> Entity<TerminalView> {
        cx.update(|cx| cx.remove_global::<TestForeground>());
        use_plain_shell(cx);
        let terminal = env
            .project
            .update(cx, |project, cx| project.create_terminal_shell(None, cx))
            .await
            .unwrap();
        add_terminal(env, terminal, cx)
    }

    /// Real processes: waits in real time.
    #[cfg(unix)]
    pub(in crate::zenith_agent_tab) async fn wait(
        cx: &mut TestAppContext,
        what: &str,
        mut done: impl FnMut(&mut TestAppContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(120);
        while !done(cx) {
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(20));
            cx.background_executor
                .timer(Duration::from_millis(50))
                .await;
            cx.run_until_parked();
        }
    }

    #[cfg(unix)]
    pub(in crate::zenith_agent_tab) fn send(
        terminal: &Entity<Terminal>,
        keys: &'static str,
        cx: &mut TestAppContext,
    ) {
        terminal.update(cx, |terminal, _| terminal.input(keys.as_bytes()));
    }

    #[cfg(unix)]
    fn is_running(terminal: &Entity<Terminal>, cx: &mut TestAppContext) -> bool {
        terminal.read_with(cx, |terminal, _| {
            terminal.running_program(is_shell).is_some()
        })
    }

    #[cfg(unix)]
    #[gpui::test]
    async fn a_real_shell_asks_only_while_a_program_runs(cx: &mut TestAppContext) {
        let env = env(cx, "unused").await;
        let view = add_shell(&env, cx).await;
        let terminal = view.read_with(cx, |view, _| view.terminal().clone());
        let pane = pane_of(&env, false, cx);
        send(&terminal, "sleep 60\r", cx);
        wait(cx, "sleep in front", |cx| is_running(&terminal, cx)).await;
        close_tab(&env, &pane, view.entity_id(), SaveIntent::Close, cx);
        assert_eq!(
            asked(cx).as_deref(),
            Some("sleep is still running. Close and stop it?")
        );
        answer("Cancel", cx);
        send(&terminal, "\x03", cx);
        wait(cx, "sleep stopped", |cx| !is_running(&terminal, cx)).await;
        // A shell inside the shell, at its prompt.
        send(&terminal, "/bin/sh -i\r", cx);
        send(&terminal, "echo ne''sted\r", cx);
        wait(cx, "the nested shell", |cx| {
            terminal.read_with(cx, |terminal, _| terminal.get_content().contains("nested"))
        })
        .await;
        close_tab(&env, &pane, view.entity_id(), SaveIntent::Close, cx);
        assert_eq!(asked(cx), None);
        assert_eq!(ids(&pane, cx), Vec::<EntityId>::new());
    }

    #[cfg(unix)]
    #[gpui::test]
    async fn exit_closes_without_a_question(cx: &mut TestAppContext) {
        let env = env(cx, "unused").await;
        let view = add_shell(&env, cx).await;
        let terminal = view.read_with(cx, |view, _| view.terminal().clone());
        let pane = pane_of(&env, false, cx);
        send(&terminal, "exit\r", cx);
        wait(cx, "the tab to close", |cx| {
            cx.has_pending_prompt() || ids(&pane, cx).is_empty()
        })
        .await;
        assert_eq!(asked(cx), None);
    }
}
