mod actions;
mod apps;
pub mod nextjs_panel;
mod setup;
pub use actions::ServerAction;
pub use apps::NextApp;
pub use nextjs_panel::{
    NextFilter, NextJsFilter, NextJsPanel, PreviousFilter, ShowAllRoutes, ShowPages,
    ShowRouteHandlers, ToggleNextJsPanel,
};
pub use setup::{NextJsSettings, init};

use apps::{CONFIG_FILES, MANIFEST_MAX_BYTES, excluded, find_apps, read_inside};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AppRouterKind {
    Page,
    Layout,
    Loading,
    Error,
    RouteHandler,
    NotFound,
    Template,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComponentBoundary {
    ServerComponent,
    ClientComponent,
    ServerAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRoute {
    pub url_path: String,
    pub kind: AppRouterKind,
    pub file_path: PathBuf,
    /// The `app/` or `src/app/` folder the file is below.
    pub app_root: PathBuf,
    pub is_dynamic: bool,
    pub dynamic_params: Vec<String>,
    pub http_methods: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RscDiagnostic {
    pub file_path: PathBuf,
    pub line: usize,
    pub message: String,
}

/// The App Router special files, by file name: `page`, `layout`, `loading`, `error`, `route`,
/// `not-found` or `template` with a js, jsx, ts, tsx or mjs extension. `page.test.tsx` and
/// `layout.css` are not special files.
fn kind_of_file_name(name: &str) -> Option<AppRouterKind> {
    let (stem, extension) = name.rsplit_once('.')?;
    if !matches!(extension, "js" | "jsx" | "ts" | "tsx" | "mjs") {
        return None;
    }
    Some(match stem {
        "page" => AppRouterKind::Page,
        "layout" => AppRouterKind::Layout,
        "loading" => AppRouterKind::Loading,
        "error" => AppRouterKind::Error,
        "route" => AppRouterKind::RouteHandler,
        "not-found" => AppRouterKind::NotFound,
        "template" => AppRouterKind::Template,
        _ => return None,
    })
}

/// What the index takes from a path under a worktree root (unix separators): the app dir it
/// lies under (`app` or `src/app`) and its kind. Only special files below an app dir count, and
/// nothing below `node_modules/`, `.next/` or `vendor/`.
pub(crate) fn classify(rel: &str) -> Option<(&'static str, AppRouterKind)> {
    let app_dir = ["app", "src/app"].into_iter().find(|dir| {
        rel.strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
    })?;
    if rel
        .split('/')
        .any(|part| matches!(part, "node_modules" | ".next" | "vendor"))
    {
        return None;
    }
    let kind = kind_of_file_name(rel.rsplit('/').next()?)?;
    Some((app_dir, kind))
}

/// Lines longer than this are not looked at for HTTP methods: a minified or hostile file is one
/// huge line.
/// ponytail: a handler declaration is a short line. Raise it if a generated one is missed.
const MAX_METHOD_LINE_BYTES: usize = 4 * 1024;

const HTTP_METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// A route of the Pages Router: one per file below `pages/` or `src/pages/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagesRoute {
    pub url_path: String,
    pub file_path: PathBuf,
    /// The `pages/` or `src/pages/` folder the file is below.
    pub pages_root: PathBuf,
    pub is_dynamic: bool,
    pub dynamic_params: Vec<String>,
    pub is_api: bool,
}

fn is_script(rel: &str) -> bool {
    rel.rsplit_once('.')
        .is_some_and(|(_, extension)| matches!(extension, "js" | "jsx" | "ts" | "tsx" | "mjs"))
}

/// The part of a worktree-relative path below the app folder `app` (empty = the root).
fn below_app<'a>(app: &str, rel: &'a str) -> Option<&'a str> {
    if app.is_empty() {
        Some(rel)
    } else {
        rel.strip_prefix(app)?.strip_prefix('/')
    }
}

/// [`classify`] for an app in a folder of the worktree.
pub(crate) fn classify_in(app: &str, rel: &str) -> Option<(&'static str, AppRouterKind)> {
    classify(below_app(app, rel)?)
}

/// What a script of an app is to the index.
#[derive(Debug, PartialEq)]
pub(crate) enum FileRole<'a> {
    App {
        app: &'a str,
        app_dir: &'static str,
        kind: AppRouterKind,
    },
    Pages {
        app: &'a str,
        pages_dir: &'static str,
        /// The path below `pages_dir`.
        rel: &'a str,
    },
    /// Anything else: it may hold server actions.
    Script,
}

/// What a worktree-relative path is, given the app folders of its worktree. The deepest app that
/// holds the file wins; a file in no app is nothing.
pub(crate) fn file_role<'a>(apps: &[&'a str], rel: &'a str) -> Option<FileRole<'a>> {
    if !is_script(rel) || excluded(rel) {
        return None;
    }
    let (app, below) = apps
        .iter()
        .filter_map(|&app| Some((app, below_app(app, rel)?)))
        .max_by_key(|(app, _)| app.len())?;
    if let Some((app_dir, kind)) = classify_in(app, rel) {
        return Some(FileRole::App { app, app_dir, kind });
    }
    let pages = ["pages", "src/pages"]
        .into_iter()
        .find_map(|dir| Some((dir, below.strip_prefix(dir)?.strip_prefix('/')?)));
    if let Some((pages_dir, rel)) = pages {
        return Some(FileRole::Pages {
            app,
            pages_dir,
            rel,
        });
    }
    (!below.ends_with(".d.ts")).then_some(FileRole::Script)
}

/// Most files remembered as left out; a flag per folder stands for the rest.
pub(crate) const MAX_LEFT_OUT: usize = 1_000;

/// What a limit keeps out of the lists. The greater one is what is said when both do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Missing {
    /// The file was read; not all of its server actions are listed.
    Actions,
    Files,
}

/// What one indexed file holds.
#[derive(PartialEq)]
pub(crate) enum Indexed {
    /// The boundary is known for a page, layout or error boundary that could be read.
    App(AppRoute, Option<ComponentBoundary>),
    Pages(PagesRoute),
    /// Each action's name and line. The file is the entry's key, so no path is kept per action.
    Actions(Vec<(String, usize)>),
    /// A route handler that cannot be opened or is too large.
    Unread,
}

/// The routes and server actions of the project, one entry per file. The file is the key, so one
/// file is added or forgotten in one step, and two files that give the same URL (`app/` and
/// `src/app/`, or a page and its layout) are both kept.
#[derive(Default)]
pub struct NextJsIndex {
    files: HashMap<PathBuf, Indexed>,
    /// The apps of each worktree, by its root.
    apps: BTreeMap<PathBuf, Vec<NextApp>>,
    /// Files left out, wholly or in part, for a cap, at most [`MAX_LEFT_OUT`] of them.
    left_out: HashMap<PathBuf, Missing>,
    /// The roots that have had more of those than are remembered.
    left_out_over: HashMap<PathBuf, Missing>,
    /// [`MAX_LEFT_OUT`], unless a test sets a small one.
    max_left_out: Option<usize>,
}

impl NextJsIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_nextjs_project(root_path: &Path) -> bool {
        let files = CONFIG_FILES
            .into_iter()
            .filter(|name| root_path.join(name).is_file())
            .chain(["package.json"]);
        !find_apps(root_path, files, |path| {
            read_inside(root_path, path, MANIFEST_MAX_BYTES)
        })
        .is_empty()
    }

    /// The route of `file_path` (below `app_root`), or `None` when it is not a special file.
    /// Parses `content` (read for a route handler only); needs no lock, so callers do it before
    /// taking one.
    pub fn route_for(app_root: &Path, file_path: &Path, content: &str) -> Option<AppRoute> {
        let relative = file_path.strip_prefix(app_root).ok()?;
        let kind = kind_of_file_name(&relative.file_name()?.to_string_lossy())?;
        let parent_dir = relative.parent().unwrap_or(Path::new(""));
        let (url_path, is_dynamic, dynamic_params) = calculate_route_path(parent_dir);
        let http_methods = if kind == AppRouterKind::RouteHandler {
            extract_http_methods(content)
        } else {
            Vec::new()
        };
        Some(AppRoute {
            url_path,
            kind,
            file_path: file_path.to_path_buf(),
            app_root: app_root.to_path_buf(),
            is_dynamic,
            dynamic_params,
            http_methods,
        })
    }

    pub fn index_app_file(&mut self, app_root: &Path, file_path: &Path, content: &str) {
        if let Some(route) = Self::route_for(app_root, file_path, content) {
            self.insert(route);
        }
    }

    pub fn insert(&mut self, route: AppRoute) {
        self.set(route.file_path.clone(), Indexed::App(route, None));
    }

    pub(crate) fn set(&mut self, file_path: PathBuf, entry: Indexed) {
        self.files.insert(file_path, entry);
    }

    pub fn remove_file(&mut self, file_path: &Path) {
        self.files.remove(file_path);
    }

    /// Forgets every file under `root`.
    pub fn remove_dir(&mut self, root: &Path) {
        self.files.retain(|path, _| !path.starts_with(root));
        self.left_out.retain(|path, _| !path.starts_with(root));
        self.left_out_over
            .retain(|other, _| !other.starts_with(root));
    }

    /// What is known to be missing for a cap.
    pub(crate) fn missing(&self) -> Option<Missing> {
        self.left_out
            .values()
            .chain(self.left_out_over.values())
            .copied()
            .max()
    }

    /// Remembers that `file_path`, below `root`, was left out, wholly or in part, for a cap.
    pub(crate) fn note_left_out(&mut self, root: &Path, file_path: PathBuf, missing: Missing) {
        let max = self.max_left_out.unwrap_or(MAX_LEFT_OUT);
        if self.left_out.len() < max || self.left_out.contains_key(&file_path) {
            self.left_out.insert(file_path, missing);
        } else {
            let over = self
                .left_out_over
                .entry(root.to_path_buf())
                .or_insert(missing);
            *over = (*over).max(missing);
        }
    }

    /// The file was read whole, or is gone.
    pub(crate) fn forget_left_out(&mut self, file_path: &Path) {
        self.left_out.remove(file_path);
    }

    /// The worktree at `root` has no app left, so what it left out is missing from nothing. The
    /// folders of `others` inside it keep theirs.
    pub(crate) fn forget_left_out_of(&mut self, root: &Path, others: &[Arc<Path>]) {
        self.left_out.retain(|path, _| {
            !path.starts_with(root)
                || others
                    .iter()
                    .any(|other| other.starts_with(root) && path.starts_with(other))
        });
        self.left_out_over.remove(root);
    }

    /// The folders whose files left out are to be listed again: none is remembered any more, yet
    /// there were more.
    pub(crate) fn roots_to_relist(&self) -> Vec<PathBuf> {
        if self.left_out.is_empty() {
            self.left_out_over.keys().cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// Replaces what was left out below `root` with what a full listing of it leaves out; a file
    /// already indexed is not. Returns whether that changes [`Self::missing`].
    pub(crate) fn set_left_out(&mut self, root: &Path, files: Vec<PathBuf>) -> bool {
        let before = self.missing();
        self.left_out.retain(|path, _| !path.starts_with(root));
        self.left_out_over.remove(root);
        for file in files {
            if !self.holds(&file) {
                self.note_left_out(root, file, Missing::Files);
            }
        }
        before != self.missing()
    }

    /// Whether the file is an indexed App Router route.
    pub fn contains_file(&self, file_path: &Path) -> bool {
        matches!(self.files.get(file_path), Some(Indexed::App(..)))
    }

    /// Whether there is any entry for the file.
    pub(crate) fn holds(&self, file_path: &Path) -> bool {
        self.files.contains_key(file_path)
    }

    pub(crate) fn entry(&self, file_path: &Path) -> Option<&Indexed> {
        self.files.get(file_path)
    }

    pub(crate) fn action_count_of(&self, file_path: &Path) -> usize {
        match self.files.get(file_path) {
            Some(Indexed::Actions(actions)) => actions.len(),
            _ => 0,
        }
    }

    pub(crate) fn action_count(&self) -> usize {
        self.files
            .keys()
            .map(|path| self.action_count_of(path))
            .sum()
    }

    pub(crate) fn action_count_under(&self, root: &Path) -> usize {
        self.files
            .keys()
            .filter(|path| path.starts_with(root))
            .map(|path| self.action_count_of(path))
            .sum()
    }

    pub(crate) fn file_count(&self) -> usize {
        self.files.len()
    }

    pub(crate) fn file_count_under(&self, root: &Path) -> usize {
        self.files
            .keys()
            .filter(|path| path.starts_with(root))
            .count()
    }

    fn app_routes(&self) -> impl Iterator<Item = &AppRoute> {
        self.files.values().filter_map(|entry| match entry {
            Indexed::App(route, _) => Some(route),
            _ => None,
        })
    }

    pub fn route_count(&self) -> usize {
        self.app_routes().count()
    }

    pub fn route_count_under(&self, root: &Path) -> usize {
        self.app_routes()
            .filter(|route| route.file_path.starts_with(root))
            .count()
    }

    /// Every App Router route, by URL and then by file.
    pub fn routes_sorted(&self) -> Vec<AppRoute> {
        let mut routes: Vec<AppRoute> = self.app_routes().cloned().collect();
        routes.sort_by(|a, b| (&a.url_path, &a.file_path).cmp(&(&b.url_path, &b.file_path)));
        routes
    }

    /// Every Pages Router route, by URL and then by file.
    pub fn pages_routes_sorted(&self) -> Vec<PagesRoute> {
        let mut routes: Vec<PagesRoute> = self
            .files
            .values()
            .filter_map(|entry| match entry {
                Indexed::Pages(route) => Some(route.clone()),
                _ => None,
            })
            .collect();
        routes.sort_by(|a, b| (&a.url_path, &a.file_path).cmp(&(&b.url_path, &b.file_path)));
        routes
    }

    /// Every server action, by file and then by line.
    pub fn server_actions_sorted(&self) -> Vec<ServerAction> {
        let mut actions: Vec<ServerAction> = self
            .files
            .iter()
            .filter_map(|(path, entry)| match entry {
                Indexed::Actions(actions) => Some((path, actions)),
                _ => None,
            })
            .flat_map(|(path, actions)| {
                actions.iter().map(|(name, line)| ServerAction {
                    name: name.clone(),
                    file_path: path.clone(),
                    line: *line,
                })
            })
            .collect();
        actions.sort_by(|a, b| (&a.file_path, a.line).cmp(&(&b.file_path, b.line)));
        actions
    }

    /// Where a page or layout runs; `None` when that is not known or means nothing (API routes).
    pub fn boundary(&self, file_path: &Path) -> Option<ComponentBoundary> {
        match self.files.get(file_path)? {
            Indexed::App(_, boundary) => *boundary,
            Indexed::Pages(route) => (!route.is_api).then_some(ComponentBoundary::ClientComponent),
            _ => None,
        }
    }

    fn unread(&self) -> impl Iterator<Item = &Path> {
        self.files
            .iter()
            .filter(|(_, entry)| matches!(entry, Indexed::Unread))
            .map(|(path, _)| path.as_path())
    }

    /// Route handlers that could not be opened or are too large.
    pub fn unread_count(&self) -> usize {
        self.unread().count()
    }

    /// The first of them by path.
    pub fn first_unread(&self) -> Option<&Path> {
        self.unread().min()
    }

    pub(crate) fn apps_of(&self, root: &Path) -> Option<&[NextApp]> {
        self.apps.get(root).map(Vec::as_slice)
    }

    pub(crate) fn set_apps(&mut self, root: &Path, apps: Vec<NextApp>) {
        self.apps.insert(root.to_path_buf(), apps);
    }

    pub(crate) fn forget_apps(&mut self, root: &Path) {
        self.apps.remove(root);
    }

    pub fn apps(&self) -> impl Iterator<Item = &NextApp> {
        self.apps.values().flatten()
    }

    /// The `next` version, when every app asks for the same one.
    pub fn next_version(&self) -> Option<&str> {
        let mut versions = self.apps().map(|app| app.version.as_deref());
        let first = versions.next()??;
        versions
            .all(|version| version == Some(first))
            .then_some(first)
    }

    pub fn find_routes_for_path(&self, url_path: &str) -> Vec<&AppRoute> {
        let mut routes: Vec<&AppRoute> = self
            .app_routes()
            .filter(|route| route.url_path == url_path)
            .collect();
        routes.sort_by(|a, b| a.file_path.cmp(&b.file_path));
        routes
    }

    pub fn route_completions(&self, prefix: &str) -> Vec<String> {
        let mut matches: Vec<String> = self
            .app_routes()
            .filter(|route| route.url_path.starts_with(prefix))
            .map(|route| route.url_path.clone())
            .collect();
        matches.sort();
        matches.dedup();
        matches
    }

    pub fn check_component_safety(&self, file_path: &Path, content: &str) -> Vec<RscDiagnostic> {
        analyze_component_safety(file_path, content)
    }
}

/// The URL form of a `[id]`, `[...slug]` or `[[...slug]]` name, with its parameter.
fn dynamic_segment(seg: &str) -> Option<(String, &str)> {
    if let Some(param) = seg
        .strip_prefix("[[...")
        .and_then(|rest| rest.strip_suffix("]]"))
    {
        Some((format!("*{{{param}}}?"), param))
    } else if let Some(param) = seg
        .strip_prefix("[...")
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Some((format!("*{{{param}}}"), param))
    } else {
        let param = seg.strip_prefix('[')?.strip_suffix(']')?;
        Some((format!(":{param}"), param))
    }
}

/// The Pages Router address of a file at `rel` below `pages/` (unix separators), or `None` for a
/// file that is no route: `_app`, `_document`, `_error`, a declaration file or another type.
pub fn pages_route_path(rel: &str) -> Option<(String, bool, Vec<String>)> {
    if !is_script(rel) {
        return None;
    }
    let (stem, _) = rel.rsplit_once('.')?;
    if stem.ends_with(".d") || matches!(stem, "_app" | "_document" | "_error") {
        return None;
    }
    let stem = match stem.strip_suffix("index") {
        Some(folder) if folder.is_empty() || folder.ends_with('/') => folder,
        _ => stem,
    };
    let mut url_path = String::new();
    let mut dynamic_params = Vec::new();
    for name in stem.split('/').filter(|name| !name.is_empty()) {
        url_path.push('/');
        match dynamic_segment(name) {
            Some((segment, param)) => {
                url_path.push_str(&segment);
                dynamic_params.push(param.to_string());
            }
            None => url_path.push_str(name),
        }
    }
    if url_path.is_empty() {
        url_path.push('/');
    }
    Some((url_path, !dynamic_params.is_empty(), dynamic_params))
}

pub fn calculate_route_path(relative_dir: &Path) -> (String, bool, Vec<String>) {
    let mut segments = Vec::new();
    let mut is_dynamic = false;
    let mut dynamic_params = Vec::new();

    for comp in relative_dir.components() {
        let seg = comp.as_os_str().to_string_lossy();

        if seg.starts_with('(') && seg.ends_with(')') {
            continue;
        }

        if seg.starts_with('@') {
            continue;
        }

        if let Some((segment, param)) = dynamic_segment(&seg) {
            dynamic_params.push(param.to_string());
            segments.push(segment);
            is_dynamic = true;
        } else {
            segments.push(seg.to_string());
        }
    }

    let url_path = if segments.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", segments.join("/"))
    };

    (url_path, is_dynamic, dynamic_params)
}

/// The HTTP verbs a route handler exports (`export async function GET`, `export const POST =`),
/// each once, in the order found. Lines over [`MAX_METHOD_LINE_BYTES`] are skipped.
pub fn extract_http_methods(content: &str) -> Vec<String> {
    let mut found: Vec<&str> = Vec::new();
    for line in content.lines() {
        if line.len() > MAX_METHOD_LINE_BYTES {
            continue;
        }
        let trimmed = line.trim();
        if !trimmed.starts_with("export") {
            continue;
        }
        for method in HTTP_METHODS {
            if !found.contains(&method)
                && (trimmed.contains(&format!("function {method}"))
                    || trimmed.contains(&format!("const {method} =")))
            {
                found.push(method);
            }
        }
        if found.len() == HTTP_METHODS.len() {
            break;
        }
    }
    found.into_iter().map(String::from).collect()
}

/// Leading white space and comments.
fn skip_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        if let Some(comment) = text.strip_prefix("//") {
            text = comment.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(comment) = text.strip_prefix("/*") {
            text = comment.split_once("*/").map_or("", |(_, rest)| rest);
        } else {
            return text;
        }
    }
}

/// The `'use client'` or `'use server'` directive of a file. Only the strings ahead of any code
/// count: after an `import` it is no directive.
pub fn detect_component_boundary(content: &str) -> ComponentBoundary {
    let mut rest = content.strip_prefix('\u{feff}').unwrap_or(content);
    loop {
        rest = skip_trivia(rest);
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
            break;
        };
        let Some(body) = rest.strip_prefix(quote) else {
            break;
        };
        let Some((directive, after)) = body
            .find([quote, '\n'])
            .and_then(|end| Some((body.get(..end)?, body.get(end..)?.strip_prefix(quote)?)))
        else {
            break;
        };
        let tail = after.trim_start_matches([' ', '\t']);
        let ends_statement = tail.is_empty()
            || tail.starts_with([';', '\n', '\r'])
            || tail.starts_with("//")
            || tail.starts_with("/*");
        if !ends_statement {
            break;
        }
        match directive {
            "use client" => return ComponentBoundary::ClientComponent,
            "use server" => return ComponentBoundary::ServerAction,
            _ => rest = tail.strip_prefix(';').unwrap_or(tail),
        }
    }
    ComponentBoundary::ServerComponent
}

pub fn analyze_component_safety(file_path: &Path, content: &str) -> Vec<RscDiagnostic> {
    let boundary = detect_component_boundary(content);
    let mut diagnostics = Vec::new();

    if boundary != ComponentBoundary::ServerComponent {
        return diagnostics;
    }

    let client_hooks = [
        "useState",
        "useEffect",
        "useReducer",
        "useRef",
        "useLayoutEffect",
        "useContext",
        "useImperativeHandle",
    ];

    for (line_index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with('*') {
            continue;
        }

        for &hook in &client_hooks {
            if let Some(pos) = line.find(hook) {
                let is_word_boundary_before = if pos > 0 {
                    let prev_char = line[..pos].chars().last();
                    prev_char
                        .map(|c| !c.is_alphanumeric() && c != '_')
                        .unwrap_or(true)
                } else {
                    true
                };

                let after_pos = pos + hook.len();
                let is_call_after = if after_pos < line.len() {
                    let next_str = line[after_pos..].trim_start();
                    next_str.starts_with('(')
                } else {
                    false
                };

                if is_word_boundary_before && is_call_after {
                    diagnostics.push(RscDiagnostic {
                        file_path: file_path.to_path_buf(),
                        line: line_index + 1,
                        message: format!(
                            "React hook '{hook}' cannot be called in a Server Component. Add '\"use client\"' to the top of the file."
                        ),
                    });
                }
            }
        }
    }

    diagnostics
}

/// The route path typed so far when `line` (a line up to the cursor) ends inside a string given
/// to an `href` attribute (`href="…"`, `href={'…'}`, `` href={`…`} ``, as on `<Link>` and `<a>`)
/// or to `router.push(…)` / `router.replace(…)`. Only an absolute path counts: `''` or `'/…'`.
pub fn route_path_prefix(line: &str) -> Option<&str> {
    let quote_at = line.rfind(|character: char| matches!(character, '\'' | '"' | '`'))?;
    let prefix = &line[quote_at + 1..];
    if !(prefix.is_empty() || prefix.starts_with('/'))
        || prefix
            .chars()
            .any(|character| character.is_whitespace() || character == '$')
    {
        return None;
    }
    let before = line[..quote_at].trim_end();
    let before = before.strip_suffix('{').map_or(before, str::trim_end);
    if let Some(attribute) = before.strip_suffix('=') {
        let name = attribute
            .trim_end()
            .rsplit(|character: char| {
                !(character.is_ascii_alphanumeric() || character == '_' || character == '-')
            })
            .next()?;
        return (name == "href").then_some(prefix);
    }
    let call = before.strip_suffix('(')?;
    let (receiver, method) = call.rsplit_once('.')?;
    (matches!(method.trim(), "push" | "replace") && receiver.trim_end().ends_with("router"))
        .then_some(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_router_path_calculation() {
        let (path, is_dyn, _) = calculate_route_path(Path::new(""));
        assert_eq!(path, "/");
        assert!(!is_dyn);

        let (path, is_dyn, _) = calculate_route_path(Path::new("about"));
        assert_eq!(path, "/about");
        assert!(!is_dyn);

        let (path, is_dyn, _) = calculate_route_path(Path::new("(marketing)/about"));
        assert_eq!(path, "/about");
        assert!(!is_dyn);

        let (path, is_dyn, params) = calculate_route_path(Path::new("posts/[slug]"));
        assert_eq!(path, "/posts/:slug");
        assert!(is_dyn);
        assert_eq!(params, vec!["slug"]);

        let (path, is_dyn, params) = calculate_route_path(Path::new("shop/[...categories]"));
        assert_eq!(path, "/shop/*{categories}");
        assert!(is_dyn);
        assert_eq!(params, vec!["categories"]);
    }

    #[test]
    fn test_route_handlers_methods() {
        let content = r#"
import { NextResponse } from 'next/server';

export async function GET(request: Request) {
    return NextResponse.json({ ok: true });
}

export async function POST(request: Request) {
    return NextResponse.json({ created: true });
}
"#;
        let mut index = NextJsIndex::new();
        let app_root = Path::new("/app/src/app");
        let route_file = Path::new("/app/src/app/api/webhooks/route.ts");

        index.index_app_file(app_root, route_file, content);

        let routes = index.find_routes_for_path("/api/webhooks");
        assert_eq!(routes.len(), 1);
        let route = routes[0];
        assert_eq!(route.kind, AppRouterKind::RouteHandler);
        assert_eq!(route.http_methods, vec!["GET", "POST"]);

        let completions = index.route_completions("/api");
        assert_eq!(completions, vec!["/api/webhooks"]);
    }

    #[test]
    fn test_rsc_safety_diagnostics() {
        let server_component = r#"
import { fetchUser } from '@/lib/db';

export default function UserProfile({ id }: { id: string }) {
    const [user, setUser] = useState(null);
    return <div>User</div>;
}
"#;
        let diagnostics = analyze_component_safety(Path::new("UserProfile.tsx"), server_component);
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0]
                .message
                .contains("React hook 'useState' cannot be called in a Server Component")
        );
        assert_eq!(diagnostics[0].line, 5);

        let client_component = r#""use client";
import { useState } from 'react';

export default function UserProfile() {
    const [user, setUser] = useState(null);
    return <div>User</div>;
}
"#;
        let client_diagnostics =
            analyze_component_safety(Path::new("UserProfile.tsx"), client_component);
        assert!(client_diagnostics.is_empty());
    }

    #[test]
    fn test_project_detection_reads_manifests_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("package.json");
        assert!(!NextJsIndex::is_nextjs_project(dir.path()));

        std::fs::write(&manifest, r#"{"dependencies": {"next": "14"}}"#).unwrap();
        assert!(NextJsIndex::is_nextjs_project(dir.path()));

        // The marker sits past the read limit, so it is not seen.
        let mut big = " ".repeat(MANIFEST_MAX_BYTES as usize + 16);
        big.push_str("\"next\"");
        std::fs::write(&manifest, big).unwrap();
        assert!(!NextJsIndex::is_nextjs_project(dir.path()));
    }

    /// A pipe in place of the manifest must not block detection.
    #[cfg(unix)]
    #[test]
    fn test_project_detection_ignores_a_pipe_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let path =
            std::ffi::CString::new(dir.path().join("package.json").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        assert!(!NextJsIndex::is_nextjs_project(dir.path()));
    }

    #[test]
    fn test_only_app_router_files_below_an_app_dir_are_classified() {
        for (yes, dir, kind) in [
            ("app/page.tsx", "app", AppRouterKind::Page),
            ("app/(shop)/cart/page.jsx", "app", AppRouterKind::Page),
            (
                "src/app/blog/[slug]/layout.js",
                "src/app",
                AppRouterKind::Layout,
            ),
            ("app/loading.ts", "app", AppRouterKind::Loading),
            ("app/error.tsx", "app", AppRouterKind::Error),
            ("app/api/x/route.mjs", "app", AppRouterKind::RouteHandler),
            ("src/app/not-found.tsx", "src/app", AppRouterKind::NotFound),
            ("app/a/template.js", "app", AppRouterKind::Template),
        ] {
            assert_eq!(classify(yes), Some((dir, kind)), "{yes}");
        }
        for no in [
            "page.tsx",
            "pages/index.tsx",
            "app",
            "app/",
            "application/page.tsx",
            "lib/app/page.tsx",
            "src/lib/app/page.tsx",
            "app/page.css",
            "app/page.md",
            "app/page.d.ts",
            "app/page.test.tsx",
            "app/layout.tsx.bak",
            "app/route.php",
            "app/components/Button.tsx",
            "app/node_modules/pkg/page.tsx",
            "app/.next/page.tsx",
            "app/vendor/x/page.tsx",
            "node_modules/next/app/page.tsx",
            ".next/app/page.tsx",
        ] {
            assert_eq!(classify(no), None, "{no}");
        }
    }

    #[test]
    fn test_a_file_that_is_no_app_router_file_gets_no_route() {
        let mut index = NextJsIndex::new();
        let root = Path::new("/p/app");
        index.index_app_file(root, Path::new("/p/app/page.test.tsx"), "");
        index.index_app_file(root, Path::new("/p/app/Button.tsx"), "");
        index.index_app_file(root, Path::new("/elsewhere/page.tsx"), "");
        assert_eq!(index.route_count(), 0);
    }

    #[test]
    fn test_http_methods_skip_long_lines_and_repeat_nothing() {
        let long = format!(
            "export async function GET() {{ /* {} */ }}",
            "x".repeat(MAX_METHOD_LINE_BYTES)
        );
        let content = format!("{long}\nexport async function POST() {{}}\n");
        assert_eq!(extract_http_methods(&content), ["POST"]);

        let twice = "export async function GET() {}\nexport const GET = () => {};\nexport function GET() {}\n";
        assert_eq!(extract_http_methods(twice), ["GET"]);

        let all = HTTP_METHODS
            .iter()
            .chain(HTTP_METHODS.iter())
            .map(|method| format!("export async function {method}() {{}}\n"))
            .collect::<String>();
        assert_eq!(extract_http_methods(&all), HTTP_METHODS);
    }

    #[test]
    fn test_files_with_one_url_are_all_kept_and_leave_one_by_one() {
        let mut index = NextJsIndex::new();
        let files = [
            ("/p/app", "/p/app/about/page.tsx"),
            ("/p/src/app", "/p/src/app/about/page.tsx"),
            ("/p/app", "/p/app/about/layout.tsx"),
        ];
        for (root, file) in files {
            index.index_app_file(Path::new(root), Path::new(file), "");
        }
        assert_eq!(index.find_routes_for_path("/about").len(), 3);
        assert_eq!(index.route_completions("/"), ["/about"]);

        index.remove_file(Path::new("/p/app/about/page.tsx"));
        let left: Vec<_> = index
            .find_routes_for_path("/about")
            .into_iter()
            .map(|route| route.file_path.clone())
            .collect();
        assert_eq!(
            left,
            [
                PathBuf::from("/p/app/about/layout.tsx"),
                PathBuf::from("/p/src/app/about/page.tsx")
            ]
        );
        index.remove_dir(Path::new("/p/src"));
        assert_eq!(index.route_count(), 1);
    }

    #[test]
    fn test_route_path_prefix_inside_an_href_or_router_string() {
        for (line, prefix) in [
            ("  <Link href=\"", ""),
            ("  <Link href=\"/bl", "/bl"),
            ("  <a href='/about/te", "/about/te"),
            ("  <Link href={'/api", "/api"),
            ("  <Link href={ \"/x", "/x"),
            ("  <Link href={`/blog/", "/blog/"),
            ("    router.push('/dash", "/dash"),
            ("    router.replace( \"/", "/"),
            ("    this.router.push(`/a", "/a"),
        ] {
            assert_eq!(route_path_prefix(line), Some(prefix), "{line}");
        }
        for line in [
            "  <Link href=\"/a\" className=\"",
            "  <div className=\"fl",
            "  <a data-href=\"/",
            "  <Link href={`/blog/${slug}/",
            "  <a href=\"https://",
            "  <a href=\"relative",
            "    router.prefetch('/",
            "    history.push('/",
            "    router.push({ pathname: '/",
            "  const x = '/",
            "  <Link href=\"/a b",
            "",
        ] {
            assert_eq!(route_path_prefix(line), None, "{line}");
        }
    }

    #[test]
    fn test_classify_in_reads_below_the_app_folder_only() {
        assert_eq!(
            classify_in("apps/web", "apps/web/app/page.tsx"),
            Some(("app", AppRouterKind::Page))
        );
        assert_eq!(
            classify_in("apps/web", "apps/web/src/app/a/page.tsx"),
            Some(("src/app", AppRouterKind::Page))
        );
        assert_eq!(classify_in("apps/web", "apps/website/app/page.tsx"), None);
        assert_eq!(classify_in("apps/web", "app/page.tsx"), None);
        assert_eq!(classify_in("", "lib/app/page.tsx"), None);
    }

    #[test]
    fn test_the_deepest_app_takes_a_file() {
        let apps = ["", "apps/web"];
        assert_eq!(
            file_role(&apps, "apps/web/pages/a.tsx"),
            Some(FileRole::Pages {
                app: "apps/web",
                pages_dir: "pages",
                rel: "a.tsx"
            })
        );
        assert_eq!(
            file_role(&apps, "src/pages/a.tsx"),
            Some(FileRole::Pages {
                app: "",
                pages_dir: "src/pages",
                rel: "a.tsx"
            })
        );
        assert_eq!(file_role(&apps, "actions/cart.ts"), Some(FileRole::Script));
        for none in ["types/a.d.ts", "a.css", "node_modules/x/a.ts"] {
            assert_eq!(file_role(&apps, none), None, "{none}");
        }
        assert_eq!(file_role(&["apps/web"], "lib/app/page.tsx"), None);
    }

    #[test]
    fn test_pages_router_addresses() {
        for (file, url) in [
            ("legacy/faq.tsx", "/legacy/faq"),
            ("index.tsx", "/"),
            ("blog/index.js", "/blog"),
            ("blog/[slug].tsx", "/blog/:slug"),
            ("shop/[...all].tsx", "/shop/*{all}"),
            ("api/health.ts", "/api/health"),
            ("reindex.tsx", "/reindex"),
        ] {
            let path = pages_route_path(file).map(|(url, ..)| url);
            assert_eq!(path.as_deref(), Some(url), "{file}");
        }
        for file in [
            "_app.tsx",
            "_document.tsx",
            "_error.tsx",
            "types.d.ts",
            "style.css",
        ] {
            assert_eq!(pages_route_path(file), None, "{file}");
        }
    }

    #[test]
    fn test_the_directive_counts_only_ahead_of_any_code() {
        use ComponentBoundary::{ClientComponent, ServerAction, ServerComponent};
        for (content, boundary) in [
            (
                "// note\n\"use client\"\nimport x from 'x'\n",
                ClientComponent,
            ),
            ("/* note */ \"use client\";", ClientComponent),
            ("\"use client\"; // why\n", ClientComponent),
            (
                "/**\n a\n*/\n'use strict';\n'use client';\n",
                ClientComponent,
            ),
            ("\u{feff}'use server'\n", ServerAction),
            ("import x from 'x'\n\"use client\"\n", ServerComponent),
            ("\"use client\".length\n", ServerComponent),
            ("\"use client\n", ServerComponent),
            ("/* \"use client\"", ServerComponent),
            (
                "export async function a() {\n  'use server'\n}\n",
                ServerComponent,
            ),
        ] {
            assert_eq!(detect_component_boundary(content), boundary, "{content:?}");
        }
    }

    #[test]
    fn test_one_version_only_when_every_app_agrees() {
        let app = |name: &str, version: Option<&str>| NextApp {
            dir: Path::new("/p").join(name),
            name: name.into(),
            version: version.map(String::from),
        };
        for (apps, version) in [
            (vec![app("a", Some("15.1"))], Some("15.1")),
            (
                vec![app("a", Some("15.1")), app("b", Some("15.1"))],
                Some("15.1"),
            ),
            (vec![app("a", Some("15.1")), app("b", Some("14.2"))], None),
            (vec![app("a", Some("15.1")), app("b", None)], None),
            (Vec::new(), None),
        ] {
            let mut index = NextJsIndex::new();
            index.set_apps(Path::new("/p"), apps);
            assert_eq!(index.next_version(), version);
        }
    }

    #[test]
    fn test_files_left_out_are_remembered_up_to_a_bound() {
        let mut index = NextJsIndex::new();
        let files: Vec<PathBuf> = (0..MAX_LEFT_OUT + 5)
            .map(|n| format!("/p/x{n}.ts").into())
            .collect();
        assert!(index.set_left_out(Path::new("/p"), files.clone()));
        assert_eq!(index.left_out.len(), MAX_LEFT_OUT);
        // With the remembered ones gone, the ones past them are still missing.
        for file in &files {
            index.forget_left_out(file);
        }
        assert!(index.missing().is_some());
        assert!(index.set_left_out(Path::new("/p"), Vec::new()));
        assert!(index.missing().is_none());
    }
}
