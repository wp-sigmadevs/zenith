use editor::Editor;
use gpui::prelude::*;
use gpui::{
    Action, AnyElement, AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, ParentElement, Pixels, Render, Role, ScrollStrategy, SharedString, Styled,
    Subscription, UniformListScrollHandle, WeakEntity, Window, px, uniform_list,
};
use settings::Settings as _;
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use text::Point;
use ui::prelude::*;
use ui::{Tooltip, utils::format_number_with_commas};
use util::{ResultExt as _, truncate_and_trailoff};
use workspace::dock::{DockPosition, Panel, PanelEvent, RailsActive, zenith_panel_menu};
use workspace::{OpenOptions, Workspace};
use zenith_ui::{
    Badge, EmptyState, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt as _,
    KeyCap, Pill, Progress, Spinner, TextField, Tone, ToolFooter, ToolWindowHeader, ZBanner,
    ZButton, ZButtonVariant, ZTooltip, badge_ink, tokens as T, tool_chevron, tool_columns,
    tool_row, tool_row_muted, tool_skeleton, visible_text,
};

use super::{
    CallbackTarget, HookKind, HookSummary, IndexProgress, WordPressIndex, WordPressSettings,
};
use crate::setup::FILES_PER_BATCH;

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

const PATTERN_HINT: &str = "Dynamic hook name, matched as a pattern";
const LOADING_FOOTER: &str = "Panel stays usable: results stream in";
const CAP_NOTICE: &str = "More than 20,000 PHP files: the rest are not indexed.";
/// Said instead where the cap on hooks left files out: it is true of either cap.
const HOOK_CAP_NOTICE: &str = "Too many PHP files or hooks: the rest are not indexed.";
/// The board's grey rows: how wide each name is.
const SKELETON_WIDTHS: [Pixels; 9] = [
    px(170.),
    px(120.),
    px(210.),
    px(150.),
    px(190.),
    px(130.),
    px(160.),
    px(200.),
    px(140.),
];

/// What makes the folder a WordPress one, for the text of the empty panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderKind {
    Theme,
    Plugin,
    Site,
}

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
    /// The project folders, to name a file by its path inside one.
    roots: Vec<PathBuf>,
    /// The version of the WordPress in the project.
    core_version: Option<String>,
    /// How many files could not be read, and the first of them.
    unread: Option<(usize, PathBuf)>,
    /// The first of them can be opened.
    unread_opens: bool,
    /// The last frame had the card's "Open file" button.
    had_open_button: bool,
    /// The last frame had files, and so the toolbar.
    had_files: bool,
    /// Files were left out by the cap.
    capped: bool,
    over_hook_cap: bool,
    /// How far the indexer is.
    pub(crate) progress: IndexProgress,
    pub(crate) folder: Option<FolderKind>,
    /// A folder is still in its first scan.
    pub(crate) scanning: bool,
    /// Around the empty card and the error card, to see that one of them has the keyboard when
    /// it goes away.
    empty_focus: FocusHandle,
    error_focus: FocusHandle,
    /// The filter field, made by the first `render`: `new` has no window.
    filter: Option<Entity<TextField>>,
    filter_changed: Option<Subscription>,
    scroll_handle: UniformListScrollHandle,
    /// How often `rows` was rebuilt, for tests of how often the indexer disturbs the panel.
    #[cfg(test)]
    pub(crate) rebuilds: usize,
    /// The colour each row's muted text was last drawn in.
    #[cfg(test)]
    quiet_colors: std::cell::RefCell<std::collections::HashMap<usize, Color>>,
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
            roots: Vec::new(),
            core_version: None,
            unread: None,
            unread_opens: false,
            had_open_button: false,
            had_files: false,
            capped: false,
            over_hook_cap: false,
            progress: IndexProgress::default(),
            folder: None,
            scanning: false,
            empty_focus: cx.focus_handle(),
            error_focus: cx.focus_handle(),
            filter: None,
            filter_changed: None,
            scroll_handle: UniformListScrollHandle::new(),
            #[cfg(test)]
            rebuilds: 0,
            #[cfg(test)]
            quiet_colors: Default::default(),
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

    pub(crate) fn set_progress(&mut self, progress: IndexProgress, cx: &mut Context<Self>) {
        if self.progress != progress {
            self.progress = progress;
            cx.notify();
        }
    }

    pub(crate) fn set_folder(
        &mut self,
        folder: impl Into<Option<FolderKind>>,
        cx: &mut Context<Self>,
    ) {
        self.folder = folder.into();
        cx.notify();
    }

    pub(crate) fn set_scanning(&mut self, scanning: bool, cx: &mut Context<Self>) {
        if self.scanning != scanning {
            self.scanning = scanning;
            cx.notify();
        }
    }

    /// What the empty card says about the folder. Nothing while a folder is still being read, or
    /// while files cannot be.
    pub(crate) fn empty_description(&self) -> Option<&'static str> {
        let settled = !self.scanning && self.progress.done >= self.progress.queued;
        self.folder
            .filter(|_| settled && self.unread.is_none())
            .map(|folder| match folder {
                FolderKind::Theme => "This folder has a theme header but the index is empty.",
                FolderKind::Plugin => "This folder has a plugin header but the index is empty.",
                FolderKind::Site => "No PHP files were found.",
            })
    }

    /// Only a job of more than one round: saving a file must not flash the panel.
    pub(crate) fn loading(&self) -> bool {
        self.progress.queued > FILES_PER_BATCH && self.progress.done < self.progress.queued
    }

    /// `path` inside its project folder, or its file name where no folder holds it.
    fn shown_path(&self, path: &Path) -> String {
        self.roots
            .iter()
            .filter_map(|root| path.strip_prefix(root).ok())
            .min_by_key(|inside| inside.as_os_str().len())
            .map_or_else(
                || file_name(path),
                |inside| inside.to_string_lossy().into_owned(),
            )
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
        self.roots = index.roots.clone();
        self.core_version = index.core_version().map(str::to_string);
        self.unread = index
            .first_unread()
            .map(|first| (index.unread_count(), first.to_path_buf()));
        self.unread_opens = index
            .first_unread()
            .is_some_and(|first| !index.unopenable.contains(first));
        self.capped = !index.capped.is_empty();
        self.over_hook_cap = !index.over_hook_cap.is_empty();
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
                        // Its own first: `{` sorts after the letters of the names it covers.
                        listener.hook_name != hook.name,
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
        // Enter on a button is that button's own: the key has to travel on to it.
        let filtering = self
            .filter
            .as_ref()
            .is_some_and(|filter| filter.focus_handle(cx).is_focused(window));
        // A click on the error card's text puts the keyboard on the card itself, not a button.
        if !(filtering
            || self.focus_handle.is_focused(window)
            || self.list_focus.is_focused(window)
            || self.error_focus.is_focused(window))
        {
            cx.propagate();
            return;
        }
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
        let counts = if self.search_query.is_empty() && self.filter_kind.is_none() {
            format!("{hooks} · {files}")
        } else {
            format!("{} of {hooks} · {files}", number(self.shown_hooks))
        };
        let mut parts = Vec::new();
        // What is missing comes first, so that a narrow panel does not cut it away.
        if self.capped {
            parts.push("Limit reached".to_string());
        }
        if let Some((count, _)) = &self.unread {
            parts.push(format!("{} unread", plural(*count, "file")));
        }
        parts.push(counts);
        if let Some(version) = &self.core_version {
            parts.push(format!("core {version}"));
        }
        parts.join(" · ")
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
        let pill = Pill::new(id, format!("{name} {}", number(count)))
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

    /// The filter field, Re-index, the chips, the error card and the column titles.
    fn render_toolbar(
        &mut self,
        error: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
                    .flex_wrap()
                    .pt(px(2.))
                    .px(px(10.))
                    .pb(px(8.))
                    .gap(px(6.))
                    .child(chip_slot(
                        "zenith-wp-chip-all",
                        self.chip("wp-filter-all", "All", total, None, cx),
                    ))
                    .child(chip_slot(
                        "zenith-wp-chip-actions",
                        self.chip(
                            "wp-filter-actions",
                            "Actions",
                            actions,
                            Some(HookKind::Action),
                            cx,
                        ),
                    ))
                    .child(chip_slot(
                        "zenith-wp-chip-filters",
                        self.chip(
                            "wp-filter-filters",
                            "Filters",
                            total - actions,
                            Some(HookKind::Filter),
                            cx,
                        ),
                    )),
            )
            .children(error)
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
            if self.loading() {
                return tool_skeleton("wp-hooks-skeleton", &SKELETON_WIDTHS);
            }
            return self.render_empty(cx);
        }
        if self.rows.is_empty() {
            let message = SharedString::from(match self.filter_kind {
                Some(HookKind::Action) if self.search_query.is_empty() => {
                    "No actions found".to_string()
                }
                Some(HookKind::Filter) if self.search_query.is_empty() => {
                    "No filters found".to_string()
                }
                _ => format!("No hooks match \"{}\"", self.search_query),
            });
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

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        const TITLE: &str = "No hooks indexed yet";
        let description = self.empty_description();
        let spoken = match description {
            Some(description) => format!("{TITLE}. {description}"),
            None => TITLE.to_string(),
        };
        let mut state = EmptyState::new(IconName::ZenithHook, TITLE).tool();
        if let Some(description) = description {
            state = state.description(description);
        }
        let card = div()
            .id("wp-hooks-empty")
            .debug_selector(|| "zenith-wp-empty".into())
            .w_full()
            .track_focus(&self.empty_focus)
            .role(Role::Status)
            .aria_label(spoken)
            .child(
                state.action(
                    ZButton::secondary("wp-empty-reindex", "Index project only")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ReindexRequested))),
                ),
            );
        // In the middle of the panel; it scrolls where the panel is too low for it.
        div()
            .id("wp-hooks-empty-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(v_flex().min_h_full().justify_center().child(card))
            .into_any_element()
    }

    /// The card for files that could not be read.
    fn render_unread(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (count, first) = self.unread.as_ref()?;
        let title = format!("Could not read {}", plural(*count, "file"));
        let mut message = format!(
            "{} could not be opened or is too large.",
            self.shown_path(first)
        );
        if self.file_count > 0 {
            let others = plural(self.file_count, "file");
            message.push_str(&format!(" Hooks from the other {others} are shown."));
        }
        let path = first.clone();
        let open = self.unread_opens.then(|| {
            ZButton::primary("wp-unread-open", "Open file").on_click(
                cx.listener(move |this, _, window, cx| this.open_unread(path.clone(), window, cx)),
            )
        });
        let reindex = ZButton::secondary("wp-unread-reindex", "Re-index")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReindexRequested)));
        let mut banner = ZBanner::new(Tone::Error, message).title(title).below();
        if let Some(open) = open {
            banner = banner.action(div().debug_selector(|| "zenith-wp-open".into()).child(open));
        }
        Some(
            div()
                .flex_none()
                .p(px(10.))
                .track_focus(&self.error_focus)
                .debug_selector(|| "zenith-wp-unread".into())
                .child(banner.action(reindex))
                .into_any_element(),
        )
    }

    fn open_unread(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // A planted `x.php -> /dev/zero` is unread too, and opening it would never end.
        let file = cx.background_spawn(async move {
            std::fs::metadata(&path)
                .is_ok_and(|metadata| metadata.is_file())
                .then_some(path)
        });
        let workspace = self.workspace.clone();
        cx.spawn_in(window, async move |_, cx| {
            if let Some(path) = file.await {
                cx.update(|window, cx| open_at_line(&workspace, path, 1, window, cx))?;
            }
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    }

    /// The bar and counts of a long indexing job.
    fn render_loading(&self, cx: &App) -> AnyElement {
        let IndexProgress {
            done,
            queued,
            folder,
        } = &self.progress;
        let count = format!("{} / {} files", number(*done), number(*queued));
        let title = match folder {
            Some(folder) => format!("Indexing hooks in {folder}"),
            None => "Indexing hooks".to_string(),
        };
        let base = |text: SharedString| Label::new(text).size(LabelSize::Custom(T::FS_BASE));
        v_flex()
            .id("wp-hooks-indexing")
            .role(Role::Status)
            .aria_label(format!("{title}, {count}"))
            .debug_selector(|| "zenith-wp-indexing".into())
            .flex_none()
            .pt(px(12.))
            .px(px(12.))
            .pb(px(4.))
            .gap(px(10.))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x(px(8.))
                    .child(Spinner::new("Indexing"))
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(px(4.))
                            .child(base(if folder.is_some() {
                                "Indexing hooks in".into()
                            } else {
                                "Indexing hooks".into()
                            }))
                            .when_some(folder.clone(), |row, folder| {
                                row.child(div().min_w_0().child(
                                    base(folder.into()).buffer_font(cx).truncate().single_line(),
                                ))
                            }),
                    )
                    .child(div().flex_1())
                    .child(base(count.into()).color(Color::Muted)),
            )
            .child(Progress::new(
                "wp-hooks-progress",
                *done as f32 / (*queued).max(1) as f32,
                "Hook indexing progress",
            ))
            .into_any_element()
    }

    fn jump_title(&self, path: &Path, line: usize) -> String {
        format!("{}:{line}", self.shown_path(path))
    }

    /// The tooltip of a definition or listener line: where Enter goes, after a listener's
    /// callback.
    fn jump_tooltip(
        &self,
        path: &Path,
        line: usize,
        callback: Option<&str>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
        let place = SharedString::from(visible_text(&self.jump_title(path, line)));
        let callback = callback.map(|callback| SharedString::from(tooltip_part(callback)));
        Tooltip::element(move |_, cx| {
            v_flex()
                .when_some(callback.clone(), |tooltip, callback| {
                    tooltip.child(
                        div()
                            .max_w_72()
                            .debug_selector(|| "zenith-wp-jump-callback".into())
                            .child(Label::new(callback).buffer_font(cx)),
                    )
                })
                .child(
                    h_flex()
                        .debug_selector(|| "zenith-wp-jump".into())
                        .gap(px(6.))
                        .child(Label::new("Jump to"))
                        .child(Label::new(place.clone()).buffer_font(cx))
                        .child(KeyCap::new("⏎")),
                )
                .into_any_element()
        })
    }

    /// What a screen reader hears for a row: its marks and its state too.
    fn row_label(&self, ix: usize) -> String {
        match &self.rows[ix] {
            Row::Hook(hook) => {
                let hook = &self.hooks[*hook];
                format!(
                    "{}, {}{}, {}, {}, {}, {}",
                    hook.name,
                    match hook.kind {
                        HookKind::Action => "action",
                        HookKind::Filter => "filter",
                    },
                    if hook.pattern { ", pattern" } else { "" },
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
                    "Definition of {name}, {call}, at {}",
                    self.jump_title(path, *line)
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
                    "Listener {callback} of {name}, priority {priority}{args}, at {}",
                    self.jump_title(path, *line)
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
        let muted = || {
            let color = tool_row_muted(selected, cx);
            #[cfg(test)]
            self.quiet_colors.borrow_mut().insert(ix, color);
            color
        };
        let small = |text: String| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_PILL))
                .color(muted())
        };
        // In a narrow row the file name is truncated and `:line` stays whole.
        let place = |path: &Path, line: usize| {
            let part = |text: String| {
                Label::new(text)
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(muted())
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
                            .child(Badge::new(letter, tone).on_row(selected)),
                    )
                    .child(
                        div()
                            .id(("wp-hook-name", ix))
                            .min_w_0()
                            .debug_selector(move || format!("zenith-wp-name-{ix}"))
                            .tooltip(ZTooltip::text(name_tooltip(hook)))
                            .child(
                                Label::new(hook.name.clone())
                                    .size(LabelSize::Custom(T::FS_BASE))
                                    .buffer_font(cx)
                                    .truncate(),
                            ),
                    )
                    .map(|row| {
                        let source = small(source.unwrap_or("–").to_string()).truncate();
                        // The badge and the source are each whole or absent: what does not fit
                        // wraps to a second line, which the one-badge height hides. The source
                        // goes first. The empty first item lets even the first of them wrap.
                        let height = rems(18. / 16.);
                        row.child(
                            h_flex()
                                .flex_wrap()
                                .content_start()
                                .h(height)
                                // Takes the free room only: asking for its own width first
                                // would take a fraction of the name with it.
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                // Takes back the row's gap: each item brings its own.
                                .ml(px(-6.))
                                .debug_selector(move || format!("zenith-wp-extras-{ix}"))
                                .child(div().w_0().h(height))
                                .when(hook.pattern, |extras| {
                                    extras.child(
                                        div().flex_none().pl(px(6.)).child(
                                            div()
                                                .id(("wp-hook-pattern", ix))
                                                .debug_selector(move || {
                                                    format!("zenith-wp-pattern-{ix}")
                                                })
                                                .tooltip(ZTooltip::text(PATTERN_HINT))
                                                .child(
                                                    Badge::new("pattern", Tone::Neutral)
                                                        .on_row(selected),
                                                ),
                                        ),
                                    )
                                })
                                .child(
                                    div().flex_none().ml_auto().pl(px(12.)).child(
                                        div()
                                            .max_w(px(140.))
                                            .debug_selector(move || {
                                                format!("zenith-wp-source-{ix}")
                                            })
                                            .child(source),
                                    ),
                                ),
                        )
                    })
                    .child(uses_pill(uses_text(hook), selected, cx))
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
                    .tooltip(self.jump_tooltip(path, line, None))
                    .child(icon(IconName::ArrowUpRight, Color::Muted))
                    .child(
                        div().flex_none().child(
                            Label::new(call)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(muted()),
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
                .child(small(format!("{} more", number(*more))))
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
                    .tooltip(self.jump_tooltip(path, line, Some(callback)))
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
                                div().flex_none().child(
                                    Badge::new(priority_text(*priority), Tone::Neutral)
                                        .on_row(selected),
                                ),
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

/// A project's text as a tooltip says it: bounded, with nothing hidden in it.
fn tooltip_part(text: &str) -> String {
    truncate_and_trailoff(&visible_text(text), 200)
}

/// A hook row's whole name, and its source, which a narrow row may hide.
fn name_tooltip(hook: &HookSummary) -> String {
    let name = tooltip_part(&hook.name);
    match &hook.source {
        Some(source) => format!("{name} \u{b7} {}", tooltip_part(source)),
        None => name,
    }
}

fn number(count: usize) -> String {
    format_number_with_commas(count as u128)
}

fn plural(count: usize, noun: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{} {noun}{ending}", number(count))
}

/// How the count at the end of a hook row reads.
fn uses_text(hook: &HookSummary) -> String {
    match (hook.uncounted, hook.listeners) {
        (false, count) => number(count),
        (true, 0) => "not counted".to_string(),
        (true, own) => format!("{}+", number(own)),
    }
}

fn chip_slot(selector: &'static str, chip: Pill) -> impl IntoElement {
    div()
        .flex_none()
        .debug_selector(move || selector.into())
        .child(chip)
}

fn loading_footer(cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .id("wp-hooks-loading-footer")
        .role(Role::Status)
        .aria_label(LOADING_FOOTER)
        .debug_selector(|| "zenith-wp-loading-footer".into())
        .flex_none()
        .h(rems(30. / 16.))
        .px(px(12.))
        .border_t_1()
        .border_color(T::separator_for(cx.theme()))
        .child(
            div().min_w_0().child(
                Label::new(LOADING_FOOTER)
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(Color::Muted)
                    .truncate(),
            ),
        )
}

/// Says that a cap left files out.
fn cap_line(notice: &'static str, cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .id("wp-hooks-cap")
        .role(Role::Status)
        .aria_label(notice)
        .debug_selector(|| "zenith-wp-cap".into())
        .flex_none()
        .min_h(rems(30. / 16.))
        .py(px(4.))
        .px(px(12.))
        .border_t_1()
        .border_color(T::separator_for(cx.theme()))
        .child(
            div().min_w_0().child(
                Label::new(notice)
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(Color::Muted),
            ),
        )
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
fn uses_pill(count: String, selected: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let wash = theme.status().hint_background;
    let text = T::readable_on_row(theme, theme.colors().text_muted, wash, selected);
    let selector = count.clone();
    h_flex()
        .debug_selector(move || badge_ink(&selector, text))
        .flex_none()
        .justify_center()
        .h(rems(18. / 16.))
        .min_w(rems(18. / 16.))
        .px(px(6.))
        .rounded(T::R_PILL)
        .bg(wash)
        .child(
            Label::new(count)
                .size(LabelSize::Custom(T::FS_PILL))
                .color(Color::Custom(text)),
        )
}

/// How a listener's callback reads in the list.
fn callback_text(callback: &CallbackTarget) -> String {
    // A name is kept as the PHP string literal has it, where `\\` is one backslash.
    let read = |name: &str| name.replace(r"\\", r"\");
    match callback {
        CallbackTarget::Function(function) => read(function),
        CallbackTarget::Method {
            class_name,
            method_name,
            is_static,
        } => {
            let separator = if *is_static { "::" } else { "->" };
            format!(
                "{}{separator}{method_name}",
                read(class_name.as_deref().unwrap_or("$this"))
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

    fn position(&self, _window: &Window, cx: &App) -> DockPosition {
        WordPressSettings::get_global(cx).dock
    }

    fn position_is_valid(&self, _: DockPosition) -> bool {
        true
    }

    fn set_position(
        &mut self,
        position: DockPosition,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = self.workspace.clone();
        // Deferred: the caller can be in the middle of updating the workspace, which holds the
        // file system.
        cx.defer(move |cx| {
            let Some(workspace) = workspace.upgrade() else {
                return;
            };
            let fs = workspace.read(cx).app_state().fs.clone();
            settings::update_settings_file(fs, cx, move |settings, _| {
                let dock = match position {
                    DockPosition::Left => settings::DockPosition::Left,
                    DockPosition::Bottom => settings::DockPosition::Bottom,
                    DockPosition::Right => settings::DockPosition::Right,
                };
                settings
                    .zenith
                    .get_or_insert_default()
                    .wordpress
                    .get_or_insert_default()
                    .dock = Some(dock);
            });
        });
    }

    fn default_size(&self, _window: &Window, _cx: &App) -> Pixels {
        px(460.)
    }

    /// Toggling the panel lands on the list, also before the first `render`.
    fn activation_focus_handle(&self, _cx: &App) -> FocusHandle {
        self.list_focus.clone()
    }

    fn icon(&self, _window: &Window, _cx: &App) -> Option<IconName> {
        Some(IconName::ZenithHook)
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
        let loading = self.loading();
        // A control with the keyboard that is about to go away hands it to the list: the empty
        // card, the error card or its "Open file", and the toolbar with the last file.
        let lost_in_card = self.unread.is_none() || (self.had_open_button && !self.unread_opens);
        if (self.empty_focus.contains_focused(window, cx) && (indexed || loading))
            || (self.error_focus.contains_focused(window, cx) && lost_in_card)
            || (self.had_files && !indexed && self.focus_handle.contains_focused(window, cx))
        {
            window.focus(&self.list_focus, cx);
        }
        self.had_open_button = self.unread_opens;
        self.had_files = indexed;
        let mut error = self.render_unread(cx);
        let toolbar = indexed.then(|| self.render_toolbar(error.take(), window, cx));
        // In the bottom dock the dock's own tab row has the title and the two buttons.
        let position = WordPressSettings::get_global(cx).dock;
        let tabbed = position == DockPosition::Bottom && cx.has_global::<RailsActive>();
        let header = (!tabbed).then(|| {
            let mut header = ToolWindowHeader::new("wp-hooks-header", "WordPress")
                .on_hide(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close)));
            if let Some(workspace) = self.workspace.upgrade() {
                let dock = workspace.read(cx).dock_at_position(position).downgrade();
                header = header.menu(
                    div()
                        .debug_selector(|| "zenith-wp-options".into())
                        .child(zenith_panel_menu(Arc::new(cx.entity()), dock)),
                );
            }
            div()
                .debug_selector(|| "zenith-wp-header".into())
                .child(header)
        });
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
            .children(header)
            .children(loading.then(|| self.render_loading(cx)))
            // Without files there is no toolbar to hold the card.
            .children(error)
            .children(toolbar)
            .child(
                v_flex()
                    .id("wp-hooks-list")
                    .debug_selector(|| "zenith-wp-list".into())
                    .role(Role::Tree)
                    .aria_label("Hooks")
                    .track_focus(&self.list_focus)
                    .focus_ring_inset(cx)
                    .flex_1()
                    .min_h_0()
                    .child(self.render_list(cx)),
            )
            .when(self.capped, |panel| {
                let notice = if self.over_hook_cap {
                    HOOK_CAP_NOTICE
                } else {
                    CAP_NOTICE
                };
                panel.child(cap_line(notice, cx))
            })
            .map(|panel| {
                if loading {
                    panel.child(loading_footer(cx))
                } else if indexed {
                    panel.child(
                        div().debug_selector(|| "zenith-wp-footer".into()).child(
                            ToolFooter::new(self.footer_text())
                                .warning(self.capped || self.unread.is_some())
                                .hint(["↑↓", "⏎"], "jump"),
                        ),
                    )
                } else {
                    panel
                }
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

    /// The panel alone in a window, with no workspace to give lost focus back.
    fn bare(
        index: WordPressIndex,
        dock: DockPosition,
        cx: &mut TestAppContext,
    ) -> (Entity<WpHooksPanel>, &mut VisualTestContext) {
        cx.update(|cx| {
            workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            set_dock(dock, cx);
        });
        let index = Arc::new(RwLock::new(index));
        let (panel, cx) =
            cx.add_window_view(|_, cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));
        cx.run_until_parked();
        (panel, cx)
    }

    fn index_of(files: &[(&str, &str)]) -> WordPressIndex {
        let mut index = WordPressIndex::new();
        index.add_root(Path::new("/p"));
        for (path, source) in files {
            index.index_source(PathBuf::from(path), source);
        }
        index
    }

    fn labels(panel: &WpHooksPanel) -> Vec<String> {
        (0..panel.rows.len())
            .map(|ix| panel.row_label(ix))
            .collect()
    }

    fn change_index(
        panel: &Entity<WpHooksPanel>,
        cx: &mut VisualTestContext,
        change: impl FnOnce(&mut WordPressIndex),
    ) {
        panel.update(cx, |panel, cx| {
            change(&mut panel.index.write().unwrap());
            panel.index_changed(cx);
        });
        cx.run_until_parked();
    }

    fn progress(done: usize, queued: usize) -> IndexProgress {
        IndexProgress {
            done,
            queued,
            folder: Some("wp-includes".to_string()),
        }
    }

    #[gpui::test]
    fn a_pattern_shows_its_own_listeners_first(cx: &mut App) {
        // `zz_p_{…}` sorts after every `zz_p_000`, so by name alone its own line is cut.
        let covered: String = (0..250)
            .map(|n| format!("add_action('zz_p_{n:03}', 'f');\n"))
            .collect();
        let index = index_of(&[
            ("/p/d.php", "<?php\ndo_action('zz_p_' . $t);\n"),
            ("/p/q.php", &format!("<?php\n{covered}")),
            ("/p/z.php", "<?php\nadd_action('zz_p_' . $t, 'own');\n"),
        ]);
        let index = Arc::new(RwLock::new(index));
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            panel.set_search_query("zz_p_{".into(), cx);
            panel.toggle_expand("zz_p_{…}", cx);
            let labels = labels(panel);
            assert_eq!(labels.len(), 203);
            assert_eq!(
                labels[201],
                "Listener own of zz_p_{…}, priority 10, at z.php:2"
            );
            assert_eq!(labels[202], "51 more listeners of zz_p_{…}, not shown");
        });
    }

    #[gpui::test]
    fn a_pattern_keeps_the_calls_of_one_line_in_column_order(cx: &mut App) {
        // The later call of each line has the name that sorts first.
        let lines =
            "add_action('zz_p_b', 'second', 20); add_action('zz_p_a', 'first', 5);\n".repeat(101);
        let index = index_of(&[
            ("/p/a.php", &format!("<?php\n{lines}")),
            ("/p/d.php", "<?php\ndo_action('zz_p_' . $t);\n"),
        ]);
        let index = Arc::new(RwLock::new(index));
        let panel = cx.new(|cx| WpHooksPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            panel.set_search_query("zz_p_{".into(), cx);
            panel.toggle_expand("zz_p_{…}", cx);
            let labels = labels(panel);
            assert_eq!(labels.len(), 203);
            assert_eq!(
                labels[2..6],
                [
                    "Listener second of zz_p_{…}, priority 20, at a.php:2",
                    "Listener first of zz_p_{…}, priority 5, at a.php:2",
                    "Listener second of zz_p_{…}, priority 20, at a.php:3",
                    "Listener first of zz_p_{…}, priority 5, at a.php:3",
                ]
            );
        });
    }

    #[test]
    fn a_callback_shows_one_backslash_where_php_reads_one() {
        let method = CallbackTarget::Method {
            class_name: Some(r"Acme\\Admin".into()),
            method_name: "boot".into(),
            is_static: true,
        };
        assert_eq!(callback_text(&method), r"Acme\Admin::boot");
        let function = CallbackTarget::Function(r"Acme\\boot".into());
        assert_eq!(callback_text(&function), r"Acme\boot");
        // Source that was not understood stays as written.
        let raw = CallbackTarget::Unknown(r"$f . 'Acme\\boot'".into());
        assert_eq!(callback_text(&raw), r"$f . 'Acme\\boot'");
    }

    #[gpui::test]
    async fn a_pattern_badge_and_its_source_are_whole_or_absent(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        fixture.panel.update(cx, |panel, cx| {
            {
                let mut index = panel.index.write().unwrap();
                index.add_root(Path::new("/p"));
                index.index_source(
                    PathBuf::from("/p/wp-content/plugins/acme-toolkit/a.php"),
                    "<?php\ndo_action('zz_a_long_pattern_hook_name_' . $x);\n",
                );
            }
            panel.index_changed(cx);
            panel.set_search_query("zz_a_long".into(), cx);
        });
        open_panel(&fixture, cx);
        for width in [240., 300., 360., 420., 480., 540., 600., 800.] {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                let size = workspace::dock::PanelSizeState {
                    size: Some(px(width)),
                    flex: None,
                };
                assert!(workspace.set_panel_size_state::<WpHooksPanel>(size, window, cx));
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let row = cx.debug_bounds("zenith-wp-row-0").expect("row").size.width;
            assert!(
                row > px(width - 20.) && row <= px(width),
                "{row:?} at {width}"
            );
            let outer = cx.debug_bounds("zenith-wp-extras-0").expect("extras");
            let mut shown = |selector: &'static str| {
                cx.debug_bounds(selector).is_some_and(|inner| {
                    let slack = px(0.5);
                    let inside = inner.left() >= outer.left() - slack
                        && inner.right() <= outer.right() + slack
                        && inner.top() >= outer.top() - slack
                        && inner.bottom() <= outer.bottom() + slack;
                    let below = inner.top() >= outer.bottom() - slack;
                    assert!(
                        inside || below,
                        "{selector} cut at {width}: {inner:?} {outer:?}"
                    );
                    inside
                })
            };
            let badge = shown("zenith-wp-pattern-0");
            let source = shown("zenith-wp-source-0");
            assert!(badge || !source, "the source outlasts the badge at {width}");
            if width == 240. {
                assert!(!badge && !source, "the name comes first");
            }
            if width == 800. {
                assert!(badge && source, "a wide row shows both");
            }
        }
    }

    #[gpui::test]
    async fn a_pattern_name_is_not_cut_while_there_is_room_beside_it(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        fixture.panel.update(cx, |panel, cx| {
            {
                let mut index = panel.index.write().unwrap();
                index.add_root(Path::new("/p"));
                // Long, so that losing a fraction of itself is losing whole pixels.
                index.index_source(
                    PathBuf::from("/p/wp-content/plugins/acme-toolkit/a.php"),
                    &format!(
                        "<?php\ndo_action('zz_a_long{}_' . $x);\n",
                        "_name".repeat(24)
                    ),
                );
            }
            panel.index_changed(cx);
            panel.set_search_query("zz_a_long".into(), cx);
        });
        open_panel(&fixture, cx);
        let mut name_at = |width: f32| {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                let size = workspace::dock::PanelSizeState {
                    size: Some(px(width)),
                    flex: None,
                };
                assert!(workspace.set_panel_size_state::<WpHooksPanel>(size, window, cx));
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let row = cx.debug_bounds("zenith-wp-row-0").expect("row").size.width;
            assert!(
                row > px(width - 20.) && row <= px(width),
                "{row:?} at {width}"
            );
            cx.debug_bounds("zenith-wp-name-0")
                .expect("name")
                .size
                .width
        };
        let whole = name_at(1800.);
        // Wide enough for the name and the count, with room to spare.
        for width in (0..=30).map(|step| whole.as_f32() + 140. + step as f32 * 10.) {
            let name = name_at(width);
            assert_eq!(name, whole, "the name is cut in a {width} px panel");
        }
    }

    #[gpui::test]
    async fn a_pattern_row_is_marked_and_a_short_one_is_not_counted(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .index_source(PathBuf::from("/p/d.php"), "<?php\ndo_action('wp_' . $x);\n");
            panel.index_changed(cx);
            panel.set_search_query("wp_{".into(), cx);
        });
        open_panel(&fixture, cx);
        fixture.panel.read_with(cx, |panel, _| {
            assert_eq!(
                panel.row_label(0),
                "wp_{…}, action, pattern, collapsed, listeners not counted, 1 definition, \
                 source unknown"
            );
            let hook = panel.hooks.iter().find(|hook| hook.name == "wp_{…}");
            assert_eq!(uses_text(hook.expect("the pattern")), "not counted");
        });
        assert!(cx.debug_bounds("zenith-wp-pattern-0").is_some());
        // A fixed name has no badge.
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("zz_".into(), cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-wp-pattern-0").is_none());
    }

    #[gpui::test]
    async fn a_line_says_where_it_jumps_to_inside_the_project(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.panel.update(cx, |panel, cx| {
            let mut index = panel.index.write().unwrap();
            index.add_root(Path::new("/p"));
            index.index_source(
                PathBuf::from("/p/includes/Core/Assets.php"),
                "<?php\n\nadd_filter('zz_alpha', 'enqueue');\n",
            );
            drop(index);
            panel.index_changed(cx);
            panel.toggle_expand("zz_alpha", cx);
            assert_eq!(
                panel.jump_title(Path::new("/p/includes/Core/Assets.php"), 18),
                "includes/Core/Assets.php:18"
            );
            // Outside every project folder the file name has to do.
            assert_eq!(panel.jump_title(Path::new("/q/x.php"), 2), "x.php:2");
            assert!(
                labels(panel).contains(
                    &"Listener enqueue of zz_alpha, priority 10, at includes/Core/Assets.php:3"
                        .to_string()
                )
            );
        });
        open_panel(&fixture, cx);
        assert!(cx.debug_bounds("zenith-wp-jump").is_none());
        let row = cx.debug_bounds("zenith-wp-row-1").expect("the definition");
        cx.simulate_mouse_move(row.center(), None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-wp-jump").is_some());
    }

    #[gpui::test]
    async fn the_footer_names_the_core_version(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        change_index(&fixture.panel, cx, |index| {
            index.index_source(
                PathBuf::from("/p/wp-includes/version.php"),
                "<?php\n$wp_version = '6.8.1';\n",
            )
        });
        fixture.panel.read_with(cx, |panel, _| {
            assert_eq!(panel.footer_text(), "2 of 20 hooks · 2 files · core 6.8.1");
        });
    }

    #[gpui::test]
    async fn a_long_job_shows_its_progress_until_it_ends(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        change_index(&fixture.panel, cx, |index| {
            index.remove_file(Path::new("/p/p.php"))
        });
        fixture.panel.update(cx, |panel, cx| {
            panel.set_progress(progress(1_204, 3_980), cx);
        });
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        for text in [
            "Indexing hooks in wp-includes, 1,204 / 3,980 files",
            "Panel stays usable: results stream in",
        ] {
            assert!(tree.contains(text), "{text}");
        }
        assert!(!tree.contains("No hooks indexed yet"));
        assert!(cx.debug_bounds("zenith-skeleton-row").is_some());

        // The first hooks take the place of the grey rows; bar and footer stay.
        change_index(&fixture.panel, cx, |index| {
            index.index_source(PathBuf::from("/p/p.php"), "<?php\ndo_action('zz_beta');\n")
        });
        assert!(cx.debug_bounds("zenith-skeleton-row").is_none());
        assert!(cx.debug_bounds("zenith-wp-row-0").is_some());
        assert!(cx.debug_bounds("zenith-wp-indexing").is_some());
        assert!(cx.debug_bounds("zenith-wp-loading-footer").is_some());
        assert!(cx.debug_bounds("zenith-wp-footer").is_none());

        fixture.panel.update(cx, |panel, cx| {
            panel.set_progress(progress(3_980, 3_980), cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-wp-indexing").is_none());
        assert!(cx.debug_bounds("zenith-wp-footer").is_some());
    }

    #[gpui::test]
    async fn one_round_of_files_never_shows_loading(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        for (queued, shown) in [(1, false), (500, false), (501, true)] {
            fixture.panel.update(cx, |panel, cx| {
                panel.set_progress(progress(0, queued), cx);
            });
            cx.run_until_parked();
            assert_eq!(
                cx.debug_bounds("zenith-wp-indexing").is_some(),
                shown,
                "{queued}"
            );
        }
    }

    #[gpui::test]
    async fn the_empty_card_says_what_the_folder_is(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        change_index(&fixture.panel, cx, |index| {
            index.remove_file(Path::new("/p/p.php"))
        });
        for (folder, text) in [
            (
                FolderKind::Theme,
                "No hooks indexed yet. This folder has a theme header but the index is empty.",
            ),
            (
                FolderKind::Plugin,
                "No hooks indexed yet. This folder has a plugin header but the index is empty.",
            ),
            (
                FolderKind::Site,
                "No hooks indexed yet. No PHP files were found.",
            ),
        ] {
            fixture
                .panel
                .update(cx, |panel, cx| panel.set_folder(folder, cx));
            cx.run_until_parked();
            let tree = a11y_tree(cx);
            assert!(tree.contains(text), "{text}");
            assert!(tree.contains("Index project only"));
        }
        // While files wait to be read nothing is said about the folder.
        fixture.panel.update(cx, |panel, cx| {
            panel.set_progress(progress(0, 3), cx);
        });
        cx.run_until_parked();
        assert!(!a11y_tree(cx).contains("No PHP files were found."));
    }

    #[gpui::test]
    async fn a_chip_with_nothing_to_show_says_so_without_a_query(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        for (keep, chip, text) in [
            (HookKind::Action, HookKind::Filter, "No filters found"),
            (HookKind::Filter, HookKind::Action, "No actions found"),
        ] {
            fixture.panel.update(cx, |panel, cx| {
                let mut hooks = panel.index.read().unwrap().hook_summaries();
                hooks.retain(|hook| hook.kind == keep);
                panel.set_hooks(hooks, cx);
                panel.set_search_query(String::new(), cx);
                panel.set_filter_kind(Some(chip), cx);
            });
            cx.run_until_parked();
            assert!(a11y_tree(cx).contains(text), "{text}");
        }
    }

    #[gpui::test]
    async fn the_panel_has_the_hook_icon_and_the_options_menu(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture.panel.update_in(cx, |panel, window, cx| {
            assert_eq!(panel.icon(window, cx), Some(IconName::ZenithHook));
            assert!(panel.position_is_valid(DockPosition::Right));
            assert!(panel.position_is_valid(DockPosition::Bottom));
            assert!(panel.position_is_valid(DockPosition::Left));
        });
        let options = cx.debug_bounds("zenith-wp-options").expect("options");
        cx.simulate_click(options.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        a11y_tree(cx);
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        for entry in ["Options", "Move to", "Resize"] {
            assert!(tree.contains(entry), "{entry}");
        }
    }

    #[gpui::test]
    fn the_bottom_dock_keeps_one_title(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(RailsActive));
        let index = index_of(&[("/p/p.php", "<?php\ndo_action('zz');\n")]);
        let (panel, cx) = bare(index, DockPosition::Bottom, cx);
        assert!(cx.debug_bounds("zenith-wp-header").is_none());
        cx.update(|_, cx| set_dock(DockPosition::Right, cx));
        panel.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-wp-header").is_some());
    }

    #[gpui::test]
    fn the_keyboard_goes_to_the_list_when_the_empty_card_leaves(cx: &mut TestAppContext) {
        let (panel, cx) = bare(WordPressIndex::new(), DockPosition::Right, cx);
        panel.update_in(cx, |panel, window, cx| {
            window.focus(&panel.list_focus, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.focus_next(cx));
        assert_eq!(focused_label(cx), "Index project only");

        change_index(&panel, cx, |index| {
            index.index_source(PathBuf::from("/p/p.php"), "<?php\ndo_action('zz');\n")
        });
        assert!(panel.update_in(cx, |panel, window, _| panel.list_focus.is_focused(window)));
    }

    #[gpui::test]
    fn unread_files_have_a_card_that_hands_the_keyboard_on(cx: &mut TestAppContext) {
        let index = index_of(&[("/p/p.php", "<?php\ndo_action('zz');\n")]);
        let (panel, cx) = bare(index, DockPosition::Right, cx);
        assert!(cx.debug_bounds("zenith-wp-unread").is_none());
        change_index(&panel, cx, |index| {
            index.mark_unread(PathBuf::from("/p/inc/big.php"))
        });
        assert!(a11y_tree(cx).contains(
            "Could not read 1 file: inc/big.php could not be opened or is too large. \
             Hooks from the other 1 file are shown."
        ));
        change_index(&panel, cx, |index| {
            index.mark_unread(PathBuf::from("/p/z.php"))
        });
        assert!(a11y_tree(cx).contains("Could not read 2 files: inc/big.php"));

        // Tab order: the card's buttons stand between the chips and the list.
        panel.update_in(cx, |panel, window, cx| {
            window.focus(&panel.list_focus, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.focus_prev(cx));
        assert_eq!(focused_label(cx), "Re-index");
        cx.update(|window, cx| window.focus_prev(cx));
        assert_eq!(focused_label(cx), "Open file");

        change_index(&panel, cx, |index| {
            index.remove_file(Path::new("/p/inc/big.php"));
            index.remove_file(Path::new("/p/z.php"));
        });
        assert!(cx.debug_bounds("zenith-wp-unread").is_none());
        assert!(panel.update_in(cx, |panel, window, _| panel.list_focus.is_focused(window)));
    }

    #[gpui::test]
    async fn files_past_the_cap_are_said_under_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert!(cx.debug_bounds("zenith-wp-cap").is_none());
        change_index(&fixture.panel, cx, |index| {
            index.capped.insert(PathBuf::from("/p/last.php"));
        });
        assert!(a11y_tree(cx).contains("More than 20,000 PHP files: the rest are not indexed."));
        let cap = cx.debug_bounds("zenith-wp-cap").expect("the line");
        let footer = cx.debug_bounds("zenith-wp-footer").expect("the footer");
        assert!(cap.bottom() <= footer.top());
    }

    fn draw_at(fixture: &Fixture, width: f32, cx: &mut VisualTestContext) {
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            let size = workspace::dock::PanelSizeState {
                size: Some(px(width)),
                flex: None,
            };
            assert!(workspace.set_panel_size_state::<WpHooksPanel>(size, window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    fn hover(selector: &'static str, cx: &mut VisualTestContext) {
        let at = cx.debug_bounds(selector).expect(selector).center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    async fn an_ordinary_source_is_whole_or_absent(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        fixture.panel.update(cx, |panel, cx| {
            {
                let mut index = panel.index.write().unwrap();
                index.add_root(Path::new("/p"));
                index.index_source(
                    PathBuf::from("/p/wp-content/plugins/acme-toolkit/a.php"),
                    "<?php\ndo_action('zz_a_long_ordinary_hook_name');\n",
                );
            }
            panel.index_changed(cx);
            panel.set_search_query("zz_a_long".into(), cx);
        });
        open_panel(&fixture, cx);
        draw_at(&fixture, 800., cx);
        let whole = cx.debug_bounds("zenith-wp-source-0").expect("source").size;
        for width in [240., 268., 320., 360., 420., 480., 600.] {
            draw_at(&fixture, width, cx);
            let row = cx.debug_bounds("zenith-wp-row-0").expect("row");
            let source = cx.debug_bounds("zenith-wp-source-0").expect("source");
            let shown = source.top() < row.top() + px(12.);
            if shown {
                assert_eq!(source.size, whole, "the source is cut at {width}");
                assert!(source.right() <= row.right(), "at {width}");
            }
            if width == 268. {
                assert!(!shown, "the name comes first");
            }
        }
    }

    #[gpui::test]
    async fn a_hook_name_and_a_callback_are_said_on_hover(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        draw_at(&fixture, 460., cx);
        hover("zenith-wp-name-0", cx);
        assert!(cx.debug_bounds("zenith-tooltip-zz_alpha").is_some());

        fixture
            .panel
            .update(cx, |panel, cx| panel.toggle_expand("zz_alpha", cx));
        draw_at(&fixture, 460., cx);
        hover("zenith-wp-callback-2", cx);
        assert!(cx.debug_bounds("zenith-wp-jump").is_some());
        assert!(cx.debug_bounds("zenith-wp-jump-callback").is_some());
    }

    #[test]
    fn a_tooltip_shows_what_would_hide_or_reorder_text() {
        let text = tooltip_part("a\u{202e}b\u{2066}c\u{200b}d\u{2029}e");
        for hidden in ['\u{202e}', '\u{2066}', '\u{200b}', '\u{2029}'] {
            assert!(!text.contains(hidden), "{text:?}");
        }
        assert!(text.contains("\\u{202e}"), "{text}");
    }

    #[gpui::test]
    async fn a_hook_name_says_its_source_too_on_hover(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.panel.update(cx, |panel, cx| {
            {
                let mut index = panel.index.write().unwrap();
                index.add_root(Path::new("/p"));
                index.index_source(
                    PathBuf::from("/p/wp-content/plugins/acme-toolkit/a.php"),
                    "<?php\ndo_action('zz_from_a_plugin');\n",
                );
            }
            panel.index_changed(cx);
            panel.set_search_query("zz_from".into(), cx);
        });
        open_panel(&fixture, cx);
        draw_at(&fixture, 460., cx);
        hover("zenith-wp-name-0", cx);
        assert!(
            cx.debug_bounds("zenith-tooltip-zz_from_a_plugin \u{b7} acme-toolkit")
                .is_some()
        );
    }

    #[test]
    fn a_tooltip_of_a_long_name_is_bounded_and_one_line() {
        let text = tooltip_part(&format!("a\n{}", "b".repeat(10_000)));
        assert!(text.chars().count() <= 201, "{}", text.len());
        assert!(!text.contains('\n'));
    }

    #[gpui::test]
    async fn incomplete_results_mark_the_footer_with_a_warning(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());
        change_index(&fixture.panel, cx, |index| {
            index.mark_unread(PathBuf::from("/p/big.php"))
        });
        let tree = a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());
        assert!(
            tree.contains("\"1 file unread \u{b7} 2 of 20 hooks \u{b7} 1 file\""),
            "{tree}"
        );
        assert!(
            tree.contains("Warning: the results are incomplete"),
            "{tree}"
        );

        change_index(&fixture.panel, cx, |index| {
            index.remove_file(Path::new("/p/big.php"));
            index.capped.insert(PathBuf::from("/p/last.php"));
        });
        a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());
        assert_eq!(
            fixture.panel.read_with(cx, |panel, _| panel.footer_text()),
            "Limit reached \u{b7} 2 of 20 hooks \u{b7} 1 file"
        );
    }

    #[gpui::test]
    async fn the_hook_limit_is_said_and_cleared(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        let extra = PathBuf::from("/p/q.php");
        fixture.panel.update(cx, |panel, cx| {
            {
                let mut index = panel.index.write().unwrap();
                *index = WordPressIndex::with_hook_cap(1);
                index.index_source(PathBuf::from("/p/p.php"), "<?php\ndo_action('zz_one');\n");
                index.index_source(extra.clone(), "<?php\ndo_action('zz_two');\n");
                assert_eq!(index.capped.len(), 1, "the file over the limit is recorded");
            }
            panel.index_changed(cx);
        });
        assert!(a11y_tree(cx).contains("Too many PHP files or hooks: the rest are not indexed."));

        // A later re-index that fits takes the notice away.
        change_index(&fixture.panel, cx, |index| {
            index.remove_file(Path::new("/p/p.php"));
            index.index_source(extra.clone(), "<?php\ndo_action('zz_two');\n");
            assert_eq!(index.capped.len(), 0);
        });
        a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-wp-cap").is_none());

        change_index(&fixture.panel, cx, |index| {
            index.index_source(PathBuf::from("/p/p.php"), "<?php\ndo_action('zz_one');\n");
            assert_eq!(index.over_hook_cap.len(), 1);
            index.remove_dir(Path::new("/p"));
            assert_eq!(index.over_hook_cap.len(), 0);
        });
    }

    #[gpui::test]
    async fn the_empty_card_is_in_the_middle(cx: &mut TestAppContext) {
        let (panel, cx) = bare(WordPressIndex::new(), DockPosition::Right, cx);
        a11y_tree(cx);
        let card = cx.debug_bounds("zenith-wp-empty").expect("card");
        let list = cx.debug_bounds("zenith-wp-list").expect("list");
        assert!(
            (card.center().y - list.center().y).abs() < px(2.),
            "{card:?} in {list:?}"
        );
        drop(panel);
    }

    #[gpui::test]
    async fn muted_text_on_the_selected_row_is_made_readable(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        a11y_tree(cx);
        fixture.panel.read_with(cx, |panel, _| {
            let colors = panel.quiet_colors.borrow();
            assert!(
                matches!(colors.get(&0), Some(Color::Custom(_))),
                "{colors:?}"
            );
        });
    }

    #[gpui::test]
    async fn the_chips_wrap_in_a_narrow_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        change_index(&fixture.panel, cx, |index| {
            for file in 0..2 {
                let source: String = (0..6_000)
                    .map(|n| format!("do_action('gen_{file}_{n}');\n"))
                    .collect();
                index.index_source(
                    PathBuf::from(format!("/p/g{file}.php")),
                    &format!("<?php\n{source}"),
                );
            }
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

        let tree = a11y_tree(cx);
        for text in [
            "All 12,020",
            "Actions 12,014",
            "2 of 12,020 hooks · 3 files",
        ] {
            assert!(tree.contains(text), "{text}");
        }
        let panel = cx.debug_bounds("zenith-wp-header").expect("header");
        assert!(panel.size.width <= px(240.), "{:?}", panel.size.width);
        for chip in [
            "zenith-wp-chip-all",
            "zenith-wp-chip-actions",
            "zenith-wp-chip-filters",
        ] {
            let bounds = cx.debug_bounds(chip).expect(chip);
            assert!(bounds.right() <= panel.right(), "{chip}: {bounds:?}");
        }
        let first = cx.debug_bounds("zenith-wp-chip-all").expect("All");
        let last = cx.debug_bounds("zenith-wp-chip-filters").expect("Filters");
        assert!(last.top() >= first.bottom(), "they did not wrap");
    }

    /// Writes `zenith.wordpress.dock` into the user settings, as an edited settings file would.
    fn set_dock(dock: DockPosition, cx: &mut App) {
        let dock = match dock {
            DockPosition::Left => settings::DockPosition::Left,
            DockPosition::Bottom => settings::DockPosition::Bottom,
            DockPosition::Right => settings::DockPosition::Right,
        };
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .wordpress
                    .get_or_insert_default()
                    .dock = Some(dock);
            });
        });
    }

    /// The dock that holds the panel, and the panel's own word for it.
    fn docked(fixture: &Fixture, cx: &mut VisualTestContext) -> (Vec<DockPosition>, DockPosition) {
        let holding = fixture.workspace.read_with(cx, |workspace, cx| {
            [
                DockPosition::Left,
                DockPosition::Bottom,
                DockPosition::Right,
            ]
            .into_iter()
            .filter(|position| {
                let dock = workspace.dock_at_position(*position);
                dock.read(cx).panel::<WpHooksPanel>().is_some()
            })
            .collect()
        });
        let said = fixture
            .panel
            .update_in(cx, |panel, window, cx| Panel::position(&*panel, window, cx));
        (holding, said)
    }

    /// The middle of the node with this accessible name.
    fn node_center(cx: &mut VisualTestContext, label: &str) -> gpui::Point<Pixels> {
        a11y_tree(cx);
        cx.update(|window, _| {
            let scale = f64::from(window.scale_factor());
            let update = window.last_a11y_tree_update().expect("a tree");
            let bounds = update
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .and_then(|(_, node)| node.bounds())
                .expect("a node with that name");
            gpui::point(
                px(((bounds.x0 + bounds.x1) / 2. / scale) as f32),
                px(((bounds.y0 + bounds.y1) / 2. / scale) as f32),
            )
        })
    }

    #[test]
    fn the_dock_setting_is_read_and_defaults_to_the_right() {
        let mut content = settings::SettingsContent::default();
        assert_eq!(
            WordPressSettings::from_settings(&content).dock,
            DockPosition::Right
        );
        content
            .zenith
            .get_or_insert_default()
            .wordpress
            .get_or_insert_default()
            .dock = Some(settings::DockPosition::Left);
        assert_eq!(
            WordPressSettings::from_settings(&content).dock,
            DockPosition::Left
        );
    }

    #[gpui::test]
    async fn the_panel_follows_a_changed_dock_setting(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Right], DockPosition::Right)
        );
        cx.update(|_, cx| set_dock(DockPosition::Left, cx));
        cx.run_until_parked();
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Left], DockPosition::Left)
        );
    }

    #[gpui::test]
    async fn choosing_the_bottom_dock_saves_it_and_moves_the_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.set_position(DockPosition::Bottom, window, cx);
        });
        cx.run_until_parked();
        let fs = fixture
            .workspace
            .read_with(cx, |workspace, _| workspace.app_state().fs.clone());
        let file = fs
            .as_fake()
            .files()
            .into_iter()
            .find(|path| path.ends_with("settings.json"))
            .expect("a settings file");
        let saved = fs.load(&file).await.unwrap();
        assert!(saved.contains("\"wordpress\""), "{saved}");
        assert!(saved.contains("\"dock\": \"bottom\""), "{saved}");
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Bottom], DockPosition::Bottom)
        );
    }

    #[gpui::test]
    async fn move_to_offers_the_three_docks(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        let options = node_center(cx, "Options");
        cx.simulate_click(options, gpui::Modifiers::none());
        cx.run_until_parked();
        a11y_tree(cx);
        cx.run_until_parked();
        // Its submenu opens under the pointer.
        let move_to = node_center(cx, "Move to");
        cx.simulate_mouse_move(move_to, None, gpui::Modifiers::none());
        cx.run_until_parked();
        a11y_tree(cx);
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        for dock in ["Left Top", "Left Bottom", "Right Top"] {
            assert!(tree.contains(dock), "{dock}: {tree}");
        }
    }

    #[gpui::test]
    async fn enter_on_the_options_button_opens_its_menu(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
        for _ in 0..30 {
            if focused_label(cx) == "Options" {
                break;
            }
            cx.update(|window, cx| window.focus_prev(cx));
        }
        assert_eq!(focused_label(cx), "Options");
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        assert!(a11y_tree(cx).contains("Move to"));
        // The selected hook was not expanded.
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
    }

    #[gpui::test]
    async fn open_file_leaves_alone_what_is_not_a_file(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        // A file in the project's file system, a folder on the disk, which is where it is checked.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("planted.php");
        std::fs::create_dir(&path).unwrap();
        let fs = fixture
            .workspace
            .read_with(cx, |workspace, _| workspace.app_state().fs.clone());
        fs.as_fake()
            .insert_tree(dir.path(), serde_json::json!({ "planted.php": "<?php\n" }))
            .await;
        fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.open_unread(path, window, cx));
        cx.run_until_parked();
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_none());
        });
    }

    #[gpui::test]
    fn a_file_nothing_can_open_has_no_open_button(cx: &mut TestAppContext) {
        let mut index = index_of(&[("/p/p.php", "<?php\ndo_action('zz');\n")]);
        index.mark_unread(PathBuf::from("/p/big.php"));
        let (panel, cx) = bare(index, DockPosition::Right, cx);
        panel.update_in(cx, |panel, window, cx| {
            window.focus(&panel.list_focus, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.focus_prev(cx));
        cx.update(|window, cx| window.focus_prev(cx));
        assert_eq!(focused_label(cx), "Open file");

        change_index(&panel, cx, |index| {
            index.unopenable.insert(PathBuf::from("/p/big.php"));
        });
        assert!(cx.debug_bounds("zenith-wp-unread").is_some());
        assert!(cx.debug_bounds("zenith-wp-open").is_none());
        assert!(panel.update_in(cx, |panel, window, _| panel.list_focus.is_focused(window)));
    }

    #[gpui::test]
    fn the_keyboard_goes_to_the_list_when_the_last_file_goes(cx: &mut TestAppContext) {
        let index = index_of(&[("/p/p.php", "<?php\ndo_action('zz');\n")]);
        let (panel, cx) = bare(index, DockPosition::Right, cx);
        panel.update_in(cx, |panel, window, cx| {
            let filter = panel.filter.clone().expect("a filter field");
            window.focus(&filter.focus_handle(cx), cx);
        });
        cx.run_until_parked();

        change_index(&panel, cx, |index| index.remove_file(Path::new("/p/p.php")));
        assert!(panel.update_in(cx, |panel, window, _| panel.list_focus.is_focused(window)));
    }

    #[gpui::test]
    async fn enter_works_after_a_click_on_the_error_card(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        open_panel(&fixture, cx);
        change_index(&fixture.panel, cx, |index| {
            index.mark_unread(PathBuf::from("/p/big.php"))
        });
        let card = cx.debug_bounds("zenith-wp-unread").expect("the card");
        cx.simulate_click(
            card.origin + gpui::point(px(20.), px(20.)),
            gpui::Modifiers::none(),
        );
        assert!(fixture.panel.update_in(cx, |panel, window, _| {
            panel.error_focus.is_focused(window)
        }));
        cx.simulate_keystrokes("down enter");
        assert_eq!(selected(&fixture, cx), (Some(1), 3));

        // Enter on a button of the card is still the button's.
        let pressed = std::rc::Rc::new(std::cell::Cell::new(false));
        cx.update(|_, cx| {
            let pressed = pressed.clone();
            cx.subscribe(&fixture.panel, move |_, _: &ReindexRequested, _| {
                pressed.set(true)
            })
            .detach();
        });
        for _ in 0..30 {
            if focused_label(cx) == "Re-index" {
                break;
            }
            cx.update(|window, cx| window.focus_next(cx));
        }
        assert_eq!(focused_label(cx), "Re-index");
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        assert!(pressed.get());
        assert_eq!(selected(&fixture, cx), (Some(1), 3));
    }

    #[gpui::test]
    fn the_badges_of_the_selected_row_are_drawn_readable_on_it(cx: &mut TestAppContext) {
        let index = index_of(&[(
            "/p/p.php",
            "<?php\nadd_action('zz', 'f', 20);\ndo_action('zz');\ndo_action(\"save_{$type}\");\n",
        )]);
        let (panel, cx) = bare(index, DockPosition::Right, cx);
        cx.update(|_, cx| {
            // A selection the badges' own colours do not read on.
            let mut theme = (**cx.theme()).clone();
            theme.styles.colors.ghost_element_selected = gpui::hsla(0., 0., 0.45, 1.);
            theme.styles.status.success_background = gpui::transparent_black();
            theme.styles.status.hint_background = gpui::transparent_black();
            theme::GlobalTheme::update_theme(cx, Arc::new(theme));
        });
        panel.update(cx, |panel, cx| {
            panel.expanded_hooks.insert("zz".to_string());
            panel.build_rows(None);
            cx.notify();
        });
        cx.run_until_parked();

        // Each badge with the row that has it: a hook's kind and count, a pattern's mark, a
        // listener's priority.
        let drawn = panel.read_with(cx, |panel, _| {
            let mut drawn = Vec::new();
            for (ix, row) in panel.rows.iter().enumerate() {
                match row {
                    Row::Hook(hook) => {
                        let hook = &panel.hooks[*hook];
                        let tone = match hook.kind {
                            HookKind::Action => Tone::Ok,
                            HookKind::Filter => Tone::Info,
                        };
                        if hook.name == "zz" {
                            drawn.push((ix, "A".to_string(), Some(tone)));
                            drawn.push((ix, uses_text(hook), None));
                        } else if hook.pattern {
                            drawn.push((ix, "pattern".to_string(), Some(Tone::Neutral)));
                        }
                    }
                    Row::Listener { more: 0, .. } => {
                        drawn.push((ix, "p20".to_string(), Some(Tone::Neutral)));
                    }
                    _ => {}
                }
            }
            drawn
        });
        assert_eq!(drawn.len(), 4, "{drawn:?}");
        for (ix, label, tone) in drawn {
            panel.update(cx, |panel, cx| {
                panel.selected = Some(ix);
                cx.notify();
            });
            cx.run_until_parked();
            let ink = cx.update(|_, cx| match tone {
                Some(tone) => tone.colors_on_row(cx.theme(), true).1,
                // The count's own two colours.
                None => {
                    let theme = cx.theme();
                    let wash = theme.status().hint_background;
                    T::readable_on_row(theme, theme.colors().text_muted, wash, true)
                }
            });
            let plain = cx.update(|_, cx| match tone {
                Some(tone) => tone.colors(cx.theme()).1,
                None => cx.theme().colors().text_muted,
            });
            assert_ne!(ink, plain, "{label}");
            let selector = Box::leak(zenith_ui::badge_ink(&label, ink).into_boxed_str());
            assert!(cx.debug_bounds(selector).is_some(), "{label}");
        }
    }
}
