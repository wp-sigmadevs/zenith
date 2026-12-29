use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    IntoElement, ParentElement, Pixels, Render, Role, ScrollStrategy, SharedString, Styled,
    Subscription, UniformListScrollHandle, WeakEntity, Window, px, uniform_list,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use ui::prelude::*;
use ui::{Color, IconName, Label, LabelCommon};
use util::ResultExt as _;
use workspace::dock::{DockPosition, Panel, PanelEvent};
use workspace::{OpenOptions, Workspace};
use zenith_ui::{
    Badge, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt as _, Pill, TextField,
    Tone, ToolFooter, ToolWindowHeader, ZButton, ZButtonVariant, tokens as T, tool_chevron,
    tool_columns, tool_row,
};

use super::{AppRoute, AppRouterKind, NextJsIndex};

gpui::actions!(
    zenith_nextjs,
    [
        /// Toggles focus on the Next.js panel.
        ToggleNextJsPanel,
        /// Shows every App Router file in the Next.js panel.
        ShowAllRoutes,
        /// Shows only the pages in the Next.js panel.
        ShowPages,
        /// Shows only the route handlers (API routes) in the Next.js panel.
        ShowRouteHandlers,
        /// Switches the Next.js panel to the previous filter.
        PreviousFilter,
        /// Switches the Next.js panel to the next filter.
        NextFilter
    ]
);

/// Which kinds of file the panel lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextJsFilter {
    All,
    Pages,
    RouteHandlers,
}

impl NextJsFilter {
    const ORDER: [Self; 3] = [Self::All, Self::Pages, Self::RouteHandlers];

    /// Whether a file of `kind` is a row of the tree under this filter.
    fn lists(self, kind: AppRouterKind) -> bool {
        match self {
            Self::All => matches!(kind, AppRouterKind::Page | AppRouterKind::RouteHandler),
            Self::Pages => kind == AppRouterKind::Page,
            Self::RouteHandlers => kind == AppRouterKind::RouteHandler,
        }
    }

    /// The next (or previous) filter; the ends wrap round.
    fn step(self, forward: bool) -> Self {
        let n = Self::ORDER.len();
        let ix = Self::ORDER.iter().position(|f| *f == self).unwrap_or(0);
        Self::ORDER[(if forward { ix + 1 } else { ix + n - 1 }) % n]
    }
}

/// The panel's "Re-scan" button was pressed.
pub struct RescanRequested;

/// What the list needs of one route, worked out when the index changes.
struct RouteText {
    /// The file from its app folder on, as `app/about/page.tsx`.
    app_path: String,
    /// The route groups in its folders, as `(marketing)`; empty without one.
    group: String,
    /// The parallel-route slots in its folders, as `@modal`; empty without one.
    slot: String,
    /// What the filter text is matched against, lowercased.
    search: String,
}

impl RouteText {
    fn new(route: &AppRoute) -> Self {
        let relative = route
            .file_path
            .strip_prefix(&route.app_root)
            .unwrap_or(&route.file_path);
        let folders = |keep: fn(&str) -> bool| {
            relative
                .parent()
                .into_iter()
                .flat_map(Path::components)
                .map(|part| part.as_os_str().to_string_lossy())
                .filter(|part| keep(part))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let group = folders(|part| part.starts_with('(') && part.ends_with(')'));
        let slot = folders(|part| part.starts_with('@'));
        let below_src = route
            .app_root
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "src");
        let app_path = format!(
            "{}{}/{}",
            if below_src { "src/" } else { "" },
            file_name(&route.app_root),
            relative.to_string_lossy().replace('\\', "/")
        );
        let search = format!(
            "{}\n{app_path}\n{}",
            route.url_path,
            route.http_methods.join(" ")
        )
        .to_lowercase();
        Self {
            app_path,
            group,
            slot,
            search,
        }
    }
}

/// The layout, loading and error files beside a page or route handler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Beside {
    layout: bool,
    loading: bool,
    error: bool,
}

/// One selectable line: a page or route handler in the tree, or a file under "Layouts and
/// boundaries".
pub(crate) struct Row {
    /// Position in `routes`.
    route: usize,
    depth: usize,
    /// `None` without children.
    expanded: Option<bool>,
    /// `false` for a line kept only because a line below it matches the filter text.
    matched: bool,
    boundary: bool,
    beside: Beside,
}

/// One 24 px line of the list: a section head, or a line of `rows`.
enum Item {
    Head {
        text: SharedString,
        spoken: SharedString,
    },
    Row(usize),
}

fn url_segments(url_path: &str) -> Vec<&str> {
    url_path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect()
}

pub struct NextJsPanel {
    /// The root's, so the panel counts as focused from every control in it.
    focus_handle: FocusHandle,
    /// The list's, where the keyboard goes when the panel is focused.
    list_focus: FocusHandle,
    pub(crate) index: Arc<RwLock<NextJsIndex>>,
    filter: NextJsFilter,
    workspace: WeakEntity<Workspace>,
    /// Every file of the index, by app folder and then URL segments, so a route's children
    /// follow it. Rebuilt when the index changes, not per frame.
    routes: Vec<AppRoute>,
    /// One per entry of `routes`.
    texts: Vec<RouteText>,
    pages: usize,
    handlers: usize,
    /// The selectable lines that pass the filter.
    pub(crate) rows: Vec<Row>,
    /// `rows` with the section heads between them.
    items: Vec<Item>,
    /// Where each line of `rows` is in `items`.
    item_of_row: Vec<usize>,
    /// Folded routes, by app folder and URL.
    collapsed: HashSet<(PathBuf, String)>,
    query: String,
    /// The keyboard-selected line of `rows`.
    selected: Option<usize>,
    scroll_handle: UniformListScrollHandle,
    /// Made on the first render, which has the window a text field needs.
    filter_field: Option<Entity<TextField>>,
    _filter_changed: Option<Subscription>,
    /// Made on the first render, as the field is.
    forward_focus: Option<Subscription>,
}

impl NextJsPanel {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        index: Arc<RwLock<NextJsIndex>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self {
            focus_handle: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            index,
            filter: NextJsFilter::All,
            workspace,
            routes: Vec::new(),
            texts: Vec::new(),
            pages: 0,
            handlers: 0,
            rows: Vec::new(),
            items: Vec::new(),
            item_of_row: Vec::new(),
            collapsed: HashSet::new(),
            query: String::new(),
            selected: None,
            scroll_handle: UniformListScrollHandle::new(),
            filter_field: None,
            _filter_changed: None,
            forward_focus: None,
        };
        panel.reload();
        panel
    }

    /// The index changed (the indexer finished a round): take its routes again.
    pub(crate) fn index_changed(&mut self, cx: &mut Context<Self>) {
        self.reload();
        cx.notify();
    }

    fn reload(&mut self) {
        let selected = self.selected_key();
        let mut routes = read_index(&self.index).routes_sorted();
        // Cached: splitting the URL in a comparator would allocate on every comparison.
        routes.sort_by_cached_key(|route| {
            let segments: Vec<String> = url_segments(&route.url_path)
                .into_iter()
                .map(str::to_string)
                .collect();
            // A slot has the URL of the page it is shown in: before that page, so that the page
            // comes last and has the children.
            let in_slot = RouteText::new(route).slot.is_empty();
            (
                route.app_root.clone(),
                segments,
                in_slot,
                route.file_path.clone(),
            )
        });
        self.texts = routes.iter().map(RouteText::new).collect();
        let count = |kind: AppRouterKind| routes.iter().filter(|route| route.kind == kind).count();
        self.pages = count(AppRouterKind::Page);
        self.handlers = count(AppRouterKind::RouteHandler);
        self.routes = routes;
        self.build_rows(selected);
    }

    pub fn set_filter(&mut self, filter: NextJsFilter, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.filter = filter;
            let selected = self.selected_key();
            self.build_rows(selected);
        }
        cx.notify();
    }

    fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.query != query {
            let selected = self.selected_key();
            self.query = query.to_string();
            self.build_rows(selected);
            cx.notify();
        }
    }

    /// Who the selected line is (its file, which only one line has), so the selection can
    /// follow it when `rows` changes.
    fn selected_key(&self) -> Option<PathBuf> {
        let row = self.rows.get(self.selected?)?;
        Some(self.routes[row.route].file_path.clone())
    }

    /// The pages and route handlers as a tree, in list order. A route's parents are the routes
    /// of the same app folder whose URL begins its URL; `query` (lowercased) keeps the matches
    /// and their parents and overrides folding.
    fn tree_rows(&self, query: &str) -> Vec<Row> {
        struct Node<'a> {
            route: usize,
            segments: Vec<&'a str>,
            parent: Option<usize>,
            depth: usize,
        }

        let mut beside: HashMap<&Path, Beside> = HashMap::new();
        for route in &self.routes {
            let Some(folder) = route.file_path.parent() else {
                continue;
            };
            match route.kind {
                AppRouterKind::Layout => beside.entry(folder).or_default().layout = true,
                AppRouterKind::Loading => beside.entry(folder).or_default().loading = true,
                AppRouterKind::Error => beside.entry(folder).or_default().error = true,
                _ => {}
            }
        }

        let mut nodes: Vec<Node> = Vec::new();
        // The nodes above the current one, outermost first.
        let mut above: Vec<usize> = Vec::new();
        for (ix, route) in self.routes.iter().enumerate() {
            if !self.filter.lists(route.kind) {
                continue;
            }
            let segments = url_segments(&route.url_path);
            while let Some(&top) = above.last() {
                let node = &nodes[top];
                if self.routes[node.route].app_root == route.app_root
                    && segments.starts_with(&node.segments)
                {
                    break;
                }
                above.pop();
            }
            // Two files with one URL are siblings; the last, next to them, holds the children.
            let twin = above
                .last()
                .copied()
                .filter(|&top| nodes[top].segments == segments);
            let (parent, depth) = match (twin, above.last()) {
                (Some(twin), _) => (nodes[twin].parent, nodes[twin].depth),
                (None, Some(&top)) => (Some(top), nodes[top].depth + 1),
                (None, None) => (None, 0),
            };
            if twin.is_some() {
                above.pop();
            }
            above.push(nodes.len());
            nodes.push(Node {
                route: ix,
                segments,
                parent,
                depth,
            });
        }

        let fold_key = |node: &Node| {
            let route = &self.routes[node.route];
            (route.app_root.clone(), route.url_path.clone())
        };
        let matched: Vec<bool> = nodes
            .iter()
            .map(|node| self.texts[node.route].search.contains(query))
            .collect();
        let mut shown = matched.clone();
        if query.is_empty() {
            for ix in 0..nodes.len() {
                let visible = nodes[ix].parent.is_none_or(|parent| {
                    shown[parent] && !self.collapsed.contains(&fold_key(&nodes[parent]))
                });
                shown[ix] = visible;
            }
        } else {
            // A parent is listed before its children.
            for ix in (0..nodes.len()).rev() {
                if shown[ix]
                    && let Some(parent) = nodes[ix].parent
                {
                    shown[parent] = true;
                }
            }
        }
        let mut has_children = vec![false; nodes.len()];
        for (ix, node) in nodes.iter().enumerate() {
            if let Some(parent) = node.parent
                && (query.is_empty() || shown[ix])
            {
                has_children[parent] = true;
            }
        }

        nodes
            .iter()
            .enumerate()
            .filter(|(ix, _)| shown[*ix])
            .map(|(ix, node)| Row {
                route: node.route,
                depth: node.depth,
                expanded: has_children[ix]
                    .then(|| !query.is_empty() || !self.collapsed.contains(&fold_key(node))),
                matched: matched[ix],
                boundary: false,
                beside: self.routes[node.route]
                    .file_path
                    .parent()
                    .and_then(|folder| beside.get(folder).copied())
                    .unwrap_or_default(),
            })
            .collect()
    }

    /// Rebuilds `rows`, then selects `selected` again: its own line, else (it is gone) the old
    /// position kept within the list, else (there was none) the first row, so Enter works on
    /// arrival. With filter text the selection is a match, not a parent kept for one.
    fn build_rows(&mut self, selected: Option<PathBuf>) {
        let query = self.query.to_lowercase();
        let mut rows = self.tree_rows(&query);
        let tree_len = rows.len();
        if self.filter == NextJsFilter::All {
            rows.extend(
                self.routes
                    .iter()
                    .enumerate()
                    .filter(|(ix, route)| {
                        !self.filter.lists(route.kind) && self.texts[*ix].search.contains(&query)
                    })
                    .map(|(ix, _)| Row {
                        route: ix,
                        depth: 0,
                        expanded: None,
                        matched: true,
                        boundary: true,
                        beside: Beside::default(),
                    }),
            );
        }

        let mut items = Vec::new();
        let mut item_of_row = Vec::with_capacity(rows.len());
        for ix in 0..rows.len() {
            if ix == 0 && tree_len > 0 {
                items.push(Item::Head {
                    text: "APP/ · APP ROUTER".into(),
                    spoken: "app/ · App Router".into(),
                });
            }
            if ix == tree_len {
                let count = rows.len() - tree_len;
                items.push(Item::Head {
                    text: format!("LAYOUTS AND BOUNDARIES · {count}").into(),
                    spoken: format!("Layouts and boundaries · {count}").into(),
                });
            }
            item_of_row.push(items.len());
            items.push(Item::Row(ix));
        }

        let previous = self.selected;
        let mut next = selected
            .and_then(|key| {
                rows.iter()
                    .position(|row| self.routes[row.route].file_path == key)
            })
            .or_else(|| {
                let last = rows.len().checked_sub(1)?;
                Some(previous.map_or(0, |ix| ix.min(last)))
            });
        if !query.is_empty() && next.is_some_and(|ix| !rows[ix].matched) {
            next = rows.iter().position(|row| row.matched).or(next);
        }
        self.rows = rows;
        self.items = items;
        self.item_of_row = item_of_row;
        self.selected = next;
        if let Some(ix) = next.filter(|ix| Some(*ix) != previous) {
            self.scroll_to_row(ix);
        }
    }

    fn scroll_to_row(&self, ix: usize) {
        // The first line brings its section head with it.
        let item = if ix == 0 {
            0
        } else {
            self.item_of_row.get(ix).copied().unwrap_or(0)
        };
        self.scroll_handle
            .scroll_to_item(item, ScrollStrategy::Nearest);
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = Some(ix);
        self.scroll_to_row(ix);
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

    /// Folds or unfolds the line's children; nothing to do while filter text overrides folding.
    fn set_folded(&mut self, ix: usize, folded: bool, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix) else {
            return;
        };
        if !self.query.is_empty() || row.expanded.is_none() {
            return;
        }
        let route = &self.routes[row.route];
        let key = (route.app_root.clone(), route.url_path.clone());
        let changed = if folded {
            self.collapsed.insert(key)
        } else {
            self.collapsed.remove(&key)
        };
        if changed {
            let selected = self.selected_key();
            self.build_rows(selected);
            cx.notify();
        }
    }

    /// Left: an open route folds, any other line goes to its parent.
    fn select_parent(&mut self, _: &menu::SelectParent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else {
            return;
        };
        let Some(row) = self.rows.get(ix) else {
            return;
        };
        let depth = row.depth;
        if row.expanded == Some(true) && self.query.is_empty() {
            self.set_folded(ix, true, cx);
        } else if let Some(parent) = self.rows[..ix].iter().rposition(|row| row.depth < depth) {
            self.select(parent, cx);
        }
    }

    /// Right: a folded route unfolds, an open one goes to its first child.
    fn select_child(&mut self, _: &menu::SelectChild, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else {
            return;
        };
        match self.rows.get(ix).and_then(|row| row.expanded) {
            Some(false) => self.set_folded(ix, false, cx),
            Some(true) => self.select((ix + 1).min(self.rows.len().saturating_sub(1)), cx),
            None => {}
        }
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.selected {
            self.activate(ix, window, cx);
        }
    }

    /// The handler of a key that moves or opens rows. It passes the key on unless the list (or,
    /// with `from_filter`, the filter field) has focus, so Enter on a button presses the button.
    fn row_key<A: Action>(
        handler: fn(&mut Self, &A, &mut Window, &mut Context<Self>),
        from_filter: bool,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, action, window, cx| {
            if this.focus_handle.is_focused(window)
                || this.list_focus.is_focused(window)
                || (from_filter && this.filter_focused(window, cx))
            {
                handler(this, action, window, cx)
            } else {
                cx.propagate()
            }
        })
    }

    fn filter_focused(&self, window: &Window, cx: &App) -> bool {
        self.filter_field
            .as_ref()
            .is_some_and(|field| field.focus_handle(cx).is_focused(window))
    }

    /// Escape: in the filter field it clears the text, then goes to the list; elsewhere it
    /// hands the keyboard back to the editor.
    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = self.filter_field.clone()
            && self.filter_focused(window, cx)
        {
            if field.read(cx).text(cx).is_empty() {
                window.focus(&self.list_focus, cx);
            } else {
                field.update(cx, |field, cx| field.set_text("", window, cx));
            }
            return;
        }
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| workspace.focus_center_pane(window, cx));
        }
    }

    /// Enter or click: opens the row's file at the top.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix) else {
            return;
        };
        let path = self.routes[row.route].file_path.clone();
        self.select(ix, cx);
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| {
                workspace
                    .open_abs_path(path, OpenOptions::default(), window, cx)
                    .detach_and_log_err(cx);
            });
        }
    }

    /// A row's element id: the file is unique to the line, so two rows never share one.
    fn row_id(&self, ix: usize) -> SharedString {
        let route = &self.routes[self.rows[ix].route];
        format!("route-{}", route.file_path.display()).into()
    }

    /// What assistive technology reads for a row; the selection is said in words, not only by
    /// the row's colour.
    fn row_label(&self, ix: usize) -> String {
        let route = &self.routes[self.rows[ix].route];
        let methods = if route.http_methods.is_empty() {
            String::new()
        } else {
            format!(", methods {}", route.http_methods.join(" "))
        };
        let selected = if self.selected == Some(ix) {
            ", selected"
        } else {
            ""
        };
        format!(
            "{} {}{methods}, {}{selected}",
            kind_name(route.kind),
            route.url_path,
            file_name(&route.file_path)
        )
    }

    /// What a row shows beyond its name: the route group and the badges of the files beside it,
    /// or the path of a layout or boundary file.
    fn row_description(&self, ix: usize) -> Option<String> {
        let row = &self.rows[ix];
        let text = &self.texts[row.route];
        if row.boundary {
            return Some(text.app_path.clone());
        }
        let mut parts = Vec::new();
        if !text.group.is_empty() {
            parts.push(format!("group {}", text.group));
        }
        if !text.slot.is_empty() {
            parts.push(format!("slot {}", text.slot));
        }
        let beside: Vec<&str> = [
            (row.beside.layout, "layout"),
            (row.beside.loading, "loading"),
            (row.beside.error, "error boundary"),
        ]
        .into_iter()
        .filter_map(|(present, name)| present.then_some(name))
        .collect();
        if !beside.is_empty() {
            parts.push(format!("has {}", beside.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    /// The badges at the end of a row, left to right.
    fn badges(&self, ix: usize) -> Vec<(SharedString, Tone, Option<IconName>)> {
        let row = &self.rows[ix];
        let route = &self.routes[row.route];
        let error = || ("ERROR".into(), Tone::Error, Some(IconName::XCircle));
        let mut badges: Vec<(SharedString, Tone, Option<IconName>)> = Vec::new();
        if row.beside.loading {
            badges.push(("LOADING".into(), Tone::Neutral, None));
        }
        if row.beside.error {
            badges.push(error());
        }
        if row.beside.layout {
            badges.push(("LAYOUT".into(), Tone::Neutral, None));
        }
        match route.kind {
            AppRouterKind::Page => badges.push(("PAGE".into(), Tone::Neutral, None)),
            AppRouterKind::RouteHandler => {
                badges.extend(route.http_methods.iter().map(|method| {
                    let tone = match method.as_str() {
                        "GET" => Tone::Ok,
                        "POST" => Tone::Info,
                        "PUT" | "PATCH" => Tone::Warn,
                        "DELETE" => Tone::Error,
                        _ => Tone::Neutral,
                    };
                    (SharedString::from(method.clone()), tone, None)
                }));
                badges.push(("API".into(), Tone::Info, None));
            }
            AppRouterKind::Layout => badges.push(("LAYOUT".into(), Tone::Neutral, None)),
            AppRouterKind::Loading => badges.push(("LOADING".into(), Tone::Neutral, None)),
            AppRouterKind::Error => badges.push(error()),
            AppRouterKind::NotFound => badges.push(("404".into(), Tone::Warn, None)),
            AppRouterKind::Template => badges.push(("TEMPLATE".into(), Tone::Neutral, None)),
        }
        badges
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[ix];
        let route = &self.routes[row.route];
        let text = &self.texts[row.route];
        let selected = self.selected == Some(ix);
        let expanded = row.expanded;
        let description = self.row_description(ix);
        let chevron = match expanded {
            Some(expanded) => div()
                .id(("nextjs-chevron", ix))
                .flex_none()
                .debug_selector(move || format!("zenith-nextjs-chevron-{ix}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select(ix, cx);
                    this.set_folded(ix, expanded, cx);
                }))
                .child(tool_chevron(expanded))
                .into_any_element(),
            None => div().flex_none().w(px(12.)).into_any_element(),
        };
        let (name, group) = if row.boundary {
            (text.app_path.clone(), String::new())
        } else {
            let named = [text.group.as_str(), text.slot.as_str()];
            (route.url_path.clone(), named.join(" ").trim().to_string())
        };
        tool_row(self.row_id(ix), selected, cx)
            .pl(px(8. + 16. * row.depth as f32))
            .pr(px(10.))
            .role(Role::TreeItem)
            .aria_level(row.depth + 1)
            .aria_label(self.row_label(ix))
            .map(|element| match expanded {
                Some(expanded) => element.aria_expanded(expanded),
                None => element,
            })
            .when_some(description, |element, description| {
                element.aria_description(description)
            })
            .when(selected, |element| element.aria_active_descendant())
            .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
            .child(chevron)
            .child(
                // A share of the row that the badges cannot take, plus whatever they leave.
                h_flex()
                    .flex_basis(gpui::relative(0.35))
                    .flex_grow(1.)
                    .flex_shrink_0()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(6.))
                    .debug_selector(move || format!("zenith-nextjs-name-{ix}"))
                    .child(
                        div().min_w_0().child(
                            Label::new(name)
                                .size(LabelSize::Custom(T::FS_BASE))
                                .buffer_font(cx)
                                .truncate(),
                        ),
                    )
                    .when(!group.is_empty(), |element| {
                        element.child(
                            Label::new(group)
                                .size(LabelSize::Custom(T::FS_PILL))
                                .color(Color::Muted),
                        )
                    }),
            )
            .child(
                // Shrinks and clips; the row's label still says every badge.
                h_flex().min_w_0().overflow_hidden().gap(px(6.)).children(
                    self.badges(ix).into_iter().map(|(label, tone, icon)| {
                        let badge = Badge::new(label, tone);
                        div().flex_none().child(match icon {
                            Some(icon) => badge.icon(icon),
                            None => badge,
                        })
                    }),
                ),
            )
            .into_any_element()
    }

    fn render_item(&self, item_ix: usize, cx: &mut Context<Self>) -> AnyElement {
        match &self.items[item_ix] {
            Item::Head { text, spoken } => h_flex()
                .id(("nextjs-head", item_ix))
                .role(Role::Heading)
                .aria_label(spoken.clone())
                .w_full()
                .h(T::H_ROW)
                .pl(px(12.))
                .pr(px(10.))
                .text_size(T::FS_CAPS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().colors().text_muted)
                .child(text.clone())
                .into_any_element(),
            &Item::Row(ix) => div()
                .w_full()
                .h(T::H_ROW)
                .px(px(6.))
                .debug_selector(move || format!("zenith-nextjs-row-{ix}"))
                .child(self.render_row(ix, cx))
                .into_any_element(),
        }
    }

    fn filter_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextField> {
        if let Some(field) = &self.filter_field {
            return field.clone();
        }
        let field = cx.new(|cx| {
            TextField::search(window, cx, "Filter routes, files or methods")
                .aria_label("Filter routes, files or methods")
                .key_hint(&FocusFilter)
                .tab_index(0)
        });
        let panel = cx.weak_entity();
        let query = self.query.clone();
        let changed = field.update(cx, |field, cx| {
            // Before subscribing, so restoring the text is not taken for an edit.
            field.set_text(&query, window, cx);
            field.on_change(
                move |text, _, cx| {
                    panel
                        .update(cx, |panel, cx| panel.set_query(text, cx))
                        .log_err();
                },
                window,
                cx,
            )
        });
        self._filter_changed = Some(changed);
        self.filter_field = Some(field.clone());
        field
    }

    fn chip(
        &self,
        id: &'static str,
        label: String,
        filter: NextJsFilter,
        cx: &mut Context<Self>,
    ) -> Pill {
        let active = self.filter == filter;
        let pill = Pill::new(id, label)
            .selected(active)
            .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)));
        if active {
            pill.icon(IconName::Check)
        } else {
            pill
        }
    }

    /// Why the list has no lines.
    fn empty_text(&self) -> Option<SharedString> {
        if !self.rows.is_empty() {
            return None;
        }
        Some(if !self.query.is_empty() {
            format!("No routes match \"{}\"", self.query).into()
        } else if self.routes.is_empty() {
            "No app/ folder found".into()
        } else {
            match self.filter {
                NextJsFilter::All => "No routes found".into(),
                NextJsFilter::Pages => "No pages found".into(),
                NextJsFilter::RouteHandlers => "No API routes found".into(),
            }
        })
    }
}

fn route_count_text(count: usize) -> String {
    if count == 1 {
        "1 route".to_string()
    } else {
        format!("{count} routes")
    }
}

fn kind_name(kind: AppRouterKind) -> &'static str {
    match kind {
        AppRouterKind::Page => "Page",
        AppRouterKind::Layout => "Layout",
        AppRouterKind::Loading => "Loading",
        AppRouterKind::Error => "Error",
        AppRouterKind::RouteHandler => "API route",
        AppRouterKind::NotFound => "Not found",
        AppRouterKind::Template => "Template",
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Focusable for NextJsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<PanelEvent> for NextJsPanel {}

impl EventEmitter<RescanRequested> for NextJsPanel {}

impl Panel for NextJsPanel {
    fn persistent_name() -> &'static str {
        "NextJsPanel"
    }

    fn panel_key() -> &'static str {
        "nextjs_panel"
    }

    fn activation_focus_handle(&self, _cx: &App) -> FocusHandle {
        self.list_focus.clone()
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
        px(480.)
    }

    fn icon(&self, _window: &Window, _cx: &App) -> Option<IconName> {
        Some(IconName::Code)
    }

    fn icon_tooltip(&self, _window: &Window, _cx: &App) -> Option<&'static str> {
        Some("Next.js App Router")
    }

    fn toggle_action(&self) -> Box<dyn Action> {
        Box::new(ToggleNextJsPanel)
    }

    fn activation_priority(&self) -> u32 {
        ACTIVATION_PRIORITY
    }
}

impl Render for NextJsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.forward_focus.is_none() {
            // A click beside the controls focuses the root; the keys belong to the list.
            self.forward_focus =
                Some(cx.on_focus(&self.focus_handle, window, |this, window, cx| {
                    window.focus(&this.list_focus, cx)
                }));
        }
        let filter_field = self.filter_field(window, cx);
        // The filter keeps the keyboard while Up and Down move through the rows, and only a
        // node inside the focused one can stand in for it: the field says the selected row.
        let spoken = self
            .selected
            .filter(|_| self.filter_focused(window, cx))
            .map(|ix| self.row_label(ix).into());
        filter_field.update(cx, |field, cx| field.set_aria_description(spoken, cx));
        let total = self.pages + self.handlers;
        let list = match self.empty_text() {
            Some(text) => div()
                .id("nextjs-empty")
                .role(Role::Status)
                .aria_label(text.clone())
                .p_2()
                .child(Label::new(text).size(LabelSize::Small).color(Color::Muted))
                .into_any_element(),
            // Only the lines in view are built; an app can have thousands of files.
            None => uniform_list(
                "nextjs-rows",
                self.items.len(),
                cx.processor(|this, range: Range<usize>, _, cx| {
                    range.map(|ix| this.render_item(ix, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll_handle)
            .flex_1()
            .py(px(4.))
            .into_any_element(),
        };
        v_flex()
            .id("nextjs-panel")
            .key_context("NextJsPanel")
            .track_focus(&self.focus_handle)
            .on_action(Self::row_key(Self::select_next, true, cx))
            .on_action(Self::row_key(Self::select_previous, true, cx))
            .on_action(Self::row_key(Self::confirm, true, cx))
            .on_action(Self::row_key(Self::select_first, false, cx))
            .on_action(Self::row_key(Self::select_last, false, cx))
            .on_action(Self::row_key(Self::select_parent, false, cx))
            .on_action(Self::row_key(Self::select_child, false, cx))
            .on_action(cx.listener(Self::cancel))
            // The panel is not modal: Tab and Shift-Tab leave it at its ends.
            .on_action(cx.listener(|_, _: &FocusNextControl, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPreviousControl, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &FocusFilter, window, cx| {
                if let Some(field) = &this.filter_field {
                    window.focus(&field.focus_handle(cx), cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &ShowAllRoutes, _, cx| {
                    this.set_filter(NextJsFilter::All, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ShowPages, _, cx| this.set_filter(NextJsFilter::Pages, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowRouteHandlers, _, cx| {
                this.set_filter(NextJsFilter::RouteHandlers, cx)
            }))
            .on_action(cx.listener(|this, _: &PreviousFilter, _, cx| {
                this.set_filter(this.filter.step(false), cx)
            }))
            .on_action(cx.listener(|this, _: &NextFilter, _, cx| {
                this.set_filter(this.filter.step(true), cx)
            }))
            .size_full()
            .bg(cx.theme().colors().panel_background)
            .overflow_hidden()
            .child(
                div()
                    .debug_selector(|| "zenith-nextjs-header".into())
                    .child(
                        ToolWindowHeader::new("nextjs-header", "Next.js")
                            .on_hide(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close))),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .pt(px(8.))
                    .pb(px(6.))
                    .px(px(10.))
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(filter_field))
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(|| "zenith-nextjs-rescan".into())
                            .child(
                                ZButton::icon_only(
                                    "nextjs-rescan",
                                    IconName::RotateCw,
                                    "Re-scan",
                                    ZButtonVariant::Ghost,
                                )
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(RescanRequested))),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .pt(px(2.))
                    .pb(px(8.))
                    .px(px(10.))
                    .gap(px(6.))
                    .child(self.chip(
                        "nextjs-filter-all",
                        format!("All {total}"),
                        NextJsFilter::All,
                        cx,
                    ))
                    .child(self.chip(
                        "nextjs-filter-pages",
                        format!("Pages {}", self.pages),
                        NextJsFilter::Pages,
                        cx,
                    ))
                    .child(self.chip(
                        "nextjs-filter-apis",
                        format!("APIs {}", self.handlers),
                        NextJsFilter::RouteHandlers,
                        cx,
                    )),
            )
            .child(
                tool_columns(cx)
                    .child("ROUTE")
                    .child(div().flex_1())
                    .child("KIND"),
            )
            .child(
                v_flex()
                    .id("nextjs-list")
                    .role(Role::Tree)
                    .aria_label("App Router routes")
                    .track_focus(&self.list_focus)
                    .focus_ring_inset(cx)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(list),
            )
            .child(ToolFooter::new(route_count_text(total)).hint(["⏎"], "open file"))
    }
}

/// Dock panels need unique priorities (a debug build panics on a clash). Taken: 0 agent,
/// 1 project, 2 terminal, 3 git, 5 collab, 6 outline, 7 debugger, 8 todo, 9 problems,
/// 10 scratches, 11 WordPress hooks, 12 Laravel, 13 Next.js, 99 search, 200 workspace tests.
const ACTIVATION_PRIORITY: u32 = 13;

/// Reads the shared index; a lock poisoned by a panicked indexer still yields the last index
/// instead of panicking the render.
pub(crate) fn read_index<T>(index: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    index.read().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext, VisualTestContext};

    fn route(url: &str, kind: AppRouterKind, file: &str, methods: &[&str]) -> AppRoute {
        let app_root = if file.starts_with("/p/src/app/") {
            "/p/src/app"
        } else {
            "/p/app"
        };
        AppRoute {
            app_root: PathBuf::from(app_root),
            url_path: url.to_string(),
            kind,
            file_path: PathBuf::from(file),
            is_dynamic: false,
            dynamic_params: Vec::new(),
            http_methods: methods.iter().map(|m| m.to_string()).collect(),
        }
    }

    fn index_with(routes: Vec<AppRoute>) -> Arc<RwLock<NextJsIndex>> {
        let index = Arc::new(RwLock::new(NextJsIndex::new()));
        for route in routes {
            index.write().unwrap().insert(route);
        }
        index
    }

    /// Rows: / page, /about page, /api/hook route (GET, POST), then the layout file under
    /// "Layouts and boundaries".
    fn sample() -> Vec<AppRoute> {
        vec![
            route("/", AppRouterKind::Layout, "/p/app/layout.tsx", &[]),
            route("/", AppRouterKind::Page, "/p/app/page.tsx", &[]),
            route("/about", AppRouterKind::Page, "/p/app/about/page.tsx", &[]),
            route(
                "/api/hook",
                AppRouterKind::RouteHandler,
                "/p/app/api/hook/route.ts",
                &["GET", "POST"],
            ),
        ]
    }

    fn selected_file(panel: &NextJsPanel) -> Option<String> {
        panel
            .selected_key()
            .map(|key| key.to_string_lossy().into_owned())
    }

    #[gpui::test]
    fn test_nextjs_panel_state(cx: &mut App) {
        let panel =
            cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index_with(sample()), cx));
        panel.update(cx, |this, cx| {
            assert_eq!((this.filter, this.rows.len()), (NextJsFilter::All, 4));
            this.set_filter(NextJsFilter::Pages, cx);
            assert_eq!((this.filter, this.rows.len()), (NextJsFilter::Pages, 2));
            this.set_filter(NextJsFilter::RouteHandlers, cx);
            assert_eq!(this.rows.len(), 1);
            this.set_filter(NextJsFilter::All, cx);
            assert_eq!(this.rows.len(), 4);
        });
    }

    #[test]
    fn test_filters_cycle_both_ways() {
        use NextJsFilter::*;
        assert_eq!(All.step(true), Pages);
        assert_eq!(Pages.step(true), RouteHandlers);
        assert_eq!(RouteHandlers.step(true), All);
        assert_eq!(All.step(false), RouteHandlers);
        assert_eq!(RouteHandlers.step(false), Pages);
        assert_eq!(Pages.step(false), All);
    }

    #[gpui::test]
    fn test_first_row_is_selected_on_arrival_and_none_when_empty(cx: &mut App) {
        let index = index_with(Vec::new());
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.read_with(cx, |panel, _| assert_eq!(panel.selected, None));
        index.write().unwrap().insert(sample().remove(2));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.selected, Some(0));
            assert_eq!(
                selected_file(panel).as_deref(),
                Some("/p/app/about/page.tsx")
            );
        });
    }

    #[gpui::test]
    fn test_selection_follows_its_file_across_rebuilds(cx: &mut App) {
        let index = index_with(sample());
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.update(cx, |panel, _| {
            // Rows: / page, /about, /api/hook, the layout. Select /about.
            panel.selected = Some(1);
            assert_eq!(
                selected_file(panel).as_deref(),
                Some("/p/app/about/page.tsx")
            );
        });

        // A route sorting above it arrives: the selected row moves down by one.
        index
            .write()
            .unwrap()
            .insert(route("/a", AppRouterKind::Page, "/p/app/a/page.tsx", &[]));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.selected, Some(2));
            assert_eq!(
                selected_file(panel).as_deref(),
                Some("/p/app/about/page.tsx")
            );
        });

        // The filter hides rows and shows them again: the selection stays on its file.
        panel.update(cx, |panel, cx| {
            panel.set_filter(NextJsFilter::Pages, cx);
            assert_eq!((panel.rows.len(), panel.selected), (3, Some(2)));
            panel.set_filter(NextJsFilter::All, cx);
            assert_eq!((panel.rows.len(), panel.selected), (5, Some(2)));
        });

        // The selected file goes away: the position is kept within the list.
        index
            .write()
            .unwrap()
            .remove_file(Path::new("/p/app/about/page.tsx"));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.rows.len(), panel.selected), (4, Some(2)));
        });
    }

    #[gpui::test]
    fn test_two_files_with_one_url_are_both_listed_and_told_apart(cx: &mut App) {
        // `app/` and `src/app/` both give /about; the same name must not merge or share an id.
        let index = index_with(vec![
            route("/about", AppRouterKind::Page, "/p/app/about/page.tsx", &[]),
            route(
                "/about",
                AppRouterKind::Page,
                "/p/src/app/about/page.tsx",
                &[],
            ),
        ]);
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, _| {
            assert_eq!(panel.rows.len(), 2);
            assert_ne!(panel.row_id(0), panel.row_id(1));
            panel.selected = Some(1);
            assert_eq!(
                selected_file(panel).as_deref(),
                Some("/p/src/app/about/page.tsx")
            );
        });
    }

    #[gpui::test]
    fn test_row_labels_say_kind_methods_file_and_selection(cx: &mut App) {
        let panel =
            cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index_with(sample()), cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.row_label(0), "Page /, page.tsx, selected");
            assert_eq!(panel.row_label(1), "Page /about, page.tsx");
            assert_eq!(
                panel.row_label(2),
                "API route /api/hook, methods GET POST, route.ts"
            );
            assert_eq!(panel.row_label(3), "Layout /, layout.tsx");
        });
    }

    struct Fixture {
        workspace: Entity<Workspace>,
        panel: Entity<NextJsPanel>,
    }

    /// A workspace over `/p` with the panel added by hand and the keys a keymap file would
    /// give it. Rows: / page, /about page, /api/hook route, the layout.
    async fn fixture(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
        fixture_with(sample(), cx).await
    }

    async fn fixture_with(
        routes: Vec<AppRoute>,
        cx: &mut TestAppContext,
    ) -> (Fixture, &mut VisualTestContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            let panel = Some("NextJsPanel");
            cx.bind_keys([
                gpui::KeyBinding::new("down", menu::SelectNext, panel),
                gpui::KeyBinding::new("up", menu::SelectPrevious, panel),
                gpui::KeyBinding::new("enter", menu::Confirm, panel),
                gpui::KeyBinding::new("escape", menu::Cancel, panel),
                gpui::KeyBinding::new("left", menu::SelectParent, panel),
                gpui::KeyBinding::new("right", menu::SelectChild, panel),
            ]);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/p",
                serde_json::json!({
                    "app": {
                        "layout.tsx": "export default function L() {}\n",
                        "page.tsx": "export default function P() {}\n",
                        "about": { "page.tsx": "export default function A() {}\n" },
                        "api": { "hook": { "route.ts": "export async function GET() {}\n" } },
                    },
                }),
            )
            .await;
        let project = project::Project::test(app_state.fs.clone(), ["/p".as_ref()], cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            let weak = cx.entity().downgrade();
            let panel = cx.new(|cx| NextJsPanel::new(weak, index_with(routes), cx));
            workspace.add_panel(panel.clone(), window, cx);
            panel
        });
        (Fixture { workspace, panel }, cx)
    }

    fn state(
        fixture: &Fixture,
        cx: &mut VisualTestContext,
    ) -> (NextJsFilter, Option<usize>, usize) {
        fixture.panel.read_with(cx, |panel, _| {
            (panel.filter, panel.selected, panel.rows.len())
        })
    }

    fn active_file(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
        let editor = fixture
            .workspace
            .read_with(cx, |workspace, cx| {
                workspace.active_item_as::<editor::Editor>(cx)
            })
            .expect("a file is open");
        editor.read_with(cx, |editor, cx| {
            editor
                .buffer()
                .read(cx)
                .as_singleton()
                .and_then(|buffer| buffer.read(cx).file())
                .map(|file| file.path().as_unix_str().to_string())
                .unwrap_or_default()
        })
    }

    fn focus_panel(fixture: &Fixture, cx: &mut VisualTestContext) {
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<NextJsPanel>(window, cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn keyboard_selects_filters_opens_and_hands_back(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        // The toggle action puts the keyboard on the panel itself.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<NextJsPanel>(window, cx);
        });
        cx.run_until_parked();
        let focused = |cx: &mut VisualTestContext| {
            fixture
                .panel
                .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
        };
        assert!(focused(cx));

        // The first row is selected on arrival; the ends stop the selection.
        assert_eq!(state(&fixture, cx), (NextJsFilter::All, Some(0), 4));
        cx.simulate_keystrokes("down down down down down");
        assert_eq!(state(&fixture, cx).1, Some(3));
        cx.simulate_keystrokes("up up up up up");
        assert_eq!(state(&fixture, cx).1, Some(0));

        // Enter opens the file at the top.
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(active_file(&fixture, cx), "app/about/page.tsx");

        // Escape hands the keyboard to the editor.
        focus_panel(&fixture, cx);
        assert!(focused(cx));
        cx.simulate_keystrokes("escape");
        assert!(!focused(cx));

        // Left goes to the parent, then folds it; right unfolds it, then goes to the child.
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("left");
        assert_eq!(state(&fixture, cx), (NextJsFilter::All, Some(0), 4));
        cx.simulate_keystrokes("left");
        assert_eq!(state(&fixture, cx), (NextJsFilter::All, Some(0), 2));
        cx.simulate_keystrokes("right");
        assert_eq!(state(&fixture, cx), (NextJsFilter::All, Some(0), 4));
        cx.simulate_keystrokes("right");
        assert_eq!(state(&fixture, cx), (NextJsFilter::All, Some(1), 4));

        cx.dispatch_action(ShowRouteHandlers);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(active_file(&fixture, cx), "app/api/hook/route.ts");
    }

    #[gpui::test]
    async fn filter_actions_set_the_filter(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        cx.dispatch_action(ShowPages);
        assert_eq!(state(&fixture, cx).0, NextJsFilter::Pages);
        cx.dispatch_action(ShowRouteHandlers);
        assert_eq!(
            state(&fixture, cx),
            (NextJsFilter::RouteHandlers, Some(0), 1)
        );
        cx.dispatch_action(ShowAllRoutes);
        assert_eq!(state(&fixture, cx).0, NextJsFilter::All);
    }

    /// A click on a row that is no longer there (the list shrank) selects nothing.
    #[gpui::test]
    async fn activating_a_missing_row_changes_nothing(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.activate(99, window, cx);
        });
        assert_eq!(state(&fixture, cx), (NextJsFilter::All, Some(0), 4));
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
        const TAKEN_BY_OTHERS: [u32; 13] = [0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 99];
        assert!(!TAKEN_BY_OTHERS.contains(&ACTIVATION_PRIORITY));
        assert_ne!(ACTIVATION_PRIORITY, 200);
        assert_eq!(ACTIVATION_PRIORITY, 13);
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
            workspace.toggle_panel_focus::<NextJsPanel>(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(height(cx, "zenith-nextjs-row-0"), px(24.));
        assert_eq!(height(cx, "zenith-nextjs-header"), px(36.));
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

    fn page(url: &str, file: &str) -> AppRoute {
        route(url, AppRouterKind::Page, file, &[])
    }

    fn panel_for(routes: Vec<AppRoute>, cx: &mut App) -> Entity<NextJsPanel> {
        cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index_with(routes), cx))
    }

    fn lines(panel: &NextJsPanel) -> Vec<(String, usize)> {
        panel
            .rows
            .iter()
            .map(|row| (panel.routes[row.route].url_path.clone(), row.depth))
            .collect()
    }

    fn badge_texts(panel: &NextJsPanel, ix: usize) -> Vec<(String, Tone)> {
        panel
            .badges(ix)
            .into_iter()
            .map(|(label, tone, _)| (label.to_string(), tone))
            .collect()
    }

    fn heads(panel: &NextJsPanel) -> Vec<String> {
        panel
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Head { spoken, .. } => Some(spoken.to_string()),
                Item::Row(_) => None,
            })
            .collect()
    }

    #[gpui::test]
    fn test_routes_nest_under_their_parents_in_segment_order(cx: &mut App) {
        let panel = panel_for(
            vec![
                page("/blog-x", "/p/app/blog-x/page.tsx"),
                page("/blog/:slug", "/p/app/blog/[slug]/page.tsx"),
                page("/blog", "/p/app/blog/page.tsx"),
                route(
                    "/api/orders",
                    AppRouterKind::RouteHandler,
                    "/p/app/api/orders/route.ts",
                    &["GET", "PATCH", "DELETE"],
                ),
                page("/", "/p/app/page.tsx"),
            ],
            cx,
        );
        panel.read_with(cx, |panel, _| {
            let expected = [
                ("/", 0),
                ("/api/orders", 1),
                ("/blog", 1),
                ("/blog/:slug", 2),
                ("/blog-x", 1),
            ]
            .map(|(url, depth)| (url.to_string(), depth));
            assert_eq!(lines(panel), expected);
            assert_eq!(
                badge_texts(panel, 1),
                [
                    ("GET", Tone::Ok),
                    ("PATCH", Tone::Warn),
                    ("DELETE", Tone::Error),
                    ("API", Tone::Info)
                ]
                .map(|(label, tone)| (label.to_string(), tone))
            );
        });
    }

    #[gpui::test]
    fn test_a_slot_leaves_the_children_to_the_page(cx: &mut App) {
        let panel = panel_for(
            vec![
                page("/", "/p/app/(shop)/page.tsx"),
                page("/", "/p/app/@modal/page.tsx"),
                page("/about", "/p/app/about/page.tsx"),
            ],
            cx,
        );
        panel.read_with(cx, |panel, _| {
            let rows: Vec<_> = (0..panel.rows.len())
                .map(|ix| {
                    let row = &panel.rows[ix];
                    let path = panel.texts[row.route].app_path.as_str();
                    (path, row.depth, row.expanded, panel.row_description(ix))
                })
                .collect();
            assert_eq!(
                rows,
                [
                    ("app/@modal/page.tsx", 0, None, Some("slot @modal".into())),
                    (
                        "app/(shop)/page.tsx",
                        0,
                        Some(true),
                        Some("group (shop)".into())
                    ),
                    ("app/about/page.tsx", 1, None, None),
                ]
            );
        });
    }

    #[gpui::test]
    async fn left_and_right_go_past_a_slot_to_the_page(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            let slot = page("/", "/p/app/@modal/page.tsx");
            panel.index.write().unwrap().insert(slot);
            panel.index_changed(cx);
            panel.select(2, cx);
        });
        load_keymaps(cx);
        let selected = |cx: &mut VisualTestContext| {
            fixture
                .panel
                .read_with(cx, |panel, _| selected_file(panel).unwrap())
        };
        let child = selected(cx);
        cx.simulate_keystrokes("left");
        assert!(selected(cx).ends_with("/app/page.tsx"), "{}", selected(cx));
        cx.simulate_keystrokes("right");
        assert_eq!(selected(cx), child);
    }

    #[gpui::test]
    fn test_a_route_group_is_named_beside_its_url(cx: &mut App) {
        let panel = panel_for(
            vec![page("/pricing", "/p/app/(marketing)/pricing/page.tsx")],
            cx,
        );
        panel.read_with(cx, |panel, _| {
            assert_eq!(lines(panel), [("/pricing".to_string(), 0)]);
            assert_eq!(panel.texts[0].group, "(marketing)");
            assert_eq!(panel.texts[0].app_path, "app/(marketing)/pricing/page.tsx");
            assert_eq!(
                panel.row_description(0).as_deref(),
                Some("group (marketing)")
            );
        });
    }

    #[gpui::test]
    fn test_a_layout_is_a_badge_on_its_page_and_a_boundary_line(cx: &mut App) {
        let panel = panel_for(
            vec![
                page("/", "/p/src/app/page.tsx"),
                route("/", AppRouterKind::Layout, "/p/src/app/layout.tsx", &[]),
                route("/", AppRouterKind::Loading, "/p/src/app/loading.tsx", &[]),
                route("/", AppRouterKind::Error, "/p/src/app/error.tsx", &[]),
            ],
            cx,
        );
        panel.update(cx, |panel, cx| {
            assert_eq!(
                badge_texts(panel, 0),
                [
                    ("LOADING", Tone::Neutral),
                    ("ERROR", Tone::Error),
                    ("LAYOUT", Tone::Neutral),
                    ("PAGE", Tone::Neutral)
                ]
                .map(|(label, tone)| (label.to_string(), tone))
            );
            assert_eq!(
                panel.row_description(0).as_deref(),
                Some("has layout, loading, error boundary")
            );
            assert_eq!(panel.rows.len(), 4);
            assert_eq!(
                panel.row_description(1).as_deref(),
                Some("src/app/error.tsx")
            );
            assert_eq!(
                heads(panel),
                ["app/ · App Router", "Layouts and boundaries · 3"]
            );
            panel.set_filter(NextJsFilter::Pages, cx);
            assert_eq!(panel.rows.len(), 1);
            assert_eq!(heads(panel), ["app/ · App Router"]);
        });
    }

    #[gpui::test]
    fn test_filter_text_matches_methods_and_keeps_parents(cx: &mut App) {
        let panel = panel_for(sample(), cx);
        panel.update(cx, |panel, cx| {
            // A folded parent does not hide a match.
            panel.set_folded(0, true, cx);
            assert_eq!(panel.rows.len(), 2);
            panel.set_query("POST", cx);
            assert_eq!(
                lines(panel),
                [("/".to_string(), 0), ("/api/hook".to_string(), 1)]
            );
            // The match is selected, not the parent kept for it.
            assert_eq!(panel.selected, Some(1));
            assert_eq!(panel.rows[0].expanded, Some(true));
            panel.set_query("about/page", cx);
            assert_eq!(
                lines(panel),
                [("/".to_string(), 0), ("/about".to_string(), 1)]
            );
            panel.set_query("zz", cx);
            assert_eq!(
                panel.empty_text().as_deref(),
                Some("No routes match \"zz\"")
            );
            panel.set_query("", cx);
            assert_eq!(panel.rows.len(), 2);
        });
    }

    #[test]
    fn test_one_route_is_not_plural() {
        assert_eq!(route_count_text(0), "0 routes");
        assert_eq!(route_count_text(1), "1 route");
        assert_eq!(route_count_text(2), "2 routes");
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
        cx.run_until_parked();
    }

    /// Draws every view anew: a cached panel that is reused leaves its nodes out of the tree.
    fn draw_a11y(cx: &mut VisualTestContext) {
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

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

    /// What is spoken after the name of the focused node.
    fn focused_description(cx: &mut VisualTestContext) -> String {
        draw_a11y(cx);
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

    fn a11y_tree(cx: &mut VisualTestContext) -> String {
        draw_a11y(cx);
        cx.update(|window, _| window.debug_a11y_tree_json())
            .expect("a tree")
    }

    fn filter_focused(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
        fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.filter_focused(window, cx))
    }

    #[gpui::test]
    async fn tab_find_and_escape_work_with_the_shipped_keymaps(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        load_keymaps(cx);
        let find = if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        };

        assert_eq!(focused_label(cx), "Page /, page.tsx, selected");
        cx.simulate_keystrokes(find);
        cx.run_until_parked();
        assert!(filter_focused(&fixture, cx));
        assert!(focused_description(cx).starts_with("Page /, page.tsx, selected"));
        cx.simulate_keystrokes("down");
        assert!(!focused_description(cx).starts_with("Page /, page.tsx, selected"));
        cx.simulate_keystrokes("up");
        for expected in [
            "Re-scan",
            "All 3",
            "Pages 2",
            "APIs 1",
            "Page /, page.tsx, selected",
        ] {
            cx.simulate_keystrokes("tab");
            cx.run_until_parked();
            assert_eq!(focused_label(cx), expected);
        }

        // Down and Enter in the filter act on the list.
        cx.simulate_keystrokes(find);
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        assert_eq!(state(&fixture, cx).1, Some(1));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(active_file(&fixture, cx), "app/about/page.tsx");

        focus_panel(&fixture, cx);
        cx.simulate_keystrokes(find);
        cx.run_until_parked();
        cx.simulate_input("zz");
        cx.run_until_parked();
        assert_eq!(state(&fixture, cx).2, 0);
        // The chips count every route, not the filtered ones.
        assert!(a11y_tree(cx).contains("\"All 3\""));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(state(&fixture, cx).2, 4);
        assert!(filter_focused(&fixture, cx));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!filter_focused(&fixture, cx));
        assert!(
            fixture
                .panel
                .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
        );

        // Left folds the root by the shipped keymap.
        cx.simulate_keystrokes("up up up left");
        assert_eq!(state(&fixture, cx).2, 2);
    }

    #[gpui::test]
    async fn the_toggle_leaves_the_panel_from_the_filter_as_from_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();

        // What the toggle did: (focused the panel, dock open, the editor has the keyboard).
        let toggle = |cx: &mut VisualTestContext| {
            let did_focus = fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.toggle_panel_focus::<NextJsPanel>(window, cx)
            });
            cx.run_until_parked();
            let (open, in_editor) = fixture.workspace.update_in(cx, |workspace, window, cx| {
                let editor = workspace
                    .active_item_as::<editor::Editor>(cx)
                    .expect("a file is open");
                (
                    workspace.right_dock().read(cx).is_open(),
                    editor.focus_handle(cx).is_focused(window),
                )
            });
            (did_focus, open, in_editor)
        };

        focus_panel(&fixture, cx);
        let from_list = toggle(cx);
        assert_eq!((from_list.0, from_list.2), (false, true));

        focus_panel(&fixture, cx);
        cx.dispatch_action(FocusFilter);
        cx.run_until_parked();
        assert!(filter_focused(&fixture, cx));
        assert_eq!(toggle(cx), from_list);

        // Focus on the panel's root goes on to the list.
        focus_panel(&fixture, cx);
        fixture.panel.update_in(cx, |panel, window, cx| {
            window.focus(&panel.focus_handle, cx);
        });
        cx.run_until_parked();
        assert!(
            fixture
                .panel
                .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
        );
    }

    #[gpui::test]
    async fn one_route_is_spoken_in_the_singular_and_the_panel_opens_480_px_wide(
        cx: &mut TestAppContext,
    ) {
        let (fixture, cx) = fixture_with(vec![page("/about", "/p/app/about/page.tsx")], cx).await;
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"1 route\""), "{tree}");
        assert!(tree.contains("\"app/ · App Router\""), "{tree}");
        let width = fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.default_size(window, cx));
        assert_eq!(width, px(480.));
    }

    #[gpui::test]
    async fn a_click_on_the_chevron_folds_without_opening_the_file(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        let chevron = cx
            .debug_bounds("zenith-nextjs-chevron-0")
            .expect("the root has a chevron");
        cx.simulate_click(chevron.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(state(&fixture, cx).2, 2);
        assert!(fixture.workspace.read_with(cx, |workspace, cx| {
            workspace.active_item_as::<editor::Editor>(cx).is_none()
        }));
    }

    #[gpui::test]
    async fn badges_leave_the_url_a_readable_share(cx: &mut TestAppContext) {
        let handler = |url: &str, file: &str, methods: &[&str]| {
            route(url, AppRouterKind::RouteHandler, file, methods)
        };
        let beside = |kind: AppRouterKind, file: &str| route("/shop", kind, file, &[]);
        let routes = vec![
            handler(
                "/api/orders",
                "/p/app/api/orders/route.ts",
                &["GET", "POST", "PUT", "PATCH", "DELETE"],
            ),
            handler(
                "/api/orders/:id",
                "/p/app/api/orders/[id]/route.ts",
                &["GET", "PUT", "PATCH", "DELETE"],
            ),
            page("/shop", "/p/app/shop/page.tsx"),
            beside(AppRouterKind::Loading, "/p/app/shop/loading.tsx"),
            beside(AppRouterKind::Error, "/p/app/shop/error.tsx"),
            beside(AppRouterKind::Layout, "/p/app/shop/layout.tsx"),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        for width in [360., 240.] {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.right_dock().update(cx, |dock, cx| {
                    dock.resize_panel_sizes(Some(px(width)), None, window, cx)
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            for (row, name) in [
                ("zenith-nextjs-row-0", "zenith-nextjs-name-0"),
                ("zenith-nextjs-row-1", "zenith-nextjs-name-1"),
                ("zenith-nextjs-row-2", "zenith-nextjs-name-2"),
            ] {
                let row = cx.debug_bounds(row).expect(row).size.width;
                let name = cx.debug_bounds(name).expect(name).size.width;
                assert!(row <= px(width), "{row:?} at {width}");
                assert!(name >= row * 0.25, "{name:?} of {row:?} at {width}");
            }
        }
    }

    #[gpui::test]
    async fn one_badge_leaves_the_url_the_rest_of_the_row(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(vec![page("/about", "/p/app/about/page.tsx")], cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        let name = cx.debug_bounds("zenith-nextjs-name-0").expect("name");
        assert!(name.size.width > px(300.), "{:?}", name.size.width);
    }
}
