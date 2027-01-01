use editor::Editor;
use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, IntoElement, ParentElement, Pixels, Render, Role, ScrollStrategy, SharedString,
    Styled, Subscription, Task, UniformListScrollHandle, WeakEntity, Window, px, uniform_list,
};
use language::Point;
use settings::Settings as _;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use ui::prelude::*;
use ui::utils::format_number_with_commas;
use ui::{Color, IconName, Label, LabelCommon};
use util::{ResultExt as _, truncate_and_remove_front, truncate_and_trailoff};
use workspace::dock::{DockPosition, Panel, PanelEvent, RailsActive, zenith_panel_menu};
use workspace::{OpenOptions, Workspace};
use zenith_ui::{
    Badge, EmptyState, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt as _,
    Pill, Spinner, TextField, Tone, ToolFooter, ToolWindowHeader, ZBanner, ZButton, ZButtonVariant,
    ZTooltip, tokens as T, tool_chevron, tool_columns, tool_row, tool_row_muted, tool_skeleton,
    visible_text,
};

use super::{
    AppRoute, AppRouterKind, ComponentBoundary, Missing, NextApp, NextJsIndex, NextJsSettings,
};
use crate::apps::CONFIG_FILES;

gpui::actions!(
    zenith_nextjs,
    [
        /// Toggles focus on the Next.js panel.
        ToggleNextJsPanel,
        /// Shows every route, server action and layout in the Next.js panel.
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

/// The folders that hold routes, from an app's folder.
const ROUTE_FOLDERS: [&str; 4] = ["app", "src/app", "pages", "src/pages"];

/// Widths of the names of the grey rows drawn while the first list is read (board 29).
const SKELETON_WIDTHS: [Pixels; 9] = [
    px(90.),
    px(130.),
    px(110.),
    px(150.),
    px(100.),
    px(140.),
    px(120.),
    px(90.),
    px(130.),
];

/// What the list needs of one route, worked out when the index changes.
struct RouteText {
    /// The file from its app folder on, as `app/about/page.tsx`; after the app's folder when the
    /// app is not the project's root.
    app_path: String,
    /// The route groups in its folders, as `(marketing)`; empty without one.
    group: String,
    /// The parallel-route slots in its folders, as `@modal`; empty without one.
    slot: String,
    /// What the filter text is matched against, lowercased.
    search: String,
    /// The address as drawn and spoken: see [`display_url`].
    shown_url: String,
    /// The app's place in [`Notes::apps`]; one past the end for a file of no known app.
    app: usize,
    /// Where a page or layout runs, or an error boundary that declares it.
    runs_on: Option<ComponentBoundary>,
}

impl RouteText {
    fn new(
        route: &AppRoute,
        apps: &[(PathBuf, String)],
        boundary: Option<ComponentBoundary>,
        app_router: bool,
    ) -> Self {
        let relative = route
            .file_path
            .strip_prefix(&route.app_root)
            .unwrap_or(&route.file_path);
        let folders = |keep: fn(&str) -> bool| {
            relative
                .parent()
                .into_iter()
                // Groups and slots are App Router folders; `pages/` has neither.
                .filter(|_| app_router)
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
        let app = app_of(apps, &route.file_path);
        let label = app_label(apps, app);
        let app_path = format!(
            "{label}{}{}{}/{}",
            if label.is_empty() { "" } else { "/" },
            if below_src { "src/" } else { "" },
            file_name(&route.app_root),
            relative.to_string_lossy().replace('\\', "/")
        );
        let shown_url = display_url(&route.url_path);
        let search = format!(
            "{}\n{shown_url}\n{app_path}\n{}",
            route.url_path,
            route.http_methods.join(" ")
        )
        .to_lowercase();
        Self {
            app_path,
            group,
            slot,
            search,
            shown_url,
            app,
            runs_on: boundary.filter(|boundary| match route.kind {
                AppRouterKind::RouteHandler => false,
                // One without the directive cannot be a Server Component: Next.js refuses it.
                AppRouterKind::Error => *boundary == ComponentBoundary::ClientComponent,
                _ => true,
            }),
        }
    }
}

/// An address as the board writes it: a catch-all `*{slug}` as `*`, an optional one with its
/// slash, `/*{slug}?`, as `{/*}`.
fn display_url(url_path: &str) -> String {
    let mut shown = String::with_capacity(url_path.len());
    for segment in url_path.split('/').skip(1) {
        match segment.strip_prefix("*{") {
            Some(rest) if rest.ends_with("}?") => shown.push_str("{/*}"),
            Some(rest) if rest.ends_with('}') => shown.push_str("/*"),
            _ => {
                shown.push('/');
                shown.push_str(segment);
            }
        }
    }
    shown
}

/// Gives apps of one label, as in two workspace folders, as many parent folders as tells them
/// apart.
fn tell_apart(apps: &mut [(PathBuf, String)]) {
    loop {
        // Each label's first folder, and whether another one has it too. One folder can be listed
        // twice, through two nested workspace folders: no parent tells it from itself.
        let mut uses: HashMap<String, (PathBuf, bool)> = HashMap::new();
        for (dir, label) in apps.iter().filter(|(_, label)| !label.is_empty()) {
            let (first, shared) = uses
                .entry(label.clone())
                .or_insert_with(|| (dir.clone(), false));
            *shared |= first != dir;
        }
        let mut longer = false;
        for (dir, label) in apps.iter_mut() {
            if !uses.get(label.as_str()).is_some_and(|(_, shared)| *shared) {
                continue;
            }
            let wanted = Path::new(label.as_str()).components().count() + 1;
            let Some(skip) = dir.components().count().checked_sub(wanted) else {
                continue;
            };
            let path: PathBuf = dir.components().skip(skip).collect();
            *label = path.to_string_lossy().replace('\\', "/");
            longer = true;
        }
        if !longer {
            break;
        }
    }
}

/// The app that holds `path`, the deepest one first; `apps.len()` when none does.
fn app_of(apps: &[(PathBuf, String)], path: &Path) -> usize {
    apps.iter()
        .enumerate()
        .filter(|(_, (dir, _))| path.starts_with(dir))
        .max_by_key(|(_, (dir, _))| dir.as_os_str().len())
        .map_or(apps.len(), |(ix, _)| ix)
}

fn app_label(apps: &[(PathBuf, String)], app: usize) -> &str {
    apps.get(app).map_or("", |(_, label)| label.as_str())
}

/// A file as it is named in the list: from the project's root, so two apps are told apart.
fn shown_path(apps: &[(PathBuf, String)], path: &Path) -> String {
    let shown = match apps.get(app_of(apps, path)) {
        Some((dir, label)) => Path::new(label).join(path.strip_prefix(dir).unwrap_or(path)),
        None => path.to_path_buf(),
    };
    shown.to_string_lossy().replace('\\', "/")
}

/// One server action as the list shows it.
struct ActionText {
    name: String,
    file_path: PathBuf,
    line: usize,
    /// As `actions/cart.ts`.
    shown: String,
    /// What the filter text is matched against, lowercased.
    search: String,
}

/// What the panel says about the project beside its lines.
#[derive(Default)]
struct Notes {
    /// Each app's folder, with the name it has in heads and paths (empty for the root).
    apps: Vec<(PathBuf, String)>,
    /// The `next` version all apps ask for.
    version: Option<String>,
    /// Whether an app asks for a plain version of `next`, so its `package.json` names it.
    versioned: bool,
    /// Route files that could not be read, and the first of them.
    unread: usize,
    first_unread: Option<(PathBuf, String)>,
    /// Whether anything is missing for a cap on the number of files or routes.
    left_out: Option<Missing>,
    /// Looked for only when there is nothing to list.
    has_route_folder: bool,
    config: Option<(PathBuf, &'static str)>,
}

/// The index as the list needs it: copied while the lock is held, then sorted without it.
struct Listing {
    /// The App Router files, then the `pages/` routes.
    routes: Vec<AppRoute>,
    /// One per entry of `routes`.
    texts: Vec<RouteText>,
    app_route_count: usize,
    actions: Vec<ActionText>,
    pages: usize,
    handlers: usize,
    notes: Notes,
}

impl Listing {
    fn read(index: &RwLock<NextJsIndex>) -> Self {
        let index = read_index(index);
        let with_boundary = |route: AppRoute| {
            let boundary = index.boundary(&route.file_path);
            (route, boundary)
        };
        let app_routes: Vec<_> = index
            .routes_sorted()
            .into_iter()
            .map(with_boundary)
            .collect();
        let pages_routes: Vec<_> = index
            .pages_routes_sorted()
            .into_iter()
            .map(|route| {
                with_boundary(AppRoute {
                    url_path: route.url_path,
                    kind: if route.is_api {
                        AppRouterKind::RouteHandler
                    } else {
                        AppRouterKind::Page
                    },
                    file_path: route.file_path,
                    app_root: route.pages_root,
                    is_dynamic: route.is_dynamic,
                    dynamic_params: route.dynamic_params,
                    // A Pages Router handler declares no method.
                    http_methods: Vec::new(),
                })
            })
            .collect();
        let server_actions = index.server_actions_sorted();
        let mut apps: Vec<NextApp> = index.apps().cloned().collect();
        let version = index.next_version().map(str::to_string);
        let unread = index.unread_count();
        let first_unread = index.first_unread().map(Path::to_path_buf);
        let left_out = index.missing();
        drop(index);

        apps.sort_by(|a, b| (&a.name, &a.dir).cmp(&(&b.name, &b.dir)));
        let versioned = apps.iter().any(|app| app.version.is_some());
        // Two folders of a workspace can each be an app at their root: name them by folder.
        let roots = apps.iter().filter(|app| app.name.is_empty()).count();
        let mut apps: Vec<(PathBuf, String)> = apps
            .into_iter()
            .map(|app| {
                let label = if app.name.is_empty() && roots > 1 {
                    file_name(&app.dir)
                } else {
                    app.name
                };
                (app.dir, label)
            })
            .collect();
        tell_apart(&mut apps);

        let mut app_routes: Vec<(RouteText, AppRoute)> = app_routes
            .into_iter()
            .map(|(route, boundary)| (RouteText::new(&route, &apps, boundary, true), route))
            .collect();
        // Cached: splitting the URL in a comparator would allocate on every comparison.
        app_routes.sort_by_cached_key(|(text, route)| {
            let segments: Vec<String> = url_segments(&route.url_path)
                .into_iter()
                .map(str::to_string)
                .collect();
            // A slot has the URL of the page it is shown in: before that page, so that the page
            // comes last and has the children.
            let in_slot = text.slot.is_empty();
            (
                text.app,
                route.app_root.clone(),
                segments,
                in_slot,
                route.file_path.clone(),
            )
        });
        let app_route_count = app_routes.len();
        let mut pages_routes: Vec<(RouteText, AppRoute)> = pages_routes
            .into_iter()
            .map(|(route, boundary)| (RouteText::new(&route, &apps, boundary, false), route))
            .collect();
        // Stable: within an app they stay by URL and file.
        pages_routes.sort_by_key(|(text, _)| text.app);
        let (texts, routes): (Vec<RouteText>, Vec<AppRoute>) =
            app_routes.into_iter().chain(pages_routes).unzip();

        let actions = server_actions
            .into_iter()
            .map(|action| {
                let shown = shown_path(&apps, &action.file_path);
                ActionText {
                    search: format!("{}\n{shown}", action.name).to_lowercase(),
                    shown,
                    name: action.name,
                    file_path: action.file_path,
                    line: action.line,
                }
            })
            .collect();
        let count = |kind: AppRouterKind| routes.iter().filter(|route| route.kind == kind).count();
        let pages = count(AppRouterKind::Page);
        let handlers = count(AppRouterKind::RouteHandler);
        let first_unread = first_unread.map(|path| {
            let shown = shown_path(&apps, &path);
            (path, shown)
        });
        Self {
            pages,
            handlers,
            routes,
            texts,
            app_route_count,
            actions,
            notes: Notes {
                apps,
                version,
                versioned,
                unread,
                first_unread,
                left_out,
                has_route_folder: false,
                config: None,
            },
        }
    }

    fn is_empty(&self) -> bool {
        self.routes.is_empty() && self.actions.is_empty() && self.notes.unread == 0
    }

    /// With nothing to list, what the empty card needs from the disk. Never on the main thread.
    fn look_for_folders(&mut self) {
        if !self.is_empty() {
            return;
        }
        let dirs = || self.notes.apps.iter().map(|(dir, _)| dir);
        self.notes.has_route_folder =
            dirs().any(|dir| ROUTE_FOLDERS.iter().any(|name| dir.join(name).is_dir()));
        self.notes.config = dirs().find_map(|dir| {
            CONFIG_FILES.into_iter().find_map(|name| {
                let path = dir.join(name);
                path.is_file().then_some((path, name))
            })
        });
    }
}

/// The layout, loading and error files beside a page or route handler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Beside {
    layout: bool,
    loading: bool,
    error: bool,
}

/// The part of the list a line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The tree of an app's App Router.
    App,
    /// An app's `pages/` routes.
    Pages,
    Actions,
    /// "Layouts and boundaries".
    Boundaries,
}

/// One selectable line.
pub(crate) struct Row {
    /// Position in `routes`; in `actions` for a server action.
    route: usize,
    part: Part,
    depth: usize,
    /// `None` without children.
    expanded: Option<bool>,
    /// `false` for a line kept only because a line below it matches the filter text.
    matched: bool,
    beside: Beside,
}

impl Row {
    /// A line outside the tree.
    fn flat(route: usize, part: Part) -> Self {
        Self {
            route,
            part,
            depth: 0,
            expanded: None,
            matched: true,
            beside: Beside::default(),
        }
    }
}

/// What the panel draws under its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// The first list has not arrived.
    Loading,
    /// A Next.js app without a routes folder.
    EmptyCard,
    List,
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

const LEFT_OUT_WHY: &str =
    "A limit was reached: 20,000 files per folder, or 100,000 routes and actions in all.";

const ACTIONS_LEFT_OUT_WHY: &str = "Some server actions are past a limit and are not listed.";

pub struct NextJsPanel {
    /// The root's, so the panel counts as focused from every control in it.
    focus_handle: FocusHandle,
    /// The list's, where the keyboard goes when the panel is focused.
    list_focus: FocusHandle,
    pub(crate) index: Arc<RwLock<NextJsIndex>>,
    filter: NextJsFilter,
    workspace: WeakEntity<Workspace>,
    /// Every App Router file of the index, by app and then URL segments, so a route's children
    /// follow it, then the `pages/` routes. Rebuilt when the index changes, not per frame.
    routes: Vec<AppRoute>,
    /// One per entry of `routes`.
    texts: Vec<RouteText>,
    /// How many of `routes` are App Router files.
    app_route_count: usize,
    actions: Vec<ActionText>,
    pages: usize,
    handlers: usize,
    notes: Notes,
    /// The first list has not arrived.
    loading: bool,
    /// The first listing of the project is done, so the next list is a complete one.
    scanned: bool,
    /// Builds the list off the main thread while the index keeps changing.
    builder: Option<Task<()>>,
    /// The index changed after the running build read it.
    stale: bool,
    /// Whether the last frame had no list, to catch the focus when the list goes.
    was_bare: bool,
    config_focus: FocusHandle,
    open_unread_focus: FocusHandle,
    rescan_unread_focus: FocusHandle,
    /// The selectable lines that pass the filter.
    pub(crate) rows: Vec<Row>,
    /// `rows` with the section heads between them.
    items: Vec<Item>,
    /// Where each line of `rows` is in `items`.
    item_of_row: Vec<usize>,
    /// Folded routes, by app router folder and URL: the app plus the address.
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
    /// The colour each row's muted text was last drawn in.
    #[cfg(test)]
    quiet_colors: std::cell::RefCell<std::collections::HashMap<usize, Color>>,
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
            app_route_count: 0,
            actions: Vec::new(),
            pages: 0,
            handlers: 0,
            notes: Notes::default(),
            loading: false,
            scanned: false,
            builder: None,
            stale: false,
            was_bare: false,
            config_focus: cx.focus_handle(),
            open_unread_focus: cx.focus_handle(),
            rescan_unread_focus: cx.focus_handle(),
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
            #[cfg(test)]
            quiet_colors: Default::default(),
        };
        // The index of a new panel is still empty, so this reads nothing of any size.
        panel.show(Listing::read(&panel.index));
        panel
    }

    /// Takes the index's routes at once, as tests want them.
    #[cfg(test)]
    pub(crate) fn index_changed(&mut self, cx: &mut Context<Self>) {
        self.show(Listing::read(&self.index));
        cx.notify();
    }

    /// The index changed (the indexer finished a round): takes its routes again, off the main
    /// thread. One build runs at a time; changes during it make one more.
    pub(crate) fn rebuild_in_background(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        if self.builder.is_some() {
            return;
        }
        self.builder = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(Some((index, complete))) = this.update(cx, |this, _| {
                    if std::mem::take(&mut this.stale) {
                        return Some((this.index.clone(), this.scanned));
                    }
                    // This task ends here, so it is let go, not cancelled.
                    if let Some(builder) = this.builder.take() {
                        builder.detach();
                    }
                    None
                }) else {
                    return;
                };
                let listing = cx
                    .background_spawn(async move {
                        let mut listing = Listing::read(&index);
                        listing.look_for_folders();
                        listing
                    })
                    .await;
                let shown = this.update(cx, |this, cx| {
                    this.loading &= !complete && listing.is_empty();
                    this.show(listing);
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        }));
    }

    #[cfg(test)]
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    #[cfg(test)]
    pub(crate) fn shows_empty_card(&self) -> bool {
        self.shown() == Shown::EmptyCard
    }

    /// The project's files are about to be listed for the first time.
    pub(crate) fn start_loading(&mut self) {
        self.loading = true;
    }

    /// The first listing is done: the loading state ends with the next list, even an empty one.
    pub(crate) fn scan_finished(&mut self, cx: &mut Context<Self>) {
        if self.loading && !self.scanned {
            self.scanned = true;
            self.rebuild_in_background(cx);
        }
    }

    fn show(&mut self, listing: Listing) {
        let selected = self.selected_line();
        self.routes = listing.routes;
        self.texts = listing.texts;
        self.app_route_count = listing.app_route_count;
        self.actions = listing.actions;
        self.pages = listing.pages;
        self.handlers = listing.handlers;
        self.notes = listing.notes;
        self.build_rows(selected);
    }

    fn shown(&self) -> Shown {
        let nothing = self.routes.is_empty() && self.actions.is_empty() && self.notes.unread == 0;
        if nothing && self.loading {
            Shown::Loading
        } else if nothing
            && self.notes.left_out.is_none()
            && !self.notes.apps.is_empty()
            && !self.notes.has_route_folder
        {
            // With no app left there is nothing to say about its folders.
            Shown::EmptyCard
        } else {
            Shown::List
        }
    }

    /// Server actions count as routes, as on the board.
    fn total(&self) -> usize {
        self.pages + self.handlers + self.actions.len()
    }

    pub fn set_filter(&mut self, filter: NextJsFilter, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.filter = filter;
            let selected = self.selected_line();
            self.build_rows(selected);
        }
        cx.notify();
    }

    fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.query != query {
            let selected = self.selected_line();
            self.query = query.to_string();
            self.build_rows(selected);
            cx.notify();
        }
    }

    /// Who a line is: its file, and for a server action its name, which outlives a moved line.
    fn line_key(&self, row: &Row) -> (&Path, &str) {
        if row.part == Part::Actions {
            let action = &self.actions[row.route];
            (&action.file_path, &action.name)
        } else {
            (&self.routes[row.route].file_path, "")
        }
    }

    /// The selected line's key, so the selection can follow it when `rows` changes.
    fn selected_line(&self) -> Option<(PathBuf, String)> {
        let (path, name) = self.line_key(self.rows.get(self.selected?)?);
        Some((path.to_path_buf(), name.to_string()))
    }

    /// The selected line's file.
    #[cfg(test)]
    fn selected_key(&self) -> Option<PathBuf> {
        Some(self.selected_line()?.0)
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
        for (ix, route) in self.routes.iter().enumerate().take(self.app_route_count) {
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
                part: Part::App,
                depth: node.depth,
                expanded: has_children[ix]
                    .then(|| !query.is_empty() || !self.collapsed.contains(&fold_key(node))),
                matched: matched[ix],
                beside: self.routes[node.route]
                    .file_path
                    .parent()
                    .and_then(|folder| beside.get(folder).copied())
                    .unwrap_or_default(),
            })
            .collect()
    }

    /// The `pages/` routes the filter lets through, by app.
    fn pages_rows(&self, query: &str) -> Vec<Row> {
        self.routes
            .iter()
            .enumerate()
            .skip(self.app_route_count)
            .filter(|(ix, route)| {
                self.filter.lists(route.kind) && self.texts[*ix].search.contains(query)
            })
            .map(|(ix, _)| Row::flat(ix, Part::Pages))
            .collect()
    }

    /// The head above the first line of a part (of an app's part, for the two routers).
    fn head(&self, part: Part, app: usize, rows: &[Row]) -> Item {
        let count = || format_number(rows.iter().filter(|row| row.part == part).count());
        let router = |folder: &str, router: &str| {
            let label = app_label(&self.notes.apps, app);
            let slash = if label.is_empty() { "" } else { "/" };
            Item::Head {
                text: format!(
                    "{}{slash}{}/ · {}",
                    label.to_uppercase(),
                    folder.to_uppercase(),
                    router.to_uppercase()
                )
                .into(),
                spoken: format!("{label}{slash}{folder}/ · {router}").into(),
            }
        };
        match part {
            Part::App => router("app", "App Router"),
            Part::Pages => router("pages", "Pages Router"),
            Part::Actions => Item::Head {
                text: format!("SERVER ACTIONS · {}", count()).into(),
                spoken: format!("Server actions · {}", count()).into(),
            },
            Part::Boundaries => Item::Head {
                text: format!("LAYOUTS AND BOUNDARIES · {}", count()).into(),
                spoken: format!("Layouts and boundaries · {}", count()).into(),
            },
        }
    }

    /// Rebuilds `rows`, then selects `selected` again: its own line, else (it is gone) the old
    /// position kept within the list, else (there was none) the first row, so Enter works on
    /// arrival. With filter text the selection is a match, not a parent kept for one.
    fn build_rows(&mut self, selected: Option<(PathBuf, String)>) {
        let query = self.query.to_lowercase();
        // Each app's tree, then its `pages/` routes.
        let mut rows = Vec::new();
        let mut pages = self.pages_rows(&query).into_iter().peekable();
        for row in self.tree_rows(&query) {
            let app = self.texts[row.route].app;
            while let Some(page) = pages.next_if(|page| self.texts[page.route].app < app) {
                rows.push(page);
            }
            rows.push(row);
        }
        rows.extend(pages);
        if self.filter == NextJsFilter::All {
            rows.extend(
                self.actions
                    .iter()
                    .enumerate()
                    .filter(|(_, action)| action.search.contains(&query))
                    .map(|(ix, _)| Row::flat(ix, Part::Actions)),
            );
            rows.extend(
                self.routes
                    .iter()
                    .enumerate()
                    .take(self.app_route_count)
                    .filter(|(ix, route)| {
                        !self.filter.lists(route.kind) && self.texts[*ix].search.contains(&query)
                    })
                    .map(|(ix, _)| Row::flat(ix, Part::Boundaries)),
            );
        }

        let mut items = Vec::new();
        let mut item_of_row = Vec::with_capacity(rows.len());
        let mut headed = None;
        for (ix, row) in rows.iter().enumerate() {
            let app = match row.part {
                Part::App | Part::Pages => self.texts[row.route].app,
                Part::Actions | Part::Boundaries => 0,
            };
            if headed != Some((row.part, app)) {
                headed = Some((row.part, app));
                items.push(self.head(row.part, app, &rows));
            }
            item_of_row.push(items.len());
            items.push(Item::Row(ix));
        }

        let previous = self.selected;
        let mut next = selected
            .and_then(|(file, name)| {
                rows.iter()
                    .position(|row| self.line_key(row) == (file.as_path(), name.as_str()))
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
            let selected = self.selected_line();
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

    /// Enter or click: opens the row's file, a server action at its line.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix) else {
            return;
        };
        let (path, line) = if row.part == Part::Actions {
            let action = &self.actions[row.route];
            (action.file_path.clone(), Some(action.line))
        } else {
            (self.routes[row.route].file_path.clone(), None)
        };
        self.select(ix, cx);
        self.open(path, line, window, cx);
    }

    /// Opens `path`, at the start of `line` (counted from 1) when there is one.
    fn open(&self, path: PathBuf, line: Option<usize>, window: &mut Window, cx: &mut App) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let open = workspace.update(cx, |workspace, cx| {
            workspace.open_abs_path(path, OpenOptions::default(), window, cx)
        });
        let Some(line) = line else {
            open.detach_and_log_err(cx);
            return;
        };
        window
            .spawn(cx, async move |cx| {
                let Some(item) = open.await.log_err() else {
                    return;
                };
                if let Some(editor) = item.downcast::<Editor>() {
                    let row = u32::try_from(line.saturating_sub(1)).unwrap_or(u32::MAX);
                    cx.update(|window, cx| {
                        editor.update(cx, |editor, cx| {
                            editor.go_to_singleton_buffer_point(Point::new(row, 0), window, cx)
                        })
                    })
                    .log_err();
                }
            })
            .detach();
    }

    /// "Open file": what stands under a route file's name can be a pipe or a device, and opening
    /// one would never end, so only a regular file is opened.
    fn open_unread(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let file = cx.background_spawn(async move {
            std::fs::metadata(&path)
                .is_ok_and(|metadata| metadata.is_file())
                .then_some(path)
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Some(path) = file.await {
                this.update_in(cx, |this, window, cx| this.open(path, None, window, cx))
                    .log_err();
            }
        })
        .detach();
    }

    /// A row's element id: the file (with the line, for a server action) is unique to the line, so
    /// two rows never share one.
    fn row_id(&self, ix: usize) -> SharedString {
        let row = &self.rows[ix];
        if row.part == Part::Actions {
            let action = &self.actions[row.route];
            return format!("action-{}:{}", action.file_path.display(), action.line).into();
        }
        format!("route-{}", self.routes[row.route].file_path.display()).into()
    }

    /// What assistive technology reads for a row; the selection is said in words, not only by
    /// the row's colour.
    fn row_label(&self, ix: usize) -> String {
        let row = &self.rows[ix];
        let selected = if self.selected == Some(ix) {
            ", selected"
        } else {
            ""
        };
        if row.part == Part::Actions {
            let action = &self.actions[row.route];
            return format!(
                "Server action {}, {}, line {}{selected}",
                action.name, action.shown, action.line
            );
        }
        let route = &self.routes[row.route];
        let methods = if route.http_methods.is_empty() {
            String::new()
        } else {
            format!(", methods {}", route.http_methods.join(" "))
        };
        let runs_on = self
            .runs_on(ix)
            .map(|(_, _, _, spoken)| format!(", {spoken}"))
            .unwrap_or_default();
        // Two apps have the same addresses: with more than one, a row says whose it is.
        let app = match app_label(&self.notes.apps, self.texts[row.route].app) {
            label if self.notes.apps.len() > 1 && !label.is_empty() => format!(", in {label}"),
            _ => String::new(),
        };
        format!(
            "{} {}{app}{methods}, {}{runs_on}{selected}",
            kind_name(route.kind),
            self.texts[row.route].shown_url,
            file_name(&route.file_path)
        )
    }

    /// The "Runs on" badge of a page, layout or error boundary: its text, tone and icon, and what is spoken.
    fn runs_on(&self, ix: usize) -> Option<(&'static str, Tone, IconName, &'static str)> {
        let row = &self.rows[ix];
        if row.part == Part::Actions {
            return None;
        }
        Some(match self.texts[row.route].runs_on? {
            ComponentBoundary::ClientComponent => {
                ("CLIENT", Tone::Info, IconName::Screen, "Client Component")
            }
            ComponentBoundary::ServerComponent | ComponentBoundary::ServerAction => {
                ("SERVER", Tone::Ok, IconName::Server, "Server Component")
            }
        })
    }

    /// What a row shows beyond its name: the route group and the badges of the files beside it,
    /// or the path of a layout or boundary file.
    fn row_description(&self, ix: usize) -> Option<String> {
        let row = &self.rows[ix];
        let text = &self.texts[row.route];
        if row.part == Part::Boundaries {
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

    /// The badges in the pieces that are shown whole or not at all: a handler's methods are one
    /// piece, as a part of them would say that the others are not answered.
    fn badge_units(&self, ix: usize) -> Vec<Vec<(SharedString, Tone, Option<IconName>)>> {
        let route = &self.routes[self.rows[ix].route];
        let mut units: Vec<_> = self
            .badges(ix)
            .into_iter()
            .map(|badge| vec![badge])
            .collect();
        if route.kind == AppRouterKind::RouteHandler && !route.http_methods.is_empty() {
            // The methods stand just before the closing API badge.
            let end = units.len().saturating_sub(1);
            let start = end.saturating_sub(route.http_methods.len());
            let methods = units.drain(start..end).flatten().collect();
            units.insert(start, methods);
        }
        units
    }

    /// What a route's row says on hover: all that a narrow panel may cut or hide.
    fn row_tooltip(&self, ix: usize) -> String {
        let row = &self.rows[ix];
        let route = &self.routes[row.route];
        let text = &self.texts[row.route];
        let mut parts = vec![tooltip_part(&text.shown_url)];
        if row.part != Part::Boundaries {
            if !route.http_methods.is_empty() {
                parts.push(tooltip_part(&route.http_methods.join(" ")));
            }
            // Only what stands beside the file: one higher up covers it too, so nothing is
            // said to be missing.
            let beside = [
                (row.beside.loading, "loading"),
                (row.beside.error, "error boundary"),
                (row.beside.layout, "layout"),
            ];
            parts.extend(
                beside
                    .into_iter()
                    .filter(|(present, _)| *present)
                    .map(|(_, name)| name.to_string()),
            );
        }
        // The file's name is at the end, so a long path loses its start.
        parts.push(truncate_and_remove_front(
            &visible_text(&text.app_path),
            TOOLTIP_PART,
        ));
        parts.join(" \u{b7} ")
    }

    /// A server action: its name, then where it is.
    fn render_action_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let action = &self.actions[self.rows[ix].route];
        let selected = self.selected == Some(ix);
        let quiet = || {
            let color = tool_row_muted(selected, cx);
            #[cfg(test)]
            self.quiet_colors.borrow_mut().insert(ix, color);
            color
        };
        tool_row(self.row_id(ix), selected, cx)
            .pl(px(20.))
            .pr(px(10.))
            .role(Role::TreeItem)
            .aria_level(1)
            .aria_label(self.row_label(ix))
            .when(selected, |element| element.aria_active_descendant())
            .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
            .child(div().flex_none().w(px(12.)))
            .child(
                div().flex_none().child(
                    Icon::new(IconName::BoltOutlined)
                        .size(IconSize::XSmall)
                        .color(Color::Accent),
                ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(gpui::relative(0.6))
                    .overflow_hidden()
                    .debug_selector(move || format!("zenith-nextjs-name-{ix}"))
                    .child(
                        Label::new(action.name.clone())
                            .size(LabelSize::Custom(T::FS_BASE))
                            .buffer_font(cx)
                            .truncate(),
                    ),
            )
            .child(
                h_flex().flex_1().min_w_0().justify_end().child(
                    Label::new(format!("{}:{}", action.shown, action.line))
                        .size(LabelSize::Custom(T::FS_SMALL))
                        .color(quiet())
                        .buffer_font(cx)
                        .truncate_start(),
                ),
            )
            .into_any_element()
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[ix];
        if row.part == Part::Actions {
            return self.render_action_row(ix, cx);
        }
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
        let (name, group) = if row.part == Part::Boundaries {
            (text.app_path.clone(), String::new())
        } else {
            let named = [text.group.as_str(), text.slot.as_str()];
            (text.shown_url.clone(), named.join(" ").trim().to_string())
        };
        let grouped = !group.is_empty();
        let runs_on = self.runs_on(ix).map(|(label, tone, icon, _)| {
            // Stays when a narrow panel clips the badges before it.
            div()
                .flex_none()
                .debug_selector(move || format!("zenith-nextjs-runs-on-{ix}"))
                .child(Badge::new(label, tone).icon(icon).on_row(selected))
        });
        let badge_height = rems(18. / 16.);
        let badge_element = move |(label, tone, icon): (SharedString, Tone, Option<IconName>)| {
            let selector = format!("zenith-nextjs-badge-{ix}-{label}");
            let badge = Badge::new(label, tone).on_row(selected);
            div().debug_selector(move || selector).child(match icon {
                Some(icon) => badge.icon(icon),
                None => badge,
            })
        };
        let mut units = self.badge_units(ix);
        // A handler's kind stays when a narrow panel clips the badges before it.
        let api = if self.routes[row.route].kind == AppRouterKind::RouteHandler {
            units.pop()
        } else {
            None
        };
        let muted = || {
            let color = tool_row_muted(selected, cx);
            #[cfg(test)]
            self.quiet_colors.borrow_mut().insert(ix, color);
            color
        };
        let tooltip = self.row_tooltip(ix);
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
            // A narrow panel cuts the address and hides badges: the tooltip has them.
            .tooltip(ZTooltip::text(tooltip))
            .child(chevron)
            .child(
                // The name, the group and the badges. The share of the row this box never goes
                // under is for all three, so a short name takes only its own width from the
                // badges.
                h_flex()
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .min_w(gpui::relative(0.35))
                    .overflow_hidden()
                    .debug_selector(move || format!("zenith-nextjs-name-{ix}"))
                    .child(
                        div()
                            .min_w_0()
                            .debug_selector(move || format!("zenith-nextjs-url-{ix}"))
                            .child(
                                Label::new(name)
                                    .size(LabelSize::Custom(T::FS_BASE))
                                    .buffer_font(cx)
                                    .truncate(),
                            ),
                    )
                    .when(!group.is_empty(), |element| {
                        element.child(
                            // Only what is left over, so it goes before a badge or the name does.
                            // The gap is inside, so that it goes too.
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .debug_selector(move || format!("zenith-nextjs-group-{ix}"))
                                .child(
                                    div().pl(px(6.)).child(
                                        Label::new(group)
                                            .size(LabelSize::Custom(T::FS_PILL))
                                            .color(muted())
                                            .truncate(),
                                    ),
                                ),
                        )
                    })
                    .child(
                        // A badge is whole or absent: what does not fit wraps to a second line, which
                        // the one-badge height hides. Laid out from the right, so the last ones stay
                        // longest; the row's label still says every badge.
                        h_flex()
                            .flex_row_reverse()
                            .flex_wrap()
                            .content_start()
                            .h(badge_height)
                            // Without a group, the badges take the spare room to stay at the right.
                            .when(!grouped, |element| element.flex_grow(1.))
                            // The badges give their room up before the name does. A smaller number
                            // takes enough from the name to cut it with an ellipsis.
                            .flex_shrink(1_000_000_000.)
                            .min_w_0()
                            .overflow_hidden()
                            .debug_selector(move || format!("zenith-nextjs-badges-{ix}"))
                            // The empty first item lets even the first badge wrap.
                            .child(div().w_0().h(badge_height))
                            .children(units.into_iter().rev().map(|unit| {
                                h_flex().flex_none().children(
                                    unit.into_iter()
                                        .map(|badge| div().pl(px(6.)).child(badge_element(badge))),
                                )
                            })),
                    ),
            )
            .children(
                api.into_iter()
                    .flatten()
                    .map(|badge| div().flex_none().child(badge_element(badge))),
            )
            .children(runs_on)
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
        } else if self.routes.is_empty() && self.actions.is_empty() {
            "No routes found".into()
        } else {
            match self.filter {
                NextJsFilter::All => "No routes found".into(),
                NextJsFilter::Pages => "No pages found".into(),
                NextJsFilter::RouteHandlers => "No API routes found".into(),
            }
        })
    }
}

/// How much of one piece of a project's text a tooltip says.
const TOOLTIP_PART: usize = 200;

fn tooltip_part(text: &str) -> String {
    truncate_and_trailoff(&visible_text(text), TOOLTIP_PART)
}

fn format_number(count: usize) -> String {
    format_number_with_commas(count as u128)
}

fn route_count_text(count: usize) -> String {
    if count == 1 {
        "1 route".to_string()
    } else {
        format!("{} routes", format_number(count))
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

impl NextJsPanel {
    /// Until the first list arrives (board 29, "Loading").
    fn render_loading(&self, cx: &App) -> AnyElement {
        let spoken = "Scanning app/ and pages/";
        let code = |text: &'static str| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_BASE))
                .buffer_font(cx)
        };
        let words = |text: &'static str| Label::new(text).size(LabelSize::Custom(T::FS_BASE));
        v_flex()
            .id("nextjs-loading")
            .role(Role::Status)
            .aria_label(spoken)
            .debug_selector(|| "zenith-nextjs-loading".into())
            .child(
                h_flex()
                    .p(px(12.))
                    .gap(px(8.))
                    .child(Spinner::new(spoken).size(px(15.)))
                    .child(
                        h_flex()
                            .min_w_0()
                            .flex_wrap()
                            .child(words("Scanning "))
                            .child(code("app/"))
                            .child(words(" and "))
                            .child(code("pages/")),
                    ),
            )
            .child(tool_skeleton("nextjs-skeleton", &SKELETON_WIDTHS))
            .into_any_element()
    }

    /// A Next.js app without a routes folder (board 29, "Empty").
    fn render_empty_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = "No app/ or pages/ folder";
        let config = self.notes.config.clone();
        // Says `next` is in `package.json` only when that is what made this an app.
        let found = match &config {
            Some((_, name)) if !self.notes.versioned => Some(*name),
            _ => (!self.notes.apps.is_empty()).then_some("next in package.json"),
        };
        let description = found.map(|found| {
            format!("Found {found} but no routes directory. Create app/page.tsx to get started.")
        });
        let spoken = match &description {
            Some(description) => format!("{title}. {description}"),
            None => title.to_string(),
        };
        let mut card = EmptyState::new(IconName::ZenithNext, title).tool();
        if let Some(description) = description {
            card = card.description(description);
        }
        if let Some((path, name)) = config {
            card = card.action(
                div()
                    .debug_selector(|| "zenith-nextjs-open-config".into())
                    .child(
                        ZButton::secondary("nextjs-open-config", format!("Open {name}"))
                            .track_focus(&self.config_focus)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open(path.clone(), None, window, cx)
                            })),
                    ),
            );
        }
        let card = div()
            .id("nextjs-empty-card")
            .role(Role::Status)
            .aria_label(spoken)
            .debug_selector(|| "zenith-nextjs-empty-card".into())
            .child(card);
        // In the middle of the panel; it scrolls where the panel is too low for it.
        div()
            .id("nextjs-empty-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(v_flex().min_h_full().justify_center().child(card))
            .into_any_element()
    }

    /// Route files that could not be read, above what was (board 29, "Error").
    fn render_unread(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (path, shown) = self.notes.first_unread.clone()?;
        let title = match self.notes.unread {
            1 => "Could not read 1 route file".to_string(),
            count => format!("Could not read {} route files", format_number(count)),
        };
        let others = match self.pages + self.handlers {
            0 => String::new(),
            1 => " Routes from 1 other file are shown.".to_string(),
            count => format!(
                " Routes from the other {} files are shown.",
                format_number(count)
            ),
        };
        let banner = ZBanner::new(
            Tone::Error,
            format!("{shown} could not be opened or is too large.{others}"),
        )
        .title(title)
        .below()
        .action(
            ZButton::primary("nextjs-open-unread", "Open file")
                .track_focus(&self.open_unread_focus)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_unread(path.clone(), window, cx)
                })),
        )
        .action(
            ZButton::secondary("nextjs-error-rescan", "Re-scan")
                .icon(IconName::RotateCw)
                .track_focus(&self.rescan_unread_focus)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(RescanRequested))),
        );
        Some(
            v_flex()
                .flex_none()
                .debug_selector(|| "zenith-nextjs-unread".into())
                .child(div().p(px(10.)).child(banner))
                .child(
                    h_flex()
                        .id("nextjs-partial")
                        .role(Role::Heading)
                        .aria_label("Partial results")
                        .h(T::H_ROW)
                        .pl(px(12.))
                        .text_size(T::FS_CAPS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().colors().text_muted)
                        .child("PARTIAL RESULTS"),
                )
                .into_any_element(),
        )
    }

    /// The filter field and Re-scan, then the chips; the chips wrap in a narrow panel.
    fn render_controls(&self, filter_field: Entity<TextField>, cx: &mut Context<Self>) -> Div {
        let chip = |selector: &'static str, chip: Pill| {
            div().debug_selector(move || selector.into()).child(chip)
        };
        let all = self.chip(
            "nextjs-filter-all",
            format!("All {}", format_number(self.total())),
            NextJsFilter::All,
            cx,
        );
        let pages = self.chip(
            "nextjs-filter-pages",
            format!("Pages {}", format_number(self.pages)),
            NextJsFilter::Pages,
            cx,
        );
        let handlers = self.chip(
            "nextjs-filter-apis",
            format!("APIs {}", format_number(self.handlers)),
            NextJsFilter::RouteHandlers,
            cx,
        );
        v_flex()
            .flex_none()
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
                    .flex_wrap()
                    .pt(px(2.))
                    .pb(px(8.))
                    .px(px(10.))
                    .gap(px(6.))
                    .child(chip("zenith-nextjs-chip-all", all))
                    .child(chip("zenith-nextjs-chip-pages", pages))
                    .child(chip("zenith-nextjs-chip-apis", handlers)),
            )
    }

    /// The title, the options menu and hide. In the bottom dock the dock's tabs carry all three.
    fn render_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = NextJsSettings::get_global(cx).dock;
        if position == DockPosition::Bottom && cx.has_global::<RailsActive>() {
            return None;
        }
        let mut header = ToolWindowHeader::new("nextjs-header", "Next.js")
            .on_hide(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close)));
        if let Some(workspace) = self.workspace.upgrade() {
            let dock = workspace.read(cx).dock_at_position(position);
            header = header.menu(zenith_panel_menu(Arc::new(cx.entity()), dock.downgrade()));
        }
        Some(
            div()
                .debug_selector(|| "zenith-nextjs-header".into())
                .child(header)
                .into_any_element(),
        )
    }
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

    fn position(&self, _window: &Window, cx: &App) -> DockPosition {
        NextJsSettings::get_global(cx).dock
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
                    .nextjs
                    .get_or_insert_default()
                    .dock = Some(dock);
            });
        });
    }

    fn default_size(&self, _window: &Window, _cx: &App) -> Pixels {
        px(480.)
    }

    fn icon(&self, _window: &Window, _cx: &App) -> Option<IconName> {
        Some(IconName::ZenithNext)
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
        let shown = self.shown();
        let bare = shown != Shown::List;
        // A control that is not drawn any more hands the keyboard to the list, which always is.
        let lost = (bare
            && !self.was_bare
            && self.focus_handle.contains_focused(window, cx)
            && !self.list_focus.is_focused(window))
            || (shown != Shown::EmptyCard && self.config_focus.is_focused(window))
            || (self.notes.unread == 0
                && (self.open_unread_focus.is_focused(window)
                    || self.rescan_unread_focus.is_focused(window)));
        self.was_bare = bare;
        if lost {
            window.focus(&self.list_focus, cx);
        }
        let content = match shown {
            Shown::Loading => self.render_loading(cx),
            Shown::EmptyCard => self.render_empty_card(cx),
            Shown::List => match self.empty_text() {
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
            },
        };
        let header = self.render_header(cx);
        let controls = (!bare).then(|| self.render_controls(filter_field, cx));
        let unread = self.render_unread(cx);
        let columns = (!bare).then(|| {
            tool_columns(cx)
                .child("ROUTE")
                .child(div().flex_1())
                .child("KIND")
                .child(
                    h_flex()
                        .flex_none()
                        .w(px(64.))
                        .justify_end()
                        .child("RUNS ON"),
                )
        });
        let footer = (!bare).then(|| {
            let count = route_count_text(self.total());
            let text = match &self.notes.version {
                Some(version) => format!("next {version} · {count}"),
                None => count,
            };
            // First, so that a narrow panel does not cut it away.
            let left_out = self.notes.left_out;
            let text = match left_out {
                Some(Missing::Files) => format!("not all files read · {text}"),
                Some(Missing::Actions) => format!("not all actions listed · {text}"),
                None => text,
            };
            let text = match self.notes.unread {
                0 => text,
                1 => format!("1 file unread · {text}"),
                unread => format!("{} files unread · {text}", format_number(unread)),
            };
            div()
                .id("nextjs-footer")
                .flex_none()
                .w_full()
                .when_some(left_out, |footer, missing| {
                    footer.tooltip(ZTooltip::text(match missing {
                        Missing::Files => LEFT_OUT_WHY,
                        Missing::Actions => ACTIONS_LEFT_OUT_WHY,
                    }))
                })
                .child(
                    ToolFooter::new(text)
                        .warning(self.notes.unread > 0 || left_out.is_some())
                        .hint(["⏎"], "open file"),
                )
        });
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
                // The field is drawn only with the list.
                if this.shown() == Shown::List
                    && let Some(field) = &this.filter_field
                {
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
            .children(header)
            .children(controls)
            .children(unread)
            .children(columns)
            .child(
                v_flex()
                    .id("nextjs-list")
                    .debug_selector(|| "zenith-nextjs-list".into())
                    .role(if bare { Role::Group } else { Role::Tree })
                    .aria_label("Next.js routes")
                    .track_focus(&self.list_focus)
                    .focus_ring_inset(cx)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(content),
            )
            .children(footer)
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
    async fn the_rail_shows_the_next_js_mark(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        let icon = fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.icon(window, cx));
        assert_eq!(icon, Some(IconName::ZenithNext));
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
    async fn a_badge_is_whole_or_absent_and_the_last_ones_stay(cx: &mut TestAppContext) {
        let beside = |kind: AppRouterKind, file: &str| route("/", kind, file, &[]);
        let routes = vec![
            page("/", "/p/app/page.tsx"),
            beside(AppRouterKind::Loading, "/p/app/loading.tsx"),
            beside(AppRouterKind::Error, "/p/app/error.tsx"),
            beside(AppRouterKind::Layout, "/p/app/layout.tsx"),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            set_entry(
                panel,
                "/p/app/page.tsx",
                crate::Indexed::App(
                    page("/", "/p/app/page.tsx"),
                    Some(ComponentBoundary::ServerComponent),
                ),
            );
            panel.index_changed(cx);
        });
        for width in [240., 320., 390., 460., 700.] {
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
            let outer = cx.debug_bounds("zenith-nextjs-badges-0").expect("badges");
            assert!(
                cx.debug_bounds("zenith-nextjs-runs-on-0").is_some(),
                "RUNS ON at {width}"
            );
            let [loading, error, layout, page] = [
                "zenith-nextjs-badge-0-LOADING",
                "zenith-nextjs-badge-0-ERROR",
                "zenith-nextjs-badge-0-LAYOUT",
                "zenith-nextjs-badge-0-PAGE",
            ]
            .map(|selector| {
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
            });
            assert!(
                page >= layout && layout >= error && error >= loading,
                "at {width}: {loading} {error} {layout} {page}"
            );
            if width == 320. || width == 390. {
                assert!(page, "at {width}: PAGE is hidden");
            }
            if width == 320. {
                assert!(!loading, "at {width}: LOADING has no room");
            }
            if width == 700. {
                assert!(loading && error && layout && page, "a wide row shows all");
            }
        }
    }

    #[gpui::test]
    fn test_an_error_boundary_says_where_it_runs_if_it_declares_it(cx: &mut App) {
        let panel = panel_for(Vec::new(), cx);
        panel.update(cx, |panel, cx| {
            for (url, file, boundary) in [
                ("/", "/p/app/error.tsx", ComponentBoundary::ClientComponent),
                (
                    "/shop",
                    "/p/app/shop/error.tsx",
                    ComponentBoundary::ServerComponent,
                ),
            ] {
                let route = route(url, AppRouterKind::Error, file, &[]);
                set_entry(panel, file, crate::Indexed::App(route, Some(boundary)));
            }
            panel.index_changed(cx);
            assert_eq!(
                panel.row_label(0),
                "Error /, error.tsx, Client Component, selected"
            );
            assert_eq!(panel.runs_on(0).map(|badge| badge.0), Some("CLIENT"));
            assert_eq!(panel.row_label(1), "Error /shop, error.tsx");
            assert!(panel.runs_on(1).is_none());
        });
    }

    #[gpui::test]
    async fn one_badge_leaves_the_url_the_rest_of_the_row(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(vec![page("/about", "/p/app/about/page.tsx")], cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        let name = cx.debug_bounds("zenith-nextjs-name-0").expect("name");
        assert!(name.size.width > px(300.), "{:?}", name.size.width);
    }

    fn next_app(dir: &str, name: &str, version: Option<&str>) -> NextApp {
        NextApp {
            dir: PathBuf::from(dir),
            name: name.to_string(),
            version: version.map(str::to_string),
        }
    }

    fn page_below(app_dir: &str, url: &str, file: &str) -> AppRoute {
        let mut route = page(url, &format!("{app_dir}/app/{file}"));
        route.app_root = PathBuf::from(format!("{app_dir}/app"));
        route
    }

    fn pages_route(url: &str, file: &str, is_api: bool) -> crate::Indexed {
        crate::Indexed::Pages(crate::PagesRoute {
            url_path: url.to_string(),
            file_path: PathBuf::from(file),
            pages_root: PathBuf::from("/p/pages"),
            is_dynamic: false,
            dynamic_params: Vec::new(),
            is_api,
        })
    }

    fn set_entry(panel: &NextJsPanel, file: &str, entry: crate::Indexed) {
        panel.index.write().unwrap().set(PathBuf::from(file), entry);
    }

    #[gpui::test]
    fn test_two_apps_with_one_address_are_two_sections(cx: &mut App) {
        let index = index_with(vec![
            page_below("/w/apps/web", "/", "page.tsx"),
            page_below("/w/apps/web", "/about", "about/page.tsx"),
            page_below("/w/apps/admin", "/", "page.tsx"),
            page_below("/w/apps/admin", "/users", "users/page.tsx"),
        ]);
        index.write().unwrap().set_apps(
            Path::new("/w"),
            vec![
                next_app("/w/apps/web", "apps/web", None),
                next_app("/w/apps/admin", "apps/admin", None),
            ],
        );
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            assert_eq!(
                heads(panel),
                ["apps/admin/app/ · App Router", "apps/web/app/ · App Router"]
            );
            assert!(matches!(
                &panel.items[0],
                Item::Head { text, .. } if text.as_ref() == "APPS/ADMIN/APP/ · APP ROUTER"
            ));
            assert_eq!(
                lines(panel),
                [
                    ("/".to_string(), 0),
                    ("/users".to_string(), 1),
                    ("/".to_string(), 0),
                    ("/about".to_string(), 1),
                ]
            );
            // Folding one app's "/" leaves the other's open.
            panel.set_folded(0, true, cx);
            assert_eq!(
                lines(panel),
                [
                    ("/".to_string(), 0),
                    ("/".to_string(), 0),
                    ("/about".to_string(), 1),
                ]
            );
        });
    }

    #[test]
    fn test_catch_all_addresses_are_written_as_on_the_board() {
        assert_eq!(display_url("/"), "/");
        assert_eq!(display_url("/blog/:id"), "/blog/:id");
        assert_eq!(display_url("/shop/*{slug}"), "/shop/*");
        assert_eq!(display_url("/shop/*{slug}?"), "/shop{/*}");
        assert_eq!(display_url("/*{slug}?"), "{/*}");
    }

    #[gpui::test]
    fn test_pages_and_layouts_say_where_they_run(cx: &mut App) {
        let panel = panel_for(Vec::new(), cx);
        panel.update(cx, |panel, cx| {
            for (route, boundary) in [
                (
                    page("/*{slug}?", "/p/app/[[...slug]]/page.tsx"),
                    ComponentBoundary::ClientComponent,
                ),
                (
                    route("/", AppRouterKind::Layout, "/p/app/layout.tsx", &[]),
                    ComponentBoundary::ServerComponent,
                ),
                (
                    route(
                        "/api",
                        AppRouterKind::RouteHandler,
                        "/p/app/api/route.ts",
                        &[],
                    ),
                    ComponentBoundary::ServerComponent,
                ),
            ] {
                let file = route.file_path.clone();
                panel
                    .index
                    .write()
                    .unwrap()
                    .set(file, crate::Indexed::App(route, Some(boundary)));
            }
            panel.index_changed(cx);
            // Rows: the catch-all page, /api, the layout.
            assert_eq!(
                panel.row_label(0),
                "Page {/*}, page.tsx, Client Component, selected"
            );
            assert_eq!(panel.runs_on(0).map(|badge| badge.0), Some("CLIENT"));
            assert_eq!(panel.row_label(1), "API route /api, route.ts");
            assert!(panel.runs_on(1).is_none());
            assert_eq!(panel.row_label(2), "Layout /, layout.tsx, Server Component");
            assert_eq!(panel.runs_on(2).map(|badge| badge.0), Some("SERVER"));
        });
    }

    #[gpui::test]
    fn test_pages_routes_and_server_actions_have_their_own_sections(cx: &mut App) {
        let panel = panel_for(vec![page("/", "/p/app/page.tsx")], cx);
        panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .set_apps(Path::new("/p"), vec![next_app("/p", "", Some("15.1"))]);
            set_entry(
                panel,
                "/p/pages/old.tsx",
                pages_route("/old", "/p/pages/old.tsx", false),
            );
            set_entry(
                panel,
                "/p/pages/api/health.ts",
                pages_route("/api/health", "/p/pages/api/health.ts", true),
            );
            set_entry(
                panel,
                "/p/actions/cart.ts",
                crate::Indexed::Actions(vec![
                    ("addToCart".to_string(), 8),
                    ("removeFromCart".to_string(), 20),
                ]),
            );
            panel.index_changed(cx);
            assert_eq!(
                heads(panel),
                [
                    "app/ · App Router",
                    "pages/ · Pages Router",
                    "Server actions · 2"
                ]
            );
            assert_eq!(panel.rows.len(), 5);
            assert_eq!(panel.row_label(1), "API route /api/health, health.ts");
            assert_eq!(panel.row_label(2), "Page /old, old.tsx, Client Component");
            assert_eq!(
                panel.row_label(3),
                "Server action addToCart, actions/cart.ts, line 8"
            );
            assert_eq!((panel.pages, panel.handlers, panel.total()), (2, 1, 5));
            assert_eq!(panel.notes.version.as_deref(), Some("15.1"));
            assert_eq!(route_count_text(1234), "1,234 routes");

            // The selection stays on an action whose line moved.
            panel.selected = Some(4);
            set_entry(
                panel,
                "/p/actions/cart.ts",
                crate::Indexed::Actions(vec![("removeFromCart".to_string(), 31)]),
            );
            panel.index_changed(cx);
            assert_eq!(
                panel.row_label(3),
                "Server action removeFromCart, actions/cart.ts, line 31, selected"
            );

            panel.set_filter(NextJsFilter::Pages, cx);
            assert_eq!(heads(panel), ["app/ · App Router", "pages/ · Pages Router"]);
            assert_eq!(panel.rows.len(), 2);
        });
    }

    #[gpui::test]
    async fn a_server_action_opens_at_its_line(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        let fs = fixture.workspace.read_with(cx, |workspace, cx| {
            workspace.project().read(cx).fs().clone()
        });
        fs.as_fake()
            .insert_file(
                "/p/actions.ts",
                b"'use server'\n\nexport async function save() {}\n".to_vec(),
            )
            .await;
        cx.run_until_parked();
        fixture.panel.update_in(cx, |panel, window, cx| {
            set_entry(
                panel,
                "/p/actions.ts",
                crate::Indexed::Actions(vec![("save".to_string(), 3)]),
            );
            panel.index_changed(cx);
            // Rows: / page, /about, /api/hook, the action, the layout.
            panel.activate(3, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(active_file(&fixture, cx), "actions.ts");
        let editor = fixture
            .workspace
            .read_with(cx, |workspace, cx| workspace.active_item_as::<Editor>(cx))
            .expect("the file is open");
        let head = editor.update(cx, |editor, cx| {
            let snapshot = editor.display_snapshot(cx);
            editor.selections.newest::<Point>(&snapshot).head()
        });
        assert_eq!(head, Point::new(2, 0));
    }

    #[gpui::test]
    async fn unread_files_show_a_card_over_partial_results(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .set_apps(Path::new("/p"), vec![next_app("/p", "", None)]);
            set_entry(panel, "/p/app/later/route.ts", crate::Indexed::Unread);
            set_entry(panel, "/p/app/broken/route.ts", crate::Indexed::Unread);
            panel.index_changed(cx);
        });
        let tree = a11y_tree(cx);
        assert!(tree.contains("Could not read 2 route files"), "{tree}");
        assert!(tree.contains(
            "app/broken/route.ts could not be opened or is too large. \
             Routes from the other 3 files are shown."
        ));
        assert!(tree.contains("\"Partial results\""));
        assert!(tree.contains("\"Open file\""));
        assert!(cx.debug_bounds("zenith-nextjs-unread").is_some());

        // The card goes with the focused button in it: the keyboard goes to the list.
        fixture.panel.update_in(cx, |panel, window, cx| {
            window.focus(&panel.open_unread_focus, cx);
        });
        draw_a11y(cx);
        // In the very frame that drops the card. Left to the workspace, the keyboard is on no
        // element in that frame and reaches the list only two frames later, which a screen
        // reader hears as the focus jumping away and back.
        cx.update(|window, cx| {
            fixture.panel.update(cx, |panel, cx| {
                let mut index = panel.index.write().unwrap();
                index.remove_file(Path::new("/p/app/later/route.ts"));
                index.remove_file(Path::new("/p/app/broken/route.ts"));
                drop(index);
                panel.index_changed(cx);
            });
            window.refresh();
            window.draw(cx).clear(cx);
            assert!(fixture.panel.read(cx).list_focus.is_focused(window));
        });
        draw_a11y(cx);
        assert!(cx.debug_bounds("zenith-nextjs-unread").is_none());
        assert!(
            fixture
                .panel
                .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
        );
    }

    #[gpui::test]
    async fn loading_ends_in_the_card_of_a_project_without_routes(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("next.config.mjs"), "export default {}\n").unwrap();
        let (fixture, cx) = fixture_with(Vec::new(), cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().set_apps(
                dir.path(),
                vec![NextApp {
                    dir: dir.path().to_path_buf(),
                    name: String::new(),
                    version: Some("15.1".to_string()),
                }],
            );
            panel.start_loading();
            cx.notify();
        });
        draw_a11y(cx);
        assert!(cx.debug_bounds("zenith-nextjs-loading").is_some());
        assert!(cx.debug_bounds("zenith-nextjs-chip-all").is_none());

        fixture
            .panel
            .update(cx, |panel, cx| panel.scan_finished(cx));
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-nextjs-loading").is_none());
        assert!(tree.contains("No app/ or pages/ folder"), "{tree}");
        assert!(tree.contains(
            "Found next in package.json but no routes directory. \
             Create app/page.tsx to get started."
        ));
        assert!(tree.contains("\"Open next.config.mjs\""));
        assert!(cx.debug_bounds("zenith-nextjs-open-config").is_some());

        // A routes folder, even an empty one, is not a missing one.
        std::fs::create_dir(dir.path().join("app")).unwrap();
        fixture
            .panel
            .update(cx, |panel, cx| panel.rebuild_in_background(cx));
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"No routes found\""), "{tree}");
        assert!(cx.debug_bounds("zenith-nextjs-open-config").is_none());
        assert!(cx.debug_bounds("zenith-nextjs-chip-all").is_some());
    }

    #[gpui::test]
    async fn a_project_that_is_no_app_any_more_shows_no_card(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("app")).unwrap();
        let (fixture, cx) = fixture_with(Vec::new(), cx).await;
        focus_panel(&fixture, cx);
        // `next` left the package.json: the folder has no app.
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .set_apps(dir.path(), Vec::new());
            panel.index_changed(cx);
        });
        let tree = a11y_tree(cx);
        assert!(!tree.contains("No app/ or pages/ folder"), "{tree}");
        assert!(tree.contains("\"No routes found\""), "{tree}");
        assert!(tree.contains("\"Re-scan\""), "{tree}");
        assert!(tree.contains("\"Next.js routes\""), "{tree}");
    }

    /// The empty card alone in a window.
    struct CardOnly(Entity<NextJsPanel>);

    impl Render for CardOnly {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |panel, cx| panel.render_empty_card(cx))
        }
    }

    /// Holds no asset, and notes each one asked for: an icon is only seen by the file it loads.
    struct AskedAssets(Arc<std::sync::Mutex<Vec<String>>>);

    impl gpui::AssetSource for AskedAssets {
        fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(path.to_string());
            Ok(None)
        }

        fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn the_empty_card_has_the_next_js_mark() {
        let asked: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
        let mut cx = gpui::HeadlessAppContext::with_asset_source(
            Arc::new(gpui::NoopTextSystem),
            Arc::new(AskedAssets(asked.clone())),
        );
        let window = cx
            .open_window(gpui::size(px(400.), px(400.)), |_, cx| {
                settings::init(cx);
                theme_settings::init(theme::LoadThemes::JustBase, cx);
                let panel =
                    cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), Arc::default(), cx));
                cx.new(|_| CardOnly(panel))
            })
            .expect("a window");
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
        })
        .expect("drawn");
        let asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        // Once a frame, and no other icon.
        let mark = IconName::ZenithNext.path().to_string();
        assert!(
            !asked.is_empty() && asked.iter().all(|path| *path == mark),
            "{asked:?}"
        );
    }

    #[gpui::test]
    fn apps_in_folders_of_one_name_are_told_apart(cx: &mut App) {
        let index = index_with(vec![
            page_below("/x/one/web", "/", "page.tsx"),
            page_below("/x/two/web", "/", "page.tsx"),
            page_below("/x/admin", "/", "page.tsx"),
            page_below("/y/site/apps/docs", "/", "page.tsx"),
            page_below("/z/site/apps/docs", "/", "page.tsx"),
        ]);
        {
            let mut index = index.write().unwrap();
            for root in ["/x/one/web", "/x/two/web", "/x/admin"] {
                index.set_apps(Path::new(root), vec![next_app(root, "", None)]);
            }
            for root in ["/y/site", "/z/site"] {
                index.set_apps(
                    Path::new(root),
                    vec![next_app(&format!("{root}/apps/docs"), "apps/docs", None)],
                );
            }
        }
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, _| {
            assert_eq!(
                heads(panel),
                [
                    "admin/app/ · App Router",
                    "one/web/app/ · App Router",
                    "two/web/app/ · App Router",
                    "y/site/apps/docs/app/ · App Router",
                    "z/site/apps/docs/app/ · App Router",
                ]
            );
            assert_eq!(panel.row_label(1), "Page /, in one/web, page.tsx");
        });
    }

    #[gpui::test]
    fn one_app_reached_through_two_folders_keeps_its_short_name(cx: &mut App) {
        let index = index_with(vec![page_below("/m/web", "/", "page.tsx")]);
        {
            let mut index = index.write().unwrap();
            index.set_apps(
                Path::new("/m"),
                vec![next_app("/m", "", None), next_app("/m/web", "web", None)],
            );
            index.set_apps(Path::new("/m/web"), vec![next_app("/m/web", "", None)]);
        }
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.update(cx, |panel, _| {
            assert_eq!(heads(panel), ["web/app/ · App Router"]);
        });

        // The same folder twice and another of its name: two names, not three.
        {
            let mut index = index.write().unwrap();
            index.set_apps(Path::new("/n/web"), vec![next_app("/n/web", "", None)]);
        }
        let other = page_below("/n/web", "/", "page.tsx");
        index.write().unwrap().insert(other);
        panel.update(cx, |panel, cx| {
            panel.index_changed(cx);
            // Apps come in the order of their folder below the workspace folder: the one
            // reached as `web` of `/m` is last.
            assert_eq!(
                heads(panel),
                ["n/web/app/ · App Router", "m/web/app/ · App Router"]
            );
        });
    }

    #[gpui::test]
    fn the_rows_of_two_apps_say_whose_they_are(cx: &mut App) {
        let index = index_with(vec![
            page_below("/w/apps/web", "/", "page.tsx"),
            page_below("/w/apps/admin", "/", "page.tsx"),
        ]);
        index.write().unwrap().set_apps(
            Path::new("/w"),
            vec![
                next_app("/w/apps/web", "apps/web", None),
                next_app("/w/apps/admin", "apps/admin", None),
            ],
        );
        let panel = cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, _| {
            assert_eq!(
                panel.row_label(0),
                "Page /, in apps/admin, page.tsx, selected"
            );
            assert_eq!(panel.row_label(1), "Page /, in apps/web, page.tsx");
        });
    }

    #[gpui::test]
    async fn open_file_opens_only_a_regular_file(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        // A file in the project's file system, a folder on the disk, which is where it is
        // checked, as it would be for a pipe.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("route.ts");
        std::fs::create_dir(&path).unwrap();
        let fs = fixture.workspace.read_with(cx, |workspace, cx| {
            workspace.project().read(cx).fs().clone()
        });
        fs.as_fake()
            .insert_tree(
                dir.path(),
                serde_json::json!({ "route.ts": "export async function GET() {}\n" }),
            )
            .await;
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().set_apps(
                dir.path(),
                vec![NextApp {
                    dir: dir.path().to_path_buf(),
                    name: "planted".to_string(),
                    version: None,
                }],
            );
            panel
                .index
                .write()
                .unwrap()
                .set(path.clone(), crate::Indexed::Unread);
            panel.index_changed(cx);
        });
        let button = node_center(cx, "Open file");
        cx.simulate_click(button, gpui::Modifiers::none());
        cx.run_until_parked();
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_none());
        });

        // The same button opens it once it is a file.
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "export async function GET() {}\n").unwrap();
        let button = node_center(cx, "Open file");
        cx.simulate_click(button, gpui::Modifiers::none());
        cx.run_until_parked();
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_some());
        });
    }

    #[gpui::test]
    async fn enter_on_the_options_button_opens_its_menu(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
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
        // Enter did not open the selected route as well.
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_none());
        });
    }

    #[gpui::test]
    async fn the_list_is_built_off_the_main_thread(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .insert(page("/new", "/p/app/new/page.tsx"));
            panel.rebuild_in_background(cx);
            assert_eq!(panel.rows.len(), 4);
        });
        cx.run_until_parked();
        assert_eq!(state(&fixture, cx).2, 5);
    }

    #[gpui::test]
    async fn the_header_has_the_options_menu_and_goes_in_the_bottom_dock(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        assert!(a11y_tree(cx).contains("\"Options\""));
        fixture.panel.update(cx, |panel, _| {
            assert!(panel.position_is_valid(DockPosition::Left));
            assert!(panel.position_is_valid(DockPosition::Bottom));
            assert!(panel.position_is_valid(DockPosition::Right));
        });
        cx.update(|_, cx| cx.set_global(RailsActive));
        draw_a11y(cx);
        assert!(cx.debug_bounds("zenith-nextjs-header").is_some());
        cx.update(|_, cx| set_dock(DockPosition::Bottom, cx));
        cx.run_until_parked();
        draw_a11y(cx);
        // The panel is drawn there, without a title of its own.
        assert!(cx.debug_bounds("zenith-nextjs-chip-all").is_some());
        assert!(cx.debug_bounds("zenith-nextjs-header").is_none());
    }

    fn draw_at(fixture: &Fixture, width: f32, cx: &mut VisualTestContext) {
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
    }

    /// Whether a badge shows in its row's box: whole or absent, never cut.
    fn badge_shown(cx: &mut VisualTestContext, ix: usize, label: &str, width: f32) -> bool {
        let outer: &'static str = Box::leak(format!("zenith-nextjs-badges-{ix}").into_boxed_str());
        let badge: &'static str =
            Box::leak(format!("zenith-nextjs-badge-{ix}-{label}").into_boxed_str());
        let outer = cx.debug_bounds(outer).expect("badges");
        cx.debug_bounds(badge).is_some_and(|inner| {
            let slack = px(0.5);
            let inside = inner.left() >= outer.left() - slack
                && inner.right() <= outer.right() + slack
                && inner.top() >= outer.top() - slack
                && inner.bottom() <= outer.bottom() + slack;
            assert!(
                inside || inner.top() >= outer.bottom() - slack,
                "{badge} cut at {width}: {inner:?} {outer:?}"
            );
            inside
        })
    }

    #[gpui::test]
    async fn the_method_badges_are_shown_all_or_none(cx: &mut TestAppContext) {
        let routes = vec![route(
            "/api/orders/:id",
            AppRouterKind::RouteHandler,
            "/p/app/api/orders/[id]/route.ts",
            &["GET", "PATCH", "DELETE"],
        )];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        for width in [240., 268., 300., 320., 340., 360., 400., 440., 475., 700.] {
            draw_at(&fixture, width, cx);
            let [get, patch, delete] =
                ["GET", "PATCH", "DELETE"].map(|label| badge_shown(cx, 0, label, width));
            assert!(
                get == patch && patch == delete,
                "at {width}: {get} {patch} {delete}"
            );
            if width >= 475. {
                assert!(get, "there is room for the methods at {width}");
            }
        }
    }

    #[gpui::test]
    async fn the_group_and_free_room_give_way_before_the_name(cx: &mut TestAppContext) {
        let beside = |kind: AppRouterKind, file: &str| route("/pricing", kind, file, &[]);
        let routes = vec![
            page("/pricing", "/p/app/(marketing)/pricing/page.tsx"),
            beside(
                AppRouterKind::Loading,
                "/p/app/(marketing)/pricing/loading.tsx",
            ),
            beside(AppRouterKind::Error, "/p/app/(marketing)/pricing/error.tsx"),
            beside(
                AppRouterKind::Layout,
                "/p/app/(marketing)/pricing/layout.tsx",
            ),
            route("/", AppRouterKind::Error, "/p/app/error.tsx", &[]),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            let page = page("/pricing", "/p/app/(marketing)/pricing/page.tsx");
            let boundary = Some(ComponentBoundary::ServerComponent);
            set_entry(
                panel,
                "/p/app/(marketing)/pricing/page.tsx",
                crate::Indexed::App(page, boundary),
            );
            let error = route("/", AppRouterKind::Error, "/p/app/error.tsx", &[]);
            let boundary = Some(ComponentBoundary::ClientComponent);
            set_entry(
                panel,
                "/p/app/error.tsx",
                crate::Indexed::App(error, boundary),
            );
            panel.index_changed(cx);
        });
        // The page's row, and the last line: `app/error.tsx` under the boundaries.
        let last = fixture.panel.read_with(cx, |panel, _| {
            panel
                .rows
                .iter()
                .position(|row| {
                    row.part == Part::Boundaries
                        && panel.texts[row.route].app_path == "app/error.tsx"
                })
                .expect("the boundary line")
        });
        let last: &'static str = Box::leak(format!("zenith-nextjs-url-{last}").into_boxed_str());
        let names = |cx: &mut VisualTestContext| {
            ["zenith-nextjs-url-0", last]
                .map(|selector| cx.debug_bounds(selector).expect(selector).size.width)
        };
        draw_at(&fixture, 900., cx);
        let whole = names(cx);
        for width in [268., 320., 475., 240.] {
            draw_at(&fixture, width, cx);
            assert_eq!(names(cx), whole, "a name is cut at {width}");
        }
    }

    #[gpui::test]
    async fn a_badge_is_hidden_only_when_it_does_not_fit_beside_the_name(cx: &mut TestAppContext) {
        let server = ComponentBoundary::ServerComponent;
        let client = ComponentBoundary::ClientComponent;
        let pages = [
            ("/blog", "/p/app/blog/page.tsx", server),
            ("/blog/new", "/p/app/blog/new/page.tsx", server),
            ("/blog/new/a", "/p/app/blog/new/a/page.tsx", server),
            ("/cart", "/p/app/cart/page.tsx", client),
            ("/cart/pay", "/p/app/cart/pay/page.tsx", client),
            ("/cart/pay/a", "/p/app/cart/pay/a/page.tsx", client),
        ];
        let routes = pages.map(|(url, file, _)| page(url, file)).to_vec();
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            for (url, file, boundary) in pages {
                set_entry(
                    panel,
                    file,
                    crate::Indexed::App(page(url, file), Some(boundary)),
                );
            }
            panel.index_changed(cx);
        });
        cx.run_until_parked();
        let depths = fixture.panel.read_with(cx, |panel, _| {
            panel.rows.iter().map(|row| row.depth).collect::<Vec<_>>()
        });
        assert_eq!(depths, [0, 1, 2, 0, 1, 2]);
        let bounds = |cx: &mut VisualTestContext, part: &str| {
            let selector: &'static str =
                Box::leak(format!("zenith-nextjs-{part}").into_boxed_str());
            cx.debug_bounds(selector).expect(selector)
        };
        // With room for everything: the row width that each name and its badges need.
        draw_at(&fixture, 900., cx);
        let needed: Vec<(Pixels, Pixels)> = (0..pages.len())
            .map(|ix| {
                let row = bounds(cx, &format!("row-{ix}"));
                let name = bounds(cx, &format!("url-{ix}"));
                let page = bounds(cx, &format!("badge-{ix}-PAGE"));
                let runs_on = bounds(cx, &format!("runs-on-{ix}"));
                let gap = runs_on.left() - page.right();
                let needed = name.right() - row.left() + gap + (row.right() - page.left());
                (needed, name.size.width)
            })
            .collect();
        for (needed, _) in &needed {
            assert!(
                *needed < px(480.),
                "the widths below never reach {needed:?}"
            );
        }
        let mut wrong = Vec::new();
        for width in (240..=480).step_by(2) {
            let width = width as f32;
            draw_at(&fixture, width, cx);
            for (ix, (needed, natural)) in needed.iter().enumerate() {
                let row = bounds(cx, &format!("row-{ix}")).size.width;
                let name = bounds(cx, &format!("url-{ix}")).size.width;
                let shown = badge_shown(cx, ix, "PAGE", width);
                // A pixel for rounding.
                if row >= *needed + px(1.) && (!shown || name < *natural) {
                    wrong.push(format!(
                        "row {ix} at {width}: PAGE {shown}, name {name:?}/{natural:?}, \
                         row {row:?} needs {needed:?}"
                    ));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} hidden with room: {wrong:#?}",
            wrong.len()
        );
    }

    #[gpui::test]
    async fn a_long_name_keeps_its_share_of_a_deep_row(cx: &mut TestAppContext) {
        let mut url = String::new();
        let routes: Vec<_> = (0..7)
            .map(|_| {
                url.push_str("/organisation");
                page(&url, &format!("/p/app{url}/page.tsx"))
            })
            .collect();
        let deepest = routes[6].clone();
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            let boundary = Some(ComponentBoundary::ServerComponent);
            panel.index.write().unwrap().set(
                deepest.file_path.clone(),
                crate::Indexed::App(deepest, boundary),
            );
            panel.index_changed(cx);
        });
        draw_at(&fixture, 240., cx);
        let row = cx.debug_bounds("zenith-nextjs-row-6").expect("row");
        let name = cx.debug_bounds("zenith-nextjs-url-6").expect("url");
        // The row without its sides' padding: 6 px around it, 8 px and a 16 px step per level.
        let content = row.size.width - px(12. + 8. + 16. * 6. + 10.);
        assert!(
            name.size.width >= content * 0.35 - px(1.),
            "{name:?} of {content:?}"
        );
    }

    /// Where a name and the badges beside it start and end in a row with room for everything.
    /// A group is not counted: it gives up all its room.
    fn room_needed(cx: &mut VisualTestContext, ix: usize, first_badge: &str) -> Pixels {
        let bounds = |cx: &mut VisualTestContext, part: String| {
            let selector: &'static str = Box::leak(part.into_boxed_str());
            cx.debug_bounds(selector).expect(selector)
        };
        let row = bounds(cx, format!("zenith-nextjs-row-{ix}"));
        let url = bounds(cx, format!("zenith-nextjs-url-{ix}"));
        let badge = bounds(cx, format!("zenith-nextjs-badge-{ix}-{first_badge}"));
        // Each badge brings the 6 px gap before it.
        url.right() - row.left() + px(6.) + (row.right() - badge.left())
    }

    #[gpui::test]
    async fn every_badge_of_a_short_row_shows_when_it_fits(cx: &mut TestAppContext) {
        let beside = |kind: AppRouterKind, file: &str| route("/", kind, file, &[]);
        let routes = vec![
            page("/", "/p/app/page.tsx"),
            beside(AppRouterKind::Loading, "/p/app/loading.tsx"),
            beside(AppRouterKind::Error, "/p/app/error.tsx"),
            beside(AppRouterKind::Layout, "/p/app/layout.tsx"),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            let boundary = Some(ComponentBoundary::ServerComponent);
            let file = "/p/app/page.tsx";
            set_entry(panel, file, crate::Indexed::App(page("/", file), boundary));
            panel.index_changed(cx);
        });
        for width in [390., 700.] {
            draw_at(&fixture, width, cx);
            for label in ["LOADING", "ERROR", "LAYOUT", "PAGE"] {
                assert!(badge_shown(cx, 0, label, width), "{label} at {width}");
            }
        }
    }

    #[gpui::test]
    async fn badges_stay_at_the_right_edge(cx: &mut TestAppContext) {
        let routes = vec![
            page("/about", "/p/app/about/page.tsx"),
            page("/blog", "/p/app/(marketing)/blog/page.tsx"),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        for width in [240., 480., 900.] {
            draw_at(&fixture, width, cx);
            for (row, badge) in [
                ("zenith-nextjs-row-0", "zenith-nextjs-badge-0-PAGE"),
                ("zenith-nextjs-row-1", "zenith-nextjs-badge-1-PAGE"),
            ] {
                let row = cx.debug_bounds(row).expect(row);
                let badge = cx.debug_bounds(badge).expect(badge);
                // 6 px around the row and 10 px inside it.
                let off = (row.right() - px(16.) - badge.right()).abs();
                assert!(off <= px(1.), "{badge:?} in {row:?} at {width}");
            }
        }
    }

    #[gpui::test]
    async fn a_route_group_gives_way_before_a_badge(cx: &mut TestAppContext) {
        let page_file = "/p/app/(marketing)/about/page.tsx";
        let routes = vec![
            page("/about", page_file),
            route(
                "/api/users",
                AppRouterKind::RouteHandler,
                "/p/app/(admin)/api/users/route.ts",
                &["GET", "POST"],
            ),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            let boundary = Some(ComponentBoundary::ServerComponent);
            let route = page("/about", page_file);
            set_entry(panel, page_file, crate::Indexed::App(route, boundary));
            panel.index_changed(cx);
        });
        cx.run_until_parked();
        draw_at(&fixture, 900., cx);
        let rows = [(0, "PAGE"), (1, "GET")].map(|(ix, badge)| {
            let selector: &'static str =
                Box::leak(format!("zenith-nextjs-group-{ix}").into_boxed_str());
            assert!(cx.debug_bounds(selector).is_some(), "{selector}");
            let needed = room_needed(cx, ix, badge);
            assert!(needed < px(480.), "the widths below never reach {needed:?}");
            (ix, badge, needed)
        });
        let mut wrong = Vec::new();
        for width in (220..=480).step_by(2) {
            let width = width as f32;
            draw_at(&fixture, width, cx);
            for (ix, badge, needed) in rows {
                let selector: &'static str =
                    Box::leak(format!("zenith-nextjs-row-{ix}").into_boxed_str());
                let row = cx.debug_bounds(selector).expect("row");
                if ix == 1 {
                    let api = cx.debug_bounds("zenith-nextjs-badge-1-API").expect("API");
                    assert!(api.right() <= row.right(), "API cut at {width}");
                }
                // A pixel for rounding.
                if row.size.width >= needed + px(1.) && !badge_shown(cx, ix, badge, width) {
                    wrong.push(format!("{badge} at {width}, needs {needed:?}"));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} hidden with room: {wrong:?}",
            wrong.len()
        );
    }

    #[gpui::test]
    async fn a_url_keeps_a_quarter_of_the_row_beside_method_badges(cx: &mut TestAppContext) {
        let handler = |url: &str, file: &str, methods: &[&str]| {
            route(url, AppRouterKind::RouteHandler, file, methods)
        };
        let routes = vec![
            handler(
                "/api/organisations/orders",
                "/p/app/api/organisations/orders/route.ts",
                &["GET", "POST", "PUT", "PATCH", "DELETE"],
            ),
            handler(
                "/api/x",
                "/p/app/api/x/route.ts",
                &["GET", "PUT", "PATCH", "DELETE"],
            ),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        draw_at(&fixture, 900., cx);
        let natural = ["zenith-nextjs-url-0", "zenith-nextjs-url-1"]
            .map(|url| cx.debug_bounds(url).expect(url).size.width);
        for width in (240..=480).step_by(8) {
            draw_at(&fixture, width as f32, cx);
            for (ix, natural) in natural.iter().enumerate() {
                let row: &'static str =
                    Box::leak(format!("zenith-nextjs-row-{ix}").into_boxed_str());
                let url: &'static str =
                    Box::leak(format!("zenith-nextjs-url-{ix}").into_boxed_str());
                let row = cx.debug_bounds(row).expect(row).size.width;
                let url = cx.debug_bounds(url).expect(url).size.width;
                assert!(
                    url >= (*natural).min(row * 0.25),
                    "row {ix} at {width}: {url:?} of {natural:?}, row {row:?}"
                );
            }
        }
    }

    #[gpui::test]
    async fn one_badge_leaves_a_long_url_most_of_a_wide_row(cx: &mut TestAppContext) {
        let url = format!("/{}", "organisation".repeat(6));
        let routes = vec![page(&url, "/p/app/long/page.tsx")];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        draw_at(&fixture, 480., cx);
        let name = cx.debug_bounds("zenith-nextjs-url-0").expect("url");
        assert!(name.size.width > px(300.), "{name:?}");
    }

    /// The test text system, keeping every line it is asked to lay out: what is painted.
    struct Painted {
        inner: gpui::NoopTextSystem,
        lines: std::sync::Mutex<Vec<String>>,
    }

    impl gpui::PlatformTextSystem for Painted {
        fn add_fonts(&self, fonts: Vec<std::borrow::Cow<'static, [u8]>>) -> gpui::Result<()> {
            self.inner.add_fonts(fonts)
        }
        fn all_font_names(&self) -> Vec<String> {
            self.inner.all_font_names()
        }
        fn font_id(&self, font: &gpui::Font) -> gpui::Result<gpui::FontId> {
            self.inner.font_id(font)
        }
        fn font_metrics(&self, font: gpui::FontId) -> gpui::FontMetrics {
            self.inner.font_metrics(font)
        }
        fn typographic_bounds(
            &self,
            font: gpui::FontId,
            glyph: gpui::GlyphId,
        ) -> gpui::Result<gpui::Bounds<f32>> {
            self.inner.typographic_bounds(font, glyph)
        }
        fn advance(
            &self,
            font: gpui::FontId,
            glyph: gpui::GlyphId,
        ) -> gpui::Result<gpui::Size<f32>> {
            self.inner.advance(font, glyph)
        }
        fn glyph_for_char(&self, font: gpui::FontId, ch: char) -> Option<gpui::GlyphId> {
            self.inner.glyph_for_char(font, ch)
        }
        fn glyph_raster_bounds(
            &self,
            params: &gpui::RenderGlyphParams,
        ) -> gpui::Result<gpui::Bounds<gpui::DevicePixels>> {
            self.inner.glyph_raster_bounds(params)
        }
        fn rasterize_glyph(
            &self,
            params: &gpui::RenderGlyphParams,
            bounds: gpui::Bounds<gpui::DevicePixels>,
        ) -> gpui::Result<(gpui::Size<gpui::DevicePixels>, Vec<u8>)> {
            self.inner.rasterize_glyph(params, bounds)
        }
        fn layout_line(
            &self,
            text: &str,
            font_size: Pixels,
            runs: &[gpui::FontRun],
        ) -> gpui::LineLayout {
            self.lines.lock().unwrap().push(text.to_string());
            self.inner.layout_line(text, font_size, runs)
        }
        fn recommended_rendering_mode(
            &self,
            font: gpui::FontId,
            font_size: Pixels,
        ) -> gpui::TextRenderingMode {
            self.inner.recommended_rendering_mode(font, font_size)
        }
    }

    /// A name a few hundredths of a pixel short of its width is drawn with an ellipsis, which
    /// bounds rounded to device pixels cannot show. So this reads the drawn text.
    #[test]
    fn a_short_name_is_not_cut_while_the_badges_shrink() {
        let painted = Arc::new(Painted {
            inner: gpui::NoopTextSystem::new(),
            lines: Default::default(),
        });
        let mut cx = gpui::HeadlessAppContext::new(painted.clone());
        cx.update(|cx| {
            workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
        });
        // Names of 5 and 10 characters, whose widths are near whole numbers.
        let urls = ["/shop", "/blog", "/cart", "/api/users"];
        let mut routes = Vec::new();
        for url in urls {
            for (kind, file) in [
                (AppRouterKind::Page, "page"),
                (AppRouterKind::Loading, "loading"),
                (AppRouterKind::Error, "error"),
                (AppRouterKind::Layout, "layout"),
            ] {
                routes.push(route(url, kind, &format!("/p/app{url}/{file}.tsx"), &[]));
            }
        }
        let index = index_with(routes);
        let mut cut = Vec::new();
        for width in 200..=500 {
            let index = index.clone();
            let window = cx
                .open_window(gpui::size(px(width as f32), px(600.)), |_, cx| {
                    cx.new(|cx| NextJsPanel::new(WeakEntity::new_invalid(), index, cx))
                })
                .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.remove_window();
            })
            .unwrap();
            let lines = std::mem::take(&mut *painted.lines.lock().unwrap());
            for url in urls {
                assert!(
                    lines.iter().any(|line| line == url),
                    "{url} not drawn at {width}"
                );
            }
            cut.extend(
                lines
                    .into_iter()
                    .filter(|line| line.starts_with('/') && line.contains('…'))
                    .map(|line| (width, line)),
            );
        }
        assert!(cut.is_empty(), "{} cut names: {cut:?}", cut.len());
    }

    #[gpui::test]
    async fn a_route_row_says_all_of_it_on_hover(cx: &mut TestAppContext) {
        let routes = vec![
            route(
                "/api/orders",
                AppRouterKind::RouteHandler,
                "/p/app/api/orders/route.ts",
                &["GET", "DELETE"],
            ),
            page("/shop", "/p/app/shop/page.tsx"),
            route("/shop", AppRouterKind::Error, "/p/app/shop/error.tsx", &[]),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        focus_panel(&fixture, cx);
        for (row, tooltip) in [
            (
                "zenith-nextjs-row-0",
                "zenith-tooltip-/api/orders \u{b7} GET DELETE \u{b7} app/api/orders/route.ts",
            ),
            (
                "zenith-nextjs-row-1",
                "zenith-tooltip-/shop \u{b7} error boundary \u{b7} app/shop/page.tsx",
            ),
        ] {
            draw_at(&fixture, 480., cx);
            let at = cx.debug_bounds(row).expect(row).center();
            cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert!(cx.debug_bounds(tooltip).is_some(), "{tooltip}");
        }
    }

    #[gpui::test]
    fn a_tooltip_of_a_long_address_is_bounded(cx: &mut App) {
        let long = "a".repeat(10_000);
        let url = format!("/{long}");
        let file = format!("/p/app/{long}/page.tsx");
        let panel = panel_for(vec![page(&url, &file)], cx);
        let tooltip = panel.read(cx).row_tooltip(0);
        assert!(tooltip.chars().count() < 500, "{}", tooltip.len());
        assert!(tooltip.ends_with("/page.tsx"), "the file name stays");
    }

    #[gpui::test]
    async fn a_page_under_a_boundary_is_not_said_to_have_none(cx: &mut TestAppContext) {
        let routes = vec![
            route("/", AppRouterKind::Error, "/p/app/error.tsx", &[]),
            page("/about", "/p/app/about/page.tsx"),
        ];
        let (fixture, cx) = fixture_with(routes, cx).await;
        focus_panel(&fixture, cx);
        draw_at(&fixture, 480., cx);
        let at = cx
            .debug_bounds("zenith-nextjs-row-0")
            .expect("row")
            .center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("zenith-tooltip-/about \u{b7} app/about/page.tsx")
                .is_some(),
            "{}",
            fixture.panel.read_with(cx, |panel, _| panel.row_tooltip(0))
        );
    }

    #[gpui::test]
    fn test_a_tooltip_names_the_files_beside_the_page(cx: &mut App) {
        let beside = |kind: AppRouterKind, file: &str| route("/shop", kind, file, &[]);
        let panel = panel_for(
            vec![
                page("/shop", "/p/app/shop/page.tsx"),
                beside(AppRouterKind::Loading, "/p/app/shop/loading.tsx"),
                beside(AppRouterKind::Error, "/p/app/shop/error.tsx"),
                beside(AppRouterKind::Layout, "/p/app/shop/layout.tsx"),
            ],
            cx,
        );
        assert_eq!(
            panel.read(cx).row_tooltip(0),
            "/shop \u{b7} loading \u{b7} error boundary \u{b7} layout \u{b7} app/shop/page.tsx"
        );
    }

    #[gpui::test]
    fn test_a_tooltip_shows_what_would_hide_or_reorder_text(cx: &mut App) {
        let panel = panel_for(
            vec![page(
                "/a\u{202e}b\u{200b}c",
                "/p/app/a\u{2066}b\u{2028}c/page.tsx",
            )],
            cx,
        );
        let tooltip = panel.read(cx).row_tooltip(0);
        for hidden in ['\u{202e}', '\u{200b}', '\u{2066}', '\u{2028}'] {
            assert!(!tooltip.contains(hidden), "{tooltip:?}");
        }
        assert!(tooltip.contains("\\u{202e}"), "{tooltip}");
    }

    #[gpui::test]
    async fn a_handler_row_keeps_its_api_badge(cx: &mut TestAppContext) {
        let routes = vec![route(
            "/api/organisations/:organisation/orders/:order/notes",
            AppRouterKind::RouteHandler,
            "/p/app/api/route.ts",
            &["GET", "DELETE"],
        )];
        let (fixture, cx) = fixture_with(routes, cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        for width in [240., 268., 320., 475.] {
            draw_at(&fixture, width, cx);
            let row = cx.debug_bounds("zenith-nextjs-row-0").expect("row");
            let api = cx.debug_bounds("zenith-nextjs-badge-0-API").expect("API");
            assert!(
                api.top() < row.top() + px(12.)
                    && api.size.width > px(20.)
                    && api.right() <= row.right(),
                "at {width}: {api:?} in {row:?}"
            );
        }
    }

    #[gpui::test]
    async fn unread_files_mark_the_footer_with_a_warning(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());
        fixture.panel.update(cx, |panel, cx| {
            set_entry(panel, "/p/app/broken/route.ts", crate::Indexed::Unread);
            panel.index_changed(cx);
        });
        let tree = a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());
        assert!(tree.contains("\"1 file unread \u{b7} 3 routes\""), "{tree}");
        assert!(
            tree.contains("Warning: the results are incomplete"),
            "{tree}"
        );
    }

    #[gpui::test]
    async fn the_empty_card_is_in_the_middle(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("next.config.mjs"), "export default {}\n").unwrap();
        let (fixture, cx) = fixture_with(Vec::new(), cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().set_apps(
                dir.path(),
                vec![NextApp {
                    dir: dir.path().to_path_buf(),
                    name: String::new(),
                    version: Some("15.1".to_string()),
                }],
            );
            panel.rebuild_in_background(cx);
        });
        cx.run_until_parked();
        draw_a11y(cx);
        let card = cx.debug_bounds("zenith-nextjs-empty-card").expect("card");
        let list = cx.debug_bounds("zenith-nextjs-list").expect("list");
        assert!(
            (card.center().y - list.center().y).abs() < px(2.),
            "{card:?} in {list:?}"
        );
    }

    #[gpui::test]
    async fn muted_text_on_the_selected_row_is_made_readable(cx: &mut TestAppContext) {
        let routes = vec![page("/pricing", "/p/app/(marketing)/pricing/page.tsx")];
        let (fixture, cx) = fixture_with(routes, cx).await;
        focus_panel(&fixture, cx);
        draw_a11y(cx);
        fixture.panel.read_with(cx, |panel, _| {
            let colors = panel.quiet_colors.borrow();
            assert!(
                matches!(colors.get(&0), Some(Color::Custom(_))),
                "{colors:?}"
            );
        });
        // A server action's line has its own muted text.
        fixture.panel.update(cx, |panel, cx| {
            let actions = vec![("save".to_string(), 3)];
            set_entry(panel, "/p/actions.ts", crate::Indexed::Actions(actions));
            panel.index_changed(cx);
            panel.select(1, cx);
        });
        draw_a11y(cx);
        fixture.panel.read_with(cx, |panel, _| {
            let colors = panel.quiet_colors.borrow();
            assert!(
                matches!(colors.get(&1), Some(Color::Custom(_))),
                "{colors:?}"
            );
        });
    }

    #[gpui::test]
    async fn the_chips_wrap_in_a_narrow_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.right_dock().update(cx, |dock, cx| {
                dock.resize_panel_sizes(Some(px(160.)), None, window, cx)
            });
        });
        cx.run_until_parked();
        draw_a11y(cx);
        let header = cx.debug_bounds("zenith-nextjs-header").expect("header");
        assert!(header.size.width <= px(161.), "{:?}", header.size.width);
        for chip in [
            "zenith-nextjs-chip-all",
            "zenith-nextjs-chip-pages",
            "zenith-nextjs-chip-apis",
        ] {
            let chip = cx.debug_bounds(chip).expect(chip);
            assert!(chip.right() <= header.right(), "{chip:?} in {header:?}");
        }
    }

    /// Writes `zenith.nextjs.dock` into the user settings, as an edited settings file would.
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
                    .nextjs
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
                dock.read(cx).panel::<NextJsPanel>().is_some()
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
            NextJsSettings::from_settings(&content).dock,
            DockPosition::Right
        );
        content
            .zenith
            .get_or_insert_default()
            .nextjs
            .get_or_insert_default()
            .dock = Some(settings::DockPosition::Left);
        assert_eq!(
            NextJsSettings::from_settings(&content).dock,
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
        focus_panel(&fixture, cx);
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
        assert!(saved.contains("\"nextjs\""), "{saved}");
        assert!(saved.contains("\"dock\": \"bottom\""), "{saved}");
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Bottom], DockPosition::Bottom)
        );
    }

    #[gpui::test]
    async fn move_to_offers_the_three_docks(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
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
    async fn files_left_out_before_anything_is_read_keep_the_loading_state(
        cx: &mut TestAppContext,
    ) {
        let (fixture, cx) = fixture_with(Vec::new(), cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.start_loading();
            // As a listing over the cap says it, before the worker has read a file.
            panel
                .index
                .write()
                .unwrap()
                .set_left_out(std::path::Path::new("/p"), vec!["/p/x.ts".into()]);
            panel.rebuild_in_background(cx);
        });
        cx.run_until_parked();
        fixture.panel.read_with(cx, |panel, _| {
            assert!(panel.is_loading());
            assert!(panel.shown() == Shown::Loading);
        });

        // With the scan over and nothing to list, the footer says why.
        fixture
            .panel
            .update(cx, |panel, cx| panel.scan_finished(cx));
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        fixture.panel.read_with(cx, |panel, _| {
            assert!(!panel.is_loading());
            assert!(panel.shown() == Shown::List);
        });
        assert!(tree.contains("not all files read"), "{tree}");
    }

    #[gpui::test]
    async fn badges_on_the_selected_row_are_drawn_readable_on_it(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().set(
                PathBuf::from("/p/app/about/page.tsx"),
                crate::Indexed::App(
                    route("/about", AppRouterKind::Page, "/p/app/about/page.tsx", &[]),
                    Some(ComponentBoundary::ServerComponent),
                ),
            );
            panel.index_changed(cx);
        });
        cx.update(|_, cx| {
            // A selection the badges' own colours do not read on.
            let mut theme = (**cx.theme()).clone();
            theme.styles.colors.ghost_element_selected = gpui::hsla(0., 0., 0.45, 1.);
            theme.styles.status.success_background = gpui::transparent_black();
            theme::GlobalTheme::update_theme(cx, Arc::new(theme));
        });
        // The page's "runs on" badge, and a handler's method.
        for (row, label) in [(1, "SERVER"), (2, "GET")] {
            fixture.panel.update(cx, |panel, cx| {
                panel.selected = Some(row);
                cx.notify();
            });
            draw_a11y(cx);
            let (ink, plain) = cx.update(|_, cx| {
                (
                    Tone::Ok.colors_on_row(cx.theme(), true).1,
                    Tone::Ok.colors(cx.theme()).1,
                )
            });
            assert_ne!(ink, plain);
            let selector = Box::leak(zenith_ui::badge_ink(label, ink).into_boxed_str());
            assert!(cx.debug_bounds(selector).is_some(), "{label}");
        }
    }
}
