//! PhpStorm's Problems tool window (board 32): a small tree of files and their diagnostics,
//! scoped to the current file or the project, with severity switches, a filter and grouping.
//! Not a wrapper of the diagnostics multibuffer: that view is an editor, this is a list.

mod inspection_widget;

use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
};

use editor::Editor;
use file_icons::FileIcons;
use gpui::{
    Action, AnyElement, App, AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, IntoElement, ParentElement, Pixels, Render, Role, ScrollStrategy,
    SharedString, Styled, Subscription, Task, UniformListScrollHandle, WeakEntity, Window, actions,
    px, uniform_list,
};
use language::BufferSnapshot;
use project::{Project, ProjectItem as _, ProjectPath};
use std::path::Path;
use text::Point;
use ui::{ContextMenu, IconPosition, PopoverMenu, Tooltip, prelude::*};
use util::ResultExt as _;
use workspace::{
    Workspace,
    dock::{DockPosition, Panel, PanelEvent, RailsActive},
};
use zenith_ui::{
    Count, FocusRingExt as _, ToolSwitch,
    field::{Select, TextField},
    focus::{FocusNextControl, FocusPreviousControl},
    tokens as T,
    tool_list::{tool_chevron, tool_row},
};

actions!(
    zenith_problems,
    [
        /// Toggles focus on the Problems tool window.
        ToggleFocus,
        /// Shows the problems of the file in the active editor.
        ShowFileProblems,
        /// Shows the errors of every file in the project.
        ShowProjectErrors,
        /// Expands every file in the Problems tool window.
        ExpandAll,
        /// Collapses every file in the Problems tool window.
        CollapseAll,
    ]
);

/// The Project scope opens one buffer per file with errors; this bounds that memory.
const MAX_FILES: usize = 200;

pub fn init(cx: &mut App) {
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        workspace.register_action(|workspace, _: &ToggleFocus, window, cx| {
            workspace.toggle_panel_focus::<ProblemsPanel>(window, cx);
        });
        workspace.register_action(|workspace, _: &ShowFileProblems, window, cx| {
            show_tab(workspace, Tab::File, window, cx);
        });
        workspace.register_action(|workspace, _: &ShowProjectErrors, window, cx| {
            show_tab(workspace, Tab::Project, window, cx);
        });
        let Some(window) = window else {
            return;
        };
        for pane in workspace.panes().to_vec() {
            inspection_widget::attach(&pane, &workspace.project().clone(), window, cx);
        }
        cx.subscribe_in(&cx.entity(), window, |workspace, _, event, window, cx| {
            if let workspace::Event::PaneAdded(pane) = event {
                inspection_widget::attach(pane, &workspace.project().clone(), window, cx);
            }
        })
        .detach();
        let panel = cx.new(|cx| ProblemsPanel::new(workspace, window, cx));
        workspace.add_panel(panel, window, cx);
    })
    .detach();
}

fn show_tab(workspace: &mut Workspace, tab: Tab, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(panel) = workspace.focus_panel::<ProblemsPanel>(window, cx) {
        panel.update(cx, |panel, cx| panel.set_tab(tab, cx));
    }
}

/// The scope. Its index picks the scope's severity switches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    File,
    Project,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::File => "Current File",
            Tab::Project => "Project",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GroupBy {
    File,
    Severity,
    Analyzer,
    Rule,
}

impl GroupBy {
    fn label(self) -> &'static str {
        match self {
            GroupBy::File => "File",
            GroupBy::Severity => "Severity",
            GroupBy::Analyzer => "Analyzer",
            GroupBy::Rule => "Rule",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    fn word(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }

    /// The name of its switch and of its group.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Severity::Error => ("Errors", "Errors"),
            Severity::Warning => ("Warnings", "Warnings"),
            Severity::Info => ("Weak warnings", "Info"),
        }
    }

    // Shape and colour both differ, so status is never colour alone.
    fn mark(self) -> (IconName, Color) {
        match self {
            Severity::Error => (IconName::XCircle, Color::Error),
            Severity::Warning => (IconName::Warning, Color::Warning),
            Severity::Info => (IconName::Info, Color::Accent),
        }
    }
}

struct Problem {
    severity: Severity,
    message: SharedString,
    point: Point,
    /// One-based, in characters.
    column: usize,
    rule: Option<SharedString>,
    source: Option<SharedString>,
    /// A greyed-out hint (unused code); the inspection widget does not count it as a warning.
    unnecessary: bool,
    /// The message and the rule in lower case, for the filter.
    search: String,
}

impl Problem {
    /// One-based line, as shown after the message.
    #[cfg(test)]
    fn line_label(&self) -> String {
        format!(":{}", self.point.row + 1)
    }
}

/// "1 problem" / "10 problems", as a file or group row is read out.
fn problems_label(count: usize) -> String {
    match count {
        1 => "1 problem".to_string(),
        count => format!("{count} problems"),
    }
}

/// The analyzer's name as the boards write it.
fn analyzer_label(source: &str) -> SharedString {
    match source.to_lowercase().as_str() {
        "phpcs" => "PHPCS".into(),
        "phpstan" => "PHPStan".into(),
        "eslint" => "ESLint".into(),
        _ => source.to_string().into(),
    }
}

struct FileNode {
    path: ProjectPath,
    problems: Vec<Problem>,
    /// The path in lower case, for the filter.
    search: String,
}

impl FileNode {
    fn new(path: ProjectPath, problems: Vec<Problem>) -> Self {
        let search = path.path.as_unix_str().to_lowercase();
        Self {
            path,
            problems,
            search,
        }
    }

    fn name(&self) -> &str {
        self.path.path.file_name().unwrap_or_default()
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum GroupKey {
    File(ProjectPath),
    Named(SharedString),
}

/// A header row and the problems that pass the switches and the filter.
struct Group {
    key: GroupKey,
    title: SharedString,
    /// The file, when grouping by file.
    file: Option<usize>,
    /// (file, problem)
    items: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Group(usize),
    Problem(usize, usize),
}

/// What a row stands for, to find it again when the rows change.
enum RowId {
    Group(GroupKey),
    Problem {
        path: ProjectPath,
        message: SharedString,
        point: Point,
        /// Which one it is of the `count` rows with its file and message.
        nth: usize,
        count: usize,
    },
}

/// One-based character columns for points that come mostly in buffer order. Each is counted on
/// from the one before it on its line, so a long line is read once, not once per problem.
#[derive(Default)]
struct Columns {
    last: Point,
    /// The characters before `last` on its line.
    chars: usize,
    /// The bytes read so far.
    #[cfg(test)]
    read: usize,
}

impl Columns {
    fn column(&mut self, snapshot: &text::BufferSnapshot, point: Point) -> usize {
        if point.row != self.last.row || point.column < self.last.column {
            self.last = Point::new(point.row, 0);
            self.chars = 0;
        }
        let chunks = snapshot.text_for_range(self.last..point);
        #[cfg(test)]
        let chunks = chunks.inspect(|chunk| self.read += chunk.len());
        self.chars += chunks.map(|chunk| chunk.chars().count()).sum::<usize>();
        self.last = point;
        self.chars + 1
    }
}

/// The primary diagnostics of `snapshot`, in buffer order.
pub(crate) fn collect(snapshot: &BufferSnapshot) -> Vec<Problem> {
    let mut columns = Columns::default();
    snapshot
        .diagnostics_in_range::<_, Point>(0..snapshot.len(), false)
        .filter(|entry| entry.diagnostic.is_primary)
        .map(|entry| {
            let diagnostic = entry.diagnostic;
            let severity = match diagnostic.severity {
                lsp::DiagnosticSeverity::ERROR => Severity::Error,
                lsp::DiagnosticSeverity::WARNING => Severity::Warning,
                _ => Severity::Info,
            };
            let message: SharedString = diagnostic
                .message
                .as_str()
                .lines()
                .next()
                .unwrap_or_default()
                .to_string()
                .into();
            let rule: Option<SharedString> = diagnostic.code.as_ref().map(|code| match code {
                lsp::NumberOrString::Number(number) => number.to_string().into(),
                lsp::NumberOrString::String(string) => string.clone().into(),
            });
            let point = entry.range.start;
            let column = columns.column(snapshot, point);
            let search = format!("{message}\n{}", rule.as_deref().unwrap_or_default());
            Problem {
                severity,
                message,
                point,
                column,
                rule,
                source: diagnostic.source.clone().map(Into::into),
                unnecessary: diagnostic.is_unnecessary,
                search: search.to_lowercase(),
            }
        })
        .collect()
}

/// The files the Project scope opens, in path order: those with errors, and those with only
/// warnings when `warnings`. Past `max`, files with errors stay. The flag says some were left out.
fn project_paths(
    summaries: impl Iterator<Item = (ProjectPath, usize, usize)>,
    warnings: bool,
    max: usize,
) -> (Vec<ProjectPath>, bool) {
    let mut has_errors = BTreeMap::<ProjectPath, bool>::new();
    for (path, errors, warning_count) in summaries {
        if errors > 0 || (warnings && warning_count > 0) {
            *has_errors.entry(path).or_default() |= errors > 0;
        }
    }
    let truncated = has_errors.len() > max;
    let mut paths: Vec<(bool, ProjectPath)> = has_errors
        .into_iter()
        .map(|(path, errors)| (!errors, path))
        .collect();
    paths.sort();
    paths.truncate(max);
    let mut paths: Vec<ProjectPath> = paths.into_iter().map(|(_, path)| path).collect();
    paths.sort();
    (paths, truncated)
}

pub struct ProblemsPanel {
    project: Entity<Project>,
    workspace: WeakEntity<Workspace>,
    focus_handle: FocusHandle,
    /// The last Tab stop. The row keys act here and on the panel itself.
    list_focus: FocusHandle,
    scroll_handle: UniformListScrollHandle,
    tab: Tab,
    group_by: GroupBy,
    /// Which severities show, by scope and by severity.
    shown: [[bool; 3]; 2],
    filter_field: Entity<TextField>,
    /// The filter text in lower case.
    filter: String,
    /// The active editor's file; absent when it has no problems.
    file: Option<FileNode>,
    project_files: Vec<FileNode>,
    project_truncated: bool,
    /// Project-wide counts from the diagnostic summaries (no buffers opened).
    error_count: usize,
    warning_count: usize,
    /// The numbers on the switches; the project has none for weak warnings.
    counts: [Option<usize>; 3],
    active: bool,
    collapsed: HashSet<GroupKey>,
    groups: Vec<Group>,
    rows: Vec<Row>,
    selected: Option<usize>,
    /// The selected row as of the last change of the rows or the selection.
    selected_id: Option<RowId>,
    project_task: Task<()>,
    _filter_changed: Subscription,
}

impl ProblemsPanel {
    fn new(workspace: &Workspace, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project = workspace.project().clone();
        cx.subscribe(&project, |this, _, event, cx| {
            if matches!(event, project::Event::DiagnosticsUpdated { .. }) {
                this.diagnostics_changed(cx);
            }
        })
        .detach();
        if let Some(workspace_entity) = workspace.weak_handle().upgrade() {
            cx.subscribe(&workspace_entity, |this, _, event, cx| {
                if matches!(event, workspace::Event::ActiveItemChanged) {
                    this.refresh_file(cx);
                }
            })
            .detach();
        }
        let filter_field = cx.new(|cx| {
            TextField::filter(window, cx, "Filter problems")
                .aria_label("Filter problems")
                .tab_index(0)
        });
        let panel = cx.weak_entity();
        let filter_changed = filter_field.update(cx, |field, cx| {
            field.on_change(
                move |text, _, cx| {
                    panel
                        .update(cx, |this, cx| {
                            this.filter = text.to_lowercase();
                            this.rebuild_rows(cx);
                        })
                        .log_err();
                },
                window,
                cx,
            )
        });
        let summary = project.read(cx).diagnostic_summary(false, cx);
        Self {
            project,
            workspace: workspace.weak_handle(),
            focus_handle: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll_handle: UniformListScrollHandle::new(),
            tab: Tab::File,
            group_by: GroupBy::File,
            shown: [[true, true, true], [true, false, false]],
            filter_field,
            filter: String::new(),
            file: None,
            project_files: Vec::new(),
            project_truncated: false,
            error_count: summary.error_count,
            warning_count: summary.warning_count,
            counts: [Some(0); 3],
            active: false,
            collapsed: HashSet::new(),
            groups: Vec::new(),
            rows: Vec::new(),
            selected: None,
            selected_id: None,
            project_task: Task::ready(()),
            _filter_changed: filter_changed,
        }
    }

    fn files(&self) -> &[FileNode] {
        match self.tab {
            Tab::File => self.file.as_slice(),
            Tab::Project => &self.project_files,
        }
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.selected = None;
        self.rebuild_rows(cx);
    }

    fn set_group_by(&mut self, group_by: GroupBy, cx: &mut Context<Self>) {
        self.group_by = group_by;
        self.selected = None;
        self.rebuild_rows(cx);
    }

    fn shows(&self, severity: Severity) -> bool {
        self.shown[self.tab as usize][severity as usize]
    }

    fn set_shown(&mut self, severity: Severity, shown: bool, cx: &mut Context<Self>) {
        self.shown[self.tab as usize][severity as usize] = shown;
        // Files with warnings only are opened while the warning switch is on.
        if self.tab == Tab::Project && severity == Severity::Warning {
            self.refresh_project(cx);
        }
        self.rebuild_rows(cx);
    }

    fn diagnostics_changed(&mut self, cx: &mut Context<Self>) {
        let summary = self.project.read(cx).diagnostic_summary(false, cx);
        self.error_count = summary.error_count;
        self.warning_count = summary.warning_count;
        self.refresh_file(cx);
        if self.active {
            self.refresh_project(cx);
        }
    }

    fn active_buffer(&self, cx: &App) -> Option<Entity<language::Buffer>> {
        self.workspace
            .upgrade()?
            .read(cx)
            .active_item_as::<Editor>(cx)?
            .read(cx)
            .buffer()
            .read(cx)
            .as_singleton()
    }

    /// One buffer's diagnostics are cheap to read, so this runs inline and the tab follows
    /// the editor without a flicker.
    fn refresh_file(&mut self, cx: &mut Context<Self>) {
        self.file = self.active_buffer(cx).and_then(|buffer| {
            let path = buffer.read(cx).project_path(cx)?;
            let problems = collect(&buffer.read(cx).snapshot());
            (!problems.is_empty()).then(|| FileNode::new(path, problems))
        });
        self.rebuild_rows(cx);
    }

    fn refresh_project(&mut self, cx: &mut Context<Self>) {
        let summaries = self
            .project
            .read(cx)
            .diagnostic_summaries(false, cx)
            .map(|(path, _, summary)| (path, summary.error_count, summary.warning_count));
        let warnings = self.shown[Tab::Project as usize][Severity::Warning as usize];
        let (paths, truncated) = project_paths(summaries, warnings, MAX_FILES);
        let opens: Vec<_> = paths
            .into_iter()
            .map(|path| {
                let open = self
                    .project
                    .update(cx, |project, cx| project.open_buffer(path.clone(), cx));
                (path, open)
            })
            .collect();
        self.project_task = cx.spawn(async move |this, cx| {
            let mut files = Vec::new();
            for (path, open) in opens {
                let Some(buffer) = open.await.log_err() else {
                    continue;
                };
                let snapshot = buffer.read_with(cx, |buffer, _| buffer.snapshot());
                let problems = cx.background_spawn(async move { collect(&snapshot) }).await;
                if !problems.is_empty() {
                    files.push(FileNode::new(path, problems));
                }
            }
            this.update(cx, |this, cx| {
                this.project_files = files;
                this.project_truncated = truncated;
                this.rebuild_rows(cx);
            })
            .log_err();
        });
    }

    fn rebuild_rows(&mut self, cx: &mut Context<Self>) {
        // Ordered by (file or severity, title).
        let mut groups = BTreeMap::<(usize, SharedString), Group>::new();
        let mut counts = [0; 3];
        for (file_ix, file) in self.files().iter().enumerate() {
            let path_matches = file.search.contains(&self.filter);
            for (problem_ix, problem) in file.problems.iter().enumerate() {
                counts[problem.severity as usize] += 1;
                if !self.shows(problem.severity)
                    || !(path_matches || problem.search.contains(&self.filter))
                {
                    continue;
                }
                let (order, title): (usize, SharedString) = match self.group_by {
                    GroupBy::File => (file_ix, file.name().to_string().into()),
                    GroupBy::Severity => {
                        (problem.severity as usize, problem.severity.names().1.into())
                    }
                    GroupBy::Analyzer => (
                        0,
                        problem
                            .source
                            .as_deref()
                            .map_or("No analyzer".into(), analyzer_label),
                    ),
                    GroupBy::Rule => (0, problem.rule.clone().unwrap_or("No rule".into())),
                };
                let by_file = self.group_by == GroupBy::File;
                groups
                    .entry((order, title.clone()))
                    .or_insert_with(|| Group {
                        key: if by_file {
                            GroupKey::File(file.path.clone())
                        } else {
                            GroupKey::Named(title.clone())
                        },
                        title,
                        file: by_file.then_some(file_ix),
                        items: Vec::new(),
                    })
                    .items
                    .push((file_ix, problem_ix));
            }
        }
        self.counts = match self.tab {
            Tab::File => counts.map(Some),
            Tab::Project => [Some(self.error_count), Some(self.warning_count), None],
        };
        self.groups = groups.into_values().collect();
        let mut rows = Vec::new();
        for (group_ix, group) in self.groups.iter().enumerate() {
            rows.push(Row::Group(group_ix));
            if !self.collapsed.contains(&group.key) {
                rows.extend((0..group.items.len()).map(|ix| Row::Problem(group_ix, ix)));
            }
        }
        self.rows = rows;
        // The selection stays on its row. Where that row is gone, it stays at its place.
        self.selected = self.selected.and_then(|old| {
            let same = self.selected_id.as_ref().and_then(|id| self.find(id));
            same.or(self.rows.len().checked_sub(1).map(|last| old.min(last)))
        });
        self.selected_id = self.selected.map(|ix| self.row_id(ix));
        cx.notify();
    }

    fn row_id(&self, ix: usize) -> RowId {
        match self.rows[ix] {
            Row::Group(group_ix) => RowId::Group(self.groups[group_ix].key.clone()),
            Row::Problem(group_ix, problem_ix) => {
                let (file, problem) = self.problem(group_ix, problem_ix);
                let equal = self.equal_problems(&file.path, &problem.message);
                RowId::Problem {
                    path: file.path.clone(),
                    message: problem.message.clone(),
                    point: problem.point,
                    nth: equal.iter().position(|row| *row == ix).unwrap_or(0),
                    count: equal.len(),
                }
            }
        }
    }

    /// The rows that only their place in the file tells apart.
    fn equal_problems(&self, path: &ProjectPath, message: &SharedString) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|ix| match self.rows[*ix] {
                Row::Group(_) => false,
                Row::Problem(group_ix, ix) => {
                    let (file, problem) = self.problem(group_ix, ix);
                    problem.message == *message && file.path == *path
                }
            })
            .collect()
    }

    /// An edit moves the problems of a file, so equal ones are told apart by their order, and by
    /// their place where one came or went.
    fn find(&self, id: &RowId) -> Option<usize> {
        match id {
            RowId::Group(key) => self.rows.iter().position(
                |row| matches!(row, Row::Group(group_ix) if self.groups[*group_ix].key == *key),
            ),
            RowId::Problem {
                path,
                message,
                point,
                nth,
                count,
            } => {
                let equal = self.equal_problems(path, message);
                if equal.len() == *count {
                    return equal.get(*nth).copied();
                }
                equal.into_iter().find(|ix| match self.rows[*ix] {
                    Row::Group(_) => false,
                    Row::Problem(group_ix, ix) => self.problem(group_ix, ix).1.point == *point,
                })
            }
        }
    }

    fn problem(&self, group_ix: usize, ix: usize) -> (&FileNode, &Problem) {
        let (file_ix, problem_ix) = self.groups[group_ix].items[ix];
        let file = &self.files()[file_ix];
        (file, &file.problems[problem_ix])
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = Some(ix);
        self.selected_id = Some(self.row_id(ix));
        self.scroll_handle
            .scroll_to_item(ix, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn select_next(&mut self, _: &menu::SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        self.select(self.selected.map_or(0, |ix| (ix + 1).min(last)), cx);
    }

    fn select_previous(
        &mut self,
        _: &menu::SelectPrevious,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rows.is_empty() {
            return;
        }
        self.select(self.selected.map_or(0, |ix| ix.saturating_sub(1)), cx);
    }

    fn select_first(&mut self, _: &menu::SelectFirst, _: &mut Window, cx: &mut Context<Self>) {
        if !self.rows.is_empty() {
            self.select(0, cx);
        }
    }

    fn select_last(&mut self, _: &menu::SelectLast, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(last) = self.rows.len().checked_sub(1) {
            self.select(last, cx);
        }
    }

    /// Collapses a group, or moves from a problem to its group.
    fn select_parent(&mut self, _: &menu::SelectParent, _: &mut Window, cx: &mut Context<Self>) {
        match self.selected.and_then(|ix| self.rows.get(ix).copied()) {
            Some(Row::Group(group_ix)) => self.set_collapsed(group_ix, true, cx),
            Some(Row::Problem(group_ix, _)) => {
                if let Some(ix) = self
                    .rows
                    .iter()
                    .position(|row| *row == Row::Group(group_ix))
                {
                    self.select(ix, cx);
                }
            }
            None => {}
        }
    }

    fn select_child(&mut self, _: &menu::SelectChild, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Row::Group(group_ix)) = self.selected.and_then(|ix| self.rows.get(ix).copied())
        {
            self.set_collapsed(group_ix, false, cx);
        }
    }

    fn set_collapsed(&mut self, group_ix: usize, collapsed: bool, cx: &mut Context<Self>) {
        let Some(key) = self.groups.get(group_ix).map(|group| group.key.clone()) else {
            return;
        };
        if collapsed {
            self.collapsed.insert(key);
        } else {
            self.collapsed.remove(&key);
        }
        self.rebuild_rows(cx);
    }

    fn expand_all(&mut self, _: &ExpandAll, _: &mut Window, cx: &mut Context<Self>) {
        self.collapsed.clear();
        self.rebuild_rows(cx);
    }

    fn collapse_all(&mut self, _: &CollapseAll, _: &mut Window, cx: &mut Context<Self>) {
        self.collapsed = self.groups.iter().map(|group| group.key.clone()).collect();
        self.rebuild_rows(cx);
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.selected {
            self.activate(ix, window, cx);
        }
    }

    /// Escape: hand the keyboard back to the editor.
    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| workspace.focus_center_pane(window, cx));
        }
    }

    /// The handler of a key that moves or opens rows. It passes the key on while a toolbar
    /// control has focus, so Enter there presses the control.
    fn row_key<A: Action>(
        handler: fn(&mut Self, &A, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, action, window, cx| {
            if this.focus_handle.is_focused(window) || this.list_focus.is_focused(window) {
                handler(this, action, window, cx)
            } else {
                cx.propagate()
            }
        })
    }

    /// Enter or click: a group toggles, a problem opens its file at the problem.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select(ix, cx);
        match self.rows.get(ix).copied() {
            Some(Row::Group(group_ix)) => {
                let collapsed = self
                    .groups
                    .get(group_ix)
                    .is_some_and(|group| !self.collapsed.contains(&group.key));
                self.set_collapsed(group_ix, collapsed, cx);
            }
            Some(Row::Problem(group_ix, problem_ix)) => {
                let (file, problem) = self.problem(group_ix, problem_ix);
                self.open(file.path.clone(), problem.point, window, cx);
            }
            None => {}
        }
    }

    fn open(&self, path: ProjectPath, point: Point, window: &mut Window, cx: &mut App) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let open = workspace.update(cx, |workspace, cx| {
            workspace.open_path(path, None, true, window, cx)
        });
        window
            .spawn(cx, async move |cx| {
                let editor = open.await?.downcast::<Editor>();
                if let Some(editor) = editor {
                    cx.update(|window, cx| {
                        editor.update(cx, |editor, cx| {
                            editor.go_to_singleton_buffer_point(point, window, cx)
                        })
                    })?;
                }
                anyhow::Ok(())
            })
            .detach_and_log_err(cx);
    }

    /// Plain text of a row.
    #[cfg(test)]
    fn row_text(&self, row: Row) -> String {
        match row {
            Row::Group(group_ix) => {
                let group = &self.groups[group_ix];
                format!("{} ({})", group.title, group.items.len())
            }
            Row::Problem(group_ix, ix) => {
                let (file, problem) = self.problem(group_ix, ix);
                let mut text = format!(
                    "{}: {}{}",
                    problem.severity.word(),
                    problem.message,
                    problem.line_label()
                );
                if self.group_by != GroupBy::File {
                    text = format!("{text} {}", file.name());
                }
                text
            }
        }
    }

    /// What a screen reader says for a row.
    fn row_label(&self, row: Row) -> String {
        match row {
            Row::Group(group_ix) => {
                let group = &self.groups[group_ix];
                let dir = group
                    .file
                    .and_then(|file_ix| self.files()[file_ix].path.path.parent())
                    .map(|dir| dir.as_unix_str())
                    .filter(|dir| !dir.is_empty());
                let count = problems_label(group.items.len());
                match dir {
                    Some(dir) => format!("{}, {dir}, {count}", group.title),
                    None => format!("{}, {count}", group.title),
                }
            }
            Row::Problem(group_ix, ix) => {
                let (file, problem) = self.problem(group_ix, ix);
                let mut label = format!("{}: {}", problem.severity.word(), problem.message);
                if let Some(rule) = &problem.rule {
                    label = format!("{label}, rule {rule}");
                }
                label = format!("{label}, line {}", problem.point.row + 1);
                if self.group_by != GroupBy::File {
                    label = format!("{label}, {}", file.name());
                }
                label
            }
        }
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = self.rows[ix];
        let selected = self.selected == Some(ix);
        let item = tool_row(("zenith-problems-row", ix), selected, cx)
            .pr(px(4.))
            .role(Role::TreeItem)
            .aria_label(self.row_label(row))
            .when(selected, |row| row.aria_active_descendant())
            .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)));
        let muted = |text: String| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(Color::Muted)
        };
        match row {
            Row::Group(group_ix) => {
                let group = &self.groups[group_ix];
                let expanded = !self.collapsed.contains(&group.key);
                let file = group.file.map(|file_ix| &self.files()[file_ix]);
                let icon = file
                    .and_then(|file| FileIcons::get_icon(Path::new(file.name()), cx))
                    .map(|path| Icon::from_path(path).size(IconSize::Small));
                item.pl(px(4.))
                    .aria_expanded(expanded)
                    .child(tool_chevron(expanded))
                    .children(icon)
                    .child(
                        Label::new(group.title.clone())
                            .size(LabelSize::Custom(T::FS_BASE))
                            .weight(FontWeight::SEMIBOLD),
                    )
                    .children(file.map(|file| {
                        // The board writes the whole path, the name included.
                        div()
                            .min_w_0()
                            .child(muted(file.path.path.as_unix_str().to_string()).truncate())
                    }))
                    .child(Count::new(group.items.len()).neutral())
                    .into_any_element()
            }
            Row::Problem(group_ix, problem_ix) => {
                let (file, problem) = self.problem(group_ix, problem_ix);
                let (icon, color) = problem.severity.mark();
                item.pl(px(38.))
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(move || format!("zenith-problems-icon-{ix}"))
                            .child(
                                Icon::new(icon)
                                    .color(color)
                                    .size(IconSize::Custom(rems(15. / 16.))),
                            ),
                    )
                    .child(
                        h_flex()
                            .debug_selector(move || format!("zenith-problems-message-{ix}"))
                            .flex_1()
                            // Shares a narrow panel with the rule, which starts from 400 px.
                            .flex_basis(px(240.))
                            .min_w_0()
                            .gap(px(8.))
                            .child(
                                div().min_w_0().child(
                                    Label::new(problem.message.clone())
                                        .size(LabelSize::Custom(T::FS_BASE))
                                        .truncate(),
                                ),
                            )
                            .when(self.group_by != GroupBy::File, |this| {
                                this.child(muted(file.name().to_string()))
                            }),
                    )
                    // The board's place for the quick-fix mark.
                    .child(div().flex_none().w(px(13.)))
                    .children(problem.rule.as_ref().map(|rule| {
                        div()
                            .w(px(400.))
                            .min_w_0()
                            .debug_selector(move || format!("zenith-problems-rule-{ix}"))
                            .child(muted(rule.to_string()).buffer_font(cx).truncate())
                    }))
                    .children(problem.source.as_ref().map(|source| {
                        source_tag(source, cx)
                            .debug_selector(move || format!("zenith-problems-tag-{ix}"))
                    }))
                    .child(
                        h_flex()
                            .debug_selector(move || format!("zenith-problems-line-{ix}"))
                            .flex_none()
                            .min_w(px(48.))
                            .justify_end()
                            .child(
                                div()
                                    .debug_selector(move || {
                                        format!("zenith-problems-line-text-{ix}")
                                    })
                                    .child(
                                        muted(format!(
                                            "{}:{}",
                                            problem.point.row + 1,
                                            problem.column
                                        ))
                                        .buffer_font(cx),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_scope(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let panel = cx.weak_entity();
        let current = self.tab;
        PopoverMenu::new("zenith-problems-scope")
            .trigger(
                Select::new("zenith-problems-scope-select", "Scope", current.label())
                    .toolbar()
                    .prefix("Scope:")
                    .bold_value(),
            )
            .menu(move |window, cx| {
                let panel = panel.clone();
                Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                    menu = menu.header("Scope");
                    for tab in [Tab::File, Tab::Project] {
                        let panel = panel.clone();
                        menu = menu.toggleable_entry(
                            tab.label(),
                            tab == current,
                            IconPosition::Start,
                            None,
                            move |_, cx| {
                                panel.update(cx, |this, cx| this.set_tab(tab, cx)).log_err();
                            },
                        );
                    }
                    menu
                }))
            })
    }

    fn render_group_by(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let panel = cx.weak_entity();
        let current = self.group_by;
        PopoverMenu::new("zenith-problems-group")
            .trigger(
                Select::new("zenith-problems-group-select", "Group by", current.label())
                    .toolbar()
                    .prefix("Group by:"),
            )
            .menu(move |window, cx| {
                let panel = panel.clone();
                Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                    for group_by in [
                        GroupBy::File,
                        GroupBy::Severity,
                        GroupBy::Analyzer,
                        GroupBy::Rule,
                    ] {
                        let panel = panel.clone();
                        menu = menu.toggleable_entry(
                            group_by.label(),
                            group_by == current,
                            IconPosition::Start,
                            None,
                            move |_, cx| {
                                panel
                                    .update(cx, |this, cx| this.set_group_by(group_by, cx))
                                    .log_err();
                            },
                        );
                    }
                    menu
                }))
            })
    }

    fn switch_label(&self, severity: Severity) -> String {
        let name = severity.names().0;
        match self.counts[severity as usize] {
            Some(count) => format!("{name}: {count}"),
            None => name.to_string(),
        }
    }

    fn render_switch(&self, severity: Severity, cx: &mut Context<Self>) -> Div {
        let panel = cx.weak_entity();
        let (icon, color) = severity.mark();
        let switch = ToolSwitch::new(
            ("zenith-problems-switch", severity as usize),
            self.shows(severity),
        )
        .icon(icon, color)
        .aria_label(self.switch_label(severity))
        .on_toggle(move |shown, _, cx| {
            panel
                .update(cx, |this, cx| this.set_shown(severity, shown, cx))
                .log_err();
        });
        div()
            .flex_none()
            .debug_selector(move || format!("zenith-problems-switch-{}", severity.word()))
            .child(match self.counts[severity as usize] {
                Some(count) => switch.count(count),
                None => switch,
            })
    }

    /// JetBrains' tool window ⋮ menu: every entry is an action, so each is also bindable.
    fn header_menu(&self) -> impl IntoElement {
        let focus = self.focus_handle.clone();
        PopoverMenu::new("zenith-problems-menu")
            .trigger(
                IconButton::new("zenith-problems-menu-button", IconName::ZenithMoreVertical)
                    .icon_size(IconSize::Small)
                    .icon_color(Color::Warning)
                    .tooltip(Tooltip::text("More")),
            )
            .menu(move |window, cx| {
                let focus = focus.clone();
                Some(ContextMenu::build(window, cx, move |menu, _, _| {
                    menu.context(focus)
                        .action("File Problems", ShowFileProblems.boxed_clone())
                        .action("Project Errors", ShowProjectErrors.boxed_clone())
                        .separator()
                        .action("Hide", workspace::ToggleBottomDock.boxed_clone())
                }))
            })
    }

    /// Board 32's 34 px toolbar. With the rails on, the dock's tab row above it already carries
    /// the title, the menu and the hide button.
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let standalone = !cx.has_global::<RailsActive>();
        h_flex()
            .id("zenith-problems-toolbar")
            .role(Role::Toolbar)
            .aria_label("Problems toolbar")
            .debug_selector(|| "zenith-problems-header".into())
            .h(rems(34. / 16.))
            .flex_none()
            .px(px(10.))
            .gap(px(6.))
            .items_center()
            .border_t_1()
            .border_b_1()
            .border_color(T::separator_for(cx.theme()))
            .when(standalone, |this| {
                this.child(
                    Label::new("Problems")
                        .size(LabelSize::Custom(T::FS_HEAD))
                        .weight(FontWeight::SEMIBOLD),
                )
            })
            .child(
                div()
                    .debug_selector(|| "zenith-problems-scope".into())
                    .child(self.render_scope(cx)),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-problems-group".into())
                    .child(self.render_group_by(cx)),
            )
            .child(div().flex_1())
            .child(self.render_switch(Severity::Error, cx))
            .child(self.render_switch(Severity::Warning, cx))
            .child(self.render_switch(Severity::Info, cx))
            .child(
                div()
                    .w(px(200.))
                    .debug_selector(|| "zenith-problems-filter".into())
                    .child(self.filter_field.clone()),
            )
            .when(standalone, |this| {
                this.child(self.header_menu()).child(
                    div()
                        .debug_selector(|| "zenith-problems-hide".into())
                        .child(
                            IconButton::new("zenith-problems-hide", IconName::ZenithMinus)
                                .icon_size(IconSize::Small)
                                .icon_color(Color::Warning)
                                .tooltip(Tooltip::text("Hide"))
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(
                                        workspace::ToggleBottomDock.boxed_clone(),
                                        cx,
                                    )
                                }),
                        ),
                )
            })
    }
}

/// Board `.tag`: 62 by 18 px with a 14 % wash of its colour.
// ponytail: local until a second panel needs the same tag.
fn source_tag(source: &str, cx: &App) -> Div {
    let colors = cx.theme().colors();
    // PHPStan is amber, not the board's orange: orange marks agents.
    let color = match source.to_lowercase().as_str() {
        "phpcs" => colors.text_accent,
        "phpstan" => T::warn_soft(cx),
        "eslint" => cx.theme().status().success,
        _ => colors.text_muted,
    };
    let wash = color.opacity(0.14);
    let text = T::readable_on(color, T::composite(wash, colors.panel_background));
    h_flex()
        .flex_none()
        .justify_center()
        .w(px(62.))
        .h(rems(18. / 16.))
        .px(px(6.))
        .rounded(T::R_BADGE)
        .bg(wash)
        .child(
            div().min_w_0().child(
                Label::new(analyzer_label(source))
                    .size(LabelSize::Custom(T::FS_CAPS))
                    .weight(FontWeight::SEMIBOLD)
                    .color(Color::Custom(text))
                    .truncate(),
            ),
        )
}

impl Render for ProblemsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if !self.rows.is_empty() {
            Some(
                uniform_list(
                    "zenith-problems-rows",
                    self.rows.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        // Board: a file row is tinted across the whole panel.
                        let mut tint = T::bg_ring_for(cx.theme());
                        tint.a *= 0.45;
                        range
                            .map(|ix| {
                                let tinted = matches!(this.rows[ix], Row::Group(_))
                                    && this.selected != Some(ix);
                                div()
                                    .w_full()
                                    .h(T::H_ROW)
                                    .px(px(6.))
                                    .when(tinted, |row| row.bg(tint))
                                    .debug_selector(move || format!("zenith-problems-row-{ix}"))
                                    .child(this.render_row(ix, cx))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll_handle)
                .flex_1()
                .pt(px(2.))
                .into_any_element(),
            )
        } else {
            let message = match self.tab {
                // Problems exist, but the switches or the filter hide them all.
                _ if !self.files().is_empty() => "No problems match the filters.",
                Tab::File => "No problems in this file.",
                Tab::Project => "No errors in the project.",
            };
            Some(
                v_flex()
                    .id("zenith-problems-empty")
                    .role(Role::Status)
                    .aria_label(message)
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(Label::new(message).color(Color::Muted))
                    .into_any_element(),
            )
        };
        v_flex()
            // A node of its own, or focusing the panel reads out the whole window.
            .id("zenith-problems-panel")
            .role(Role::Group)
            .aria_label("Problems")
            .key_context("ProblemsPanel")
            .track_focus(&self.focus_handle)
            .on_action(Self::row_key(Self::select_next, cx))
            .on_action(Self::row_key(Self::select_previous, cx))
            .on_action(Self::row_key(Self::select_first, cx))
            .on_action(Self::row_key(Self::select_last, cx))
            .on_action(Self::row_key(Self::select_parent, cx))
            .on_action(Self::row_key(Self::select_child, cx))
            .on_action(Self::row_key(Self::confirm, cx))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::expand_all))
            .on_action(cx.listener(Self::collapse_all))
            // The panel is not modal: Tab and Shift-Tab leave it at its ends.
            .on_action(cx.listener(|_, _: &FocusNextControl, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPreviousControl, window, cx| window.focus_prev(cx)))
            .size_full()
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .id("zenith-problems-list")
                    .role(Role::Tree)
                    .aria_label("Problems")
                    .track_focus(&self.list_focus)
                    .focus_ring_inset(cx)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(body),
            )
            .when(self.tab == Tab::Project && self.project_truncated, |this| {
                let message = SharedString::from(format!("Showing the first {MAX_FILES} files."));
                this.child(
                    div()
                        .id("zenith-problems-truncated")
                        .role(Role::Status)
                        .aria_label(message.clone())
                        .px_2()
                        .child(
                            Label::new(message)
                                .color(Color::Muted)
                                .size(LabelSize::Small),
                        ),
                )
            })
    }
}

impl Focusable for ProblemsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<PanelEvent> for ProblemsPanel {}

impl Panel for ProblemsPanel {
    fn persistent_name() -> &'static str {
        "Problems Panel"
    }

    fn panel_key() -> &'static str {
        "ProblemsPanel"
    }

    fn position(&self, _: &Window, _: &App) -> DockPosition {
        DockPosition::Bottom
    }

    // ponytail: bottom only; a dock setting needs `settings_content`, a full rebuild.
    fn position_is_valid(&self, position: DockPosition) -> bool {
        position == DockPosition::Bottom
    }

    fn set_position(&mut self, _: DockPosition, _: &mut Window, _: &mut Context<Self>) {}

    fn default_size(&self, _: &Window, _: &App) -> Pixels {
        px(240.)
    }

    fn icon(&self, _: &Window, _: &App) -> Option<IconName> {
        Some(IconName::ZenithAlert)
    }

    fn icon_tooltip(&self, _: &Window, _: &App) -> Option<&'static str> {
        Some("Problems")
    }

    fn icon_label(&self, _: &Window, _: &App) -> Option<String> {
        (self.error_count > 0).then(|| self.error_count.to_string())
    }

    fn toggle_action(&self) -> Box<dyn Action> {
        Box::new(ToggleFocus)
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.active = active;
        if active {
            // The dock calls this inside a workspace update, which `refresh_file` reads.
            cx.defer_in(window, |this, _, cx| {
                this.refresh_file(cx);
                this.refresh_project(cx);
            });
        }
    }

    fn activation_priority(&self) -> u32 {
        9
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyBinding, TestAppContext, VisualTestContext};
    use language::DiagnosticSourceKind;
    use lsp::LanguageServerId;
    use serde_json::json;
    use workspace::{AppState, MultiWorkspace, OpenOptions};

    struct Fixture {
        project: Entity<Project>,
        workspace: Entity<Workspace>,
        panel: Entity<ProblemsPanel>,
    }

    fn diagnostic(
        line: u32,
        column: u32,
        severity: lsp::DiagnosticSeverity,
        message: &str,
    ) -> lsp::Diagnostic {
        lsp::Diagnostic {
            range: lsp::Range::new(
                lsp::Position::new(line, column),
                lsp::Position::new(line, column + 1),
            ),
            severity: Some(severity),
            message: message.into(),
            ..Default::default()
        }
    }

    fn publish(
        fixture: &Fixture,
        cx: &mut VisualTestContext,
        path: &str,
        diagnostics: Vec<lsp::Diagnostic>,
    ) {
        let lsp_store = fixture
            .project
            .read_with(cx, |project, _| project.lsp_store());
        lsp_store.update(cx, |lsp_store, cx| {
            lsp_store
                .update_diagnostics(
                    LanguageServerId(0),
                    lsp::PublishDiagnosticsParams {
                        uri: lsp::Uri::from_file_path(path).unwrap(),
                        diagnostics,
                        version: None,
                    },
                    None,
                    DiagnosticSourceKind::Pushed,
                    &[],
                    cx,
                )
                .unwrap();
        });
        cx.run_until_parked();
    }

    async fn fixture(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            cx.bind_keys([
                KeyBinding::new("down", menu::SelectNext, Some("ProblemsPanel")),
                KeyBinding::new("up", menu::SelectPrevious, Some("ProblemsPanel")),
                KeyBinding::new("enter", menu::Confirm, Some("ProblemsPanel")),
            ]);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/p",
                json!({
                    "a.rs": "fn a() {}\nlet x = 1;\nlet y = 2;\nlet z = 3;\n",
                    "b.rs": "fn b() {}\nlet w = 4;\n",
                }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), ["/p".as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace.read_with(cx, |workspace, cx| workspace.panel::<ProblemsPanel>(cx));
        let fixture = Fixture {
            project,
            workspace,
            panel: panel.expect("panel is registered"),
        };
        publish(
            &fixture,
            cx,
            "/p/a.rs",
            vec![
                diagnostic(1, 4, lsp::DiagnosticSeverity::ERROR, "bad x"),
                diagnostic(2, 0, lsp::DiagnosticSeverity::WARNING, "unused y"),
                diagnostic(3, 2, lsp::DiagnosticSeverity::HINT, "hint z"),
            ],
        );
        publish(
            &fixture,
            cx,
            "/p/b.rs",
            vec![diagnostic(0, 3, lsp::DiagnosticSeverity::ERROR, "bad b")],
        );
        (fixture, cx)
    }

    fn texts(fixture: &Fixture, cx: &mut VisualTestContext) -> Vec<String> {
        fixture.panel.read_with(cx, |panel, _| {
            panel.rows.iter().map(|row| panel.row_text(*row)).collect()
        })
    }

    async fn open_file(
        fixture: &Fixture,
        cx: &mut VisualTestContext,
        path: &str,
    ) -> Entity<Editor> {
        let editor = fixture
            .workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(path.into(), OpenOptions::default(), window, cx)
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        cx.run_until_parked();
        editor
    }

    fn open_panel(fixture: &Fixture, cx: &mut VisualTestContext) {
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<ProblemsPanel>(window, cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn project_errors_tree_drops_warnings(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(Tab::Project, cx));
        assert_eq!(
            texts(&fixture, cx),
            ["a.rs (1)", "error: bad x:2", "b.rs (1)", "error: bad b:1"]
        );
        // The rail foot draws the bottom dock's panel buttons, so this is its Problems button.
        fixture.workspace.read_with(cx, |workspace, cx| {
            let dock = workspace.dock_at_position(DockPosition::Bottom).read(cx);
            assert!(dock.panel::<ProblemsPanel>().is_some());
        });
        let label = fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.icon_label(window, cx));
        assert_eq!(label, Some("2".into()));
    }

    #[gpui::test]
    async fn file_tab_follows_active_editor(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert!(texts(&fixture, cx).is_empty());
        open_file(&fixture, cx, "/p/a.rs").await;
        assert_eq!(
            texts(&fixture, cx),
            [
                "a.rs (3)",
                "error: bad x:2",
                "warning: unused y:3",
                "info: hint z:4"
            ]
        );
        open_file(&fixture, cx, "/p/b.rs").await;
        assert_eq!(texts(&fixture, cx), ["b.rs (1)", "error: bad b:1"]);
    }

    #[gpui::test]
    async fn keyboard_selects_and_enter_lands_on_the_range(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(Tab::Project, cx));
        // Rows: a.rs, error in a.rs, b.rs, error in b.rs.
        cx.simulate_keystrokes("down down");
        let selected = |cx: &mut VisualTestContext| fixture.panel.read_with(cx, |p, _| p.selected);
        assert_eq!(selected(cx), Some(1));
        cx.simulate_keystrokes("down up up");
        assert_eq!(selected(cx), Some(0));
        cx.simulate_keystrokes("down");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let editor = fixture
            .workspace
            .read_with(cx, |workspace, cx| workspace.active_item_as::<Editor>(cx))
            .expect("the file is open");
        let head = editor.update(cx, |editor, cx| {
            let snapshot = editor.display_snapshot(cx);
            editor.selections.newest::<Point>(&snapshot).head()
        });
        assert_eq!(head, Point::new(1, 4));
    }

    #[gpui::test]
    async fn enter_on_a_file_row_collapses_it(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(Tab::Project, cx));
        cx.simulate_keystrokes("down enter");
        assert_eq!(
            texts(&fixture, cx),
            ["a.rs (1)", "b.rs (1)", "error: bad b:1"]
        );
    }

    fn bottom_dock_open(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
        fixture.workspace.read_with(cx, |workspace, cx| {
            workspace
                .dock_at_position(DockPosition::Bottom)
                .read(cx)
                .is_open()
        })
    }

    #[gpui::test]
    async fn header_hide_button_closes_the_dock(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert!(bottom_dock_open(&fixture, cx));
        let bounds = cx
            .debug_bounds("zenith-problems-hide")
            .expect("the header draws a hide button");
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!bottom_dock_open(&fixture, cx));
    }

    #[test]
    fn problems_label_pluralises() {
        assert_eq!(problems_label(1), "1 problem");
        assert_eq!(problems_label(10), "10 problems");
    }

    #[gpui::test]
    async fn expand_and_collapse_all(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(Tab::Project, cx));
        let full = ["a.rs (1)", "error: bad x:2", "b.rs (1)", "error: bad b:1"];
        assert_eq!(texts(&fixture, cx), full);
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.collapse_all(&CollapseAll, window, cx)
        });
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "b.rs (1)"]);
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.expand_all(&ExpandAll, window, cx)
        });
        assert_eq!(texts(&fixture, cx), full);
    }

    fn set_ui_font_16(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(16.0.into())
                });
            });
        });
        cx.run_until_parked();
    }

    fn height(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
        cx.debug_bounds(selector).expect(selector).size.height
    }

    #[gpui::test]
    async fn rows_are_24_px_and_the_toolbar_34_px(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        cx.update(|_, cx| cx.set_global(workspace::dock::RailsActive));
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(Tab::Project, cx));
        cx.run_until_parked();
        // A file row and a problem row.
        assert_eq!(height(cx, "zenith-problems-row-0"), px(24.));
        assert_eq!(height(cx, "zenith-problems-row-1"), px(24.));
        assert_eq!(height(cx, "zenith-problems-header"), px(34.));
        // The dock's tab row carries the title, the menu and the hide button.
        assert!(cx.debug_bounds("zenith-problems-hide").is_none());
    }

    #[gpui::test]
    async fn the_line_number_box_grows_with_a_large_ui_font(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        cx.update(|_, cx| {
            cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(32.0.into())
                });
            });
        });
        // A diagnostic is clipped to its file, so the file has to be this long.
        let fs = fixture
            .project
            .read_with(cx, |project, _| project.fs().clone());
        fs.as_fake()
            .insert_file("/p/c.rs", "\n".repeat(10_000).into_bytes())
            .await;
        cx.run_until_parked();
        publish(
            &fixture,
            cx,
            "/p/c.rs",
            vec![diagnostic(
                9_999,
                0,
                lsp::DiagnosticSeverity::ERROR,
                "far down",
            )],
        );
        // Only c.rs keeps a problem, so its row is on screen at this font size.
        publish(&fixture, cx, "/p/a.rs", vec![]);
        publish(&fixture, cx, "/p/b.rs", vec![]);
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(Tab::Project, cx));
        cx.run_until_parked();
        assert_eq!(texts(&fixture, cx), ["c.rs (1)", "error: far down:10000"]);
        let boxed = cx.debug_bounds("zenith-problems-line-1").expect("box");
        let text = cx
            .debug_bounds("zenith-problems-line-text-1")
            .expect("number");
        assert!(
            text.size.width > px(48.)
                && text.left() >= boxed.left()
                && text.right() <= boxed.right(),
            "number {text:?} leaves its box {boxed:?}"
        );
    }

    #[gpui::test]
    async fn the_toolbar_lines_show_on_the_light_theme(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        // The colour of the toolbar's top line under the theme `name`.
        let top_line = |cx: &mut gpui::VisualTestContext, file: &[u8], name: &str| {
            cx.update(|window, cx| {
                let registry = theme::ThemeRegistry::global(cx);
                theme_settings::load_user_theme(&registry, file).unwrap();
                theme::GlobalTheme::update_theme(cx, registry.get(name).unwrap());
                window.refresh();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let header = cx.debug_bounds("zenith-problems-header").expect("toolbar");
            // gpui paints a plain border as fills of the whole box, each masked to one edge.
            cx.update(|window, _| {
                let scale = window.scale_factor();
                window
                    .painted_quads()
                    .into_iter()
                    .find(|quad| {
                        let (bounds, mask) = (quad.bounds, quad.content_mask.bounds);
                        (bounds.origin.y.0 / scale - f32::from(header.origin.y)).abs() < 1.
                            && (bounds.size.width.0 / scale - f32::from(header.size.width)).abs()
                                < 1.
                            && (bounds.size.height.0 / scale - f32::from(header.size.height)).abs()
                                < 1.
                            && (mask.origin.y.0 / scale - f32::from(header.origin.y)).abs() < 1.
                            && mask.size.height.0 / scale <= 2.
                    })
                    .expect("the toolbar's top line is painted")
                    .background
                    .as_solid()
                    .expect("a solid line")
            })
        };
        let light = include_bytes!("../../../assets/themes/one/one.json");
        let line = top_line(cx, light, "One Light");
        cx.update(|_, cx| {
            assert_ne!(line, cx.theme().colors().panel_background);
            assert_eq!(line, cx.theme().colors().border_variant);
        });
        let dark = include_bytes!("../../../assets/themes/zenith/zenith.json");
        let line = top_line(cx, dark, "Zenith Dark");
        cx.update(|_, cx| {
            assert_ne!(line, cx.theme().colors().panel_background);
            assert_eq!(line, cx.theme().colors().border);
        });
    }

    fn load_keymaps(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            for json in [
                include_str!("../../../assets/keymaps/default-macos.json"),
                include_str!("../../../assets/keymaps/zenith.json"),
            ] {
                match settings::KeymapFile::load(json, cx) {
                    settings::KeymapFileLoadResult::Success { key_bindings }
                    | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                        cx.bind_keys(key_bindings)
                    }
                    settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                        panic!("{error:#}")
                    }
                }
            }
        });
    }

    /// A focused control is clicked on key up, which `simulate_keystrokes` does not send.
    fn press_enter(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").expect("keystroke"),
        });
        cx.run_until_parked();
    }

    /// A menu takes the focus two frames after it opens.
    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..2 {
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
    }

    fn set_shown(fixture: &Fixture, cx: &mut VisualTestContext, severity: Severity, on: bool) {
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_shown(severity, on, cx));
        cx.run_until_parked();
    }

    fn set_tab(fixture: &Fixture, cx: &mut VisualTestContext, tab: Tab) {
        fixture.panel.update(cx, |panel, cx| panel.set_tab(tab, cx));
        cx.run_until_parked();
    }

    fn set_group_by(fixture: &Fixture, cx: &mut VisualTestContext, group_by: GroupBy) {
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_group_by(group_by, cx));
        cx.run_until_parked();
    }

    fn set_filter(fixture: &Fixture, cx: &mut VisualTestContext, text: &str) {
        let field = fixture
            .panel
            .read_with(cx, |panel, _| panel.filter_field.clone());
        field.update_in(cx, |field, window, cx| field.set_text(text, window, cx));
        cx.run_until_parked();
    }

    fn switch_labels(fixture: &Fixture, cx: &mut VisualTestContext) -> [String; 3] {
        fixture.panel.read_with(cx, |panel, _| {
            [Severity::Error, Severity::Warning, Severity::Info]
                .map(|severity| panel.switch_label(severity))
        })
    }

    fn labels(fixture: &Fixture, cx: &mut VisualTestContext) -> Vec<String> {
        fixture.panel.read_with(cx, |panel, _| {
            panel.rows.iter().map(|row| panel.row_label(*row)).collect()
        })
    }

    /// a.rs again, each problem from another analyzer and rule.
    fn publish_rules(fixture: &Fixture, cx: &mut VisualTestContext) {
        let with = |mut diagnostic: lsp::Diagnostic, source: &str, rule: &str| {
            diagnostic.source = Some(source.into());
            diagnostic.code = Some(lsp::NumberOrString::String(rule.into()));
            diagnostic
        };
        publish(
            fixture,
            cx,
            "/p/a.rs",
            vec![
                with(
                    diagnostic(1, 4, lsp::DiagnosticSeverity::ERROR, "bad x"),
                    "phpcs",
                    "Squiz.Foo",
                ),
                with(
                    diagnostic(2, 0, lsp::DiagnosticSeverity::WARNING, "unused y"),
                    "phpstan",
                    "method.nonObject",
                ),
                diagnostic(3, 2, lsp::DiagnosticSeverity::HINT, "hint z"),
            ],
        );
    }

    #[gpui::test]
    async fn severity_switches_filter_each_scope(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        assert_eq!(
            switch_labels(&fixture, cx),
            ["Errors: 1", "Warnings: 1", "Weak warnings: 1"]
        );
        set_shown(&fixture, cx, Severity::Warning, false);
        let file = ["a.rs (2)", "error: bad x:2", "info: hint z:4"];
        assert_eq!(texts(&fixture, cx), file);
        // The project scope starts with errors only.
        set_tab(&fixture, cx, Tab::Project);
        assert_eq!(
            texts(&fixture, cx),
            ["a.rs (1)", "error: bad x:2", "b.rs (1)", "error: bad b:1"]
        );
        assert_eq!(
            switch_labels(&fixture, cx),
            ["Errors: 2", "Warnings: 1", "Weak warnings"]
        );
        set_shown(&fixture, cx, Severity::Warning, true);
        assert_eq!(
            texts(&fixture, cx),
            [
                "a.rs (2)",
                "error: bad x:2",
                "warning: unused y:3",
                "b.rs (1)",
                "error: bad b:1"
            ]
        );
        set_tab(&fixture, cx, Tab::File);
        assert_eq!(texts(&fixture, cx), file);
    }

    #[gpui::test]
    async fn the_warning_switch_loads_files_with_warnings_only(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        publish(
            &fixture,
            cx,
            "/p/b.rs",
            vec![diagnostic(0, 0, lsp::DiagnosticSeverity::WARNING, "old w")],
        );
        open_panel(&fixture, cx);
        set_tab(&fixture, cx, Tab::Project);
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "error: bad x:2"]);
        set_shown(&fixture, cx, Severity::Warning, true);
        assert_eq!(
            texts(&fixture, cx),
            [
                "a.rs (2)",
                "error: bad x:2",
                "warning: unused y:3",
                "b.rs (1)",
                "warning: old w:1"
            ]
        );
    }

    #[test]
    fn files_with_errors_stay_when_the_list_is_cut() {
        let path = |name: &str| ProjectPath {
            worktree_id: project::WorktreeId::from_usize(1),
            path: util::rel_path::rel_path(name).into(),
        };
        let summaries = || [(path("a"), 0, 1), (path("b"), 1, 0), (path("c"), 0, 0)].into_iter();
        assert_eq!(project_paths(summaries(), true, 1), (vec![path("b")], true));
        assert_eq!(
            project_paths(summaries(), true, 2),
            (vec![path("a"), path("b")], false)
        );
        assert_eq!(
            project_paths(summaries(), false, 2),
            (vec![path("b")], false)
        );
    }

    #[gpui::test]
    async fn the_filter_matches_message_rule_and_path(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        publish_rules(&fixture, cx);
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        set_filter(&fixture, cx, "hint");
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "info: hint z:4"]);
        set_filter(&fixture, cx, "SQUIZ");
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "error: bad x:2"]);
        set_filter(&fixture, cx, "nomatch");
        assert!(texts(&fixture, cx).is_empty());
        // The switches keep their numbers.
        assert_eq!(
            switch_labels(&fixture, cx),
            ["Errors: 1", "Warnings: 1", "Weak warnings: 1"]
        );
        set_tab(&fixture, cx, Tab::Project);
        set_filter(&fixture, cx, "b.rs");
        assert_eq!(texts(&fixture, cx), ["b.rs (1)", "error: bad b:1"]);
    }

    #[gpui::test]
    async fn group_by_severity_analyzer_and_rule(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        publish_rules(&fixture, cx);
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        set_group_by(&fixture, cx, GroupBy::Severity);
        assert_eq!(
            texts(&fixture, cx),
            [
                "Errors (1)",
                "error: bad x:2 a.rs",
                "Warnings (1)",
                "warning: unused y:3 a.rs",
                "Info (1)",
                "info: hint z:4 a.rs"
            ]
        );
        set_group_by(&fixture, cx, GroupBy::Analyzer);
        assert_eq!(
            texts(&fixture, cx),
            [
                "No analyzer (1)",
                "info: hint z:4 a.rs",
                "PHPCS (1)",
                "error: bad x:2 a.rs",
                "PHPStan (1)",
                "warning: unused y:3 a.rs"
            ]
        );
        set_group_by(&fixture, cx, GroupBy::Rule);
        assert_eq!(
            texts(&fixture, cx),
            [
                "No rule (1)",
                "info: hint z:4 a.rs",
                "Squiz.Foo (1)",
                "error: bad x:2 a.rs",
                "method.nonObject (1)",
                "warning: unused y:3 a.rs"
            ]
        );
        // A group folds like a file.
        open_panel(&fixture, cx);
        cx.simulate_keystrokes("down enter");
        assert_eq!(texts(&fixture, cx)[..2], ["No rule (1)", "Squiz.Foo (1)"]);
    }

    #[gpui::test]
    async fn problems_keep_rule_source_and_column(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        let fs = fixture
            .project
            .read_with(cx, |project, _| project.fs().clone());
        fs.as_fake()
            .insert_file("/p/c.rs", "é é x\ny\n".as_bytes().to_vec())
            .await;
        cx.run_until_parked();
        let mut first = diagnostic(0, 4, lsp::DiagnosticSeverity::ERROR, "one");
        first.source = Some("phpcs".into());
        first.code = Some(lsp::NumberOrString::String("Squiz.Foo".into()));
        publish(
            &fixture,
            cx,
            "/p/c.rs",
            vec![
                first,
                diagnostic(1, 0, lsp::DiagnosticSeverity::ERROR, "two"),
            ],
        );
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/c.rs").await;
        fixture.panel.read_with(cx, |panel, _| {
            let (_, one) = panel.problem(0, 0);
            assert_eq!(one.rule.as_deref(), Some("Squiz.Foo"));
            assert_eq!(one.source.as_deref(), Some("phpcs"));
            // Characters, not bytes: two of them before it take two bytes each.
            assert_eq!(one.column, 5);
            let (_, two) = panel.problem(0, 1);
            assert_eq!((two.rule.as_deref(), two.source.as_deref()), (None, None));
            assert_eq!(two.column, 1);
        });
    }

    /// Draws every view anew: a cached panel that is reused leaves its nodes out of the tree.
    fn draw_a11y(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    /// The accessible name of the node that is reported as focused.
    fn focused_label(cx: &mut VisualTestContext) -> String {
        draw_a11y(cx);
        cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .find(|(id, _)| *id == update.focus)
                .and_then(|(_, node)| node.label())
                .unwrap_or_default()
                .to_string()
        })
    }

    #[gpui::test]
    async fn the_focused_panel_and_the_selected_row_are_announced(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert!(texts(&fixture, cx).is_empty());
        assert_eq!(focused_label(cx), "Problems");
        open_file(&fixture, cx, "/p/a.rs").await;
        open_panel(&fixture, cx);
        cx.simulate_keystrokes("down");
        assert_eq!(focused_label(cx), "a.rs, 3 problems");
        cx.simulate_keystrokes("down");
        assert_eq!(focused_label(cx), "error: bad x, line 2");
    }

    fn status_labels(cx: &mut VisualTestContext) -> Vec<String> {
        draw_a11y(cx);
        cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == Role::Status)
                .filter_map(|(_, node)| node.label().map(ToString::to_string))
                .collect()
        })
    }

    #[gpui::test]
    async fn the_messages_are_exposed_as_status(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert_eq!(status_labels(cx), ["No problems in this file."]);
        open_file(&fixture, cx, "/p/a.rs").await;
        assert!(status_labels(cx).is_empty());
        set_filter(&fixture, cx, "zzz");
        assert_eq!(status_labels(cx), ["No problems match the filters."]);
        set_filter(&fixture, cx, "");
        set_tab(&fixture, cx, Tab::Project);
        fixture.panel.update(cx, |panel, cx| {
            panel.project_truncated = true;
            cx.notify();
        });
        assert_eq!(status_labels(cx), ["Showing the first 200 files."]);
        set_shown(&fixture, cx, Severity::Error, false);
        assert_eq!(
            status_labels(cx),
            [
                "No problems match the filters.",
                "Showing the first 200 files."
            ]
        );
    }

    #[gpui::test]
    async fn columns_on_one_line_are_counted_on_from_the_last(cx: &mut TestAppContext) {
        let buffer = cx.new(|cx| language::Buffer::local("é é 😀 x y\né z\n", cx));
        let snapshot = buffer.read_with(cx, |buffer, _| buffer.snapshot());
        let mut columns = Columns::default();
        // Byte columns. The third is behind the second, so its line is read again.
        let points = [(0, 3), (0, 11), (0, 6), (0, 13), (1, 3)];
        let found = points.map(|(row, column)| columns.column(&snapshot, Point::new(row, column)));
        assert_eq!(found, [3, 7, 5, 9, 3]);
        // 3 + 8, then 6 from the start again, + 7, + 3. From the start each time: 36.
        assert_eq!(columns.read, 27);
    }

    #[gpui::test]
    async fn problems_on_one_line_keep_their_columns(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        let fs = fixture
            .project
            .read_with(cx, |project, _| project.fs().clone());
        fs.as_fake()
            .insert_file("/p/c.rs", "é é 😀 x y\n".as_bytes().to_vec())
            .await;
        cx.run_until_parked();
        // UTF-16 columns, not published in order.
        let diagnostics = [(7, "x"), (2, "é"), (9, "y"), (4, "face")]
            .map(|(column, message)| diagnostic(0, column, lsp::DiagnosticSeverity::ERROR, message))
            .to_vec();
        publish(&fixture, cx, "/p/c.rs", diagnostics);
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/c.rs").await;
        let found = fixture.panel.read_with(cx, |panel, _| {
            panel.files()[0]
                .problems
                .iter()
                .map(|problem| (problem.message.to_string(), problem.column))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            found,
            [("é", 3), ("face", 5), ("x", 7), ("y", 9)]
                .map(|(message, column)| (message.to_string(), column))
        );
    }

    #[gpui::test]
    async fn rows_are_read_with_severity_rule_and_line(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        publish_rules(&fixture, cx);
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        assert_eq!(
            labels(&fixture, cx)[..2],
            ["a.rs, 3 problems", "error: bad x, rule Squiz.Foo, line 2"]
        );
        set_group_by(&fixture, cx, GroupBy::Severity);
        assert_eq!(
            labels(&fixture, cx)[..2],
            [
                "Errors, 1 problem",
                "error: bad x, rule Squiz.Foo, line 2, a.rs"
            ]
        );
    }

    #[gpui::test]
    async fn a_file_in_a_folder_is_read_with_the_folder(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        let fs = fixture
            .project
            .read_with(cx, |project, _| project.fs().clone());
        fs.create_dir("/p/src".as_ref()).await.unwrap();
        fs.as_fake()
            .insert_file("/p/src/d.rs", b"d\n".to_vec())
            .await;
        cx.run_until_parked();
        publish(
            &fixture,
            cx,
            "/p/src/d.rs",
            vec![diagnostic(0, 0, lsp::DiagnosticSeverity::ERROR, "bad d")],
        );
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/src/d.rs").await;
        assert_eq!(labels(&fixture, cx)[0], "d.rs, src, 1 problem");
    }

    #[test]
    fn marks_and_analyzer_names_are_the_boards() {
        assert_eq!(Severity::Error.mark(), (IconName::XCircle, Color::Error));
        assert_eq!(
            Severity::Warning.mark(),
            (IconName::Warning, Color::Warning)
        );
        assert_eq!(Severity::Info.mark(), (IconName::Info, Color::Accent));
        assert_eq!(analyzer_label("phpcs"), "PHPCS");
        assert_eq!(analyzer_label("phpstan"), "PHPStan");
        assert_eq!(analyzer_label("eslint"), "ESLint");
        assert_eq!(analyzer_label("rustc"), "rustc");
    }

    #[gpui::test]
    async fn the_toolbar_and_rows_are_laid_out_as_on_board_32(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        cx.update(|_, cx| cx.set_global(workspace::dock::RailsActive));
        publish_rules(&fixture, cx);
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        let mut bounds = |selector: &'static str| cx.debug_bounds(selector).expect(selector);
        let header = bounds("zenith-problems-header");
        let order = [
            "zenith-problems-scope",
            "zenith-problems-group",
            "zenith-problems-switch-error",
            "zenith-problems-switch-warning",
            "zenith-problems-switch-info",
            "zenith-problems-filter",
        ]
        .map(&mut bounds);
        assert_eq!(order[0].left() - header.left(), px(10.));
        assert_eq!(order[1].left() - order[0].right(), px(6.));
        assert!(
            order
                .windows(2)
                .all(|pair| pair[0].right() < pair[1].left())
        );
        assert_eq!(order[5].size.width, px(200.));
        assert_eq!(header.right() - order[5].right(), px(10.));
        let row = bounds("zenith-problems-row-1");
        assert_eq!(
            bounds("zenith-problems-icon-1").left() - row.left(),
            px(44.)
        );
        assert_eq!(bounds("zenith-problems-rule-1").size.width, px(400.));
        assert_eq!(
            bounds("zenith-problems-tag-1").size,
            gpui::size(px(62.), px(18.))
        );
        assert_eq!(
            row.right() - bounds("zenith-problems-line-1").right(),
            px(10.)
        );
        // No tag and no rule where the diagnostic has none.
        assert!(cx.debug_bounds("zenith-problems-tag-3").is_none());
        assert!(cx.debug_bounds("zenith-problems-rule-3").is_none());

        // The file row alone is tinted, across the whole panel.
        let file_row = cx.debug_bounds("zenith-problems-row-0").expect("file row");
        cx.update(|window, cx| {
            let mut tint = T::bg_ring_for(cx.theme());
            tint.a *= 0.45;
            let scale = window.scale_factor();
            let tinted: Vec<(f32, f32)> = window
                .painted_quads()
                .into_iter()
                .filter(|quad| quad.background.as_solid() == Some(tint))
                .map(|quad| {
                    (
                        quad.bounds.origin.y.0 / scale,
                        quad.bounds.size.width.0 / scale,
                    )
                })
                .collect();
            assert_eq!(
                tinted,
                [(f32::from(file_row.origin.y), f32::from(file_row.size.width))]
            );
        });
    }

    #[gpui::test]
    async fn the_message_keeps_room_in_a_narrow_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        publish_rules(&fixture, cx);
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        for width in [900., 600., 420.] {
            cx.simulate_resize(gpui::size(px(width), px(800.)));
            cx.run_until_parked();
            let mut bounds = |selector: &'static str| cx.debug_bounds(selector).expect(selector);
            let row = bounds("zenith-problems-row-1");
            let message = bounds("zenith-problems-message-1").size.width;
            let rule = bounds("zenith-problems-rule-1").size.width;
            // Both give way, and the line number stays inside the row.
            assert!(
                message >= px(60.),
                "message {message:?} in a {width} px window"
            );
            assert!(rule <= px(400.), "rule {rule:?} in a {width} px window");
            assert!(bounds("zenith-problems-line-1").right() <= row.right());
        }
    }

    #[gpui::test]
    async fn the_selection_stays_on_its_problem(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        open_panel(&fixture, cx);
        let selected = |cx: &mut VisualTestContext| {
            fixture.panel.read_with(cx, |panel, _| {
                panel.selected.map(|ix| panel.row_text(panel.rows[ix]))
            })
        };
        cx.simulate_keystrokes("down down down");
        assert_eq!(selected(cx).as_deref(), Some("warning: unused y:3"));
        // A row above it goes, and comes back.
        for shown in [false, true] {
            set_shown(&fixture, cx, Severity::Error, shown);
            assert_eq!(selected(cx).as_deref(), Some("warning: unused y:3"));
        }
        // Its own row goes: the selection stays in the list.
        set_shown(&fixture, cx, Severity::Warning, false);
        assert_eq!(selected(cx).as_deref(), Some("info: hint z:4"));

        // Rows that load in the background land above it.
        set_tab(&fixture, cx, Tab::Project);
        cx.simulate_keystrokes("down down down down");
        assert_eq!(selected(cx).as_deref(), Some("error: bad b:1"));
        set_shown(&fixture, cx, Severity::Warning, true);
        assert_eq!(selected(cx).as_deref(), Some("error: bad b:1"));
        cx.simulate_keystrokes("up");
        assert_eq!(selected(cx).as_deref(), Some("b.rs (1)"));
        set_shown(&fixture, cx, Severity::Warning, false);
        assert_eq!(selected(cx).as_deref(), Some("b.rs (1)"));
    }

    #[gpui::test]
    async fn the_selection_tells_equal_problems_apart(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        open_panel(&fixture, cx);
        let bad = |line| diagnostic(line, 0, lsp::DiagnosticSeverity::ERROR, "bad");
        publish(&fixture, cx, "/p/a.rs", vec![bad(1), bad(2)]);
        fixture.panel.update(cx, |panel, cx| panel.select(2, cx));
        let selected = |cx: &mut VisualTestContext| {
            fixture.panel.read_with(cx, |panel, _| {
                panel.selected.map(|ix| panel.row_text(panel.rows[ix]))
            })
        };
        assert_eq!(selected(cx).as_deref(), Some("error: bad:3"));
        // A line was added above both.
        publish(&fixture, cx, "/p/a.rs", vec![bad(2), bad(3)]);
        assert_eq!(selected(cx).as_deref(), Some("error: bad:4"));
        // The first is solved.
        publish(&fixture, cx, "/p/a.rs", vec![bad(3)]);
        assert_eq!(selected(cx).as_deref(), Some("error: bad:4"));
    }

    fn focused(fixture: &Fixture, cx: &mut VisualTestContext) -> &'static str {
        fixture.panel.update_in(cx, |panel, window, cx| {
            if panel.focus_handle.is_focused(window) {
                "panel"
            } else if panel.list_focus.is_focused(window) {
                "list"
            } else if panel.filter_field.focus_handle(cx).is_focused(window) {
                "filter"
            } else if panel.focus_handle.contains_focused(window, cx) {
                "toolbar"
            } else {
                "outside"
            }
        })
    }

    #[gpui::test]
    async fn tab_walks_the_toolbar_and_enter_presses_the_control(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        open_file(&fixture, cx, "/p/a.rs").await;
        open_panel(&fixture, cx);
        load_keymaps(cx);
        let selected = |cx: &mut VisualTestContext| fixture.panel.read_with(cx, |p, _| p.selected);
        cx.simulate_keystrokes("down down");
        assert_eq!((focused(&fixture, cx), selected(cx)), ("panel", Some(1)));
        let mut walk = Vec::new();
        for _ in 0..7 {
            cx.simulate_keystrokes("tab");
            walk.push(focused(&fixture, cx));
        }
        assert_eq!(
            walk,
            [
                "toolbar", "toolbar", "toolbar", "toolbar", "toolbar", "filter", "list"
            ]
        );
        assert_eq!(selected(cx), Some(1));
        // The list takes the row keys.
        cx.simulate_keystrokes("down");
        assert_eq!(selected(cx), Some(2));

        cx.simulate_keystrokes("shift-tab");
        cx.simulate_input("hint");
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "info: hint z:4"]);
        // Confirm from the filter opens and folds nothing. Sent as the action: the test window
        // types a newline for an Enter nobody handles.
        cx.dispatch_action(menu::Confirm);
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "info: hint z:4"]);
        assert_eq!(focused(&fixture, cx), "filter");
        set_filter(&fixture, cx, "");

        // Weak warnings, then Warnings, then Errors.
        cx.simulate_keystrokes("shift-tab");
        press_enter(cx);
        assert_eq!(
            texts(&fixture, cx),
            ["a.rs (2)", "error: bad x:2", "warning: unused y:3"]
        );
        cx.simulate_keystrokes("shift-tab");
        press_enter(cx);
        assert_eq!(texts(&fixture, cx), ["a.rs (1)", "error: bad x:2"]);
        cx.simulate_keystrokes("shift-tab");
        press_enter(cx);
        assert!(texts(&fixture, cx).is_empty());

        // Group by: its menu, the last entry is Rule.
        cx.simulate_keystrokes("shift-tab");
        press_enter(cx);
        settle(cx);
        cx.simulate_keystrokes("up enter");
        cx.run_until_parked();
        let state = |cx: &mut VisualTestContext| {
            fixture
                .panel
                .read_with(cx, |panel, _| (panel.tab, panel.group_by))
        };
        assert_eq!(state(cx), (Tab::File, GroupBy::Rule));
        // Scope: the last entry is Project.
        cx.simulate_keystrokes("shift-tab");
        press_enter(cx);
        settle(cx);
        cx.simulate_keystrokes("up enter");
        cx.run_until_parked();
        assert_eq!(state(cx), (Tab::Project, GroupBy::Rule));
    }

    #[gpui::test]
    async fn escape_hands_the_keyboard_to_the_editor(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        let editor = open_file(&fixture, cx, "/p/a.rs").await;
        load_keymaps(cx);
        let editor_focused = |cx: &mut VisualTestContext| {
            editor.update_in(cx, |editor, window, cx| {
                editor.focus_handle(cx).is_focused(window)
            })
        };
        // From the panel, a switch, the filter and the list.
        for (tabs, place) in [(0, "panel"), (3, "toolbar"), (6, "filter"), (7, "list")] {
            open_panel(&fixture, cx);
            for _ in 0..tabs {
                cx.simulate_keystrokes("tab");
            }
            assert_eq!(focused(&fixture, cx), place);
            cx.simulate_keystrokes("escape");
            assert!(editor_focused(cx), "escape from the {place}");
        }
        // With a menu open, Escape closes only the menu.
        open_panel(&fixture, cx);
        cx.simulate_keystrokes("tab");
        press_enter(cx);
        settle(cx);
        assert!(
            cx.debug_bounds("MENU_ITEM-Project").is_some(),
            "Enter opens it"
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("MENU_ITEM-Project").is_none());
        assert_eq!(focused(&fixture, cx), "toolbar");
    }
}
