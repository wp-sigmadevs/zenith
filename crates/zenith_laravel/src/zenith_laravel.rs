pub mod laravel_panel;
mod route_scan;
mod setup;
pub use laravel_panel::{LaravelPanel, LaravelPanelTab, ShowRoutes, ShowViews, ToggleLaravelPanel};
pub use route_scan::RouteEntry;
pub use setup::{LaravelSettings, init};

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewDefinition {
    pub dot_name: String,
    pub file_path: PathBuf,
    pub is_blade: bool,
    pub is_component: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteDefinition {
    pub name: String,
    pub method: String,
    pub uri: String,
    pub action: Option<String>,
    pub file_path: PathBuf,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigDefinition {
    pub key: String,
    pub file_path: PathBuf,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvDefinition {
    pub key: String,
    pub file_path: PathBuf,
    pub line: usize,
    pub example_value: Option<String>,
}

/// A line longer than this is not looked at by the route parser.
/// ponytail: a route is a short line. Raise it if a generated route file is cut off.
const MAX_ROUTE_LINE_BYTES: usize = 4 * 1024;

/// A route whose name, uri or action is longer than this is left out.
/// ponytail: real names and uris are a few dozen bytes. Raise it if a route goes missing.
const MAX_ROUTE_FIELD_BYTES: usize = 512;

/// Most routes taken from one file; the rest of it is not read.
/// ponytail: a big app has a few hundred routes per file. Raise it for a generated route file.
const MAX_ROUTES_PER_FILE: usize = 5_000;

/// Most routes held by the index; a file that would take it past this is left out entirely.
/// ponytail: a flat ceiling (about 100k routes fit in tens of MiB), like the WordPress hook cap;
/// evict the oldest file instead only if real trees reach it.
pub const MAX_INDEXED_ROUTES: usize = 100_000;

/// Most route files remembered as not read; past it the footer says "or more".
pub(crate) const MAX_UNREAD_FILES: usize = 1_000;

/// What one route file gave: every route, and of those the named ones.
struct FileRoutes {
    all: Vec<RouteEntry>,
    named: Vec<RouteDefinition>,
    /// Names whose address cannot be worked out: completed, never listed.
    unplaced_names: Vec<String>,
    /// How many routes those are, named or not.
    unplaced: usize,
    /// What the application put in front of the file, `None` if that cannot be read.
    prefix: Option<String>,
    /// The file's brackets did not pair, as while it is being typed.
    unpaired: bool,
    /// The file has more routes than [`MAX_ROUTES_PER_FILE`], so some were left out.
    cut: bool,
}

impl FileRoutes {
    /// Parses a file the application puts `prefix` in front of. With a prefix that cannot be
    /// read the file is held with no route, only its names, as its addresses are not known.
    fn read(file_path: &Path, content: &str, prefix: Option<&str>) -> Self {
        let scan = route_scan::scan_file(file_path, content, prefix);
        let named = route_scan::named_routes(&scan.routes);
        Self {
            all: scan.routes,
            named,
            unplaced_names: scan.unplaced_names,
            unplaced: scan.unplaced,
            prefix: prefix.map(str::to_string),
            unpaired: scan.unpaired,
            cut: scan.cut,
        }
    }

    /// How much of [`MAX_INDEXED_ROUTES`] the file uses.
    fn held(&self) -> usize {
        self.all.len() + self.unplaced
    }
}

/// What the panel lists, copied out of the index under its lock and put in order after it.
pub(crate) struct Listing {
    /// Each route file: its routes, and how many more have no address to list.
    pub(crate) route_files: Vec<(PathBuf, Vec<RouteEntry>, usize)>,
    pub(crate) views: Vec<ViewDefinition>,
    pub(crate) web_routes: Option<PathBuf>,
    /// Route files known not to have been read, and whether there are more than those.
    pub(crate) unread_files: usize,
    pub(crate) more_unread_files: bool,
    /// Those of them that are remembered.
    pub(crate) unread_paths: Vec<PathBuf>,
    /// A route file has routes that were left out.
    pub(crate) routes_cut: bool,
    /// A folder has views that were left out.
    pub(crate) views_left_out: bool,
}

/// By dot name, then file.
pub(crate) fn sort_views(views: &mut [ViewDefinition]) {
    views.sort_by(|a, b| (&a.dot_name, &a.file_path).cmp(&(&b.dot_name, &b.file_path)));
}

/// The index keeps what each file gave it. A name two files share lives on in the other when one
/// goes; the lookups and listings are worked out from the files, so they can never disagree
/// with them.
#[derive(Default)]
pub struct LaravelIndex {
    /// Views by file. A file in here counts toward the view cap.
    views: HashMap<PathBuf, ViewDefinition>,
    /// Routes by route file. A route file that was read is in here even when it has no route
    /// (empty lists). What the route-file cap counts.
    routes: HashMap<PathBuf, FileRoutes>,
    configs: HashMap<String, ConfigDefinition>,
    env_vars: HashMap<String, EnvDefinition>,
    /// Route files left out for their size or for the cap on their number, at most
    /// [`MAX_UNREAD_FILES`] of them.
    unread: HashSet<PathBuf>,
    /// The roots that have had more of those than are remembered.
    unread_over: HashSet<PathBuf>,
    /// [`MAX_UNREAD_FILES`], unless a test sets a small one.
    max_unread: Option<usize>,
    /// The roots that have views left out for the cap on their number.
    views_left_out: HashSet<PathBuf>,
    /// [`MAX_INDEXED_ROUTES`], unless a test sets a small one.
    max_routes: Option<usize>,
}

/// The tag a component view answers to: `components.forms.input` is `x-forms-input`.
fn component_tag(view: &ViewDefinition) -> Option<String> {
    if !view.is_component {
        return None;
    }
    let name = view
        .dot_name
        .strip_prefix("components.")
        .unwrap_or(&view.dot_name);
    Some(format!("x-{}", name.replace('.', "-")))
}

impl LaravelIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_laravel_project(root_path: &Path) -> bool {
        root_path.join("artisan").is_file()
            || root_path.join("bootstrap/app.php").is_file()
            || manifest_contains(&root_path.join("composer.json"), "laravel/framework")
    }

    pub fn index_view_path(&mut self, base_views_path: &Path, file_path: &Path) {
        let Ok(relative) = file_path.strip_prefix(base_views_path) else {
            return;
        };

        let path_str = relative.to_string_lossy();
        let (stem, is_blade) = if let Some(stripped) = path_str.strip_suffix(".blade.php") {
            (stripped, true)
        } else if let Some(stripped) = path_str.strip_suffix(".php") {
            (stripped, false)
        } else {
            return;
        };

        let dot_name = stem.replace('/', ".");
        let is_component = stem.starts_with("components/") || stem.starts_with("components.");

        let definition = ViewDefinition {
            dot_name,
            file_path: file_path.to_path_buf(),
            is_blade,
            is_component,
        };

        self.views.insert(file_path.to_path_buf(), definition);
    }

    // ponytail: the lookups and completions below scan every file, fine at the 20k-view and
    // 100k-route caps; add a name index (rebuilt per change) if completion gets slow.

    /// The view of that name; of several files, the first by path.
    pub fn find_view(&self, dot_name: &str) -> Option<&ViewDefinition> {
        self.views
            .values()
            .filter(|view| view.dot_name == dot_name)
            .min_by(|a, b| a.file_path.cmp(&b.file_path))
    }

    pub fn view_completions(&self, prefix: &str) -> Vec<String> {
        sorted_unique(
            self.views
                .values()
                .map(|view| &view.dot_name)
                .filter(|name| name.starts_with(prefix))
                .cloned(),
        )
    }

    /// The component of that tag; of several files, the first by path.
    pub fn find_component(&self, tag_name: &str) -> Option<&ViewDefinition> {
        self.views
            .values()
            .filter(|view| component_tag(view).as_deref() == Some(tag_name))
            .min_by(|a, b| a.file_path.cmp(&b.file_path))
    }

    pub fn component_completions(&self, prefix: &str) -> Vec<String> {
        sorted_unique(
            self.views
                .values()
                .filter_map(component_tag)
                .filter(|tag| tag.starts_with(prefix)),
        )
    }

    /// Replaces a file's routes with a fresh read of it, unless its brackets do not pair and a
    /// read where they did is held under the same prefix. A file that would take the index past
    /// [`MAX_INDEXED_ROUTES`] is left out entirely.
    pub fn index_route_file(&mut self, file_path: PathBuf, content: &str) {
        let routes = FileRoutes::read(&file_path, content, Some(""));
        self.insert_route_file(file_path, routes);
    }

    /// Takes in a file already parsed, so a shared index is not locked during the parse.
    fn insert_route_file(&mut self, file_path: PathBuf, routes: FileRoutes) {
        self.unread.remove(&file_path);
        // A half-typed save keeps the list of the last good one.
        if routes.unpaired
            && self
                .routes
                .get(&file_path)
                .is_some_and(|held| !held.unpaired && held.prefix == routes.prefix)
        {
            return;
        }
        let others: usize = self
            .routes
            .iter()
            .filter(|(path, _)| **path != file_path)
            .map(|(_, file)| file.held())
            .sum();
        if others + routes.held() > self.max_routes.unwrap_or(MAX_INDEXED_ROUTES) {
            self.routes.remove(&file_path);
        } else {
            self.routes.insert(file_path, routes);
        }
    }

    /// Every named route, duplicates included, by name then file then line.
    pub fn routes_sorted(&self) -> Vec<RouteDefinition> {
        let mut routes: Vec<_> = self
            .routes
            .values()
            .flat_map(|file| &file.named)
            .cloned()
            .collect();
        routes.sort_by(|a, b| route_order(a).cmp(&route_order(b)));
        routes
    }

    /// Every route, named or not: the files by path, each in the order written.
    pub fn all_routes(&self) -> Vec<RouteEntry> {
        let mut files: Vec<_> = self.routes.iter().collect();
        files.sort_by(|a, b| a.0.cmp(b.0));
        files
            .into_iter()
            .flat_map(|(_, file)| file.all.iter().cloned())
            .collect()
    }

    /// Every view, duplicates included, by dot name then file.
    pub fn views_sorted(&self) -> Vec<ViewDefinition> {
        let mut views: Vec<_> = self.views.values().cloned().collect();
        sort_views(&mut views);
        views
    }

    /// A copy for the panel, in no order: sorting it would keep the lock longer.
    pub(crate) fn listing(&self) -> Listing {
        Listing {
            route_files: self
                .routes
                .iter()
                .map(|(path, file)| (path.clone(), file.all.clone(), file.unplaced))
                .collect(),
            views: self.views.values().cloned().collect(),
            web_routes: self.web_routes_file().map(Path::to_path_buf),
            unread_files: self.unread.len(),
            more_unread_files: !self.unread_over.is_empty(),
            unread_paths: self.unread.iter().cloned().collect(),
            routes_cut: self.routes.values().any(|file| file.cut),
            views_left_out: !self.views_left_out.is_empty(),
        }
    }

    pub fn contains_file(&self, file_path: &Path) -> bool {
        self.views.contains_key(file_path) || self.routes.contains_key(file_path)
    }

    /// How many view files lie under `root`.
    pub fn view_count_under(&self, root: &Path) -> usize {
        self.views
            .keys()
            .filter(|file| file.starts_with(root))
            .count()
    }

    /// How many route files lie under `root`.
    pub fn route_file_count_under(&self, root: &Path) -> usize {
        self.routes
            .keys()
            .filter(|file| file.starts_with(root))
            .count()
    }

    /// The first `routes/web.php` that was read, with or without a named route.
    pub(crate) fn web_routes_file(&self) -> Option<&Path> {
        self.routes
            .keys()
            .filter(|file| file.ends_with("routes/web.php"))
            .map(PathBuf::as_path)
            .min()
    }

    /// Forgets the views and routes of a file that was deleted or can no longer be read.
    pub fn remove_file(&mut self, file_path: &Path) {
        self.views.remove(file_path);
        self.routes.remove(file_path);
        self.unread.remove(file_path);
    }

    /// Remembers that the route file at `file_path`, below `root`, was not read.
    pub(crate) fn note_unread(&mut self, root: &Path, file_path: PathBuf) {
        if self.unread.len() < self.max_unread.unwrap_or(MAX_UNREAD_FILES)
            || self.unread.contains(&file_path)
        {
            self.unread.insert(file_path);
        } else {
            self.unread_over.insert(root.to_path_buf());
        }
    }

    /// Takes in the route files a full listing of `root` left out; one already indexed is not.
    /// Returns whether that changes what is said of the files not read.
    pub(crate) fn note_left_out(&mut self, root: &Path, files: Vec<PathBuf>) -> bool {
        let before = (self.unread.len(), self.unread_over.is_empty());
        self.unread_over.remove(root);
        for file in files {
            if !self.contains_file(&file) {
                self.note_unread(root, file);
            }
        }
        before != (self.unread.len(), self.unread_over.is_empty())
    }

    /// Takes in the views a full listing of `root` skipped: they are left out if one of them is
    /// not indexed. Returns whether that changes what is said.
    pub(crate) fn note_views_left_out(&mut self, root: &Path, skipped: Vec<PathBuf>) -> bool {
        if skipped.iter().any(|file| !self.contains_file(file)) {
            self.views_left_out.insert(root.to_path_buf())
        } else {
            self.views_left_out.remove(root)
        }
    }

    /// The roots whose route files not read are to be looked for again: none is remembered any
    /// more, yet there were more.
    pub(crate) fn roots_to_relist(&self) -> Vec<PathBuf> {
        if self.unread.is_empty() {
            self.unread_over.iter().cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// Forgets every file under `root` (a worktree that left the project).
    pub fn remove_dir(&mut self, root: &Path) {
        self.views.retain(|file, _| !file.starts_with(root));
        self.routes.retain(|file, _| !file.starts_with(root));
        self.unread.retain(|file| !file.starts_with(root));
        self.unread_over.retain(|other| !other.starts_with(root));
        self.views_left_out.retain(|other| !other.starts_with(root));
    }

    /// The route of that name; of several files, the first by path then line.
    pub fn find_route(&self, name: &str) -> Option<&RouteDefinition> {
        self.routes
            .values()
            .flat_map(|file| &file.named)
            .filter(|route| route.name == name)
            .min_by(|a, b| route_order(a).1.cmp(&route_order(b).1))
    }

    /// Route names, also those of routes whose address cannot be worked out.
    pub fn route_completions(&self, prefix: &str) -> Vec<String> {
        sorted_unique(
            self.routes
                .values()
                .flat_map(|file| {
                    file.named
                        .iter()
                        .map(|route| &route.name)
                        .chain(&file.unplaced_names)
                })
                .filter(|name| name.starts_with(prefix))
                .cloned(),
        )
    }

    pub fn index_config_file(&mut self, config_name: &str, file_path: PathBuf, content: &str) {
        self.remove_configs_for_file(&file_path);
        let keys = parse_config_keys(config_name, &file_path, content);
        for config in keys {
            self.configs.insert(config.key.clone(), config);
        }
    }

    pub fn find_config(&self, key: &str) -> Option<&ConfigDefinition> {
        self.configs.get(key)
    }

    pub fn config_completions(&self, prefix: &str) -> Vec<String> {
        let mut matches: Vec<String> = self
            .configs
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        matches.sort();
        matches
    }

    pub fn index_env_file(&mut self, file_path: PathBuf, content: &str) {
        self.remove_env_for_file(&file_path);
        let vars = parse_env_file(&file_path, content);
        for var in vars {
            self.env_vars.insert(var.key.clone(), var);
        }
    }

    pub fn find_env(&self, key: &str) -> Option<&EnvDefinition> {
        self.env_vars.get(key)
    }

    pub fn env_completions(&self, prefix: &str) -> Vec<String> {
        let mut matches: Vec<String> = self
            .env_vars
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        matches.sort();
        matches
    }

    fn remove_configs_for_file(&mut self, file_path: &Path) {
        self.configs.retain(|_, v| v.file_path != file_path);
    }

    fn remove_env_for_file(&mut self, file_path: &Path) {
        self.env_vars.retain(|_, v| v.file_path != file_path);
    }
}

fn sorted_unique(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.collect();
    names.sort();
    names.dedup();
    names
}

/// How routes order: by name, then where they are.
fn route_order(route: &RouteDefinition) -> (&str, (&Path, usize)) {
    (&route.name, (&route.file_path, route.line))
}

/// Named routes of one file, within the ceilings above: at most [`MAX_ROUTES_PER_FILE`] routes
/// are read, none whose statement is on a line over [`MAX_ROUTE_LINE_BYTES`], none with a name,
/// uri or action over [`MAX_ROUTE_FIELD_BYTES`].
pub fn parse_route_file(file_path: &Path, content: &str) -> Vec<RouteDefinition> {
    route_scan::named_routes(&route_scan::scan_routes(file_path, content, ""))
}

pub fn parse_config_keys(
    config_name: &str,
    file_path: &Path,
    content: &str,
) -> Vec<ConfigDefinition> {
    let mut configs = Vec::new();
    let mut key_stack: Vec<(String, usize)> = Vec::new();

    for (line_index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//")
            || trimmed.starts_with('#')
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
        {
            continue;
        }

        let indent = line.len() - line.trim_start().len();
        while let Some(&(_, parent_indent)) = key_stack.last() {
            if indent <= parent_indent {
                key_stack.pop();
            } else {
                break;
            }
        }

        if let Some(arrow_idx) = trimmed.find("=>") {
            let left = trimmed[..arrow_idx].trim();
            let right = trimmed[arrow_idx + 2..].trim();

            if let Some((key_name, _)) = extract_string_literal(left) {
                let full_key = if key_stack.is_empty() {
                    format!("{config_name}.{key_name}")
                } else {
                    let parent_keys: Vec<&str> =
                        key_stack.iter().map(|(k, _)| k.as_str()).collect();
                    format!("{}.{}.{}", config_name, parent_keys.join("."), key_name)
                };

                configs.push(ConfigDefinition {
                    key: full_key,
                    file_path: file_path.to_path_buf(),
                    line: line_index + 1,
                });

                if right.starts_with('[') || right.to_lowercase().starts_with("array(") {
                    key_stack.push((key_name, indent));
                }
            }
        }
    }

    configs
}

pub fn parse_env_file(file_path: &Path, content: &str) -> Vec<EnvDefinition> {
    let mut envs = Vec::new();

    for (line_index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some(eq_idx) = trimmed.find('=') {
            let key = trimmed[..eq_idx].trim();
            let value = trimmed[eq_idx + 1..].trim();

            if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                envs.push(EnvDefinition {
                    key: key.to_string(),
                    file_path: file_path.to_path_buf(),
                    line: line_index + 1,
                    example_value: if value.is_empty() {
                        None
                    } else {
                        Some(value.to_string())
                    },
                });
            }
        }
    }

    envs
}

fn extract_string_literal(input: &str) -> Option<(String, &str)> {
    let trimmed = input.trim_start();
    let quote = trimmed.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }

    let mut escaped = false;
    let mut end_index = None;
    for (i, ch) in trimmed[1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            end_index = Some(i + 1);
            break;
        }
    }

    let end_pos = end_index?;
    let literal = &trimmed[1..end_pos];
    let remainder = &trimmed[end_pos + 1..];
    Some((literal.to_string(), remainder))
}

/// The route name typed so far when `line` (a line up to the cursor) ends inside the first string
/// argument of `route(`, `to_route(` or `->route(` (as in `redirect()->route(`).
/// shortcut: any `->route(` counts, `$request->route('id')` too; check the receiver if that
/// shows up in practice.
pub fn route_name_prefix(line: &str) -> Option<&str> {
    let quote_at = line.rfind(|character: char| character == '\'' || character == '"')?;
    let prefix = &line[quote_at + 1..];
    if !prefix
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "._-:".contains(character))
    {
        return None;
    }
    let call = line[..quote_at].trim_end().strip_suffix('(')?.trim_end();
    let function = call
        .rsplit(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .next()?;
    matches!(function, "route" | "to_route").then_some(prefix)
}

/// A manifest is small; only this much of one is read.
const MANIFEST_MAX_BYTES: u64 = 1024 * 1024;

fn manifest_contains(path: &Path, needle: &str) -> bool {
    zenith_php_tools::read_regular(path, MANIFEST_MAX_BYTES)
        .is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_views_and_components() {
        let mut index = LaravelIndex::new();
        let base = Path::new("/app/resources/views");

        index.index_view_path(base, Path::new("/app/resources/views/auth/login.blade.php"));
        index.index_view_path(
            base,
            Path::new("/app/resources/views/auth/register.blade.php"),
        );
        index.index_view_path(base, Path::new("/app/resources/views/dashboard.blade.php"));
        index.index_view_path(
            base,
            Path::new("/app/resources/views/components/alert.blade.php"),
        );

        let view = index.find_view("auth.login").expect("view should exist");
        assert_eq!(view.dot_name, "auth.login");
        assert!(view.is_blade);
        assert!(!view.is_component);

        let completions = index.view_completions("auth.");
        assert_eq!(completions, vec!["auth.login", "auth.register"]);

        let component = index
            .find_component("x-alert")
            .expect("component should exist");
        assert_eq!(component.dot_name, "components.alert");
        assert!(component.is_component);
    }

    #[test]
    fn test_routes_parsing() {
        let mut index = LaravelIndex::new();
        let content = r#"<?php
Route::get('/users', [UserController::class, 'index'])->name('users.index');
Route::post('/users', [UserController::class, 'store'])->name('users.store');
Route::delete('/users/{id}', 'UserController@destroy')->name('users.destroy');
"#;
        index.index_route_file(PathBuf::from("routes/web.php"), content);

        let route = index.find_route("users.index").expect("route should exist");
        assert_eq!(route.name, "users.index");
        assert_eq!(route.method, "GET");
        assert_eq!(route.uri, "/users");
        assert_eq!(
            route.action.as_deref(),
            Some("[UserController::class, 'index']")
        );
        assert_eq!(route.line, 2);

        let completions = index.route_completions("users.");
        assert_eq!(
            completions,
            vec!["users.destroy", "users.index", "users.store"]
        );
    }

    fn names_uris_and_lines(content: &str) -> Vec<(String, String, String, usize)> {
        parse_route_file(Path::new("routes/web.php"), content)
            .into_iter()
            .map(|route| (route.name, route.method, route.uri, route.line))
            .collect()
    }

    fn expected(
        name: &str,
        method: &str,
        uri: &str,
        line: usize,
    ) -> (String, String, String, usize) {
        (name.into(), method.into(), uri.into(), line)
    }

    #[test]
    fn test_a_name_on_a_later_line_is_read() {
        let content = "<?php\nRoute::get('/a', [C::class, 'i'])\n    ->middleware('auth') // don't cache\n\n    // ->name('old')\n    ->name('a.index');\nRoute::get('/b', 'C@b');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("a.index", "GET", "/a", 2)]
        );
    }

    #[test]
    fn test_a_verb_after_other_calls_is_read() {
        let content = "<?php\nRoute::middleware('auth')->get('/a', 'C@a')->name('a');\nRoute::middleware(['web'])\n    ->post('/b', 'C@b')\n    ->name('b');\nRoute::name('admin.')->get('/c', 'C@c')->name('c');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![
                expected("a", "GET", "/a", 2),
                expected("b", "POST", "/b", 3),
                expected("admin.c", "GET", "/c", 6),
            ]
        );
    }

    #[test]
    fn test_a_route_in_a_group_under_a_chain_is_read_once() {
        let content = "<?php\nRoute::middleware('auth')\n    ->group(fn () => Route::get('/a', 'C@a')->name('a'));\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("a", "GET", "/a", 3)]
        );
    }

    #[test]
    fn test_a_match_route_is_read() {
        let content = "<?php\nRoute::match(['get', 'post'], '/a', 'C@a')->name('a');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("a", "MATCH", "/a", 2)]
        );
    }

    #[test]
    fn test_an_as_prefix_before_the_verb_is_part_of_the_name() {
        let content =
            "<?php\nRoute::middleware('auth')->as('admin.')->get('/c', 'C@c')->name('c');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("admin.c", "GET", "/c", 2)]
        );
    }

    #[test]
    fn test_a_name_after_a_semicolon_is_not_the_earlier_routes() {
        let content = "<?php\nRoute::get('/a', 'C@a'); Route::get('/b', 'C@b')\n    ->name('b');\nRoute::get('/c'); Route::get('/d')->name('d');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("b", "GET", "/b", 2), expected("d", "GET", "/d", 4),]
        );
    }

    #[test]
    fn test_a_quote_left_open_over_lines_gives_no_route() {
        let content = "<?php\nRoute::get('/a\n    ->where(')\n    ->name('a');\nRoute::get('/b')\n    ->name('b\n    ->c');\n";
        assert_eq!(names_uris_and_lines(content), vec![]);
    }

    #[test]
    fn test_a_block_comment_is_passed_over() {
        let content = "<?php\nRoute::get('/a') /* don't ->name('old') */\n    ->name('a');\nRoute::get('/b')\n    ->middleware('x') /* ->name('b');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("a", "GET", "/a", 2)]
        );
    }

    #[test]
    fn test_a_uri_prefix_before_the_verb_is_part_of_the_address() {
        let content = "<?php\nRoute::prefix('admin')->get('/a', 'C@a')->name('a');\nRoute::middleware('auth')\n    ->prefix('admin')\n    ->get('/b', 'C@b')\n    ->name('b');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![
                expected("a", "GET", "/admin/a", 2),
                expected("b", "GET", "/admin/b", 3),
            ]
        );
    }

    #[test]
    fn test_an_attribute_is_not_a_comment() {
        let content =
            "<?php\nRoute::get('/user', fn (#[CurrentUser] User $user) => $user)->name('user');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("user", "GET", "/user", 2)]
        );
    }

    #[test]
    fn test_a_name_after_the_group_closes_is_not_the_inner_routes() {
        let joined = "<?php\nRoute::middleware('auth')->group(fn () =>\nRoute::get('/a', 'C@a'))\n->name('x');\n";
        assert_eq!(names_uris_and_lines(joined), vec![]);
        let one_line = "<?php\nRoute::middleware('auth')->group(fn () => Route::get('/a', 'C@a'))->name('x');\n";
        assert_eq!(names_uris_and_lines(one_line), vec![]);
    }

    #[test]
    fn test_a_one_line_group_with_a_chain_below_keeps_its_route() {
        let content = "<?php\nRoute::middleware('auth')->group(fn () => Route::get('/a', 'C@a')->name('a'))\n    ->middleware('x');\nRoute::middleware('auth')->group(fn () => Route::get('/b', 'C@b'))\n    ->name('x');\n";
        assert_eq!(
            names_uris_and_lines(content),
            vec![expected("a", "GET", "/a", 2)]
        );
    }

    #[test]
    fn test_config_parsing() {
        let mut index = LaravelIndex::new();
        let content = r#"<?php
return [
    'name' => 'My Laravel App',
    'env' => 'production',
    'database' => [
        'default' => 'mysql',
    ],
];
"#;
        index.index_config_file("app", PathBuf::from("config/app.php"), content);

        let config = index.find_config("app.name").expect("config should exist");
        assert_eq!(config.key, "app.name");
        assert_eq!(config.line, 3);

        let nested = index
            .find_config("app.database.default")
            .expect("nested config should exist");
        assert_eq!(nested.key, "app.database.default");
        assert_eq!(nested.line, 6);
    }

    #[test]
    fn test_env_parsing() {
        let mut index = LaravelIndex::new();
        let content = r#"
APP_NAME=Laravel
APP_ENV=local
APP_KEY=base64:xxx
DB_CONNECTION=mysql
DB_HOST=127.0.0.1
"#;
        index.index_env_file(PathBuf::from(".env"), content);

        let env_var = index.find_env("DB_HOST").expect("env should exist");
        assert_eq!(env_var.key, "DB_HOST");
        assert_eq!(env_var.example_value.as_deref(), Some("127.0.0.1"));

        let completions = index.env_completions("APP_");
        assert_eq!(completions, vec!["APP_ENV", "APP_KEY", "APP_NAME"]);
    }

    #[test]
    fn test_removing_a_file_removes_what_it_gave_the_index() {
        let mut index = LaravelIndex::new();
        let base = Path::new("/app/resources/views");
        let card = base.join("components/card.blade.php");
        index.index_view_path(base, &card);
        index.index_view_path(base, &base.join("home.blade.php"));
        let web = PathBuf::from("/app/routes/web.php");
        index.index_route_file(
            web.clone(),
            "<?php\nRoute::get('/', 'H@i')->name('home');\n",
        );
        assert_eq!(
            (
                index.view_count_under(Path::new("/app")),
                index.route_file_count_under(Path::new("/app"))
            ),
            (2, 1)
        );

        index.remove_file(&card);
        assert!(index.find_view("components.card").is_none());
        assert!(index.find_component("x-card").is_none());
        assert!(!index.contains_file(&card));
        assert!(index.find_view("home").is_some());

        index.remove_file(&web);
        assert!(index.find_route("home").is_none());
        assert!(!index.contains_file(&web));

        index.remove_dir(Path::new("/app"));
        assert!(index.views_sorted().is_empty());
        assert_eq!(index.view_count_under(Path::new("/app")), 0);
    }

    /// The name is what completion offers; an address that cannot be worked out is never listed.
    #[test]
    fn test_a_name_is_completed_when_its_address_cannot_be_worked_out() {
        let mut index = LaravelIndex::new();
        index.index_route_file(
            PathBuf::from("/a/routes/web.php"),
            "<?php\nRoute::prefix($x)->name('admin.')->group(function () {\n    Route::get('/a', 'C@a')->name('a');\n    Route::resource('b', C::class)->only('index');\n});\nRoute::get('/c/'.$y, 'C@c')->name('c');\nRoute::get('/d', 'C@d')->prefix($z)->name('d');\nRoute::group(['prefix' => $p, 'as' => 'g.'], fn () => Route::get('/e', 'C@e')->name('e'));\nRoute::resource('f', C::class)->parameters(['f' => 'x'])->only('show');\n",
        );
        assert_eq!(
            index.route_completions(""),
            ["admin.a", "admin.b.index", "c", "d", "f.show", "g.e"]
        );
        assert!(index.all_routes().is_empty());
        assert!(index.routes_sorted().is_empty());
        assert!(index.find_route("c").is_none());
    }

    #[test]
    fn test_routes_and_views_come_back_sorted() {
        let mut index = LaravelIndex::new();
        let base = Path::new("/a/resources/views");
        for name in ["zed", "alpha", "mid"] {
            index.index_view_path(base, &base.join(format!("{name}.blade.php")));
        }
        let source: String = ["q", "z", "c", "a", "m", "x", "b", "k"]
            .iter()
            .map(|n| format!("Route::get('/{n}', 'C@m')->name('{n}');\n"))
            .collect();
        index.index_route_file(PathBuf::from("/a/routes/web.php"), &source);
        let views: Vec<_> = index
            .views_sorted()
            .into_iter()
            .map(|v| v.dot_name)
            .collect();
        let routes: Vec<_> = index.routes_sorted().into_iter().map(|r| r.name).collect();
        assert_eq!(views, ["alpha", "mid", "zed"]);
        assert_eq!(routes, ["a", "b", "c", "k", "m", "q", "x", "z"]);
    }

    #[test]
    fn test_a_name_two_files_share_survives_one_of_them_going() {
        let mut index = LaravelIndex::new();
        let (web, api) = (
            PathBuf::from("/a/routes/web.php"),
            PathBuf::from("/a/routes/api.php"),
        );
        index.index_route_file(web.clone(), "Route::get('/', 'H@i')->name('home');\n");
        index.index_route_file(
            api.clone(),
            "\n\nRoute::get('/api', 'H@i')->name('home');\n",
        );
        assert_eq!(index.routes_sorted().len(), 2);
        assert_eq!(index.route_completions(""), ["home"]);

        // The first by path answers, whichever file was read last.
        assert_eq!(index.find_route("home").unwrap().file_path, api);
        index.remove_file(&api);
        let left = index.find_route("home").expect("web.php still defines it");
        assert_eq!((&left.file_path, left.line), (&web, 1));
        assert_eq!(index.routes_sorted().len(), 1);

        let base = Path::new("/a/resources/views");
        let (one, two) = (base.join("home.blade.php"), base.join("home.php"));
        let card = base.join("components/card.blade.php");
        let card_two = Path::new("/b/resources/views/components/card.blade.php");
        index.index_view_path(base, &one);
        index.index_view_path(base, &two);
        index.index_view_path(base, &card);
        index.index_view_path(Path::new("/b/resources/views"), card_two);
        assert_eq!(index.views_sorted().len(), 4);
        assert_eq!(index.find_view("home").unwrap().file_path, one);
        assert_eq!(index.find_component("x-card").unwrap().file_path, card);
        assert_eq!(index.component_completions("x-"), ["x-card"]);

        index.remove_file(&one);
        index.remove_file(&card);
        assert_eq!(index.find_view("home").unwrap().file_path, two);
        assert_eq!(index.find_component("x-card").unwrap().file_path, card_two);
        // The counts follow the files held.
        assert_eq!(index.view_count_under(Path::new("/")), 2);
        assert_eq!(index.route_file_count_under(Path::new("/")), 1);
        assert!(index.contains_file(&two) && !index.contains_file(&one));
    }

    #[test]
    fn test_completion_offers_only_the_named_routes() {
        let mut index = LaravelIndex::new();
        index.index_route_file(
            PathBuf::from("/a/routes/web.php"),
            "Route::get('/b', 'C@b');\nRoute::get('/a', fn () => 1)->name('a');\n",
        );
        assert_eq!(index.route_completions(""), ["a"]);
        assert_eq!(index.routes_sorted().len(), 1);
        let all: Vec<_> = index.all_routes().into_iter().map(|r| r.uri).collect();
        assert_eq!(all, ["/b", "/a"]);
    }

    fn route_lines(count: usize) -> String {
        (0..count)
            .map(|n| format!("Route::get('/r{n}')->name('n{n}');\n"))
            .collect()
    }

    #[test]
    fn test_one_file_yields_at_most_the_per_file_cap() {
        let routes = parse_route_file(
            Path::new("/a/routes/web.php"),
            &route_lines(3 * MAX_ROUTES_PER_FILE),
        );
        assert_eq!(routes.len(), MAX_ROUTES_PER_FILE);
    }

    #[test]
    fn test_overlong_lines_and_fields_are_skipped() {
        let file = Path::new("/a/routes/web.php");
        let long = "x".repeat(1024 * 1024);
        let huge_line = format!("Route::get('/{long}')->name('big');\n");
        assert!(parse_route_file(file, &huge_line).is_empty());

        // A well-formed route followed by padding: only the line cap rules it out.
        let padded = format!("Route::get('/a')->name('a'); // {long}\n");
        assert!(parse_route_file(file, &padded).is_empty());

        let wide = "y".repeat(MAX_ROUTE_FIELD_BYTES + 1);
        let fits = "z".repeat(MAX_ROUTE_FIELD_BYTES);
        let source = format!(
            "Route::get('/{wide}')->name('uri');\n\
             Route::get('/u')->name('{wide}');\n\
             Route::get('/a', '{wide}')->name('act');\n\
             Route::get('/{}')->name('{fits}');\n\
             Route::get('/ok')->name('ok');\n",
            &fits[1..]
        );
        let names: Vec<_> = parse_route_file(file, &source)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, [fits, "ok".to_string()]);
    }

    #[test]
    fn test_routes_without_an_address_count_toward_the_caps() {
        let line = "Route::get('/a'.$x, 'C@m');\n";
        let scan = route_scan::scan_file(
            Path::new("/a/routes/web.php"),
            &line.repeat(5_005),
            Some(""),
        );
        assert_eq!((scan.unplaced, scan.routes.len()), (5_000, 0));

        let mut index = LaravelIndex::new();
        let full = line.repeat(5_000);
        for n in 0..20 {
            index.index_route_file(PathBuf::from(format!("/a/routes/f{n}.php")), &full);
        }
        let over = PathBuf::from("/a/routes/over.php");
        index.index_route_file(over.clone(), "Route::get('/x')->name('x');\n");
        assert!(!index.contains_file(&over));
    }

    #[test]
    fn test_a_file_past_the_total_cap_is_left_out_entirely() {
        let mut index = LaravelIndex::new();
        let full = route_lines(MAX_ROUTES_PER_FILE);
        for n in 0..MAX_INDEXED_ROUTES / MAX_ROUTES_PER_FILE {
            index.index_route_file(PathBuf::from(format!("/a/routes/f{n}.php")), &full);
        }
        assert_eq!(index.routes_sorted().len(), MAX_INDEXED_ROUTES);

        let over = PathBuf::from("/a/routes/over.php");
        index.index_route_file(over.clone(), "Route::get('/x')->name('x');\n");
        assert!(!index.contains_file(&over));
        assert_eq!(index.routes_sorted().len(), MAX_INDEXED_ROUTES);

        // A file already held may be re-read at the same size: its own routes are not counted
        // twice.
        let held = PathBuf::from("/a/routes/f0.php");
        index.index_route_file(held.clone(), &full);
        assert!(index.contains_file(&held));
        assert_eq!(index.routes_sorted().len(), MAX_INDEXED_ROUTES);
    }

    #[test]
    fn test_project_detection_reads_manifests_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("composer.json");
        assert!(!LaravelIndex::is_laravel_project(dir.path()));

        std::fs::write(&manifest, r#"{"require": {"laravel/framework": "^1"}}"#).unwrap();
        assert!(LaravelIndex::is_laravel_project(dir.path()));

        // The marker sits past the read limit, so it is not seen.
        let mut big = " ".repeat(MANIFEST_MAX_BYTES as usize + 16);
        big.push_str("laravel/framework");
        std::fs::write(&manifest, big).unwrap();
        assert!(!LaravelIndex::is_laravel_project(dir.path()));
    }

    /// A pipe in place of the manifest must not block detection.
    #[cfg(unix)]
    #[test]
    fn test_project_detection_ignores_a_pipe_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let path =
            std::ffi::CString::new(dir.path().join("composer.json").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        assert!(!LaravelIndex::is_laravel_project(dir.path()));
    }

    #[test]
    fn test_route_name_prefix_inside_a_route_string() {
        for (line, prefix) in [
            ("    return route('", ""),
            ("    return route('users.in", "users.in"),
            ("$url = route(\"admin.dash", "admin.dash"),
            ("return to_route('home", "home"),
            ("return redirect()->route('posts.", "posts."),
            ("return Redirect::route( 'a-b_c:d", "a-b_c:d"),
        ] {
            assert_eq!(route_name_prefix(line), Some(prefix), "{line}");
        }
        for line in [
            "return route('home')",
            "return route('home', '",
            "return route('a') . '",
            "return myroute('",
            "return view('",
            "return route($name . '",
            "return route('two words",
            "return 'route(",
            "",
        ] {
            assert_eq!(route_name_prefix(line), None, "{line}");
        }
    }

    #[test]
    fn test_route_files_not_read_are_remembered_up_to_a_bound() {
        let mut index = LaravelIndex::new();
        for n in 0..MAX_UNREAD_FILES + 5 {
            index.note_unread(Path::new("/p"), format!("/p/routes/{n}.php").into());
        }
        let listing = index.listing();
        assert_eq!(listing.unread_files, MAX_UNREAD_FILES);
        assert!(listing.more_unread_files);
        index.remove_dir(Path::new("/p"));
        let listing = index.listing();
        assert_eq!(listing.unread_files, 0);
        assert!(!listing.more_unread_files);
    }
}
