//! Zenith: ask before a quit, restart or window close stops a busy terminal (plan: quit guard).
//!
//! Registered as the app's `workspace::ZenithCloseGuard` by `init`. Never reads or writes
//! `has_bell` or `is_dirty`: a Waiting agent must not make Cmd-Q ask "save all changes?".

use gpui::{App, PromptLevel, Task, Window};
use settings::SettingsStore;
use terminal::TaskStatus;
use workspace::{CloseIntent, Workspace};

use super::{AgentKind, AgentState, Snapshot, foreground, is_shell, sanitize, snapshot};
use crate::{TerminalView, terminal_panel::TerminalPanel};

/// Long-running tools that are meant to be left; closing them loses nothing.
pub(super) const IGNORE: &[&str] = &["tmux", "screen", "less", "more", "man", "top", "htop"];
/// Longest process name shown in the dialog, in chars.
pub(super) const MAX_NAME_CHARS: usize = 32;

/// One busy terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Busy {
    Agent(AgentKind),
    Process(String),
}

pub(super) fn setting_on(cx: &App) -> bool {
    cx.global::<SettingsStore>()
        .merged_settings()
        .zenith
        .as_ref()
        .and_then(|zenith| zenith.terminal.as_ref()?.confirm_quit_with_running)
        .unwrap_or(true)
}

/// Whether one terminal counts as busy. `task_running` is `Some` for a task terminal.
fn classify(
    agent: Option<&Snapshot>,
    task_running: Option<bool>,
    in_panel: bool,
    local: bool,
    foreground: Option<&str>,
) -> Option<Busy> {
    if let Some(agent) = agent {
        // Idle and Waiting never count; Waiting must never prompt.
        // `snapshot` builds `kind` from the foreground command only, and Claude Code runs as
        // `node` or a version-named binary, so it comes back `Unknown` while its title glyph
        // (the only way a snapshot exists; the table was captured from Claude Code) is present.
        // shortcut: assumes Claude for an unnamed agent, drop when `build` detects from argv.
        let kind = match agent.kind {
            AgentKind::Unknown => AgentKind::Claude,
            known => known,
        };
        return (agent.state == AgentState::Working && !agent.waiting).then_some(Busy::Agent(kind));
    }
    let name = |raw: Option<&str>| {
        let clean: String = sanitize(raw.unwrap_or_default())
            .chars()
            .take(MAX_NAME_CHARS)
            .collect();
        if clean.is_empty() {
            "a process".to_string()
        } else {
            clean
        }
    };
    if let Some(running) = task_running {
        // Upstream already prompts for a running task in the center (via `is_dirty`).
        return (running && in_panel).then(|| Busy::Process(name(foreground)));
    }
    if !local {
        return None; // the foreground process would be the local ssh
    }
    let command = foreground?;
    if is_shell(command)
        || AgentKind::detect(command, &[]) != AgentKind::Unknown
        || IGNORE
            .iter()
            .any(|ignored| super::command_is(command, &[*ignored]))
    {
        return None;
    }
    Some(Busy::Process(name(Some(super::command_name(command)))))
}

pub(super) fn agent_name(kind: AgentKind) -> Option<&'static str> {
    match kind {
        AgentKind::Claude => Some("Claude"),
        AgentKind::Codex => Some("Codex"),
        AgentKind::Gemini => Some("Gemini"),
        AgentKind::Agy => Some("Agy"),
        AgentKind::Unknown => None,
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The dialog message; `None` when nothing is busy.
pub fn prompt_text(busy: &[Busy], quit: bool) -> Option<String> {
    let n = busy.len();
    let first = busy.first()?;
    let verb = if quit { "Quit" } else { "Close" };
    let kinds: Vec<AgentKind> = busy
        .iter()
        .filter_map(|b| match b {
            Busy::Agent(kind) => Some(*kind),
            Busy::Process(_) => None,
        })
        .collect();
    let all_agents = kinds.len() == n;
    let sentence = if all_agents && kinds.iter().all(|k| Some(k) == kinds.first()) {
        let who = match first {
            Busy::Agent(kind) => agent_name(*kind).unwrap_or("An agent"),
            Busy::Process(_) => unreachable!(),
        };
        format!(
            "{who} is still working in {}.",
            plural(n, "terminal", "terminals")
        )
    } else if all_agents {
        format!("{n} agents are still working.")
    } else {
        let mut names: Vec<String> = Vec::new();
        for b in busy {
            let name = match b {
                Busy::Agent(kind) => agent_name(*kind).unwrap_or("an agent").to_string(),
                Busy::Process(name) => name.clone(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let list = if names.len() > 3 {
            format!("{} and {} more", names[..3].join(", "), names.len() - 3)
        } else {
            names.join(", ")
        };
        let lead = if n == 1 {
            "1 terminal is".to_string()
        } else {
            format!("{n} terminals are")
        };
        format!("{lead} still running {list}.")
    };
    Some(format!("{sentence} {verb} anyway?"))
}

fn busy_in(view: &TerminalView, in_panel: bool, cx: &App) -> Option<Busy> {
    let terminal = view.terminal().read(cx);
    // A terminal not started yet (`when_opened`) has no process; its foreground is None.
    let local = view
        .project
        .upgrade()
        .is_some_and(|project| project.read(cx).is_local());
    classify(
        snapshot(view, cx).as_ref(),
        terminal
            .task()
            .map(|task| task.status == TaskStatus::Running),
        in_panel,
        local,
        foreground(terminal, cx).as_deref(),
    )
}

/// The guard `workspace::prepare_to_close` runs first. The task always resolves.
pub fn check(
    ws: &Workspace,
    intent: CloseIntent,
    window: &mut Window,
    cx: &mut App,
) -> Option<Task<bool>> {
    if !setting_on(cx) {
        return None;
    }
    let mut busy = Vec::new();
    for pane in ws.panes() {
        for view in pane.read(cx).items_of_type::<TerminalView>() {
            busy.extend(busy_in(view.read(cx), false, cx));
        }
    }
    if let Some(panel) = ws.panel::<TerminalPanel>(cx) {
        for pane in panel.read(cx).panes() {
            for view in pane.read(cx).items_of_type::<TerminalView>() {
                busy.extend(busy_in(view.read(cx), true, cx));
            }
        }
    }
    let quit = matches!(intent, CloseIntent::Quit);
    let message = prompt_text(&busy, quit)?;
    let verb = if quit { "Quit" } else { "Close" };
    let answer = window.prompt(
        PromptLevel::Warning,
        &message,
        Some("Their processes will be stopped."),
        &[verb, "Cancel"],
        cx,
    );
    // Only the first button confirms (owner 2026-12-08: Enter answers Quit); Cancel, Esc or a
    // replaced prompt (Err) all mean no.
    Some(cx.spawn(async move |_| matches!(answer.await, Ok(0))))
}

#[cfg(test)]
pub(in crate::zenith_agent_tab) mod tests {
    use super::super::{TestForeground, init};
    use super::*;
    use gpui::{AppContext as _, Entity, TestAppContext, UpdateGlobal as _, WindowHandle};
    use project::Project;
    use settings::ZenithTerminalSettingsContent;
    use terminal::Terminal;
    use util::paths::PathStyle;
    use workspace::{MultiWorkspace, dock::DockPosition};

    const RUNNING: &str = "◐ Fix login";
    const IDLE: &str = "✳ Fix login";

    fn claude(state: AgentState, waiting: bool) -> Snapshot {
        Snapshot {
            kind: AgentKind::Claude,
            state,
            name: String::new(),
            full_name: String::new(),
            waiting,
        }
    }

    fn proc(name: &str) -> Busy {
        Busy::Process(name.into())
    }

    #[test]
    fn prompt_text_table() {
        let c = || Busy::Agent(AgentKind::Claude);
        let cases: Vec<(Vec<Busy>, bool, Option<&str>)> = vec![
            (vec![], true, None),
            (
                vec![c()],
                true,
                Some("Claude is still working in 1 terminal. Quit anyway?"),
            ),
            (
                vec![c(), c()],
                true,
                Some("Claude is still working in 2 terminals. Quit anyway?"),
            ),
            (
                vec![c(), Busy::Agent(AgentKind::Codex)],
                true,
                Some("2 agents are still working. Quit anyway?"),
            ),
            (
                vec![Busy::Agent(AgentKind::Unknown)],
                true,
                Some("An agent is still working in 1 terminal. Quit anyway?"),
            ),
            (
                vec![proc("npm")],
                true,
                Some("1 terminal is still running npm. Quit anyway?"),
            ),
            (
                vec![c(), proc("npm")],
                true,
                Some("2 terminals are still running Claude, npm. Quit anyway?"),
            ),
            (
                vec![proc("a"), proc("b"), proc("c"), proc("d"), proc("e")],
                true,
                Some("5 terminals are still running a, b, c and 2 more. Quit anyway?"),
            ),
            (
                vec![proc("a"), proc("b"), proc("c"), proc("d")],
                true,
                Some("4 terminals are still running a, b, c and 1 more. Quit anyway?"),
            ),
            (
                vec![c()],
                false,
                Some("Claude is still working in 1 terminal. Close anyway?"),
            ),
        ];
        for (busy, quit, want) in cases {
            assert_eq!(prompt_text(&busy, quit).as_deref(), want, "{busy:?}");
        }
    }

    #[test]
    fn classify_rules() {
        let work = claude(AgentState::Working, false);
        let idle = claude(AgentState::Idle, false);
        let wait = claude(AgentState::Idle, true);
        let agent = Some(Busy::Agent(AgentKind::Claude));
        assert_eq!(
            classify(Some(&work), None, true, true, Some("claude")),
            agent
        );
        assert_eq!(
            classify(Some(&idle), None, true, true, Some("claude")),
            None
        );
        assert_eq!(
            classify(Some(&wait), None, true, true, Some("claude")),
            None
        );
        for shell in ["zsh", "-zsh", "/bin/bash"] {
            assert_eq!(
                classify(None, None, true, true, Some(shell)),
                None,
                "{shell}"
            );
        }
        assert_eq!(
            classify(None, None, true, true, Some("npm")),
            Some(proc("npm"))
        );
        for ignored in ["tmux", "less", "htop", "/usr/bin/man"] {
            assert_eq!(
                classify(None, None, true, true, Some(ignored)),
                None,
                "{ignored}"
            );
        }
        // The foreground command was `node` or a version-named binary: kind unknown, name Claude.
        let mut unnamed = claude(AgentState::Working, false);
        unnamed.kind = AgentKind::Unknown;
        assert_eq!(
            classify(Some(&unnamed), None, true, true, Some("node")),
            agent
        );
        // An agent process with no title snapshot: state unknown, never counts.
        assert_eq!(classify(None, None, true, true, Some("claude")), None);
        assert_eq!(classify(None, None, true, true, None), None);
        assert_eq!(
            classify(None, None, true, false, Some("ssh")),
            None,
            "remote"
        );
        // Tasks: only a running one in the panel.
        assert_eq!(
            classify(None, Some(true), true, true, Some("npm")),
            Some(proc("npm"))
        );
        assert_eq!(classify(None, Some(true), false, true, Some("npm")), None);
        assert_eq!(classify(None, Some(false), true, true, Some("npm")), None);
        assert_eq!(
            classify(None, Some(true), true, true, None),
            Some(proc("a process"))
        );
        // Names are sanitised and capped.
        let long = "x".repeat(100);
        assert_eq!(
            classify(None, None, true, true, Some(&long)),
            Some(proc(&"x".repeat(32)))
        );
        assert_eq!(
            classify(None, None, true, true, Some("a\u{1b}[31mb")),
            Some(proc("a[31mb"))
        );
    }

    pub(in crate::zenith_agent_tab) struct Env {
        pub(in crate::zenith_agent_tab) window: WindowHandle<MultiWorkspace>,
        pub(in crate::zenith_agent_tab) panel: Entity<TerminalPanel>,
        pub(in crate::zenith_agent_tab) project: Entity<Project>,
    }

    pub(in crate::zenith_agent_tab) async fn env(cx: &mut TestAppContext, foreground: &str) -> Env {
        cx.executor().allow_parking();
        let (project, _workspace, window) = crate::tests::init_test_with_window(cx).await;
        cx.update(|cx| {
            init(cx);
            cx.set_global(TestForeground(Some(foreground.to_string())));
        });
        let panel = window
            .update(cx, |multi, window, cx| {
                multi.workspace().clone().update(cx, |ws, cx| {
                    let panel = cx.new(|cx| TerminalPanel::new(ws, window, cx));
                    ws.add_panel(panel.clone(), window, cx);
                    ws.toggle_dock(DockPosition::Bottom, window, cx);
                    panel
                })
            })
            .unwrap();
        Env {
            window,
            panel,
            project,
        }
    }

    pub(in crate::zenith_agent_tab) fn add(
        env: &Env,
        in_panel: bool,
        cx: &mut TestAppContext,
    ) -> (Entity<Terminal>, Entity<TerminalView>) {
        let project = env.project.clone();
        let panel = env.panel.clone();
        env.window
            .update(cx, |multi, window, cx| {
                let workspace = multi.workspace().clone();
                let pane = if in_panel {
                    panel.read(cx).panes()[0].clone()
                } else {
                    workspace.read(cx).active_pane().clone()
                };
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
                let view = cx.new(|cx| {
                    TerminalView::new(
                        terminal.clone(),
                        workspace.downgrade(),
                        None,
                        project.downgrade(),
                        window,
                        cx,
                    )
                });
                pane.update(cx, |pane, cx| {
                    pane.add_item(Box::new(view.clone()), true, false, None, window, cx)
                });
                (terminal, view)
            })
            .unwrap()
    }

    pub(in crate::zenith_agent_tab) fn title(
        cx: &mut TestAppContext,
        terminal: &Entity<Terminal>,
        title: &str,
    ) {
        terminal.update(cx, |terminal, cx| {
            terminal.breadcrumb_text = title.to_string();
            cx.emit(terminal::Event::BreadcrumbsChanged);
        });
    }

    fn close(
        env: &Env,
        intent: CloseIntent,
        cx: &mut TestAppContext,
    ) -> Task<anyhow::Result<bool>> {
        let task = env
            .window
            .update(cx, |multi, window, cx| {
                multi
                    .workspace()
                    .clone()
                    .update(cx, |ws, cx| ws.prepare_to_close(intent, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        task
    }

    async fn asks(env: &Env, intent: CloseIntent, cx: &mut TestAppContext) -> bool {
        let task = close(env, intent, cx);
        if cx.has_pending_prompt() {
            cx.simulate_prompt_answer("Cancel");
            cx.run_until_parked();
            assert!(!task.await.unwrap(), "Cancel stops the close");
            true
        } else {
            assert!(task.await.unwrap(), "no prompt: the close goes on");
            false
        }
    }

    #[gpui::test]
    async fn working_agent_in_the_panel_asks_cancel_stops_quit_goes_on(cx: &mut TestAppContext) {
        let env = env(cx, "claude").await;
        let (terminal, _) = add(&env, true, cx);
        title(cx, &terminal, RUNNING);
        let task = close(&env, CloseIntent::Quit, cx);
        assert_eq!(
            cx.pending_prompt(),
            Some((
                "Claude is still working in 1 terminal. Quit anyway?".into(),
                "Their processes will be stopped.".into()
            ))
        );
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(!task.await.unwrap());
        let task = close(&env, CloseIntent::Quit, cx);
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Quit");
        cx.run_until_parked();
        assert!(task.await.unwrap());
    }

    #[gpui::test]
    async fn agent_run_by_node_is_still_named_claude(cx: &mut TestAppContext) {
        // The owner's screenshot: Claude Code's foreground command is not `claude`.
        let env = env(cx, "node").await;
        let (terminal, _) = add(&env, true, cx);
        title(cx, &terminal, RUNNING);
        let task = close(&env, CloseIntent::Quit, cx);
        assert_eq!(
            cx.pending_prompt().map(|p| p.0),
            Some("Claude is still working in 1 terminal. Quit anyway?".into())
        );
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(!task.await.unwrap());
    }

    #[gpui::test]
    async fn close_window_says_close(cx: &mut TestAppContext) {
        let env = env(cx, "claude").await;
        let (terminal, _) = add(&env, true, cx);
        title(cx, &terminal, RUNNING);
        let task = close(&env, CloseIntent::CloseWindow, cx);
        assert_eq!(
            cx.pending_prompt().map(|p| p.0),
            Some("Claude is still working in 1 terminal. Close anyway?".into())
        );
        cx.simulate_prompt_answer("Close");
        cx.run_until_parked();
        assert!(task.await.unwrap());
    }

    #[gpui::test]
    async fn waiting_agent_never_asks_and_stays_clean(cx: &mut TestAppContext) {
        let env = env(cx, "claude").await;
        let (terminal, view) = add(&env, true, cx);
        title(cx, &terminal, RUNNING);
        title(cx, &terminal, IDLE);
        assert!(view.read_with(cx, |v, cx| snapshot(v, cx).is_some_and(|s| s.waiting)));
        assert!(!asks(&env, CloseIntent::Quit, cx).await);
        assert!(!view.read_with(cx, |v, _| v.has_bell));
    }

    #[gpui::test]
    async fn idle_agent_and_shell_never_ask(cx: &mut TestAppContext) {
        let env = env(cx, "claude").await;
        let (terminal, _) = add(&env, true, cx);
        title(cx, &terminal, IDLE);
        assert!(!asks(&env, CloseIntent::Quit, cx).await);
        cx.update(|cx| cx.set_global(TestForeground(Some("-zsh".into()))));
        title(cx, &terminal, RUNNING);
        assert!(!asks(&env, CloseIntent::Quit, cx).await);
    }

    #[gpui::test]
    async fn npm_asks_in_the_panel_and_the_center(cx: &mut TestAppContext) {
        for in_panel in [true, false] {
            let env = env(cx, "npm").await;
            add(&env, in_panel, cx);
            let task = close(&env, CloseIntent::Quit, cx);
            assert_eq!(
                cx.pending_prompt().map(|p| p.0),
                Some("1 terminal is still running npm. Quit anyway?".into())
            );
            cx.simulate_prompt_answer("Quit");
            cx.run_until_parked();
            assert!(task.await.unwrap());
        }
    }

    #[gpui::test]
    async fn setting_off_never_asks(cx: &mut TestAppContext) {
        let env = env(cx, "npm").await;
        add(&env, true, cx);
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
        assert!(!asks(&env, CloseIntent::Quit, cx).await);
    }
}
