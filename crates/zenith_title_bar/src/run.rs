//! The run widget (plan 14): `[configuration ▾] ▶ 🐞 ■ ↻`. Configurations are the
//! project's and the global tasks.json tasks plus debug.json scenarios; the selected
//! one is kept per workspace (its worktree roots) in the key-value store.

use std::collections::HashMap;

use db::kvp::KeyValueStore;
use gpui::{
    Action, App, Context, Entity, EntityId, Global, Subscription, Task, WeakEntity, Window, actions,
};
use project::{
    GIT_COMMAND_TASK_TAG, Project, TaskContexts, TaskSourceKind,
    debugger::dap_store::DapStoreEvent, trusted_worktrees::TrustedWorktrees,
};
use task::{DebugScenario, TaskContext, TaskId, TaskTemplate};
use ui::{ContextMenu, IconButton, PopoverMenu, Tooltip, prelude::*};
use util::ResultExt as _;
use workspace::Workspace;

actions!(
    zenith_run,
    [
        /// Runs the selected run configuration.
        RunSelected,
        /// Debugs the selected run configuration.
        DebugSelected,
        /// Stops the tasks and debug sessions started from the run widget.
        StopRun,
        /// Runs the last run configuration again.
        RerunLast,
    ]
);

const NAMESPACE: &str = "zenith_run_widget";
const NO_CONFIGURATION: &str = "Add Configuration…";

/// One entry of the configuration dropdown.
#[derive(Clone, Debug)]
pub enum RunConfig {
    Task(TaskSourceKind, TaskTemplate),
    Debug(TaskSourceKind, DebugScenario),
}

impl RunConfig {
    pub fn label(&self) -> &str {
        match self {
            Self::Task(_, template) => &template.label,
            Self::Debug(_, scenario) => &scenario.label,
        }
    }

    pub fn is_debug(&self) -> bool {
        matches!(self, Self::Debug(..))
    }

    /// What the selection is saved as; the kind keeps a task and a scenario of the same
    /// name apart.
    pub fn id(&self) -> String {
        let kind = if self.is_debug() { "debug" } else { "task" };
        format!("{kind}:{}", self.label())
    }
}

/// Tasks first, then debug scenarios, each in inventory order, without repeats (global
/// files show up once per worktree) and without git-command tasks.
pub fn merge_configs(
    tasks: impl IntoIterator<Item = (TaskSourceKind, TaskTemplate)>,
    scenarios: impl IntoIterator<Item = (TaskSourceKind, DebugScenario)>,
) -> Vec<RunConfig> {
    let mut seen = std::collections::HashSet::new();
    tasks
        .into_iter()
        .filter(|(_, template)| !template.tags.iter().any(|tag| tag == GIT_COMMAND_TASK_TAG))
        .map(|(source, template)| RunConfig::Task(source, template))
        .chain(
            scenarios
                .into_iter()
                .map(|(source, scenario)| RunConfig::Debug(source, scenario)),
        )
        .filter(|config| seen.insert(config.id()))
        .collect()
}

/// Run configurations and run state of one project.
pub struct RunModel {
    project: WeakEntity<Project>,
    configs: Vec<RunConfig>,
    selected: Option<String>,
    /// The worktree roots the selection is saved under; `None` until the project has one.
    store_key: Option<String>,
    running_tasks: Vec<TaskId>,
    debugging: bool,
    /// Configuration id and whether it was debugged.
    last_run: Option<(String, bool)>,
    _subscriptions: Vec<Subscription>,
}

impl RunModel {
    pub fn new(project: &Entity<Project>, cx: &mut Context<Self>) -> Self {
        let dap_store = project.read(cx).dap_store();
        let subscriptions = vec![
            cx.subscribe(&dap_store, |this, dap_store, event: &DapStoreEvent, cx| {
                if matches!(
                    event,
                    DapStoreEvent::DebugClientStarted(_) | DapStoreEvent::DebugClientShutdown(_)
                ) {
                    this.debugging = dap_store.read(cx).sessions().next().is_some();
                    cx.notify();
                }
            }),
            cx.subscribe(project, |this, _, event: &project::Event, cx| {
                if matches!(
                    event,
                    project::Event::WorktreeAdded(_) | project::Event::WorktreeRemoved(_)
                ) {
                    this.load_selection(cx);
                    this.refresh(cx).detach();
                }
            }),
        ];
        let mut this = Self {
            project: project.downgrade(),
            configs: Vec::new(),
            selected: None,
            store_key: None,
            running_tasks: Vec::new(),
            debugging: false,
            last_run: None,
            _subscriptions: subscriptions,
        };
        this.load_selection(cx);
        this.refresh(cx).detach();
        this
    }

    /// The model of `project`'s workspace, once [`crate::init`] made one.
    pub fn for_project(project: &Entity<Project>, cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<RunModels>()?
            .0
            .get(&project.entity_id())
            .cloned()
    }

    pub fn configs(&self) -> &[RunConfig] {
        &self.configs
    }

    /// The selected configuration, or the first one while none is selected or the
    /// selected one is gone.
    pub fn selected_config(&self) -> Option<&RunConfig> {
        self.selected
            .as_deref()
            .and_then(|id| self.configs.iter().find(|config| config.id() == id))
            .or_else(|| self.configs.first())
    }

    /// Whether the selection is a debug scenario; before the first refresh the saved id's kind
    /// says so, as it does for [`Self::label`].
    pub fn is_debug_selected(&self) -> bool {
        match self.selected_config() {
            Some(config) => config.is_debug(),
            None => self
                .selected
                .as_deref()
                .is_some_and(|id| id.starts_with("debug:")),
        }
    }

    pub fn label(&self) -> SharedString {
        if let Some(config) = self.selected_config() {
            return config.label().to_string().into();
        }
        // Before the first refresh the saved selection is all there is.
        self.selected
            .as_deref()
            .and_then(|id| id.split_once(':'))
            .map(|(_, label)| label.to_string().into())
            .unwrap_or_else(|| NO_CONFIGURATION.into())
    }

    /// Whether a task or debug session started here is still running; ■ is enabled then.
    pub fn is_running(&self) -> bool {
        !self.running_tasks.is_empty() || self.debugging
    }

    pub fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.selected = Some(id.clone());
        cx.notify();
        if let Some(key) = self.store_key.clone() {
            let store = KeyValueStore::global(cx);
            db::write_and_log(cx, move || async move {
                store.scoped(NAMESPACE).write(key, id).await
            });
        }
    }

    fn load_selection(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.upgrade() else {
            return;
        };
        let mut roots = project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| worktree.read(cx).abs_path().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        roots.sort();
        let key = (!roots.is_empty()).then(|| roots.join("\n"));
        if key == self.store_key {
            return;
        }
        self.selected = key.as_deref().and_then(|key| {
            KeyValueStore::global(cx)
                .scoped(NAMESPACE)
                .read(key)
                .log_err()
                .flatten()
        });
        self.store_key = key;
        cx.notify();
    }

    /// Re-reads the tasks and debug scenarios; the inventory sends no change events.
    pub fn refresh(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let Some(project) = self.project.upgrade() else {
            return Task::ready(());
        };
        let (inventory, worktrees) = {
            let project = project.read(cx);
            let Some(inventory) = project.task_store().read(cx).task_inventory().cloned() else {
                return Task::ready(());
            };
            let worktrees = project
                .visible_worktrees(cx)
                .map(|worktree| Some(worktree.read(cx).id()))
                .collect::<Vec<_>>();
            (inventory, worktrees)
        };
        // No worktree still lists the global files.
        let worktrees = if worktrees.is_empty() {
            vec![None]
        } else {
            worktrees
        };
        let task_lists = worktrees
            .iter()
            .map(|worktree| inventory.read(cx).list_tasks(None, None, *worktree, cx))
            .collect::<Vec<_>>();
        let scenario_lists = worktrees
            .iter()
            .map(|worktree| {
                let contexts = TaskContexts {
                    active_worktree_context: worktree.map(|id| (id, TaskContext::default())),
                    ..TaskContexts::default()
                };
                inventory.update(cx, |inventory, cx| {
                    inventory.list_debug_scenarios(&contexts, Vec::new(), Vec::new(), false, cx)
                })
            })
            .collect::<Vec<_>>();
        cx.spawn(async move |this, cx| {
            let mut tasks = Vec::new();
            for list in task_lists {
                tasks.extend(list.await);
            }
            let mut scenarios = Vec::new();
            for list in scenario_lists {
                scenarios.extend(list.await.1);
            }
            this.update(cx, |this, cx| {
                this.configs = merge_configs(tasks, scenarios);
                cx.notify();
            })
            .ok();
        })
    }

    fn started(
        &mut self,
        config_id: String,
        debug: bool,
        task: Option<TaskId>,
        cx: &mut Context<Self>,
    ) {
        self.last_run = Some((config_id, debug));
        self.running_tasks.extend(task);
        cx.notify();
    }

    fn finished(&mut self, task: &TaskId, cx: &mut Context<Self>) {
        self.running_tasks.retain(|running| running != task);
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        let running = std::mem::take(&mut self.running_tasks);
        cx.notify();
        let Some(project) = self.project.upgrade() else {
            return;
        };
        let terminals = project.read(cx).local_terminal_handles().clone();
        for terminal in terminals {
            terminal
                .update(cx, |terminal, _| {
                    if terminal
                        .task()
                        .is_some_and(|task| running.contains(&task.spawned_task.id))
                    {
                        terminal.kill_active_task();
                    }
                })
                .ok();
        }
        if self.debugging {
            project
                .read(cx)
                .dap_store()
                .update(cx, |dap_store, cx| dap_store.shutdown_sessions(cx))
                .detach();
        }
    }

    /// What ▶/🐞 (`rerun` false) or ↻ (`rerun` true) should start.
    fn target(&self, debug: bool, rerun: bool) -> Option<(RunConfig, bool)> {
        if rerun {
            let (id, debug) = self.last_run.as_ref()?;
            let config = self.configs.iter().find(|config| &config.id() == id)?;
            return Some((config.clone(), *debug));
        }
        Some((self.selected_config()?.clone(), debug))
    }
}

#[derive(Default)]
struct RunModels(HashMap<EntityId, Entity<RunModel>>);

impl Global for RunModels {}

pub fn init(cx: &mut App) {
    cx.observe_new(
        |workspace: &mut Workspace, _: Option<&mut Window>, cx: &mut Context<Workspace>| {
            let project = workspace.project().clone();
            if RunModel::for_project(&project, cx).is_none() {
                let model = cx.new(|cx| RunModel::new(&project, cx));
                let project_id = project.entity_id();
                cx.default_global::<RunModels>().0.insert(project_id, model);
                App::observe_release(cx, &project, move |_, cx| {
                    cx.default_global::<RunModels>().0.remove(&project_id);
                })
                .detach();
            }
            workspace
                .register_action(|workspace, _: &RunSelected, window, cx| {
                    launch(workspace, false, false, window, cx)
                })
                .register_action(|workspace, _: &DebugSelected, window, cx| {
                    launch(workspace, true, false, window, cx)
                })
                .register_action(|workspace, _: &RerunLast, window, cx| {
                    launch(workspace, false, true, window, cx)
                })
                .register_action(|workspace, _: &StopRun, _, cx| {
                    if let Some(model) = RunModel::for_project(workspace.project(), cx) {
                        model.update(cx, |model, cx| model.stop(cx));
                    }
                });
        },
    )
    .detach();
}

/// Whether running project code is off: a worktree is restricted, or the trust state cannot
/// be read (no store), which fails closed.
pub(crate) fn is_restricted(project: &Entity<Project>, cx: &App) -> bool {
    TrustedWorktrees::try_get_global(cx).is_none_or(|store| {
        store
            .read(cx)
            .has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
    })
}

/// Opens the trust modal and returns true when `workspace` is restricted. The modal itself
/// refuses a toggle-off (it needs Trust or Stay), so a second ▶ leaves it open.
fn refuse_if_restricted(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> bool {
    if !is_restricted(workspace.project(), cx) {
        return false;
    }
    if TrustedWorktrees::try_get_global(cx).is_none() {
        log::warn!("worktree trust state is unavailable: Run, Debug and Rerun are refused");
    }
    workspace.show_worktree_trust_security_modal(true, window, cx);
    true
}

/// ▶, 🐞 and ↻ all end here (plan UI-09 9.4), so the trust gate sits first. ■ stays ungated.
/// Refreshes the configurations first, so an edit to tasks.json is picked up.
fn launch(
    workspace: &mut Workspace,
    debug: bool,
    rerun: bool,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if refuse_if_restricted(workspace, window, cx) {
        return;
    }
    #[cfg(test)]
    tests::PAST_FIRST_GATE.with(|past| past.set(past.get() + 1));
    let Some(model) = RunModel::for_project(workspace.project(), cx) else {
        return;
    };
    let refresh = model.update(cx, |model, cx| model.refresh(cx));
    let contexts = tasks_ui::task_contexts(workspace, window, cx);
    cx.spawn_in(window, async move |workspace, cx| {
        refresh.await;
        let contexts = contexts.await;
        workspace
            .update_in(cx, |workspace, window, cx| {
                // A worktree can turn restricted while the refresh is pending.
                if refuse_if_restricted(workspace, window, cx) {
                    return;
                }
                match model.read(cx).target(debug, rerun) {
                    Some((config, debug)) => {
                        start(workspace, &model, config, debug, &contexts, window, cx)
                    }
                    // Nothing run from here yet: fall back to the task rerun.
                    None if rerun => {
                        window.dispatch_action(Box::new(zed_actions::Rerun::default()), cx)
                    }
                    None => window.dispatch_action(zed_actions::Spawn::modal().boxed_clone(), cx),
                }
            })
            .ok();
    })
    .detach();
}

fn start(
    workspace: &mut Workspace,
    model: &Entity<RunModel>,
    config: RunConfig,
    debug: bool,
    contexts: &TaskContexts,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let config_id = config.id();
    match config {
        RunConfig::Task(source, template) if !debug => {
            let context = contexts
                .context_for_task(&source, &template)
                .cloned()
                .unwrap_or_default();
            let Some(resolved) = template.resolve_task(&source.to_id_base(), &context) else {
                return;
            };
            let task_id = resolved.id.clone();
            model.update(cx, |model, cx| {
                model.started(config_id, false, Some(task_id.clone()), cx)
            });
            let model = model.downgrade();
            workspace.schedule_resolved_task_with_completion(
                source,
                resolved,
                false,
                move |_, cx| {
                    model
                        .update(cx, |model, cx| model.finished(&task_id, cx))
                        .ok();
                },
                window,
                cx,
            );
        }
        // A task has no debug scenario of its own: let the debugger's own dialog pick one.
        // Looked up by name so the title bar doesn't depend on debugger_ui.
        RunConfig::Task(..) => {
            if let Ok(action) = cx.build_action("debugger::Start", None) {
                window.dispatch_action(action, cx);
            }
        }
        RunConfig::Debug(source, scenario) => {
            let worktree_id = match &source {
                TaskSourceKind::Worktree { id, .. } => Some(*id),
                _ => contexts.worktree(),
            };
            let context = contexts.active_context().cloned().unwrap_or_default();
            model.update(cx, |model, cx| model.started(config_id, true, None, cx));
            workspace.start_debug_session(scenario, context.into(), None, worktree_id, window, cx);
        }
    }
}

/// The dropdown, rebuilt once a fresh read of the configurations lands.
fn configuration_menu(
    model: Entity<RunModel>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ContextMenu> {
    let menu = ContextMenu::build_persistent(window, cx, {
        let model = model.clone();
        move |menu, _, cx| configuration_items(menu.keep_open_on_confirm(false), &model, cx)
    });
    let refresh = model.update(cx, |model, cx| model.refresh(cx));
    let weak_menu = menu.downgrade();
    window
        .spawn(cx, async move |cx| {
            refresh.await;
            weak_menu
                .update_in(cx, |menu, window, cx| menu.rebuild(window, cx))
                .ok();
        })
        .detach();
    menu
}

fn configuration_items(mut menu: ContextMenu, model: &Entity<RunModel>, cx: &App) -> ContextMenu {
    let run_model = model.read(cx);
    let selected = run_model.selected_config().map(RunConfig::id);
    for (header, debug) in [("Tasks", false), ("Debug", true)] {
        let group = run_model
            .configs
            .iter()
            .filter(|config| config.is_debug() == debug)
            .collect::<Vec<_>>();
        if group.is_empty() {
            continue;
        }
        menu = menu.header(header);
        for config in group {
            let id = config.id();
            let toggled = selected.as_deref() == Some(id.as_str());
            let model = model.clone();
            menu = menu.toggleable_entry(
                config.label().to_string(),
                toggled,
                IconPosition::Start,
                None,
                move |_, cx| model.update(cx, |model, cx| model.select(id.clone(), cx)),
            );
        }
    }
    menu.separator().action(
        "Edit Configurations…",
        Box::new(zed_actions::OpenProjectTasks),
    )
}

/// `[configuration ▾] ▶ 🐞 ■ ↻`. ▶ turns into an outlined, amber icon while something
/// started here runs, and ■ is enabled only then.
pub(crate) fn run_controls(
    project: &Entity<Project>,
    compact: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let model = RunModel::for_project(project, cx);
    let (label, running, is_debug) = model.as_ref().map_or_else(
        || (SharedString::from(NO_CONFIGURATION), false, false),
        |model| {
            let model = model.read(cx);
            let is_debug = model.is_debug_selected();
            (model.label(), model.is_running(), is_debug)
        },
    );
    let (run_icon, run_color, run_title) = if running {
        (IconName::PlayOutlined, Color::Warning, "Run (running)")
    } else {
        (IconName::PlayFilled, Color::Success, "Run")
    };
    let restricted = is_restricted(project, cx);
    h_flex()
        .gap_0p5()
        .when(!compact, |this| {
            this.child(
                div()
                    .debug_selector(|| "zenith-run-configuration".into())
                    .child(
                        PopoverMenu::new("zenith-run-configuration-menu")
                            .menu(move |window, cx| {
                                model
                                    .clone()
                                    .map(|model| configuration_menu(model, window, cx))
                            })
                            .trigger_with_tooltip(
                                Button::new("zenith-run-configuration", label)
                                    .tab_index(0isize)
                                    .label_size(LabelSize::Small)
                                    .color(Color::Muted)
                                    .start_icon(
                                        Icon::new(if is_debug {
                                            IconName::Debug
                                        } else {
                                            IconName::PlayOutlined
                                        })
                                        .size(IconSize::XSmall)
                                        .color(Color::Muted),
                                    )
                                    .end_icon(
                                        Icon::new(IconName::ChevronDown)
                                            .size(IconSize::XSmall)
                                            .color(Color::Muted),
                                    ),
                                Tooltip::text("Run Configurations"),
                            ),
                    ),
            )
        })
        .child(
            div().debug_selector(|| "zenith-run".into()).child(
                run_button(
                    "zenith-run",
                    run_icon,
                    run_title,
                    Box::new(RunSelected),
                    restricted_tooltip("zenith-run", restricted),
                )
                .icon_color(run_color),
            ),
        )
        .child(
            div().debug_selector(|| "zenith-debug".into()).child(
                run_button(
                    "zenith-debug",
                    IconName::Debug,
                    "Debug",
                    Box::new(DebugSelected),
                    restricted_tooltip("zenith-debug", restricted),
                )
                .icon_color(Color::Success),
            ),
        )
        .when(running, |this| {
            this.child(
                div().debug_selector(|| "zenith-stop".into()).child(
                    run_button(
                        "zenith-stop",
                        IconName::Stop,
                        "Stop",
                        Box::new(StopRun),
                        None,
                    )
                    .icon_color(Color::Error),
                ),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-rerun".into())
                    .child(run_button(
                        "zenith-rerun",
                        IconName::RotateCw,
                        "Rerun",
                        Box::new(RerunLast),
                        restricted_tooltip("zenith-rerun", restricted),
                    )),
            )
        })
}

/// Plain text, no link: a tooltip cannot hold a focusable one (owner, 2026-12-07).
fn restricted_tooltip(id: &str, restricted: bool) -> Option<&'static str> {
    if !restricted {
        return None;
    }
    match id {
        "zenith-run" => Some("Run is off in Restricted Mode. Trust the project to enable it."),
        "zenith-debug" => Some("Debug is off in Restricted Mode. Trust the project to enable it."),
        "zenith-rerun" => Some("Rerun is off in Restricted Mode. Trust the project to enable it."),
        _ => None,
    }
}

/// `restricted` is the sentence shown instead of the action tooltip; it is also the label a
/// screen reader announces, so the off state is never conveyed by the tooltip alone.
fn run_button(
    id: &'static str,
    icon: IconName,
    title: &'static str,
    action: Box<dyn Action>,
    restricted: Option<&'static str>,
) -> IconButton {
    let button = IconButton::new(id, icon)
        .icon_size(crate::BUTTON_ICON)
        .tab_index(0isize)
        .on_click(crate::dispatch(action.boxed_clone()));
    let button = named(button, id, restricted.unwrap_or(title));
    match restricted {
        Some(text) => button.tooltip(restricted_tip(id, text)),
        None => button.tooltip(action_tip(id, title, action)),
    }
}

/// The one place a run button's screen-reader label is applied; the test records `label`
/// here, so what it checks is what is announced.
#[cfg_attr(not(test), allow(unused_variables))]
fn named(button: IconButton, id: &'static str, label: &'static str) -> IconButton {
    #[cfg(test)]
    tests::ARIA.with(|seen| seen.borrow_mut().push((id, label)));
    button.aria_label(label)
}

/// The restricted tooltip: `text` is both what is built and what the test records, when
/// the tooltip is shown.
#[cfg_attr(not(test), allow(unused_variables))]
fn restricted_tip(
    id: &'static str,
    text: &'static str,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let build = Tooltip::text(text);
    move |window, cx| {
        #[cfg(test)]
        tests::SHOWN.with(|seen| seen.borrow_mut().push((id, text)));
        build(window, cx)
    }
}

/// The trusted tooltip (title and key binding); `title` is what the test records.
#[cfg_attr(not(test), allow(unused_variables))]
fn action_tip(
    id: &'static str,
    title: &'static str,
    action: Box<dyn Action>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let build = crate::action_tooltip(title, action);
    move |window, cx| {
        #[cfg(test)]
        tests::SHOWN.with(|seen| seen.borrow_mut().push((id, title)));
        build(window, cx)
    }
}

#[cfg(test)]
mod tests {
    thread_local! {
        /// The tooltip text each run button built when its tooltip was shown (hovered).
        pub(super) static SHOWN: std::cell::RefCell<Vec<(&'static str, &'static str)>> =
            const { std::cell::RefCell::new(Vec::new()) };
        /// The aria label each `run_button` call applied, in render order.
        pub(super) static ARIA: std::cell::RefCell<Vec<(&'static str, &'static str)>> =
            const { std::cell::RefCell::new(Vec::new()) };
        /// How many launches got past the first trust gate (where the refresh starts).
        pub(super) static PAST_FIRST_GATE: Cell<usize> = const { Cell::new(0) };
    }

    use std::{cell::Cell, path::Path, rc::Rc};

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use project::{
        Project, TaskSourceKind,
        task_store::TaskSettingsLocation,
        trusted_worktrees::{PathTrust, TrustedWorktrees},
    };
    use serde_json::json;
    use task::{DebugScenario, TaskId, TaskTemplate};
    use ui::prelude::*;
    use workspace::{AppState, MultiWorkspace, Workspace, security_modal::SecurityModal};

    use super::{
        DebugSelected, RerunLast, RunConfig, RunModel, RunSelected, StopRun, merge_configs,
        restricted_tooltip, run_controls,
    };

    fn task(label: &str) -> (TaskSourceKind, TaskTemplate) {
        (
            TaskSourceKind::UserInput,
            TaskTemplate {
                label: label.into(),
                command: "make".into(),
                ..TaskTemplate::default()
            },
        )
    }

    fn scenario(label: &str) -> (TaskSourceKind, DebugScenario) {
        (
            TaskSourceKind::UserInput,
            DebugScenario {
                adapter: "Xdebug".into(),
                label: label.to_string().into(),
                build: None,
                config: json!({}),
                tcp_connection: None,
            },
        )
    }

    #[test]
    fn test_merge_puts_tasks_before_debug_and_drops_repeats() {
        let mut git = task("Git push").1;
        git.tags = vec![project::GIT_COMMAND_TASK_TAG.to_string()];
        let configs = merge_configs(
            [
                task("Build"),
                task("Test"),
                task("Build"),
                (TaskSourceKind::UserInput, git),
            ],
            [scenario("Build"), scenario("Listen"), scenario("Listen")],
        );
        let ids = configs.iter().map(RunConfig::id).collect::<Vec<_>>();
        assert_eq!(
            ids,
            ["task:Build", "task:Test", "debug:Build", "debug:Listen"]
        );
        assert!(!configs[1].is_debug());
        assert!(configs[3].is_debug());
    }

    /// A workspace window on `root` (one per test: the test key-value store is shared), with `crate::init` run before it opens.
    async fn setup(root: &str, cx: &mut TestAppContext) -> (Entity<Project>, VisualTestContext) {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(root, json!({ "index.php": "" }))
            .await;
        let project = Project::test(app_state.fs.clone(), [Path::new(root)], cx).await;
        let window =
            cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        (project, cx)
    }

    fn model(project: &Entity<Project>, cx: &mut VisualTestContext) -> Entity<RunModel> {
        cx.update(|_, cx| RunModel::for_project(project, cx))
            .expect("init made a run model for the workspace")
    }

    #[gpui::test]
    async fn test_model_lists_global_tasks_and_debug_scenarios(cx: &mut TestAppContext) {
        let (project, mut cx) = setup("/run-list", cx).await;
        let inventory = project.read_with(&cx, |project, cx| {
            project
                .task_store()
                .read(cx)
                .task_inventory()
                .cloned()
                .expect("local projects have a task inventory")
        });
        inventory.update(&mut cx, |inventory, _| {
            inventory
                .update_file_based_tasks(
                    TaskSettingsLocation::Global(Path::new("/config/tasks.json")),
                    Some(r#"[{ "label": "Serve", "command": "php artisan serve" }]"#),
                )
                .expect("tasks parse");
            inventory
                .update_file_based_scenarios(
                    TaskSettingsLocation::Global(Path::new("/config/debug.json")),
                    Some(
                        r#"[{ "label": "Listen for Xdebug", "adapter": "Xdebug", "request": "launch" }]"#,
                    ),
                )
                .expect("scenarios parse");
        });
        let model = model(&project, &mut cx);
        model.update(&mut cx, |model, cx| model.refresh(cx)).await;
        model.read_with(&cx, |model, _| {
            let ids = model
                .configs()
                .iter()
                .map(RunConfig::id)
                .collect::<Vec<_>>();
            assert_eq!(ids, ["task:Serve", "debug:Listen for Xdebug"]);
            assert_eq!(
                model.label(),
                "Serve",
                "first configuration until one is picked"
            );
        });
    }

    #[gpui::test]
    async fn test_selection_is_saved_per_workspace(cx: &mut TestAppContext) {
        let (project, mut cx) = setup("/run-select", cx).await;
        let model = model(&project, &mut cx);
        model.update(&mut cx, |model, cx| {
            model.select("debug:Listen for Xdebug".to_string(), cx)
        });
        cx.run_until_parked();
        let reloaded = cx.update(|_, cx| cx.new(|cx| RunModel::new(&project, cx)));
        reloaded.read_with(&cx, |model, _| {
            assert_eq!(model.selected.as_deref(), Some("debug:Listen for Xdebug"));
            assert_eq!(model.label(), "Listen for Xdebug");
        });
    }

    #[gpui::test]
    async fn test_debug_icon_is_known_before_the_first_refresh(cx: &mut TestAppContext) {
        let (project, mut cx) = setup("/run-debug-icon", cx).await;
        let model = model(&project, &mut cx);
        model.update(&mut cx, |model, cx| {
            model.select("debug:Listen for Xdebug".to_string(), cx)
        });
        cx.run_until_parked();
        let reloaded = cx.update(|_, cx| cx.new(|cx| RunModel::new(&project, cx)));
        reloaded.read_with(&cx, |model, _| {
            assert!(model.configs().is_empty(), "not refreshed yet");
            assert!(model.is_debug_selected());
        });
    }

    #[gpui::test]
    async fn test_stop_is_enabled_only_while_something_runs(cx: &mut TestAppContext) {
        let (project, mut cx) = setup("/run-stop", cx).await;
        let model = model(&project, &mut cx);
        let task_id = TaskId("build".into());
        model.read_with(&cx, |model, _| assert!(!model.is_running()));
        model.update(&mut cx, |model, cx| {
            model.started("task:Build".into(), false, Some(task_id.clone()), cx)
        });
        model.read_with(&cx, |model, _| assert!(model.is_running()));
        model.update(&mut cx, |model, cx| model.finished(&task_id, cx));
        model.read_with(&cx, |model, _| assert!(!model.is_running()));

        model.update(&mut cx, |model, cx| {
            model.started("task:Build".into(), false, Some(task_id.clone()), cx)
        });
        cx.dispatch_action(StopRun);
        cx.run_until_parked();
        model.read_with(&cx, |model, _| {
            assert!(!model.is_running(), "■ stops what ▶ started");
            assert_eq!(
                model.last_run,
                Some(("task:Build".to_string(), false)),
                "↻ still knows what to rerun"
            );
        });
    }

    /// Counts of what leaving the title bar would start: the `Spawn` and `Rerun` fallbacks.
    #[derive(Clone, Default)]
    struct Fallbacks {
        spawn: Rc<Cell<usize>>,
        rerun: Rc<Cell<usize>>,
    }

    impl Fallbacks {
        fn counts(&self) -> (usize, usize) {
            (self.spawn.get(), self.rerun.get())
        }
    }

    /// A workspace window on `root` with a trust store (unless `store` is false) and the
    /// worktree restricted, as a folder never opened before is.
    async fn setup_trust(
        root: &str,
        store: bool,
        cx: &mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        Fallbacks,
        VisualTestContext,
    ) {
        setup_trust_themes(root, store, theme::LoadThemes::JustBase, cx).await
    }

    async fn setup_trust_themes(
        root: &str,
        store: bool,
        themes: theme::LoadThemes,
        cx: &mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        Fallbacks,
        VisualTestContext,
    ) {
        let fallbacks = Fallbacks::default();
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(themes, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            if store {
                project::trusted_worktrees::init(Default::default(), cx);
            }
            let spawn = fallbacks.spawn.clone();
            cx.on_action(move |_: &zed_actions::Spawn, _| spawn.set(spawn.get() + 1));
            let rerun = fallbacks.rerun.clone();
            cx.on_action(move |_: &zed_actions::Rerun, _| rerun.set(rerun.get() + 1));
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(root, json!({ "index.php": "" }))
            .await;
        let project =
            Project::test_with_worktree_trust(app_state.fs.clone(), [Path::new(root)], cx).await;
        let window =
            cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = window
            .read_with(cx, |multi, _| multi.workspace().clone())
            .expect("window is open");
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        (project, workspace, fallbacks, cx)
    }

    fn trust(project: &Entity<Project>, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            let store = TrustedWorktrees::try_get_global(cx).expect("store");
            let worktree_store = project.read(cx).worktree_store();
            let id = project.read(cx).worktrees(cx).next().unwrap().read(cx).id();
            store.update(cx, |store, cx| {
                store.trust(
                    &worktree_store,
                    [PathTrust::Worktree(id)].into_iter().collect(),
                    cx,
                )
            });
        });
        cx.run_until_parked();
    }

    fn trust_modal(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Option<Entity<SecurityModal>> {
        workspace.read_with(cx, |workspace, cx| {
            workspace.active_modal::<SecurityModal>(cx)
        })
    }

    /// `Serve` as a task and `Listen` as a debug scenario, so a launch has something to start.
    fn add_configs(project: &Entity<Project>, cx: &mut VisualTestContext) {
        let inventory = project.read_with(cx, |project, cx| {
            project
                .task_store()
                .read(cx)
                .task_inventory()
                .cloned()
                .expect("local projects have a task inventory")
        });
        inventory.update(cx, |inventory, _| {
            inventory
                .update_file_based_tasks(
                    TaskSettingsLocation::Global(Path::new("/config/tasks.json")),
                    Some(r#"[{ "label": "Serve", "command": "true" }]"#),
                )
                .expect("tasks parse");
            inventory
                .update_file_based_scenarios(
                    TaskSettingsLocation::Global(Path::new("/config/debug.json")),
                    Some(r#"[{ "label": "Listen", "adapter": "Xdebug", "request": "launch" }]"#),
                )
                .expect("scenarios parse");
        });
    }

    #[gpui::test]
    async fn test_run_selected_opens_trust_modal_when_restricted(cx: &mut TestAppContext) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-run", true, cx).await;
        let model = model(&project, &mut cx);
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        assert!(trust_modal(&workspace, &mut cx).is_some(), "trust modal");
        assert!(!model.read_with(&cx, |model, _| model.is_running()));
        assert_eq!(fallbacks.counts(), (0, 0), "no Spawn modal");
    }

    #[gpui::test]
    async fn test_debug_selected_opens_trust_modal_when_restricted(cx: &mut TestAppContext) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-debug", true, cx).await;
        let model = model(&project, &mut cx);
        cx.dispatch_action(DebugSelected);
        cx.run_until_parked();
        assert!(trust_modal(&workspace, &mut cx).is_some(), "trust modal");
        assert!(!model.read_with(&cx, |model, _| model.is_running()));
        assert_eq!(fallbacks.counts(), (0, 0));
    }

    #[gpui::test]
    async fn test_rerun_last_opens_trust_modal_when_restricted(cx: &mut TestAppContext) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-rerun", true, cx).await;
        let model = model(&project, &mut cx);
        cx.dispatch_action(RerunLast);
        cx.run_until_parked();
        assert!(trust_modal(&workspace, &mut cx).is_some(), "trust modal");
        assert!(!model.read_with(&cx, |model, _| model.is_running()));
        assert_eq!(fallbacks.counts(), (0, 0), "no Rerun, no Spawn modal");
    }

    #[gpui::test]
    async fn test_run_selected_runs_when_trusted(cx: &mut TestAppContext) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-trusted", true, cx).await;
        trust(&project, &mut cx);
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        assert!(trust_modal(&workspace, &mut cx).is_none());
        assert_eq!(
            fallbacks.counts(),
            (1, 0),
            "nothing configured: the Spawn modal opens"
        );
        cx.dispatch_action(RerunLast);
        cx.run_until_parked();
        assert_eq!(fallbacks.counts(), (1, 1), "nothing run yet: task rerun");
    }

    #[gpui::test]
    async fn test_restricted_run_has_no_side_effects(cx: &mut TestAppContext) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-effects", true, cx).await;
        add_configs(&project, &mut cx);
        let model = model(&project, &mut cx);
        model.update(&mut cx, |model, cx| model.refresh(cx)).await;
        for config in ["task:Serve", "debug:Listen"] {
            model.update(&mut cx, |model, cx| model.select(config.into(), cx));
            cx.dispatch_action(RunSelected);
            cx.dispatch_action(DebugSelected);
            cx.dispatch_action(RerunLast);
            cx.run_until_parked();
        }
        assert!(trust_modal(&workspace, &mut cx).is_some());
        assert_eq!(fallbacks.counts(), (0, 0));
        model.read_with(&cx, |model, _| {
            assert!(!model.is_running());
            assert!(!model.debugging, "no debug session started");
            assert!(model.running_tasks.is_empty(), "no task started");
            assert_eq!(model.last_run, None, "nothing to rerun");
        });

        // The same clicks once trusted do start something: the counters above can move.
        trust(&project, &mut cx);
        model.update(&mut cx, |model, cx| model.select("task:Serve".into(), cx));
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        model.read_with(&cx, |model, _| {
            assert_eq!(model.last_run, Some(("task:Serve".to_string(), false)));
        });
    }

    #[gpui::test]
    async fn test_run_gate_keeps_an_open_modal_open(cx: &mut TestAppContext) {
        let (_, workspace, _, mut cx) = setup_trust("/gate-open", true, cx).await;
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        let first = trust_modal(&workspace, &mut cx).expect("modal");
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        let again = trust_modal(&workspace, &mut cx).expect("a second ▶ must not close it");
        assert_eq!(first.entity_id(), again.entity_id());
    }

    #[gpui::test]
    async fn test_worktree_trusted_while_shown_runs_on_next_click(cx: &mut TestAppContext) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-later", true, cx).await;
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        let modal = trust_modal(&workspace, &mut cx).expect("modal");
        assert_eq!(fallbacks.counts(), (0, 0));

        // "Trust and Continue" in the modal itself.
        modal.update(&mut cx, |modal, cx| modal.zenith_trust(cx));
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| super::is_restricted(&project, cx)));
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        assert!(trust_modal(&workspace, &mut cx).is_none());
        assert_eq!(fallbacks.counts(), (1, 0), "runs: no restart needed");
    }

    #[gpui::test]
    async fn test_run_refuses_when_trust_state_is_unreadable(cx: &mut TestAppContext) {
        let (project, _workspace, fallbacks, mut cx) =
            setup_trust("/gate-nostore", false, cx).await;
        let model = model(&project, &mut cx);
        cx.dispatch_action(RunSelected);
        cx.dispatch_action(DebugSelected);
        cx.dispatch_action(RerunLast);
        cx.run_until_parked();
        assert_eq!(fallbacks.counts(), (0, 0), "fails closed without a store");
        assert!(!model.read_with(&cx, |model, _| model.is_running()));
        assert!(cx.update(|_, cx| super::is_restricted(&project, cx)));
    }

    #[gpui::test]
    async fn test_run_gate_theme_and_size_matrix(cx: &mut TestAppContext) {
        let themes = theme::LoadThemes::All(Box::new(assets::Assets));
        let (project, workspace, fallbacks, mut cx) =
            setup_trust_themes("/gate-matrix", true, themes, cx).await;
        let widget = cx.update(|_, cx| cx.new(|_| Widget(project.clone())));
        workspace.update_in(&mut cx, |workspace, window, cx| {
            workspace.set_titlebar_item(widget.into(), window, cx)
        });
        for theme_name in ["One Light", "Zenith Dark"] {
            cx.update(|_, cx| {
                let theme = theme::ThemeRegistry::global(cx)
                    .get(theme_name)
                    .expect("theme bundled");
                theme::GlobalTheme::update_theme(cx, theme);
            });
            for (width, height) in [(640., 480.), (1280., 800.), (1920., 1080.)] {
                let viewport = gpui::size(px(width), px(height));
                cx.simulate_resize(viewport);
                cx.run_until_parked();
                for id in ["zenith-run", "zenith-debug"] {
                    let bounds = cx
                        .debug_bounds(id)
                        .unwrap_or_else(|| panic!("{theme_name} {width}: {id} shown"));
                    assert!(
                        bounds.right() <= viewport.width && bounds.bottom() <= viewport.height,
                        "{theme_name} {width}: {id} inside the viewport"
                    );
                }
                assert!(
                    trust_modal(&workspace, &mut cx).is_none(),
                    "{theme_name} {width}: no modal over the button before the click"
                );
                let run = cx.debug_bounds("zenith-run").unwrap();
                cx.simulate_click(run.center(), gpui::Modifiers::none());
                cx.run_until_parked();
                assert!(
                    trust_modal(&workspace, &mut cx).is_some(),
                    "{theme_name} {width}: clicking ▶ opens the trust modal"
                );
                assert_eq!(fallbacks.counts(), (0, 0));
                // The modal ignores Esc until a choice is made: stay restricted closes it.
                trust_modal(&workspace, &mut cx)
                    .expect("modal")
                    .update(&mut cx, |modal, cx| modal.zenith_stay(cx));
                cx.run_until_parked();
            }
        }
    }

    /// Hovers `id`, waits out the tooltip delay and returns what was shown for it.
    fn hover(id: &'static str, cx: &mut VisualTestContext) -> Vec<&'static str> {
        super::tests::SHOWN.with(|seen| seen.borrow_mut().clear());
        // Away first, so the next hover starts a fresh tooltip.
        cx.simulate_mouse_move(gpui::point(px(5.), px(400.)), None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        let at = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("{id} shown"))
            .center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        super::tests::SHOWN.with(|seen| {
            seen.borrow()
                .iter()
                .filter(|(shown, _)| *shown == id)
                .map(|(_, text)| *text)
                .collect()
        })
    }

    const RUN_OFF: &str = "Run is off in Restricted Mode. Trust the project to enable it.";
    const DEBUG_OFF: &str = "Debug is off in Restricted Mode. Trust the project to enable it.";
    const RERUN_OFF: &str = "Rerun is off in Restricted Mode. Trust the project to enable it.";

    /// The text recorded is the one `restricted_tip` / `action_tip` build the tooltip view
    /// from, when gpui shows it on hover (the helpers record and build from one variable).
    /// The drawn glyphs are not readable in the test platform.
    #[gpui::test]
    async fn test_hovering_the_buttons_shows_the_tooltip_for_the_trust_state(
        cx: &mut TestAppContext,
    ) {
        let (project, workspace, _, mut cx) = setup_trust("/gate-tooltips", true, cx).await;
        let widget = cx.update(|_, cx| cx.new(|_| Widget(project.clone())));
        workspace.update_in(&mut cx, |workspace, window, cx| {
            workspace.set_titlebar_item(widget.clone().into(), window, cx)
        });
        let model = model(&project, &mut cx);
        model.update(&mut cx, |model, cx| {
            model.started("task:Build".into(), false, Some(TaskId("build".into())), cx)
        });
        let render = |cx: &mut VisualTestContext| {
            widget.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        };
        render(&mut cx);
        assert_eq!(hover("zenith-run", &mut cx), [RUN_OFF], "restricted run");
        assert_eq!(
            hover("zenith-debug", &mut cx),
            [DEBUG_OFF],
            "restricted debug"
        );
        assert_eq!(
            hover("zenith-rerun", &mut cx),
            [RERUN_OFF],
            "restricted rerun"
        );
        assert_eq!(
            hover("zenith-stop", &mut cx),
            ["Stop"],
            "stop is never gated"
        );

        trust(&project, &mut cx);
        render(&mut cx);
        // "Run (running)": the model is running, so ▶ is in its running state.
        assert_eq!(
            hover("zenith-run", &mut cx),
            ["Run (running)"],
            "trusted run"
        );
        assert_eq!(hover("zenith-debug", &mut cx), ["Debug"], "trusted debug");
        assert_eq!(hover("zenith-rerun", &mut cx), ["Rerun"], "trusted rerun");
    }

    /// The label is the one `named` applies (it records and applies the same variable); the
    /// test platform builds no accessibility tree to read it back from.
    #[gpui::test]
    async fn test_restricted_buttons_are_announced_with_the_restricted_sentence(
        cx: &mut TestAppContext,
    ) {
        let (project, workspace, _, mut cx) = setup_trust("/gate-aria", true, cx).await;
        let widget = cx.update(|_, cx| cx.new(|_| Widget(project.clone())));
        workspace.update_in(&mut cx, |workspace, window, cx| {
            workspace.set_titlebar_item(widget.clone().into(), window, cx)
        });
        let model = model(&project, &mut cx);
        model.update(&mut cx, |model, cx| {
            model.started("task:Build".into(), false, Some(TaskId("build".into())), cx)
        });
        let labels = |cx: &mut VisualTestContext| {
            super::tests::ARIA.with(|seen| seen.borrow_mut().clear());
            widget.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            super::tests::ARIA.with(|seen| seen.borrow().clone())
        };
        let seen = labels(&mut cx);
        for expected in [
            ("zenith-run", RUN_OFF),
            ("zenith-debug", DEBUG_OFF),
            ("zenith-rerun", RERUN_OFF),
            ("zenith-stop", "Stop"),
        ] {
            assert!(
                seen.contains(&expected),
                "restricted: {expected:?} in {seen:?}"
            );
        }
        trust(&project, &mut cx);
        let seen = labels(&mut cx);
        for expected in [
            ("zenith-run", "Run (running)"),
            ("zenith-debug", "Debug"),
            ("zenith-rerun", "Rerun"),
        ] {
            assert!(
                seen.contains(&expected),
                "trusted: {expected:?} in {seen:?}"
            );
        }
    }

    /// A restricted click must stop at the first gate, before the refresh and the task
    /// contexts (which load the shell environment). The second gate alone would also stop
    /// it, only later.
    #[gpui::test]
    async fn test_a_restricted_click_stops_before_the_refresh(cx: &mut TestAppContext) {
        let (project, _workspace, _, mut cx) = setup_trust("/gate-first", true, cx).await;
        super::tests::PAST_FIRST_GATE.with(|past| past.set(0));
        cx.dispatch_action(RunSelected);
        cx.dispatch_action(DebugSelected);
        cx.dispatch_action(RerunLast);
        cx.run_until_parked();
        assert_eq!(
            super::tests::PAST_FIRST_GATE.with(Cell::get),
            0,
            "restricted"
        );

        trust(&project, &mut cx);
        cx.dispatch_action(RunSelected);
        cx.run_until_parked();
        assert_eq!(
            super::tests::PAST_FIRST_GATE.with(Cell::get),
            1,
            "trusted: the counter does move"
        );
    }

    #[gpui::test]
    async fn test_a_worktree_restricted_between_the_click_and_the_refresh_is_gated(
        cx: &mut TestAppContext,
    ) {
        let (project, workspace, fallbacks, mut cx) = setup_trust("/gate-race", true, cx).await;
        super::tests::PAST_FIRST_GATE.with(|past| past.set(0));
        trust(&project, &mut cx);
        // Trusted at the click; restricted before the queued launch task first runs, so only
        // the gate after the refresh can stop it.
        cx.update(|window, cx| window.dispatch_action(Box::new(RunSelected), cx));
        cx.update(|_, cx| {
            let store = TrustedWorktrees::try_get_global(cx).expect("store");
            let worktree_store = project.read(cx).worktree_store();
            let id = project.read(cx).worktrees(cx).next().unwrap().read(cx).id();
            store.update(cx, |store, cx| {
                store.restrict(
                    worktree_store.downgrade(),
                    [PathTrust::Worktree(id)].into_iter().collect(),
                    cx,
                )
            });
        });
        cx.run_until_parked();
        assert_eq!(
            super::tests::PAST_FIRST_GATE.with(Cell::get),
            1,
            "the click passed the first gate"
        );
        assert_eq!(fallbacks.counts(), (0, 0), "nothing starts");
        assert!(trust_modal(&workspace, &mut cx).is_some(), "trust modal");
    }

    #[test]
    fn test_restricted_tooltips_are_plain_text() {
        assert_eq!(
            restricted_tooltip("zenith-run", true),
            Some("Run is off in Restricted Mode. Trust the project to enable it.")
        );
        assert_eq!(
            restricted_tooltip("zenith-debug", true),
            Some("Debug is off in Restricted Mode. Trust the project to enable it.")
        );
        assert_eq!(restricted_tooltip("zenith-run", false), None);
        assert_eq!(restricted_tooltip("zenith-debug", false), None);
        assert_eq!(restricted_tooltip("zenith-rerun", true), Some(RERUN_OFF));
        assert_eq!(restricted_tooltip("zenith-rerun", false), None);
        assert_eq!(restricted_tooltip("zenith-stop", true), None);
    }

    struct Widget(Entity<Project>);

    impl Render for Widget {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            run_controls(&self.0, false, cx)
        }
    }

    #[gpui::test]
    async fn test_widget_shows_the_running_state(cx: &mut TestAppContext) {
        let (project, mut workspace_cx) = setup("/run-widget", cx).await;
        let model = model(&project, &mut workspace_cx);
        let window = cx.add_window({
            let project = project.clone();
            move |_, _| Widget(project)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("ICON-PlayFilled").is_some(), "idle ▶");
        assert!(cx.debug_bounds("ICON-Debug").is_some());
        assert!(cx.debug_bounds("zenith-stop").is_none());
        assert!(cx.debug_bounds("zenith-rerun").is_none());

        model.update(&mut cx, |model, cx| {
            model.started("task:Build".into(), false, Some(TaskId("build".into())), cx)
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("ICON-PlayOutlined").is_some(),
            "▶ changes while running"
        );
        assert!(cx.debug_bounds("ICON-PlayFilled").is_none());
        assert!(cx.debug_bounds("zenith-stop").is_some());
        assert!(cx.debug_bounds("zenith-rerun").is_some());
    }

    #[gpui::test]
    async fn test_stop_and_rerun_only_while_running(cx: &mut TestAppContext) {
        let (project, mut workspace_cx) = setup("/run-idle-only", cx).await;
        let model = model(&project, &mut workspace_cx);
        let window = cx.add_window({
            let project = project.clone();
            move |_, _| Widget(project)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-stop").is_none());
        assert!(cx.debug_bounds("zenith-rerun").is_none());

        let task_id = TaskId("build".into());
        model.update(&mut cx, |model, cx| {
            model.started("task:Build".into(), false, Some(task_id.clone()), cx)
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-stop").is_some());
        assert!(cx.debug_bounds("zenith-rerun").is_some());

        model.update(&mut cx, |model, cx| model.finished(&task_id, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-stop").is_none());
        assert!(cx.debug_bounds("zenith-rerun").is_none());
    }
}
