use editor::Editor;
use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Pixels, Render, Role, ScrollStrategy, SharedString, Styled, Subscription,
    UniformListScrollHandle, WeakEntity, Window, px, uniform_list,
};
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use text::Point;
use ui::prelude::*;
use util::ResultExt as _;
use workspace::dock::{DockPosition, Panel, PanelEvent};
use workspace::{OpenOptions, Workspace};
use zenith_ui::{
    Badge, EmptyState, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt as _,
    Pill, TextField, Tone, ToolFooter, ToolWindowHeader, ZButton, ZButtonVariant, ZTooltip,
    tokens as T, tool_chevron, tool_columns, tool_row,
};

use super::{CallbackTarget, HookKind, HookSummary, WordPressIndex};

gpui::actions!(
    zenith_wordpress,
    [
        /// Toggles focus on the WordPress Hooks panel.
        ToggleWpHooksPanel,
        /// Shows every hook in the WordPress Hooks panel.
        FilterAllHooks,
        /// Shows only action hooks in the WordPress Hooks panel.
        FilterActionHooks,
        /// Shows only filter hooks in the WordPress Hooks panel.
        FilterFilterHooks
    ]
);

/// Most listener lines under a pattern, which may cover thousands: the list is built again on
/// each keystroke of the filter.
const MAX_PATTERN_LINES: usize = 200;

/// A line's identity across rebuilds: its hook name and, for a definition or listener line,
/// where it is.
type RowKey = (String, Option<ChildKey>);

struct ChildKey {
    /// `None` for a definition.
    callback: Option<String>,
    path: PathBuf,
    line: usize,
    /// Which one it is of the `count` lines with its callback and file.
    nth: usize,
    count: usize,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// One line of the list. A hook line holds an index into [`WpHooksPanel::hooks`]; the lines of an
/// expanded hook follow it, flat, so every row keeps the same height.
enum Row {
    Hook(usize),
    Definition {
        hook: usize,
        ordinal: usize,
        path: PathBuf,
        line: usize,
    },
    Listener {
        hook: usize,
        ordinal: usize,
        path: PathBuf,
        line: usize,
        priority: i32,
        accepted_args: usize,
        callback: String,
        closure: bool,
        /// Above zero this is no listener but the last line of a pattern with more of them than
        /// are shown: it says how many, and has no file.
        more: usize,
    },
}

impl Row {
    /// Of a line under a hook: its callback (`None` for a definition), file and line.
    fn place(&self) -> Option<(Option<&str>, &Path, usize)> {
        match self {
            Row::Hook(_) => None,
            Row::Definition { path, line, .. } => Some((None, path, *line)),
            Row::Listener {
                path,
                line,
                callback,
                ..
            } => Some((Some(callback), path, *line)),
        }
    }
}

/// The Re-index button was pressed: whoever owns the index reads the project again.
pub struct ReindexRequested;

pub struct WpHooksPanel {
    /// The panel itself: it holds the filter and the list, so the workspace sees either as the
    /// panel being focused.
    focus_handle: FocusHandle,
    /// The list's Tab stop, where the keyboard lands when the panel is focused.
    list_focus: FocusHandle,
    /// Sends focus on the panel itself to the list; made by the first `render`.
    forward_focus: Option<Subscription>,
    pub(crate) index: Arc<RwLock<WordPressIndex>>,
    search_query: String,
    filter_kind: Option<HookKind>,
    expanded_hooks: HashSet<String>,
    workspace: WeakEntity<Workspace>,
    /// Every hook of the index, sorted by name. Rebuilt when the index changes, not per frame.
    pub(crate) hooks: Vec<HookSummary>,
    /// What the list shows: the hooks passing the filter and the lines of the expanded ones.
    rows: Vec<Row>,
    /// The keyboard-selected line of `rows`.
    selected: Option<usize>,
    /// Hook lines in `rows`.
    shown_hooks: usize,
    /// Action hooks in `hooks`, whatever the filter.
    action_hooks: usize,
    /// Files in the index.
    file_count: usize,
    /// The filter field, made by the first `render`: `new` has no window.
    filter: Option<Entity<TextField>>,
    filter_changed: Option<Subscription>,
    scroll_handle: UniformListScrollHandle,
    /// How often `rows` was rebuilt, for tests of how often the indexer disturbs the panel.
    #[cfg(test)]
    pub(crate) rebuilds: usize,
}

impl WpHooksPanel {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        index: Arc<RwLock<WordPressIndex>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self {
            focus_handle: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            forward_focus: None,
            index,
            search_query: String::new(),
            filter_kind: None,
            expanded_hooks: HashSet::new(),
            workspace,
            hooks: Vec::new(),
            rows: Vec::new(),
            selected: None,
            shown_hooks: 0,
            action_hooks: 0,
            file_count: 0,
            filter: None,
            filter_changed: None,
            scroll_handle: UniformListScrollHandle::new(),
            #[cfg(test)]
            rebuilds: 0,
        };
        panel.reload_hooks();
        panel
    }

    /// The index changed (the indexer finished a round): take its hooks again.
    pub(crate) fn index_changed(&mut self, cx: &mut Context<Self>) {
        self.reload_hooks();
        cx.notify();
    }

    /// The indexer read the hooks off the main thread: take them.
    pub(crate) fn set_hooks(&mut self, hooks: Vec<HookSummary>, cx: &mut Context<Self>) {
        let selected = self.selected_key();
        self.hooks = hooks;
        self.build_rows(selected);
        cx.notify();
    }

    fn reload_hooks(&mut self) {
        let selected = self.selected_key();
        self.hooks = read_index(&self.index).hook_summaries();
        self.build_rows(selected);
    }

    fn rebuild_rows(&mut self) {
        let selected = self.selected_key();
        self.build_rows(selected);
    }

    /// Who the selected line is, so the selection can follow it when `rows` changes: the hook's
    /// name, and for one of its lines which that is.
    fn selected_key(&self) -> Option<RowKey> {
        let selected = self.selected?;
        let row = self.rows.get(selected)?;
        let hook = match row {
            Row::Hook(hook) | Row::Definition { hook, .. } | Row::Listener { hook, .. } => *hook,
        };
        let name = self.hooks.get(hook)?.name.clone();
        let child = row.place().and_then(|(callback, path, line)| {
            let equal = self.equal_lines(self.hook_row(&name)?, callback, path);
            Some(ChildKey {
                callback: callback.map(str::to_string),
                path: path.to_path_buf(),
                line,
                nth: equal.iter().position(|ix| *ix == selected)?,
                count: equal.len(),
            })
        });
        Some((name, child))
    }

    fn hook_row(&self, name: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| matches!(row, Row::Hook(hook) if self.hooks[*hook].name == name))
    }

    /// The lines under the hook at `start`, with their rows.
    fn lines(&self, start: usize) -> impl Iterator<Item = (usize, (Option<&str>, &Path, usize))> {
        self.rows[start + 1..]
            .iter()
            .map_while(Row::place)
            .enumerate()
            .map(move |(ix, place)| (start + 1 + ix, place))
    }

    /// The rows under the hook at `start` that only their line number tells apart.
    fn equal_lines(&self, start: usize, callback: Option<&str>, path: &Path) -> Vec<usize> {
        self.lines(start)
            .filter(|(_, place)| (place.0, place.1) == (callback, path))
            .map(|(ix, _)| ix)
            .collect()
    }

    /// The line of `key`. An edit moves the lines of a file, so equal ones are told apart by their
    /// order, and by the nearest line number where one was added or removed.
    fn position(&self, key: &RowKey) -> Option<usize> {
        let (name, child) = key;
        let start = self.hook_row(name)?;
        let Some(child) = child else {
            return Some(start);
        };
        let callback = child.callback.as_deref();
        let equal = self.equal_lines(start, callback, &child.path);
        if equal.len() == child.count {
            return Some(equal[child.nth]);
        }
        self.lines(start)
            .filter(|(_, place)| place.0.is_none() == callback.is_none() && place.1 == child.path)
            .min_by_key(|(_, place)| (place.0 != callback, place.2.abs_diff(child.line)))
            .map_or(Some(start), |(ix, _)| Some(ix))
    }

    /// Rebuilds `rows`, then selects `selected` again: its own line, else its hook's line, else
    /// (it is gone) the old position kept within the list, else (there was none) the first row, so
    /// Enter works on arrival. Without files the list is not shown, so nothing is selected.
    fn build_rows(&mut self, selected: Option<RowKey>) {
        #[cfg(test)]
        {
            self.rebuilds += 1;
        }
        let index = self.index.clone();
        let index = read_index(&index);
        self.file_count = index.file_count();
        self.rows.clear();
        self.shown_hooks = 0;
        self.action_hooks = 0;
        for (ix, hook) in self.hooks.iter().enumerate() {
            if hook.kind == HookKind::Action {
                self.action_hooks += 1;
            }
            if self.filter_kind.is_some_and(|kind| hook.kind != kind)
                || !contains_ignoring_case(&hook.name, &self.search_query)
            {
                continue;
            }
            self.shown_hooks += 1;
            self.rows.push(Row::Hook(ix));
            if !self.expanded_hooks.contains(&hook.name) {
                continue;
            }
            // The index holds them in the order the files were read.
            let mut definitions = index.find_definitions(&hook.name);
            definitions.sort_by(|a, b| (&a.file_path, a.line).cmp(&(&b.file_path, b.line)));
            for (ordinal, def) in definitions.into_iter().enumerate() {
                self.rows.push(Row::Definition {
                    hook: ix,
                    ordinal,
                    path: def.file_path.clone(),
                    line: def.line,
                });
            }
            // The index holds them in the order the files were read.
            let mut listeners = index.find_listeners(&hook.name);
            let more = if hook.pattern {
                listeners.len().saturating_sub(MAX_PATTERN_LINES)
            } else {
                0
            };
            if more > 0 {
                // By name and place, not in the order the files were read: saving one of them
                // must not change which are shown.
                listeners.select_nth_unstable_by_key(MAX_PATTERN_LINES, |listener| {
                    (
                        &listener.hook_name,
                        &listener.file_path,
                        listener.line,
                        listener.column,
                    )
                });
                listeners.truncate(MAX_PATTERN_LINES);
            }
            listeners.sort_by(|a, b| {
                (&a.file_path, a.line, a.column).cmp(&(&b.file_path, b.line, b.column))
            });
            for (ordinal, listener) in listeners.into_iter().enumerate() {
                self.rows.push(Row::Listener {
                    hook: ix,
                    ordinal,
                    path: listener.file_path.clone(),
                    line: listener.line,
                    priority: listener.priority,
                    accepted_args: listener.accepted_args,
                    callback: callback_text(&listener.callback),
                    closure: listener.callback == CallbackTarget::Closure,
                    more: 0,
                });
            }
            if more > 0 {
                self.rows.push(Row::Listener {
                    hook: ix,
                    ordinal: 0,
                    path: PathBuf::new(),
                    line: 0,
                    priority: 0,
                    accepted_args: 0,
                    callback: String::new(),
                    closure: false,
                    more,
                });
            }
        }
        let previous = self.selected;
        self.selected = selected
            .and_then(|key| self.position(&key))
            .or_else(|| {
                let last = self.rows.len().checked_sub(1)?;
                Some(previous.map_or(0, |ix| ix.min(last)))
            })
            .filter(|_| self.file_count > 0);
        if let Some(ix) = self.selected.filter(|ix| Some(*ix) != previous) {
            self.scroll_handle
                .scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        // Without files the list is not shown.
        if self.file_count == 0 {
            return;
        }
        self.selected = Some(ix);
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

    /// Collapses a hook, or moves from one of its lines to the hook.
    fn select_parent(&mut self, _: &menu::SelectParent, _: &mut Window, cx: &mut Context<Self>) {
        match self.selected.and_then(|ix| self.rows.get(ix)) {
            Some(Row::Hook(hook)) => {
                let name = self.hooks[*hook].name.clone();
                if self.expanded_hooks.contains(&name) {
                    self.toggle_expand(&name, cx);
                }
            }
            Some(Row::Definition { hook, .. } | Row::Listener { hook, .. }) => {
                let hook = *hook;
                if let Some(ix) = self
                    .rows
                    .iter()
                    .position(|row| matches!(row, Row::Hook(owner) if *owner == hook))
                {
                    self.select(ix, cx);
                }
            }
            None => {}
        }
    }

    /// Expands a collapsed hook.
    fn select_child(&mut self, _: &menu::SelectChild, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Row::Hook(hook)) = self.selected.and_then(|ix| self.rows.get(ix)) {
            let name = self.hooks[*hook].name.clone();
            if !self.expanded_hooks.contains(&name) {
                self.toggle_expand(&name, cx);
            }
        }
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.selected {
            self.activate(ix, window, cx);
        }
    }

    /// Escape: in the filter it clears the text, then goes to the list; in the list it hands the
    /// keyboard back to the editor.
    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(filter) = self.filter.clone()
            && filter.focus_handle(cx).is_focused(window)
        {
            if filter.read(cx).text(cx).is_empty() {
                window.focus(&self.list_focus, cx);
            } else {
                filter.update(cx, |filter, cx| filter.set_text("", window, cx));
                self.set_search_query(String::new(), cx);
            }
            return;
        }
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| workspace.focus_center_pane(window, cx));
        }
    }

    /// Enter or click: a hook expands or collapses, a definition or listener opens its file at
    /// its line.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select(ix, cx);
        match self.rows.get(ix) {
            Some(Row::Hook(hook)) => {
                let name = self.hooks[*hook].name.clone();
                self.toggle_expand(&name, cx);
            }
            // The "more" line has no file.
            Some(Row::Listener { more: 1.., .. }) => {}
            Some(Row::Definition { path, line, .. } | Row::Listener { path, line, .. }) => {
                open_at_line(&self.workspace, path.clone(), *line, window, cx);
            }
            None => {}
        }
    }

    pub fn toggle_expand(&mut self, hook_name: &str, cx: &mut Context<Self>) {
        if self.expanded_hooks.contains(hook_name) {
            self.expanded_hooks.remove(hook_name);
        } else {
            self.expanded_hooks.insert(hook_name.to_string());
        }
        self.rebuild_rows();
        cx.notify();
    }

    pub fn set_filter_kind(&mut self, kind: Option<HookKind>, cx: &mut Context<Self>) {
        self.filter_kind = kind;
        self.rebuild_rows();
        cx.notify();
    }

    pub fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.search_query = query;
        self.rebuild_rows();
        cx.notify();
    }

    fn focus_filter(&mut self, _: &FocusFilter, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(filter) = &self.filter {
            let handle = filter.focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    fn filter_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextField> {
        if let Some(filter) = &self.filter {
            return filter.clone();
        }
        let filter = cx.new(|cx| {
            TextField::search(window, cx, "Filter hooks")
                .aria_label("Filter hooks")
                .key_hint(&FocusFilter)
                .tab_index(0)
        });
        let panel = cx.weak_entity();
        let query = self.search_query.clone();
        let subscription = filter.update(cx, |filter, cx| {
            // Before subscribing: the query is already applied.
            filter.set_text(&query, window, cx);
            filter.on_change(
                move |text, _, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            if panel.search_query != text {
                                panel.set_search_query(text.to_string(), cx);
                            }
                        })
                        .log_err();
                },
                window,
                cx,
            )
        });
        self.filter = Some(filter.clone());
        self.filter_changed = Some(subscription);
        filter
    }

    /// The footer: totals, or how many of them pass the filter.
    fn footer_text(&self) -> String {
        let hooks = plural(self.hooks.len(), "hook");
        let files = plural(self.file_count, "file");
        if self.search_query.is_empty() && self.filter_kind.is_none() {
            format!("{hooks} · {files}")
        } else {
            format!("{} of {hooks} · {files}", self.shown_hooks)
        }
    }

    /// One of the All / Actions / Filters chips; `count` is a total, not what the query leaves.
    fn chip(
        &self,
        id: &'static str,
        name: &str,
        count: usize,
        kind: Option<HookKind>,
        cx: &mut Context<Self>,
    ) -> Pill {
        let active = self.filter_kind == kind;
        let pill = Pill::new(id, format!("{name} {count}"))
            .selected(active)
            .on_click(cx.listener(move |this, _, _, cx| this.set_filter_kind(kind, cx)));
        if active {
            pill.icon(IconName::Check)
        } else {
            pill
        }
    }

    fn reindex_button(id: &'static str, cx: &mut Context<Self>) -> ZButton {
        ZButton::icon_only(id, IconName::RotateCw, "Re-index", ZButtonVariant::Ghost)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReindexRequested)))
    }

    /// The filter field, Re-index, the chips and the column titles.
    fn render_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let filter = self.filter_field(window, cx);
        let total = self.hooks.len();
        let actions = self.action_hooks;
        v_flex()
            .flex_none()
            .child(
                h_flex()
                    .debug_selector(|| "zenith-wp-filter-row".into())
                    .pt(px(8.))
                    .px(px(10.))
                    .pb(px(6.))
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "zenith-wp-filter".into())
                            .child(filter),
                    )
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(|| "zenith-wp-reindex".into())
                            .child(Self::reindex_button("wp-reindex", cx)),
                    ),
            )
            .child(
                h_flex()
                    .pt(px(2.))
                    .px(px(10.))
                    .pb(px(8.))
                    .gap(px(6.))
                    .child(self.chip("wp-filter-all", "All", total, None, cx))
                    .child(self.chip(
                        "wp-filter-actions",
                        "Actions",
                        actions,
                        Some(HookKind::Action),
                        cx,
                    ))
                    .child(self.chip(
                        "wp-filter-filters",
                        "Filters",
                        total - actions,
                        Some(HookKind::Filter),
                        cx,
                    )),
            )
            .child(
                div().debug_selector(|| "zenith-wp-columns".into()).child(
                    tool_columns(cx)
                        .child(div().flex_1().child("HOOK"))
                        .child("SOURCE")
                        .child(h_flex().w(px(30.)).justify_end().child("USES")),
                ),
            )
            .into_any_element()
    }

    /// The hooks, or what stands in for them.
    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.file_count == 0 {
            return div()
                .id("wp-hooks-empty")
                .role(Role::Status)
                .aria_label("No hooks indexed yet")
                .child(
                    EmptyState::new(IconName::ZenithHook, "No hooks indexed yet").action(
                        ZButton::secondary("wp-empty-reindex", "Re-index")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReindexRequested))),
                    ),
                )
                .into_any_element();
        }
        if self.rows.is_empty() {
            let message = SharedString::from(format!("No hooks match \"{}\"", self.search_query));
            return h_flex()
                .id("wp-hooks-no-match")
                .role(Role::Status)
                .aria_label(message.clone())
                .justify_center()
                .p(px(12.))
                .child(
                    Label::new(message)
                        .size(LabelSize::Custom(T::FS_SMALL))
                        .color(Color::Muted),
                )
                .into_any_element();
        }
        // Only the rows in view are built; a core tree has thousands of hooks.
        uniform_list(
            "wp-hook-rows",
            self.rows.len(),
            cx.processor(|this, range: Range<usize>, _, cx| {
                range
                    .map(|ix| {
                        div()
                            .w_full()
                            .h(T::H_ROW)
                            .px(px(6.))
                            .debug_selector(move || format!("zenith-wp-row-{ix}"))
                            .child(this.render_row(ix, cx))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll_handle)
        .flex_1()
        .py(px(4.))
        .into_any_element()
    }

    /// What a screen reader hears for a row: its marks and its state too.
    fn row_label(&self, ix: usize) -> String {
        match &self.rows[ix] {
            Row::Hook(hook) => {
                let hook = &self.hooks[*hook];
                format!(
                    "{}, {}, {}, {}, {}, {}",
                    hook.name,
                    match hook.kind {
                        HookKind::Action => "action",
                        HookKind::Filter => "filter",
                    },
                    if self.expanded_hooks.contains(&hook.name) {
                        "expanded"
                    } else {
                        "collapsed"
                    },
                    match (hook.uncounted, hook.listeners) {
                        (false, count) => plural(count, "listener"),
                        (true, 0) => "listeners not counted".to_string(),
                        (true, own) => format!("{own} or more listeners"),
                    },
                    plural(hook.definitions, "definition"),
                    hook.source.as_deref().map_or_else(
                        || "source unknown".to_string(),
                        |source| format!("source {source}")
                    ),
                )
            }
            Row::Definition {
                hook, path, line, ..
            } => {
                let hook = &self.hooks[*hook];
                let (name, call) = (&hook.name, definition_call(hook.kind));
                format!(
                    "Definition of {name}, {call}, at {}:{line}",
                    file_name(path)
                )
            }
            Row::Listener {
                hook,
                more: more @ 1..,
                ..
            } => format!(
                "{} of {}, not shown",
                plural(*more, "more listener"),
                self.hooks[*hook].name
            ),
            Row::Listener {
                hook,
                path,
                line,
                priority,
                accepted_args,
                callback,
                ..
            } => {
                let name = &self.hooks[*hook].name;
                let args = if *accepted_args == 1 {
                    String::new()
                } else {
                    format!(", {}", plural(*accepted_args, "argument"))
                };
                format!(
                    "Listener {callback} of {name}, priority {priority}{args}, at {}:{line}",
                    file_name(path)
                )
            }
        }
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected == Some(ix);
        let item = |id: SharedString| {
            tool_row(id, selected, cx)
                .pl(px(8.))
                .pr(px(10.))
                .role(Role::TreeItem)
                .when(selected, |row| row.aria_active_descendant())
                .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
        };
        let small = |text: String| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_PILL))
                .color(Color::Muted)
        };
        // In a narrow row the file name is truncated and `:line` stays whole.
        let place = |path: &Path, line: usize| {
            let part = |text: String| {
                Label::new(text)
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(Color::Muted)
                    .buffer_font(cx)
            };
            h_flex()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .debug_selector(move || format!("zenith-wp-file-{ix}"))
                        .child(part(file_name(path)).truncate()),
                )
                .child(
                    div()
                        .flex_none()
                        .debug_selector(move || format!("zenith-wp-line-{ix}"))
                        .child(part(format!(":{line}"))),
                )
        };
        let icon = |name: IconName, color: Color| {
            div()
                .flex_none()
                .child(Icon::new(name).size(IconSize::XSmall).color(color))
        };
        match &self.rows[ix] {
            Row::Hook(hook) => {
                let hook = &self.hooks[*hook];
                let expanded = self.expanded_hooks.contains(&hook.name);
                let (letter, kind, tone) = match hook.kind {
                    HookKind::Action => ("A", "Action", Tone::Ok),
                    HookKind::Filter => ("F", "Filter", Tone::Info),
                };
                let source = hook.source.as_deref();
                item(format!("hook-header-{}", hook.name).into())
                    // The badges and the state are said here: the marks themselves are silent.
                    .aria_label(self.row_label(ix))
                    .aria_expanded(expanded)
                    .child(div().flex_none().child(tool_chevron(expanded)))
                    .child(
                        div()
                            .id(("wp-hook-kind", ix))
                            .flex_none()
                            .tooltip(ZTooltip::text(kind))
                            .child(Badge::new(letter, tone)),
                    )
                    .child(
                        div().min_w_0().child(
                            Label::new(hook.name.clone())
                                .size(LabelSize::Custom(T::FS_BASE))
                                .buffer_font(cx)
                                .truncate(),
                        ),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .min_w_0()
                            .max_w(px(140.))
                            .child(small(source.unwrap_or("–").to_string()).truncate()),
                    )
                    .child(uses_pill(
                        match (hook.uncounted, hook.listeners) {
                            (false, count) => count.to_string(),
                            (true, 0) => "?".to_string(),
                            (true, own) => format!("{own}+"),
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            Row::Definition {
                hook,
                ordinal,
                path,
                line,
            } => {
                let hook = &self.hooks[*hook];
                let (name, line) = (&hook.name, *line);
                let call = definition_call(hook.kind);
                item(format!("def-{name}-{}-{line}-{ordinal}", path.display()).into())
                    .pl(px(44.))
                    .aria_label(self.row_label(ix))
                    .child(icon(IconName::ArrowUpRight, Color::Muted))
                    .child(
                        div().flex_none().child(
                            Label::new(call)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Muted),
                        ),
                    )
                    .child(div().flex_1())
                    .child(place(path, line))
                    .into_any_element()
            }
            Row::Listener {
                hook,
                more: more @ 1..,
                ..
            } => item(format!("more-{}", self.hooks[*hook].name).into())
                .pl(px(44.))
                .aria_label(self.row_label(ix))
                .child(small(format!("{more} more")))
                .into_any_element(),
            Row::Listener {
                hook,
                ordinal,
                path,
                line,
                priority,
                accepted_args,
                callback,
                closure,
                ..
            } => {
                let (name, line) = (&self.hooks[*hook].name, *line);
                // Board `--syn-meth`: the theme's own method colour.
                let method = cx
                    .theme()
                    .syntax()
                    .style_for_name("function.method")
                    .and_then(|style| style.color)
                    .map_or(Color::Default, Color::Custom);
                let args = (*accepted_args != 1).then(|| plural(*accepted_args, "arg"));
                item(format!("listener-{name}-{}-{line}-{ordinal}", path.display()).into())
                    .pl(px(44.))
                    .aria_label(self.row_label(ix))
                    .child(if *closure {
                        icon(IconName::Code, Color::Muted)
                    } else {
                        icon(IconName::BoltOutlined, Color::Accent)
                    })
                    .child(
                        // Half the row's content plus whatever the location leaves, so a long
                        // location cannot squeeze the callback out.
                        h_flex()
                            .flex_basis(gpui::relative(0.5))
                            .flex_grow(1.)
                            .flex_shrink_0()
                            .min_w_0()
                            .gap(px(6.))
                            .child(
                                div()
                                    .min_w_0()
                                    .debug_selector(move || format!("zenith-wp-callback-{ix}"))
                                    .child(
                                        Label::new(callback.clone())
                                            .size(LabelSize::Custom(T::FS_BASE))
                                            .color(method)
                                            .buffer_font(cx)
                                            .truncate(),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .child(Badge::new(priority_text(*priority), Tone::Neutral)),
                            )
                            .when_some(args, |group, args| {
                                // Gives its room up long before the callback does.
                                group.child(
                                    div()
                                        .flex_shrink(1000.)
                                        .min_w_0()
                                        .overflow_hidden()
                                        .child(small(args)),
                                )
                            }),
                    )
                    .child(place(path, line))
                    .into_any_element()
            }
        }
    }
}

/// Whether `haystack` holds `needle`, ASCII case aside. Allocates nothing: it runs for every hook
/// on each keystroke.
fn contains_ignoring_case(haystack: &str, needle: &str) -> bool {
    needle.is_empty()
        || haystack
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

fn plural(count: usize, noun: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{ending}")
}

/// The call that declares a hook of this kind.
fn definition_call(kind: HookKind) -> &'static str {
    match kind {
        HookKind::Action => "do_action",
        HookKind::Filter => "apply_filters",
    }
}

fn priority_text(priority: i32) -> String {
    format!("p{priority}")
}

/// Board `.pill`: how many listeners a hook has. `Count` is the error counter.
fn uses_pill(count: String, cx: &App) -> impl IntoElement {
    h_flex()
        .flex_none()
        .justify_center()
        .h(rems(18. / 16.))
        .min_w(rems(18. / 16.))
        .px(px(6.))
        .rounded(T::R_PILL)
        .bg(cx.theme().status().hint_background)
        .child(
            Label::new(count)
                .size(LabelSize::Custom(T::FS_PILL))
                .color(Color::Muted),
        )
}

/// How a listener's callback reads in the list.
fn callback_text(callback: &CallbackTarget) -> String {
    match callback {
        CallbackTarget::Function(function) => function.clone(),
        CallbackTarget::Method {
            class_name,
            method_name,
            is_static,
        } => {
            let separator = if *is_static { "::" } else { "->" };
            format!(
                "{}{separator}{method_name}",
                class_name.as_deref().unwrap_or("$this")
            )
        }
        CallbackTarget::Closure => "{closure}".to_string(),
        CallbackTarget::Unknown(raw) => raw.clone(),
    }
}

impl Focusable for WpHooksPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<PanelEvent> for WpHooksPanel {}
impl EventEmitter<ReindexRequested> for WpHooksPanel {}

impl Panel for WpHooksPanel {
    fn persistent_name() -> &'static str {
        "WpHooksPanel"
    }

    fn panel_key() -> &'static str {
        "wp_hooks_panel"
    }

    fn position(&self, _window: &Window, _cx: &App) -> DockPosition {
        DockPosition::Right
    }

    fn position_is_valid(&self, position: DockPosition) -> bool {
        matches!(
            position,
            DockPosition::Left | DockPosition::Right | DockPosition::Bottom
        )
    }

    fn set_position(
        &mut self,
        _position: DockPosition,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    fn default_size(&self, _window: &Window, _cx: &App) -> Pixels {
        px(460.)
    }

    /// Toggling the panel lands on the list, also before the first `render`.
    fn activation_focus_handle(&self, _cx: &App) -> FocusHandle {
        self.list_focus.clone()
    }

    fn icon(&self, _window: &Window, _cx: &App) -> Option<IconName> {
        Some(IconName::ZenithBookCopy)
    }

    fn icon_tooltip(&self, _window: &Window, _cx: &App) -> Option<&'static str> {
        Some("WordPress Hooks")
    }

    fn toggle_action(&self) -> Box<dyn Action> {
        Box::new(ToggleWpHooksPanel)
    }

    fn activation_priority(&self) -> u32 {
        ACTIVATION_PRIORITY
    }
}

impl Render for WpHooksPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.forward_focus.is_none() {
            let forward = cx.on_focus(&self.focus_handle, window, |this, window, cx| {
                window.focus(&this.list_focus, cx);
            });
            self.forward_focus = Some(forward);
        }
        let indexed = self.file_count > 0;
        let toolbar = indexed.then(|| self.render_toolbar(window, cx));
        if let Some(filter) = self.filter.clone() {
            // The filter keeps the keyboard while Up and Down move through the rows, and only a
            // node inside the focused one can stand in for it: the field says the selected row.
            let spoken = self
                .selected
                .filter(|_| filter.focus_handle(cx).is_focused(window))
                .map(|ix| self.row_label(ix).into());
            filter.update(cx, |field, cx| field.set_aria_description(spoken, cx));
        }
        v_flex()
            .id("wp-hooks-panel")
            .key_context("WpHooksPanel")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::select_parent))
            .on_action(cx.listener(Self::select_child))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::focus_filter))
            .on_action(cx.listener(|_, _: &FocusNextControl, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPreviousControl, window, cx| window.focus_prev(cx)))
            .on_action(
                cx.listener(|this, _: &FilterAllHooks, _, cx| this.set_filter_kind(None, cx)),
            )
            .on_action(cx.listener(|this, _: &FilterActionHooks, _, cx| {
                this.set_filter_kind(Some(HookKind::Action), cx)
            }))
            .on_action(cx.listener(|this, _: &FilterFilterHooks, _, cx| {
                this.set_filter_kind(Some(HookKind::Filter), cx)
            }))
            .size_full()
            .bg(cx.theme().colors().panel_background)
            .overflow_hidden()
            .child(
                div().debug_selector(|| "zenith-wp-header".into()).child(
                    ToolWindowHeader::new("wp-hooks-header", "WordPress")
                        .on_hide(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close))),
                ),
            )
            .children(toolbar)
            .child(
                v_flex()
                    .id("wp-hooks-list")
                    .role(Role::Tree)
                    .aria_label("Hooks")
                    .track_focus(&self.list_focus)
                    .focus_ring_inset(cx)
                    .flex_1()
                    .min_h_0()
                    .child(self.render_list(cx)),
            )
            .when(indexed, |panel| {
                panel.child(
                    div()
                        .debug_selector(|| "zenith-wp-footer".into())
                        .child(ToolFooter::new(self.footer_text()).hint(["↑↓", "⏎"], "jump")),
                )
            })
    }
}

/// Where a 1-based `line` of the index sits in the editor: column 0 of that line.
/// The column stored in the index is a byte offset into a scan that may be stale, so it is
/// not used.
pub(crate) fn line_to_point(line: usize) -> Point {
    Point::new(line.saturating_sub(1).try_into().unwrap_or(u32::MAX), 0)
}

/// Opens `path` and puts the cursor on `line` (1-based, as in the index).
fn open_at_line(
    workspace: &WeakEntity<Workspace>,
    path: PathBuf,
    line: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(workspace) = workspace.upgrade() else {
        return;
    };
    let open = workspace.update(cx, |workspace, cx| {
        workspace.open_abs_path(path, OpenOptions::default(), window, cx)
    });
    window
        .spawn(cx, async move |cx| {
            if let Some(editor) = open.await?.downcast::<Editor>() {
                cx.update(|window, cx| {
                    editor.update(cx, |editor, cx| {
                        editor.go_to_singleton_buffer_point(line_to_point(line), window, cx)
                    })
                })?;
            }
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
}

/// Dock panels need unique priorities (a debug build panics on a clash). Taken: 0 agent,
/// 1 project, 2 terminal, 3 git, 5 collab, 6 outline, 7 debugger, 8 todo, 9 problems,
/// 10 scratches, 11 WordPress hooks, 12 Laravel, 13 Next.js, 99 search, 200 workspace tests.
const ACTIVATION_PRIORITY: u32 = 11;

/// Reads the shared index; a lock poisoned by a panicked indexer still yields the last index
/// instead of panicking the render.
pub(crate) fn read_index<T>(index: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    index.read().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext, VisualTestContext};

    #[gpui::test]
    fn test_wp_hooks_panel_state(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));

        panel.update(cx, |this, cx| {
            assert_eq!(this.filter_kind, None);
            this.set_filter_kind(Some(HookKind::Action), cx);
            assert_eq!(this.filter_kind, Some(HookKind::Action));

            assert_eq!(this.search_query, "");
            this.set_search_query("admin_".to_string(), cx);
            assert_eq!(this.search_query, "admin_");

            assert!(!this.expanded_hooks.contains("init"));
            this.toggle_expand("init", cx);
            assert!(this.expanded_hooks.contains("init"));
            this.toggle_expand("init", cx);
            assert!(!this.expanded_hooks.contains("init"));
        });
    }

    #[gpui::test]
    fn test_rows_follow_the_index_filter_and_expansion(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        let core_hooks = panel.read_with(cx, |panel, _| panel.rows.len());
        assert!(core_hooks > 0, "core hooks are always listed");

        // A new hook shows up only once the panel is told the index changed.
        index.write().unwrap().index_source(
            PathBuf::from("p.php"),
            "<?php\napply_filters('zz_custom', 1);\nadd_filter('zz_custom', 'cb');\n",
        );
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), core_hooks));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), core_hooks + 1));

        panel.update(cx, |panel, cx| {
            panel.set_search_query("ZZ_".into(), cx);
            assert_eq!(panel.rows.len(), 1);
            // Expanding adds the hook's lines as rows of their own (one definition, one listener).
            panel.toggle_expand("zz_custom", cx);
            assert_eq!(panel.rows.len(), 3);
            assert_eq!(panel.shown_hooks, 1);
            panel.set_filter_kind(Some(HookKind::Action), cx);
            assert!(panel.rows.is_empty());
        });
    }

    fn selected_hook(panel: &WpHooksPanel) -> Option<&str> {
        match panel.rows.get(panel.selected?)? {
            Row::Hook(hook) | Row::Definition { hook, .. } | Row::Listener { hook, .. } => {
                Some(&panel.hooks[*hook].name)
            }
        }
    }

    #[gpui::test]
    fn test_selection_follows_its_hook_when_the_index_changes(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        index.write().unwrap().index_source(
            PathBuf::from("m.php"),
            "<?php\napply_filters('zz_m', 1);\nadd_filter('zz_m', 'cb');\n",
        );
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.update(cx, |panel, cx| {
            panel.set_search_query("zz_".into(), cx);
            panel.toggle_expand("zz_m", cx);
            // Rows: zz_m, its definition, its listener. Select the listener.
            panel.selected = Some(2);
        });

        // A hook sorting above the selected one arrives: the listener row moves down by one.
        index
            .write()
            .unwrap()
            .index_source(PathBuf::from("a.php"), "<?php\ndo_action('zz_a');\n");
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.rows.len(), 4);
            assert_eq!(panel.selected, Some(3));
            assert!(matches!(panel.rows[3], Row::Listener { .. }));
            assert_eq!(selected_hook(panel), Some("zz_m"));
        });

        // Collapsing the hook removes the selected line: the hook's own line takes the selection.
        panel.update(cx, |panel, cx| panel.toggle_expand("zz_m", cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.selected, Some(1));
            assert_eq!(selected_hook(panel), Some("zz_m"));
        });
    }

    #[gpui::test]
    fn test_selection_follows_its_hook_when_the_filter_changes(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        index.write().unwrap().index_source(
            PathBuf::from("m.php"),
            "<?php\ndo_action('zz_action');\napply_filters('zz_filter', 1);\n",
        );
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            panel.set_search_query("zz_".into(), cx);
            panel.selected = Some(1);
            assert_eq!(selected_hook(panel), Some("zz_filter"));

            panel.set_filter_kind(Some(HookKind::Filter), cx);
            assert_eq!((panel.rows.len(), panel.selected), (1, Some(0)));
            assert_eq!(selected_hook(panel), Some("zz_filter"));

            panel.set_filter_kind(None, cx);
            assert_eq!((panel.rows.len(), panel.selected), (2, Some(1)));
            assert_eq!(selected_hook(panel), Some("zz_filter"));

            // The selected hook is filtered out: the position is kept within the list.
            panel.set_filter_kind(Some(HookKind::Action), cx);
            assert_eq!((panel.rows.len(), panel.selected), (1, Some(0)));
        });
    }

    struct Fixture {
        workspace: Entity<Workspace>,
        panel: Entity<WpHooksPanel>,
    }

    /// A workspace over `/p/p.php` (hooks `zz_alpha` and `zz_beta`) with the panel added by hand
    /// and the keys a keymap file would give it.
    async fn fixture(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            let panel = Some("WpHooksPanel");
            cx.bind_keys([
                gpui::KeyBinding::new("down", menu::SelectNext, panel),
                gpui::KeyBinding::new("up", menu::SelectPrevious, panel),
                gpui::KeyBinding::new("right", menu::SelectChild, panel),
                gpui::KeyBinding::new("left", menu::SelectParent, panel),
                gpui::KeyBinding::new("enter", menu::Confirm, panel),
                gpui::KeyBinding::new("escape", menu::Cancel, panel),
            ]);
            app_state
        });
        let source = "<?php\napply_filters('zz_alpha', 1);\nadd_filter('zz_alpha', 'cb');\ndo_action('zz_beta');\n";
        app_state
            .fs
            .as_fake()
            .insert_tree("/p", serde_json::json!({ "p.php": source }))
            .await;
        let project = project::Project::test(app_state.fs.clone(), ["/p".as_ref()], cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        index
            .write()
            .unwrap()
            .index_source(PathBuf::from("/p/p.php"), source);
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            let weak = cx.entity().downgrade();
            let panel = cx.new(|cx| WpHooksPanel::new(weak, index, cx));
            workspace.add_panel(panel.clone(), window, cx);
            panel
        });
        panel.update(cx, |panel, cx| panel.set_search_query("zz_".into(), cx));
        (Fixture { workspace, panel }, cx)
    }

    fn selected(fixture: &Fixture, cx: &mut VisualTestContext) -> (Option<usize>, usize) {
        fixture
            .panel
            .read_with(cx, |panel, _| (panel.selected, panel.rows.len()))
    }

    #[gpui::test]
    async fn keyboard_selects_expands_collapses_and_opens(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        // The toggle action puts the keyboard on the panel itself.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();
        let focused = |cx: &mut VisualTestContext| {
            fixture
                .panel
                .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
        };
        assert!(focused(cx));

        // Rows: zz_alpha, zz_beta. The first is selected on arrival.
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
        // Expanding adds the definition and the listener under the selected hook.
        cx.simulate_keystrokes("right");
        assert_eq!(selected(&fixture, cx), (Some(0), 4));
        cx.simulate_keystrokes("down");
        assert_eq!(selected(&fixture, cx), (Some(1), 4));
        // Left on a line goes to its hook, left on the hook collapses it.
        cx.simulate_keystrokes("left");
        assert_eq!(selected(&fixture, cx), (Some(0), 4));
        cx.simulate_keystrokes("left");
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
        // Enter on a hook toggles it too.
        cx.simulate_keystrokes("enter");
        assert_eq!(selected(&fixture, cx), (Some(0), 4));
        // Selection never leaves the list.
        cx.simulate_keystrokes("down down down down up");
        assert_eq!(selected(&fixture, cx), (Some(2), 4));

        // Enter on the definition (line 2) opens the file with the cursor there.
        cx.simulate_keystrokes("up");
        assert_eq!(selected(&fixture, cx), (Some(1), 4));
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
        assert_eq!(head, Point::new(1, 0));

        // Escape hands the keyboard to the editor.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();
        assert!(focused(cx));
        cx.simulate_keystrokes("escape");
        assert!(!focused(cx));
        assert!(editor.update_in(cx, |editor, window, cx| {
            editor.focus_handle(cx).is_focused(window)
        }));
    }

    /// The shipped Zenith keymap gives the panel its toggle key and its left/right keys.
    #[gpui::test]
    fn test_zenith_keymap_binds_the_panel(cx: &mut App) {
        // The file itself, not the asset loader: a dev build reads assets from the checkout that
        // owns the test binary, which is not this one when the target dir is shared.
        let bindings = match settings::KeymapFile::load(
            include_str!("../../../assets/keymaps/zenith.json"),
            cx,
        ) {
            settings::KeymapFileLoadResult::Success { key_bindings }
            | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => key_bindings,
            settings::KeymapFileLoadResult::JsonParseFailure { error } => panic!("{error:#}"),
        };
        let bound = |action: &dyn Action, key: &str, context: &str| {
            bindings.iter().any(|binding| {
                binding.action().partial_eq(action)
                    && binding.keystrokes().len() == 1
                    && binding.keystrokes()[0].inner().key == key
                    && binding.predicate().map(|p| p.to_string()).as_deref() == Some(context)
            })
        };
        assert!(bound(&ToggleWpHooksPanel, "7", "Workspace"));
        assert!(bound(&menu::SelectChild, "right", "WpHooksPanel"));
        assert!(bound(&menu::SelectParent, "left", "WpHooksPanel"));
    }

    #[gpui::test]
    async fn filter_actions_follow_the_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();
        let filter = |cx: &mut VisualTestContext| fixture.panel.read_with(cx, |p, _| p.filter_kind);
        cx.dispatch_action(FilterActionHooks);
        assert_eq!(filter(cx), Some(HookKind::Action));
        cx.dispatch_action(FilterFilterHooks);
        assert_eq!(filter(cx), Some(HookKind::Filter));
        cx.dispatch_action(FilterAllHooks);
        assert_eq!(filter(cx), None);
    }

    #[test]
    fn test_index_lines_are_one_based_editor_rows_are_zero_based() {
        assert_eq!(line_to_point(1), Point::new(0, 0));
        assert_eq!(line_to_point(42), Point::new(41, 0));
        // A line of 0 never occurs in the index; it must not underflow.
        assert_eq!(line_to_point(0), Point::new(0, 0));
    }

    #[test]
    fn test_read_index_survives_a_poisoned_lock() {
        let index = Arc::new(RwLock::new(7));
        let writer = index.clone();
        std::thread::spawn(move || {
            let _guard = writer.write().unwrap();
            panic!("indexer died");
        })
        .join()
        .unwrap_err();
        assert!(index.is_poisoned());
        assert_eq!(*read_index(&index), 7);
    }

    #[test]
    fn test_activation_priority_is_not_taken_by_another_panel() {
        const TAKEN_BY_OTHERS: [u32; 11] = [0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 99];
        assert!(!TAKEN_BY_OTHERS.contains(&ACTIVATION_PRIORITY));
        assert_ne!(ACTIVATION_PRIORITY, 200);
        assert_eq!(ACTIVATION_PRIORITY, 11);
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
    async fn rows_are_24_px_and_the_header_36_px(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(height(cx, "zenith-wp-row-0"), px(24.));
        assert_eq!(height(cx, "zenith-wp-header"), px(36.));
        // The kit header's hide button closes the dock that holds the panel.
        let hide = cx.debug_bounds("tool-window-hide").expect("hide button");
        cx.simulate_click(hide.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!fixture.workspace.read_with(cx, |workspace, cx| {
            workspace
                .dock_at_position(DockPosition::Right)
                .read(cx)
                .is_open()
        }));
    }

    #[gpui::test]
    async fn a_long_file_name_leaves_the_callback_and_the_line_number(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        // Each file defines a hook and listens to it on one line: 120 and 18.
        let at_line = |line: usize, hook: &str| {
            format!(
                "<?php{}apply_filters('{hook}', 1); add_filter('{hook}', \
                 'Very_Long_Plugin_Class_Name::register_the_assets_and_routes');\n",
                "\n".repeat(line - 1)
            )
        };
        fixture.panel.update(cx, |panel, cx| {
            let mut index = panel.index.write().unwrap();
            index.index_source(
                PathBuf::from("/p/class-wc-rest-orders-controller.php"),
                &at_line(120, "yy_long"),
            );
            index.index_source(PathBuf::from("/p/Assets.php"), &at_line(18, "yy_short"));
            drop(index);
            panel.index_changed(cx);
            panel.set_search_query("yy_".into(), cx);
            panel.toggle_expand("yy_long", cx);
            panel.toggle_expand("yy_short", cx);
        });
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            // The narrow case: a width saved before the default grew.
            let size = workspace::dock::PanelSizeState {
                size: Some(px(340.)),
                flex: None,
            };
            assert!(workspace.set_panel_size_state::<WpHooksPanel>(size, window, cx));
            workspace.toggle_panel_focus::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();

        let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector).expect(selector)
        };
        // Rows: yy_long, its definition, its listener, then the same for yy_short.
        let row = bounds(cx, "zenith-wp-row-2");
        assert!(
            row.size.width > px(320.) && row.size.width <= px(340.),
            "not the narrow width: {:?}",
            row.size.width
        );
        let callback = bounds(cx, "zenith-wp-callback-2").size.width;
        assert!(
            callback >= row.size.width * 0.25,
            "callback squeezed to {callback:?} of {:?}",
            row.size.width
        );
        // The row's clip edge is 6 px inside its slot.
        for (row, line) in [
            ("zenith-wp-row-1", "zenith-wp-line-1"),
            ("zenith-wp-row-2", "zenith-wp-line-2"),
        ] {
            let (row, line) = (bounds(cx, row), bounds(cx, line));
            assert!(
                line.size.width > px(0.)
                    && line.left() >= row.left() + px(6.)
                    && line.right() <= row.right() - px(6.),
                "line number {line:?} leaves row {row:?}"
            );
        }
        // Natural widths, from the definition row, which has room to spare.
        let file = bounds(cx, "zenith-wp-file-4").size.width;
        let line = bounds(cx, "zenith-wp-line-4").size.width;
        assert!(file > px(0.) && line > px(0.));
        assert_eq!(bounds(cx, "zenith-wp-file-5").size.width, file);
        assert_eq!(bounds(cx, "zenith-wp-line-5").size.width, line);
    }

    /// Draws every view anew: a cached panel that is reused leaves its nodes out of the tree.
    fn a11y_tree(cx: &mut VisualTestContext) -> String {
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.update(|window, _| window.debug_a11y_tree_json())
            .expect("a tree")
    }

    /// The accessible name of the focused node.
    fn focused_label(cx: &mut VisualTestContext) -> String {
        a11y_tree(cx);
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

    /// What is spoken after the name of the focused node.
    fn focused_description(cx: &mut VisualTestContext) -> String {
        a11y_tree(cx);
        cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .find(|(id, _)| *id == update.focus)
                .and_then(|(_, node)| node.description())
                .unwrap_or_default()
                .to_string()
        })
    }

    /// The keys the app ships: the default keymap, then Zenith's.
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

    fn open_panel(fixture: &Fixture, cx: &mut VisualTestContext) {
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();
    }

    fn filter_is_focused(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
        fixture.panel.update_in(cx, |panel, window, cx| {
            let filter = panel.filter.as_ref().expect("a filter field");
            filter.focus_handle(cx).is_focused(window)
        })
    }

    fn list_is_focused(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
        fixture
            .panel
            .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
    }

    /// The platform's `secondary-f`.
    const FIND: &str = if cfg!(target_os = "macos") {
        "cmd-f"
    } else {
        "ctrl-f"
    };

    #[gpui::test]
    async fn the_footer_and_chips_count_the_hooks_and_files(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        let footer = |cx: &mut VisualTestContext| {
            fixture.panel.read_with(cx, |panel, _| panel.footer_text())
        };
        // 18 core hooks plus zz_alpha and zz_beta.
        assert_eq!(footer(cx), "2 of 20 hooks · 1 file");
        let tree = a11y_tree(cx);
        for label in [
            "2 of 20 hooks · 1 file",
            "All 20",
            "Actions 14",
            "Filters 6",
        ] {
            assert!(tree.contains(label), "{label}");
        }
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query(String::new(), cx));
        assert_eq!(footer(cx), "20 hooks · 1 file");
    }

    #[test]
    fn test_a_hook_names_its_source() {
        let mut index = WordPressIndex::new();
        index.add_root(Path::new("/p"));
        for (path, source) in [
            (
                "/p/wp-content/plugins/acme/a.php",
                "<?php\ndo_action('zz_acme');\n",
            ),
            ("/p/wp-includes/b.php", "<?php\ndo_action('zz_included');\n"),
            (
                "/p/p.php",
                "<?php\ndo_action('zz_own');\nadd_action('zz_heard', 'cb');\nadd_action('init', 'cb');\n",
            ),
        ] {
            index.index_source(PathBuf::from(path), source);
        }
        let summaries = index.hook_summaries();
        let source = |name: &str| {
            summaries
                .iter()
                .find(|hook| hook.name == name)
                .expect(name)
                .source
                .clone()
        };
        assert_eq!(source("zz_acme").as_deref(), Some("acme"));
        assert_eq!(source("zz_included").as_deref(), Some("core"));
        assert_eq!(source("zz_own").as_deref(), Some("p"));
        assert_eq!(source("init").as_deref(), Some("core"));
        assert_eq!(source("zz_heard"), None);
    }

    #[gpui::test]
    async fn rows_say_what_their_marks_show(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.toggle_expand("zz_alpha", cx));
        let tree = a11y_tree(cx);
        for label in [
            "zz_alpha, filter, expanded, 1 listener, 1 definition, source unknown",
            "Definition of zz_alpha, apply_filters, at p.php:2",
            "Listener cb of zz_alpha, priority 10, at p.php:3",
            "zz_beta, action, collapsed, 0 listeners, 1 definition, source unknown",
        ] {
            assert!(tree.contains(label), "{label}");
        }
        assert_eq!(priority_text(10), "p10");
        assert_eq!(callback_text(&CallbackTarget::Closure), "{closure}");
    }

    #[gpui::test]
    async fn the_selected_row_is_announced_while_the_list_has_focus(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert!(focused_label(cx).starts_with("zz_alpha, filter, collapsed"));
        cx.simulate_keystrokes("down");
        assert!(focused_label(cx).starts_with("zz_beta, action, collapsed"));
    }

    #[gpui::test]
    async fn tab_and_find_move_between_the_filter_and_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        open_panel(&fixture, cx);
        assert!(list_is_focused(&fixture, cx));

        cx.simulate_keystrokes(FIND);
        assert!(filter_is_focused(&fixture, cx));
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Re-index");

        cx.simulate_keystrokes("shift-tab");
        assert!(filter_is_focused(&fixture, cx));
        cx.simulate_keystrokes("down enter");
        assert_eq!(selected(&fixture, cx), (Some(1), 3));
        assert!(filter_is_focused(&fixture, cx));
    }

    #[gpui::test]
    async fn enter_in_the_filter_opens_the_first_match_and_rows_are_spoken(
        cx: &mut TestAppContext,
    ) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        open_panel(&fixture, cx);
        cx.simulate_keystrokes(FIND);
        assert!(focused_description(cx).starts_with("zz_alpha, filter, collapsed"));
        cx.simulate_keystrokes("enter");
        assert_eq!(selected(&fixture, cx), (Some(0), 4));
        cx.simulate_keystrokes("down");
        assert!(focused_description(cx).starts_with("Definition of zz_alpha"));
        assert!(filter_is_focused(&fixture, cx));
    }

    #[gpui::test]
    fn test_selection_stays_on_its_listener_when_files_are_read_again(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        let read = |file: &str, source: &str| {
            let source = format!("<?php\n{source}");
            index
                .write()
                .unwrap()
                .index_source(PathBuf::from(file), &source);
        };
        let a = "add_action('zz', 'cb_a');\nadd_action('zz', 'cb_a2');\n";
        read("a.php", a);
        read("b.php", "add_action('zz', 'cb_b');\n");
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        let selected = |panel: &WpHooksPanel| panel.row_label(panel.selected.unwrap());
        panel.update(cx, |panel, cx| {
            panel.set_search_query("zz".into(), cx);
            panel.toggle_expand("zz", cx);
            panel.select(2, cx);
            assert!(selected(panel).starts_with("Listener cb_a2 of"));
            // Read again as it was, then with its lines moved.
            for source in [a.to_string(), format!("\n{a}")] {
                read("a.php", &source);
                panel.index_changed(cx);
                assert_eq!(panel.selected, Some(2));
            }
            assert!(selected(panel).starts_with("Listener cb_a2 of"));
            // Its callback renamed: the nearest line of that file.
            read("a.php", &format!("\n{}", a.replace("cb_a2", "cb_new")));
            panel.index_changed(cx);
            assert!(selected(panel).starts_with("Listener cb_new of"));
            panel.select(3, cx);
            assert!(selected(panel).starts_with("Listener cb_b of"));
            read("a.php", "");
            panel.index_changed(cx);
            assert!(selected(panel).starts_with("Listener cb_b of"));
        });
    }

    #[gpui::test]
    fn test_selection_tells_equal_lines_apart(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        let read = |source: &str| {
            let source = format!("<?php\n{source}");
            let path = PathBuf::from("a.php");
            index.write().unwrap().index_source(path, &source);
        };
        let calls = "do_action('zz');\ndo_action('zz');\n";
        let closures = "add_action('zz', function () {});\nadd_action('zz', function () {});\n";
        for source in [calls, closures] {
            read(source);
            let panel =
                cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
            panel.update(cx, |panel, cx| {
                panel.set_search_query("zz".into(), cx);
                panel.toggle_expand("zz", cx);
                panel.select(2, cx);
                read(&format!("\n{source}"));
                panel.index_changed(cx);
                assert_eq!(panel.selected, Some(2));
            });
        }
    }

    #[gpui::test]
    fn test_nothing_is_selected_before_the_index_has_files(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update_in(cx, |panel, window, cx| {
            assert_eq!(panel.selected, None);
            // The hooks are not on screen, so no key reaches one.
            panel.select_next(&menu::SelectNext, window, cx);
            panel.confirm(&menu::Confirm, window, cx);
            assert_eq!(panel.selected, None);
            assert!(panel.expanded_hooks.is_empty());
        });
    }

    #[gpui::test]
    async fn the_toggle_leaves_the_filter_as_it_leaves_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        let opened = fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(
                PathBuf::from("/p/p.php"),
                OpenOptions::default(),
                window,
                cx,
            )
        });
        cx.run_until_parked();
        opened.await.expect("the file opens");
        let editor = fixture
            .workspace
            .read_with(cx, |workspace, cx| workspace.active_item_as::<Editor>(cx))
            .expect("the file is open");
        let editor_is_focused = |cx: &mut VisualTestContext| {
            editor.update_in(cx, |editor, window, cx| {
                editor.focus_handle(cx).is_focused(window)
            })
        };
        let dock_is_open = |cx: &mut VisualTestContext| {
            fixture.workspace.read_with(cx, |workspace, cx| {
                workspace
                    .dock_at_position(DockPosition::Right)
                    .read(cx)
                    .is_open()
            })
        };

        for closes in [false, true] {
            cx.update(|_, cx| {
                cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                    store.update_user_settings(cx, |content| {
                        content.workspace.close_panel_on_toggle = Some(closes);
                    });
                });
            });
            for from_filter in [false, true] {
                open_panel(&fixture, cx);
                assert!(list_is_focused(&fixture, cx));
                if from_filter {
                    cx.simulate_keystrokes(FIND);
                    assert!(filter_is_focused(&fixture, cx));
                }
                // The same call, and here it leaves the panel.
                open_panel(&fixture, cx);
                assert!(editor_is_focused(cx), "{closes} {from_filter}");
                assert_eq!(dock_is_open(cx), !closes, "{closes} {from_filter}");
            }
        }

        // Focus on the panel itself, as a click on a bare part of it gives, goes to the list.
        open_panel(&fixture, cx);
        fixture.panel.update_in(cx, |panel, window, cx| {
            window.focus(&panel.focus_handle, cx);
        });
        cx.run_until_parked();
        assert!(list_is_focused(&fixture, cx));
    }

    #[gpui::test]
    async fn escape_clears_the_filter_then_returns_to_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query(String::new(), cx));
        open_panel(&fixture, cx);
        let query = |cx: &mut VisualTestContext| {
            fixture
                .panel
                .read_with(cx, |panel, _| panel.search_query.clone())
        };

        cx.simulate_keystrokes(FIND);
        cx.simulate_input("zz");
        cx.run_until_parked();
        assert_eq!(query(cx), "zz");
        assert_eq!(selected(&fixture, cx).1, 2);

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(query(cx), "");
        assert_eq!(selected(&fixture, cx).1, 20);
        assert!(filter_is_focused(&fixture, cx));

        cx.simulate_keystrokes("escape");
        assert!(list_is_focused(&fixture, cx));
    }

    #[gpui::test]
    async fn the_toolbar_is_the_boards(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        open_panel(&fixture, cx);
        assert_eq!(height(cx, "zenith-wp-filter"), px(26.));
        assert_eq!(height(cx, "zenith-wp-filter-row"), px(40.));
        assert_eq!(height(cx, "zenith-wp-reindex"), px(24.));
        assert_eq!(height(cx, "zenith-wp-columns"), px(24.));
        assert_eq!(height(cx, "zenith-wp-footer"), px(30.));
        let width = fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.default_size(window, cx));
        assert_eq!(width, px(460.));
    }

    #[gpui::test]
    async fn an_empty_list_says_why(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("xyz".into(), cx));
        open_panel(&fixture, cx);
        assert!(a11y_tree(cx).contains(r#"No hooks match \"xyz\""#));

        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .remove_file(Path::new("/p/p.php"));
            panel.index_changed(cx);
        });
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        assert!(tree.contains("No hooks indexed yet"));
        assert!(!tree.contains("Filter hooks"));
    }

    #[gpui::test]
    async fn a_narrow_row_gives_up_the_argument_count_before_the_callback(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().index_source(
                PathBuf::from("/p/class-wc-rest-orders-controller.php"),
                "<?php\nadd_filter('zz','My_Class::method',10,2);\n",
            );
            panel.index_changed(cx);
            panel.set_search_query("zz".into(), cx);
            panel.toggle_expand("zz", cx);
        });
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            let size = workspace::dock::PanelSizeState {
                size: Some(px(240.)),
                flex: None,
            };
            assert!(workspace.set_panel_size_state::<WpHooksPanel>(size, window, cx));
            workspace.toggle_panel_focus::<WpHooksPanel>(window, cx);
        });
        cx.run_until_parked();

        // Rows: zz, then its one listener.
        let row = cx.debug_bounds("zenith-wp-row-1").expect("row").size.width;
        assert!(row > px(220.) && row <= px(240.), "not 240 px: {row:?}");
        let callback = cx.debug_bounds("zenith-wp-callback-1").expect("callback");
        assert!(
            callback.size.width >= px(32.),
            "callback squeezed to {:?} of {row:?}",
            callback.size.width
        );
    }

    #[gpui::test]
    async fn a_pattern_shows_so_many_lines_and_says_how_many_more(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        let listeners: String = (0..250)
            .map(|n| format!("add_action('zz_p_{n:03}', 'f');\n"))
            .collect();
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().index_source(
                PathBuf::from("/p/q.php"),
                &format!("<?php\ndo_action('zz_p_' . $t);\n{listeners}"),
            );
            panel.index_changed(cx);
            panel.set_search_query("zz_p_{".into(), cx);
            panel.toggle_expand("zz_p_{…}", cx);
            // The hook, its definition, 200 listeners and the rest in one line.
            assert_eq!(panel.rows.len(), 203);
            assert_eq!(
                panel.row_label(202),
                "50 more listeners of zz_p_{…}, not shown"
            );
        });
        // Enter and click go through `activate`: nothing opens, nothing changes.
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.activate(202, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(selected(&fixture, cx), (Some(202), 203));
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_none());
        });
        // It stays selected when the index is read again, and Left goes to its hook.
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.index_changed(cx);
            assert_eq!(panel.selected, Some(202));
            panel.select_parent(&menu::SelectParent, window, cx);
            assert_eq!(panel.selected, Some(0));
        });
    }

    #[gpui::test]
    fn a_pattern_that_was_not_counted_does_not_say_zero(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        for (file, from) in [("a.php", 0), ("b.php", 8_000), ("c.php", 16_000)] {
            let source: String = (from..(from + 8_000).min(20_000))
                .map(|n| format!("add_action('hook_{n:05}', 'f');\n"))
                .collect();
            index
                .write()
                .unwrap()
                .index_source(PathBuf::from(file), &format!("<?php\n{source}"));
        }
        let source: String = (0..101)
            .map(|n| format!("do_action(\"hook_{{$a}}_{n:03}\");\n"))
            .collect();
        index
            .write()
            .unwrap()
            .index_source(PathBuf::from("d.php"), &format!("<?php\n{source}"));
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));
        let label = |query: &str, cx: &mut App| {
            panel.update(cx, |panel, cx| {
                panel.set_search_query(query.into(), cx);
                panel.row_label(0)
            })
        };
        let counted = label("{$a}_000", cx);
        assert!(counted.contains(", 0 listeners,"), "{counted}");
        let left = label("{$a}_100", cx);
        assert!(left.contains(", listeners not counted,"), "{left}");
    }

    #[gpui::test]
    fn saving_a_file_keeps_the_shown_lines_and_the_selection(cx: &mut App) {
        let index = Arc::new(RwLock::new(WordPressIndex::new()));
        let read = |file: &str, source: &str| {
            index
                .write()
                .unwrap()
                .index_source(PathBuf::from(file), &format!("<?php\n{source}\n"));
        };
        read("d.php", "do_action('zz_p_' . $t);");
        for n in 0..250 {
            read(&format!("f{n:03}.php"), "add_action('zz_p_a', 'f');");
        }
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        let labels = |panel: &WpHooksPanel| -> Vec<String> {
            (0..panel.rows.len())
                .map(|ix| panel.row_label(ix))
                .collect()
        };
        panel.update(cx, |panel, cx| {
            panel.set_search_query("zz_p_{".into(), cx);
            panel.toggle_expand("zz_p_{…}", cx);
            panel.select(2, cx);
        });
        let before = panel.read_with(cx, |panel, _| labels(panel));
        assert_eq!(before.len(), 203);
        assert!(before[2].ends_with("f000.php:2"), "{}", before[2]);

        read("f000.php", "add_action('zz_p_a', 'f');");
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            let selected = panel.selected.map(|ix| panel.row_label(ix));
            assert_eq!(selected.as_ref(), before.get(2));
            assert_eq!(labels(panel), before);
        });
    }
}
