mod registrations;
mod setup;
pub mod wp_hooks_panel;
pub use registrations::{Permission, RestMethod, RestNotRead, RestRoute};
pub use setup::{WordPressSettings, init};
pub use wp_hooks_panel::{ToggleWpHooksPanel, WpHooksPanel};

use registrations::FileExtras;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Bound;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HookKind {
    Action,
    Filter,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CallbackTarget {
    Function(String),
    Method {
        class_name: Option<String>,
        method_name: String,
        /// Whether it reads `Class::method`: a class is named, by the callback or by the
        /// class the call sits in.
        is_static: bool,
    },
    Closure,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookParameter {
    pub name: String,
    pub type_hint: Option<String>,
    pub description: Option<String>,
}

/// The fixed text of a hook name that is partly worked out when PHP runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamePattern {
    /// What stands before the first varying part.
    pub start: String,
    /// What stands after the last one.
    pub end: String,
}

/// How far the indexer is with its files, counted from when it last started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexProgress {
    pub done: usize,
    pub queued: usize,
    /// The folder, directly under the project folder, of the first file of the round being read.
    pub folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookDefinition {
    pub name: String,
    pub kind: HookKind,
    pub file_path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub docblock: Option<String>,
    pub since: Option<String>,
    pub parameters: Vec<HookParameter>,
    /// Set when `name` is a dynamic one.
    pub pattern: Option<NamePattern>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookListener {
    pub hook_name: String,
    pub kind: HookKind,
    pub callback: CallbackTarget,
    pub priority: i32,
    pub accepted_args: usize,
    pub file_path: PathBuf,
    pub line: usize,
    pub column: usize,
    /// Set when `hook_name` is a dynamic one.
    pub pattern: Option<NamePattern>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookHoverInfo {
    pub name: String,
    pub kind: HookKind,
    pub docblock: Option<String>,
    pub since: Option<String>,
    pub parameters: Vec<HookParameter>,
    pub definition_count: usize,
    pub listener_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookCompletion {
    pub name: String,
    pub kind: HookKind,
    pub description: String,
    pub since: Option<String>,
}

pub struct CoreHookSpec {
    pub name: &'static str,
    pub kind: HookKind,
    pub since: &'static str,
    pub description: &'static str,
    pub parameters: &'static [(&'static str, &'static str, &'static str)],
}

pub const CORE_HOOKS: &[CoreHookSpec] = &[
    CoreHookSpec {
        name: "init",
        kind: HookKind::Action,
        since: "1.2.0",
        description: "Fires after WordPress has finished loading but before any headers are sent.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "admin_init",
        kind: HookKind::Action,
        since: "2.5.0",
        description: "Fires as an admin screen or script is being initialized.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "wp_enqueue_scripts",
        kind: HookKind::Action,
        since: "2.8.0",
        description: "Fires when scripts and styles are enqueued for the front-end.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "admin_enqueue_scripts",
        kind: HookKind::Action,
        since: "2.8.0",
        description: "Enqueue scripts and styles for all admin pages.",
        parameters: &[("hook_suffix", "string", "The current admin page.")],
    },
    CoreHookSpec {
        name: "plugins_loaded",
        kind: HookKind::Action,
        since: "1.5.0",
        description: "Fires once activated plugins have loaded.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "admin_menu",
        kind: HookKind::Action,
        since: "1.5.0",
        description: "Fires before the administration menu loads in the admin.",
        parameters: &[("context", "string", "The current admin menu context.")],
    },
    CoreHookSpec {
        name: "save_post",
        kind: HookKind::Action,
        since: "1.5.0",
        description: "Fires once a post has been saved.",
        parameters: &[
            ("post_ID", "int", "Post ID."),
            ("post", "WP_Post", "Post object."),
            (
                "update",
                "bool",
                "Whether this is an existing post being updated.",
            ),
        ],
    },
    CoreHookSpec {
        name: "wp_head",
        kind: HookKind::Action,
        since: "1.2.0",
        description: "Prints scripts or data in the head tag on the front end.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "wp_footer",
        kind: HookKind::Action,
        since: "1.5.1",
        description: "Prints scripts or data before the closing body tag on the front end.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "rest_api_init",
        kind: HookKind::Action,
        since: "4.4.0",
        description: "Fires when preparing to serve a REST API request.",
        parameters: &[("wp_rest_server", "WP_REST_Server", "Server object.")],
    },
    CoreHookSpec {
        name: "template_redirect",
        kind: HookKind::Action,
        since: "1.5.0",
        description: "Fires before determining which template to load.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "after_setup_theme",
        kind: HookKind::Action,
        since: "3.0.0",
        description: "Fires after the theme is loaded.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "widgets_init",
        kind: HookKind::Action,
        since: "2.2.0",
        description: "Fires after all default WordPress widgets have been registered.",
        parameters: &[],
    },
    CoreHookSpec {
        name: "the_content",
        kind: HookKind::Filter,
        since: "0.71",
        description: "Filters the post content.",
        parameters: &[("content", "string", "Content of the current post.")],
    },
    CoreHookSpec {
        name: "the_title",
        kind: HookKind::Filter,
        since: "0.71",
        description: "Filters the post title.",
        parameters: &[
            ("title", "string", "The post title."),
            ("id", "int", "The post ID."),
        ],
    },
    CoreHookSpec {
        name: "body_class",
        kind: HookKind::Filter,
        since: "2.8.0",
        description: "Filters the list of CSS body class names for the current post or page.",
        parameters: &[
            ("classes", "string[]", "An array of body class names."),
            (
                "class",
                "string[]",
                "An array of additional class names added to the body.",
            ),
        ],
    },
    CoreHookSpec {
        name: "plugin_action_links",
        kind: HookKind::Filter,
        since: "2.8.0",
        description: "Filters the action links displayed for each plugin in the Plugins list table.",
        parameters: &[
            ("actions", "string[]", "An array of plugin action links."),
            (
                "plugin_file",
                "string",
                "Path to the plugin file relative to the plugins directory.",
            ),
            ("plugin_data", "array", "An array of plugin data."),
            ("context", "string", "The plugin context."),
        ],
    },
    CoreHookSpec {
        name: "upload_mimes",
        kind: HookKind::Filter,
        since: "2.0.0",
        description: "Filters the list of allowed mime types and file extensions.",
        parameters: &[
            (
                "t",
                "array",
                "Mime types keyed by the file extension regex.",
            ),
            ("user", "int|WP_User", "User ID or object."),
        ],
    },
];

pub struct WordPressIndex {
    definitions_by_name: HashMap<String, Vec<HookDefinition>>,
    /// Sorted, so a pattern looks only at the names that start as it does.
    listeners_by_name: BTreeMap<String, Vec<HookListener>>,
    /// Each file with the names of the hooks it has, so that it is forgotten without a look at
    /// every other hook.
    indexed_files: HashMap<PathBuf, HashSet<String>>,
    /// The project folders being indexed, which name the source of a hook.
    roots: Vec<PathBuf>,
    /// What each file registers besides hooks; a file with nothing has no entry.
    extras: BTreeMap<PathBuf, FileExtras>,
    /// Definitions, listeners and routes held, kept in step with the three maps.
    hook_count: usize,
    hook_cap: usize,
    /// `$wp_version` of each `wp-includes/version.php`.
    core_versions: BTreeMap<PathBuf, String>,
    /// PHP files that could not be opened or are too large.
    unread: BTreeSet<PathBuf>,
    /// Those of `unread` that no editor could open either: broken links, pipes and devices.
    unopenable: BTreeSet<PathBuf>,
    /// PHP files past the cap on files per project folder, or on hooks held, so left out.
    capped: BTreeSet<PathBuf>,
    /// Those of `capped` left out by the cap on hooks.
    over_hook_cap: BTreeSet<PathBuf>,
}

impl Default for WordPressIndex {
    fn default() -> Self {
        Self::with_hook_cap(MAX_INDEXED_HOOKS)
    }
}

/// One hook as the panel lists it: no docblock, so building the list copies only names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookSummary {
    pub name: String,
    pub kind: HookKind,
    /// For a pattern, its own listeners and those of the names it covers.
    pub listeners: usize,
    /// The names a pattern covers were not counted (its fixed start is too short to match, or
    /// there were too many names to look at), so `listeners` holds its own only.
    pub uncounted: bool,
    pub definitions: usize,
    /// The name is a dynamic one.
    pub pattern: bool,
    /// `core`, a plugin or theme folder, or the project folder; `None` where nothing tells.
    pub source: Option<String>,
}

impl WordPressIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// An index that stops taking files once it holds `hook_cap` hooks.
    pub fn with_hook_cap(hook_cap: usize) -> Self {
        Self {
            definitions_by_name: HashMap::new(),
            listeners_by_name: BTreeMap::new(),
            indexed_files: HashMap::new(),
            roots: Vec::new(),
            extras: BTreeMap::new(),
            hook_count: 0,
            hook_cap,
            core_versions: BTreeMap::new(),
            unread: BTreeSet::new(),
            unopenable: BTreeSet::new(),
            capped: BTreeSet::new(),
            over_hook_cap: BTreeSet::new(),
        }
    }

    /// Indexes one PHP file, replacing what it had before. Files over
    /// [`MAX_INDEXED_FILE_BYTES`] (generated or minified code) are left out of the index.
    /// Callers that hold a lock should run [`scan_php_source`] first and call
    /// [`Self::insert_scanned`], so the lock is not held for the parse.
    pub fn index_source(&mut self, file_path: PathBuf, content: &str) {
        if content.len() > MAX_INDEXED_FILE_BYTES {
            self.remove_file(&file_path);
            return;
        }
        let (definitions, listeners) = scan_php_source(&file_path, content);
        let version = core_version_in(&file_path, content);
        let extras = registrations::scan(&file_path, content);
        if self.insert_file(file_path.clone(), definitions, listeners, extras) {
            self.set_core_version(file_path, version);
        }
    }

    fn set_core_version(&mut self, file_path: PathBuf, version: Option<String>) {
        if let Some(version) = version {
            self.core_versions.insert(file_path, version);
        }
    }

    /// The WordPress version of the core in the project, from the outermost one found.
    pub fn core_version(&self) -> Option<&str> {
        self.core_versions
            .iter()
            .min_by_key(|(path, _)| path.components().count())
            .map(|(_, version)| version.as_str())
    }

    fn mark_unread(&mut self, file_path: PathBuf) {
        self.unread.insert(file_path);
    }

    /// How many PHP files could not be read.
    pub fn unread_count(&self) -> usize {
        self.unread.len()
    }

    /// The first of them by path.
    pub fn first_unread(&self) -> Option<&Path> {
        self.unread.first().map(PathBuf::as_path)
    }

    /// Replaces a file's hooks with a finished scan. Returns whether the file is now indexed:
    /// a file that would take the index past [`MAX_INDEXED_HOOKS`] is left out.
    pub fn insert_scanned(
        &mut self,
        file_path: PathBuf,
        definitions: Vec<HookDefinition>,
        listeners: Vec<HookListener>,
    ) -> bool {
        self.insert_file(
            file_path,
            definitions,
            listeners,
            Some(FileExtras::default()),
        )
    }

    /// [`Self::insert_scanned`] with what the file registers. `extras` is `None` for a file that
    /// could not be read through, and then what it registered before stays.
    fn insert_file(
        &mut self,
        file_path: PathBuf,
        definitions: Vec<HookDefinition>,
        listeners: Vec<HookListener>,
        extras: Option<FileExtras>,
    ) -> bool {
        let extras = extras
            .or_else(|| self.extras.get(&file_path).cloned())
            // Never read through, so there is nothing to keep, and that is said.
            .unwrap_or_else(|| FileExtras {
                cut: true,
                ..FileExtras::default()
            });
        self.remove_file(&file_path);
        // ponytail: a flat ceiling on hooks held (about 500k fit in a few hundred MiB); a smarter
        // eviction (oldest file first) only matters if real trees reach it.
        let added = definitions.len() + listeners.len() + extras.routes.len();
        if self.hook_count + added > self.hook_cap {
            self.capped.insert(file_path.clone());
            self.over_hook_cap.insert(file_path);
            return false;
        }
        self.hook_count += added;
        let mut names = HashSet::new();
        for def in definitions {
            names.insert(def.name.clone());
            self.definitions_by_name
                .entry(def.name.clone())
                .or_default()
                .push(def);
        }
        for listener in listeners {
            names.insert(listener.hook_name.clone());
            self.listeners_by_name
                .entry(listener.hook_name.clone())
                .or_default()
                .push(listener);
        }
        if extras != FileExtras::default() {
            self.extras.insert(file_path.clone(), extras);
        }
        self.indexed_files.insert(file_path, names);
        true
    }

    /// The REST routes outside WordPress itself, by file and line.
    pub fn rest_routes(&self) -> Vec<RestRoute> {
        self.extras
            .iter()
            .filter(|(path, _)| !self.in_core(path))
            .flat_map(|(_, extras)| extras.routes.iter().cloned())
            .collect()
    }

    /// What [`Self::rest_routes`] is missing.
    pub fn rest_not_read(&self) -> RestNotRead {
        let mut not_read = RestNotRead::default();
        for (path, extras) in &self.extras {
            if !self.in_core(path) {
                not_read.calls += extras.not_readable;
                not_read.cut_files += usize::from(extras.cut);
            }
        }
        not_read
    }

    pub fn add_root(&mut self, root: &Path) {
        if !self.roots.iter().any(|known| known == root) {
            self.roots.push(root.to_path_buf());
        }
    }

    pub fn remove_root(&mut self, root: &Path) {
        self.roots.retain(|known| known != root);
    }

    /// How many files are indexed.
    pub fn file_count(&self) -> usize {
        self.indexed_files.len()
    }

    pub fn contains_file(&self, file_path: &Path) -> bool {
        self.indexed_files.contains_key(file_path)
    }

    /// How many indexed files lie under `root`.
    pub fn file_count_under(&self, root: &Path) -> usize {
        self.indexed_files
            .keys()
            .filter(|file| file.starts_with(root))
            .count()
    }

    pub fn remove_file(&mut self, file_path: &Path) {
        self.core_versions.remove(file_path);
        self.unread.remove(file_path);
        self.unopenable.remove(file_path);
        self.capped.remove(file_path);
        self.over_hook_cap.remove(file_path);
        if let Some(extras) = self.extras.remove(file_path) {
            self.hook_count -= extras.routes.len();
        }
        for name in self.indexed_files.remove(file_path).unwrap_or_default() {
            if let Some(defs) = self.definitions_by_name.get_mut(&name) {
                let before = defs.len();
                defs.retain(|def| def.file_path != file_path);
                self.hook_count -= before - defs.len();
                if defs.is_empty() {
                    self.definitions_by_name.remove(&name);
                }
            }
            if let Some(listeners) = self.listeners_by_name.get_mut(&name) {
                let before = listeners.len();
                listeners.retain(|listener| listener.file_path != file_path);
                self.hook_count -= before - listeners.len();
                if listeners.is_empty() {
                    self.listeners_by_name.remove(&name);
                }
            }
        }
    }

    /// Forgets every file under `root` (a worktree that left the project).
    pub fn remove_dir(&mut self, root: &Path) {
        self.forget(|path| path.starts_with(root));
    }

    fn forget(&mut self, gone: impl Fn(&Path) -> bool) {
        self.indexed_files.retain(|file, _| !gone(file));
        self.core_versions.retain(|file, _| !gone(file));
        self.unread.retain(|file| !gone(file));
        self.unopenable.retain(|file| !gone(file));
        self.capped.retain(|file| !gone(file));
        self.over_hook_cap.retain(|file| !gone(file));
        let mut removed = 0;
        self.extras.retain(|file, extras| {
            let stays = !gone(file);
            if !stays {
                removed += extras.routes.len();
            }
            stays
        });
        for defs in self.definitions_by_name.values_mut() {
            let before = defs.len();
            defs.retain(|d| !gone(&d.file_path));
            removed += before - defs.len();
        }
        for listeners in self.listeners_by_name.values_mut() {
            let before = listeners.len();
            listeners.retain(|l| !gone(&l.file_path));
            removed += before - listeners.len();
        }
        self.hook_count -= removed;
        self.definitions_by_name.retain(|_, v| !v.is_empty());
        self.listeners_by_name.retain(|_, v| !v.is_empty());
    }

    /// Every known hook (core ones included) by name, with how often it is defined and listened
    /// to. Same names and kinds as `completions("")`, without the docblocks.
    pub fn hook_summaries(&self) -> Vec<HookSummary> {
        let mut kinds: BTreeMap<&str, HookKind> = BTreeMap::new();
        for core_hook in CORE_HOOKS {
            kinds.insert(core_hook.name, core_hook.kind);
        }
        for (name, defs) in &self.definitions_by_name {
            if let Some(first) = defs.first() {
                kinds.entry(name).or_insert(first.kind);
            }
        }
        for (name, listeners) in &self.listeners_by_name {
            if let Some(first) = listeners.first() {
                kinds.entry(name).or_insert(first.kind);
            }
        }
        let patterns: BTreeMap<&str, &NamePattern> = kinds
            .keys()
            .filter_map(|&name| Some((name, self.pattern_of(name)?)))
            .collect();
        let (covered, _) = self.pattern_listeners(&patterns);
        kinds
            .into_iter()
            .map(|(name, kind)| HookSummary {
                name: name.to_string(),
                kind,
                listeners: self.listeners_by_name.get(name).map_or(0, Vec::len)
                    + covered.get(name).copied().flatten().unwrap_or(0),
                uncounted: covered.get(name) == Some(&None),
                pattern: patterns.contains_key(name),
                definitions: self.definitions_by_name.get(name).map_or(0, Vec::len),
                source: self.hook_source(name),
            })
            .collect()
    }

    fn pattern_of(&self, name: &str) -> Option<&NamePattern> {
        self.definitions_by_name
            .get(name)
            .and_then(|definitions| definitions.first()?.pattern.as_ref())
            .or_else(|| self.listeners_by_name.get(name)?.first()?.pattern.as_ref())
    }

    /// The listened names that begin with `start`: a range of the sorted names, not all of them.
    fn listened_under<'a>(
        &'a self,
        start: &'a str,
    ) -> impl Iterator<Item = (&'a String, &'a Vec<HookListener>)> {
        self.listeners_by_name
            .range::<str, _>((Bound::Included(start), Bound::Unbounded))
            .take_while(move |(name, _)| name.starts_with(start))
    }

    /// How many listeners of fixed names each pattern covers, and how many names were looked
    /// at to say so. Patterns with the same start and end are counted once. Those that share a
    /// long start could still cost names times patterns, so the looking stops at
    /// [`MAX_PATTERN_STEPS`]. A pattern not counted by then has `None`, and so has one whose
    /// start is too short to match anything.
    fn pattern_listeners<'a>(
        &'a self,
        patterns: &BTreeMap<&'a str, &'a NamePattern>,
    ) -> (HashMap<&'a str, Option<usize>>, usize) {
        let mut covered = HashMap::new();
        let mut counted = HashMap::new();
        let mut steps = 0;
        for (&name, &pattern) in patterns {
            if !is_matchable(pattern) {
                covered.insert(name, None);
                continue;
            }
            let count = *counted
                .entry((&pattern.start, &pattern.end))
                .or_insert_with(|| {
                    let mut count = 0;
                    for (heard, listeners) in self.listened_under(&pattern.start) {
                        if steps == MAX_PATTERN_STEPS {
                            return None;
                        }
                        steps += 1;
                        if covers(pattern, heard, listeners) {
                            count += listeners.len();
                        }
                    }
                    Some(count)
                });
            covered.insert(name, count);
        }
        (covered, steps)
    }

    /// Where a hook comes from, judged by where it is defined. A hook that is only listened to
    /// could come from anywhere, unless it is a known core one.
    fn hook_source(&self, name: &str) -> Option<String> {
        if CORE_HOOKS.iter().any(|hook| hook.name == name) {
            return Some("core".to_string());
        }
        let definitions = self.definitions_by_name.get(name)?;
        let in_core = definitions
            .iter()
            .any(|definition| self.in_core(&definition.file_path));
        if in_core {
            return Some("core".to_string());
        }
        // The smallest path, so the answer does not depend on the order files were read in.
        let path = definitions
            .iter()
            .map(|definition| definition.file_path.as_path())
            .min()?;
        if let Some(folder) = content_folder(path) {
            return Some(folder.to_string());
        }
        self.root_of(path)
            .and_then(|root| root.file_name())
            .map(|folder| folder.to_string_lossy().into_owned())
    }

    /// The innermost project folder that holds `path`.
    fn root_of(&self, path: &Path) -> Option<&Path> {
        self.roots
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.as_os_str().len())
            .map(PathBuf::as_path)
    }

    /// Whether `path` is a file of WordPress itself. A plugin or theme's own `wp-admin` folder is
    /// not, and neither is one above the project folder.
    fn in_core(&self, path: &Path) -> bool {
        if content_folder(path).is_some() {
            return false;
        }
        let inside = self
            .root_of(path)
            .and_then(|root| path.strip_prefix(root).ok())
            .unwrap_or(path);
        inside
            .components()
            .any(|part| matches!(part.as_os_str().to_str(), Some("wp-includes" | "wp-admin")))
    }

    pub fn find_definitions(&self, hook_name: &str) -> Vec<&HookDefinition> {
        self.definitions_by_name
            .get(hook_name)
            .map(|v| v.iter().collect())
            .unwrap_or_default()
    }

    /// A dynamic name also has the listeners of the fixed names it covers.
    pub fn find_listeners(&self, hook_name: &str) -> Vec<&HookListener> {
        let mut found: Vec<&HookListener> = self
            .listeners_by_name
            .get(hook_name)
            .map(|v| v.iter().collect())
            .unwrap_or_default();
        if let Some(pattern) = self
            .pattern_of(hook_name)
            .filter(|pattern| is_matchable(pattern))
        {
            found.extend(
                self.listened_under(&pattern.start)
                    .filter(|(name, listeners)| covers(pattern, name, listeners))
                    .flat_map(|(_, listeners)| listeners),
            );
        }
        found
    }

    pub fn completions(&self, prefix: &str) -> Vec<HookCompletion> {
        let mut results = BTreeMap::new();

        for core_hook in CORE_HOOKS {
            if core_hook.name.starts_with(prefix) {
                results.insert(
                    core_hook.name.to_string(),
                    HookCompletion {
                        name: core_hook.name.to_string(),
                        kind: core_hook.kind,
                        description: core_hook.description.to_string(),
                        since: Some(core_hook.since.to_string()),
                    },
                );
            }
        }

        for (name, defs) in &self.definitions_by_name {
            if name.starts_with(prefix) && !results.contains_key(name) {
                if let Some(first_def) = defs.first() {
                    results.insert(
                        name.clone(),
                        HookCompletion {
                            name: name.clone(),
                            kind: first_def.kind,
                            description: first_def
                                .docblock
                                .as_deref()
                                .unwrap_or("Custom project hook")
                                .to_string(),
                            since: first_def.since.clone(),
                        },
                    );
                }
            }
        }

        for (name, listeners) in &self.listeners_by_name {
            if name.starts_with(prefix) && !results.contains_key(name) {
                if let Some(first_listener) = listeners.first() {
                    results.insert(
                        name.clone(),
                        HookCompletion {
                            name: name.clone(),
                            kind: first_listener.kind,
                            description: "Registered project hook listener".to_string(),
                            since: None,
                        },
                    );
                }
            }
        }

        results.into_values().collect()
    }

    pub fn hover(&self, hook_name: &str) -> Option<HookHoverInfo> {
        let defs = self.find_definitions(hook_name);
        let listeners = self.find_listeners(hook_name);

        if let Some(core_hook) = CORE_HOOKS.iter().find(|h| h.name == hook_name) {
            let parameters = core_hook
                .parameters
                .iter()
                .map(|&(name, hint, desc)| HookParameter {
                    name: name.to_string(),
                    type_hint: Some(hint.to_string()),
                    description: Some(desc.to_string()),
                })
                .collect();

            return Some(HookHoverInfo {
                name: core_hook.name.to_string(),
                kind: core_hook.kind,
                docblock: Some(core_hook.description.to_string()),
                since: Some(core_hook.since.to_string()),
                parameters,
                definition_count: defs.len(),
                listener_count: listeners.len(),
            });
        }

        if let Some(first_def) = defs.first() {
            return Some(HookHoverInfo {
                name: first_def.name.clone(),
                kind: first_def.kind,
                docblock: first_def.docblock.clone(),
                since: first_def.since.clone(),
                parameters: first_def.parameters.clone(),
                definition_count: defs.len(),
                listener_count: listeners.len(),
            });
        }

        if let Some(first_listener) = listeners.first() {
            return Some(HookHoverInfo {
                name: first_listener.hook_name.clone(),
                kind: first_listener.kind,
                docblock: None,
                since: None,
                parameters: Vec::new(),
                definition_count: defs.len(),
                listener_count: listeners.len(),
            });
        }

        None
    }
}

/// Largest PHP file the index reads.
pub const MAX_INDEXED_FILE_BYTES: usize = 2 * 1024 * 1024;
/// Most definitions plus listeners the whole index holds; later files are left out.
pub const MAX_INDEXED_HOOKS: usize = 500_000;
/// Most lines one docblock may span; longer comments are cut there.
const MAX_DOCBLOCK_LINES: usize = 500;
/// Most characters kept of one docblock's description.
const MAX_DOCBLOCK_DESCRIPTION: usize = 8 * 1024;
/// Most bytes read from one docblock line (a longer one is cut, not skipped).
const MAX_DOCBLOCK_LINE_BYTES: usize = 1024;
/// Most `@param` entries kept per docblock.
const MAX_DOCBLOCK_PARAMS: usize = 64;
/// Most bytes of one code line searched for hooks; the rest of a longer line (minified code) is
/// not read. ponytail: a hook past this offset on a huge line is missed; split the scan by
/// statement if minified plugins need support.
const MAX_SCANNED_LINE_BYTES: usize = 4 * 1024;
/// Most hook calls read on one line.
const MAX_HOOKS_PER_LINE: usize = 64;
/// Most definitions plus listeners taken from one file.
const MAX_HOOKS_PER_FILE: usize = 10_000;
/// Most bytes searched for the end of a callback array.
const MAX_CALLBACK_ARRAY_BYTES: usize = 512;
/// Most bytes kept of the name of the class a call sits in.
const MAX_CLASS_NAME_BYTES: usize = 200;
/// Most bytes kept of a callback that cannot be read.
const MAX_UNKNOWN_BYTES: usize = 200;
/// Most lines, and bytes after its `(`, one call may run over.
const MAX_CALL_LINES: usize = 8;
const MAX_CALL_BYTES: usize = 4 * 1024;
/// Fewest characters of fixed start a pattern needs before it matches anything.
const MIN_PATTERN_START: usize = 4;
/// Most names looked at to count what all patterns cover.
const MAX_PATTERN_STEPS: usize = 2_000_000;

fn is_matchable(pattern: &NamePattern) -> bool {
    pattern.start.chars().count() >= MIN_PATTERN_START
}

/// Whether `name`, which starts as `pattern` does, is one of its names. A dynamic name is not.
fn covers(pattern: &NamePattern, name: &str, listeners: &[HookListener]) -> bool {
    name.len() > pattern.start.len() + pattern.end.len()
        && name.ends_with(&pattern.end)
        && listeners
            .first()
            .is_some_and(|listener| listener.pattern.is_none())
}

/// The `$wp_version` of WordPress's own `wp-includes/version.php`, if it says a version.
fn core_version_in(path: &Path, content: &str) -> Option<String> {
    if !path.ends_with("wp-includes/version.php") || content_folder(path).is_some() {
        return None;
    }
    content.lines().find_map(|line| {
        let value = line
            .trim()
            .strip_prefix("$wp_version")?
            .trim_start()
            .strip_prefix('=')?;
        let (version, _) = extract_first_string_literal(value)?;
        let is_version = version.len() <= 32
            && version.starts_with(|first: char| first.is_ascii_digit())
            && version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        is_version.then_some(version)
    })
}

/// `text` cut to at most `max` bytes at a character boundary.
fn prefix(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub fn scan_php_source(
    file_path: &Path,
    content: &str,
) -> (Vec<HookDefinition>, Vec<HookListener>) {
    let mut definitions = Vec::new();
    let mut listeners = Vec::new();

    let lines: Vec<&str> = content.lines().collect();
    let mut current_docblock: Option<(String, Option<String>, Vec<HookParameter>)> = None;

    // The class or trait of the nearest declaring line above.
    let mut class_name = None;
    // Whether a `/* */` comment is open, whose words declare nothing.
    let mut in_comment = false;

    // Each line is visited once: a docblock is consumed whole, then scanning goes on after it.
    let mut line_index = 0;
    while let Some(line) = lines.get(line_index) {
        if definitions.len() + listeners.len() >= MAX_HOOKS_PER_FILE {
            break;
        }
        let trimmed = line.trim();

        if trimmed.starts_with("/**") || trimmed.starts_with('*') {
            let (docblock, end) = parse_docblock_stream(&lines, line_index);
            current_docblock = Some(docblock);
            for line in lines.get(line_index..=end).unwrap_or_default() {
                in_comment = comment_open_after(line, in_comment);
            }
            line_index = end + 1;
            continue;
        }
        let commented = in_comment;
        in_comment = comment_open_after(line, in_comment);
        if !trimmed.is_empty() && !trimmed.starts_with("//") && !trimmed.starts_with('#') {
            if !commented
                && let Some(declared) = declared_class(prefix(trimmed, MAX_SCANNED_LINE_BYTES))
            {
                class_name = declared;
            }
            scan_line_for_hooks(
                file_path,
                &lines,
                line_index,
                class_name,
                &mut current_docblock,
                &mut definitions,
                &mut listeners,
            );
            current_docblock = None;
        }
        line_index += 1;
    }

    (definitions, listeners)
}

/// What a line declares: `Some(Some(name))` for a class or trait, `Some(None)` for a class
/// without a name, `None` for anything else.
fn declared_class(line: &str) -> Option<Option<&str>> {
    let mut line = line.strip_prefix("<?php").unwrap_or(line).trim_start();
    let opens_a_body = |after: &str| {
        after.is_empty()
            || after.starts_with('{')
            || starts_with_keyword(after.as_bytes(), "extends")
            || starts_with_keyword(after.as_bytes(), "implements")
    };
    if has_new_class(line, |after| opens_a_body(after) || after.starts_with('(')) {
        return Some(None);
    }
    loop {
        let (word, rest) = line.split_once(char::is_whitespace)?;
        let rest = rest.trim_start();
        match word.to_ascii_lowercase().as_str() {
            "abstract" | "final" | "readonly" => line = rest,
            "class" | "trait" => {
                let end = rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let (name, after) = rest.split_at(end);
                let after = after.trim_start();
                let declares = !name.is_empty() && (opens_a_body(after) || after.starts_with('/'));
                // Cut: every callback of the class keeps a copy.
                return declares.then_some(Some(prefix(name, MAX_CLASS_NAME_BYTES)));
            }
            _ => return None,
        }
    }
}

/// Whether `text` starts with `keyword`, which PHP reads in any case.
fn starts_with_keyword(text: &[u8], keyword: &str) -> bool {
    text.get(..keyword.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(keyword.as_bytes()))
}

/// Whether the line has a `new class` that is code, not in a string or a comment of this line,
/// and what follows it `opens` a body.
fn has_new_class(line: &str, opens: impl Fn(&str) -> bool) -> bool {
    const NEW_CLASS: &str = "new class";
    let bytes = line.as_bytes();
    let mut quotes = Quotes::default();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if quotes.is_code(byte) {
            let rest = bytes.get(at..).unwrap_or_default();
            if byte == b'#' || rest.starts_with(b"//") {
                break;
            }
            if rest.starts_with(b"/*") {
                let Some(length) = line.get(at + 2..).and_then(|comment| comment.find("*/")) else {
                    break;
                };
                at += length + 4;
                continue;
            }
            if starts_with_keyword(rest, NEW_CLASS)
                && line
                    .get(at + NEW_CLASS.len()..)
                    .is_some_and(|after| opens(after.trim_start()))
            {
                return true;
            }
        }
        at += 1;
    }
    false
}

/// Whether a `/* */` comment is open after `line`, which starts inside one if `open`. A string is
/// followed to the end of its line only, so that one left open cannot hide the rest of the file.
fn comment_open_after(line: &str, mut open: bool) -> bool {
    let bytes = line.as_bytes();
    let mut quotes = Quotes::default();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let next = bytes.get(at + 1).copied();
        if open {
            if byte == b'*' && next == Some(b'/') {
                open = false;
                at += 1;
            }
        } else if quotes.is_code(byte) {
            if byte == b'#' || (byte == b'/' && next == Some(b'/')) {
                break;
            }
            // Not every closing quote is on this line: text that ends a string from an earlier
            // line, a heredoc or HTML may hold `/*`. A comment starts only after these.
            if byte == b'/'
                && next == Some(b'*')
                && at
                    .checked_sub(1)
                    .and_then(|before| bytes.get(before))
                    .is_none_or(|before| b" \t;,(){}[]=".contains(before))
            {
                open = true;
                at += 1;
            }
        }
        at += 1;
    }
    open
}

/// Follows PHP's quotes byte by byte.
#[derive(Default)]
struct Quotes {
    open: Option<u8>,
    escaped: bool,
}

impl Quotes {
    /// Whether `byte` is code, not a quote or part of a string.
    fn is_code(&mut self, byte: u8) -> bool {
        if let Some(open) = self.open {
            if self.escaped {
                self.escaped = false;
            } else if byte == b'\\' {
                self.escaped = true;
            } else if byte == open {
                self.open = None;
            }
            false
        } else if byte == b'\'' || byte == b'"' {
            self.open = Some(byte);
            false
        } else {
            true
        }
    }
}

/// `line` up to its `//` or `#` comment.
fn code_part(line: &str) -> &str {
    let mut quotes = Quotes::default();
    let bytes = line.as_bytes();
    let comment = bytes.iter().enumerate().position(|(at, &byte)| {
        quotes.is_code(byte) && (byte == b'#' || (byte == b'/' && bytes.get(at + 1) == Some(&b'/')))
    });
    comment.and_then(|at| line.get(..at)).unwrap_or(line)
}

/// The line at `start` and those a call on it may run over, comments left out.
fn joined_call(lines: &[&str], start: usize) -> String {
    let mut joined = String::new();
    for (offset, line) in lines.iter().skip(start).take(MAX_CALL_LINES).enumerate() {
        let mut line = prefix(line, MAX_SCANNED_LINE_BYTES);
        if offset > 0 {
            let trimmed = line.trim_start();
            if trimmed.starts_with('*') {
                continue;
            }
            if let Some(comment) = trimmed.strip_prefix("/*") {
                line = comment.split_once("*/").map_or("", |(_, after)| after);
            }
        }
        joined.push_str(code_part(line));
        joined.push('\n');
        if joined.len() >= 2 * MAX_CALL_BYTES {
            break;
        }
    }
    joined
}

/// A call's arguments, from just after its `(`: split at the call's own commas, up to the `)`
/// that closes it. The flag says whether that `)` was found.
fn call_args(text: &str) -> (Vec<&str>, bool) {
    let mut quotes = Quotes::default();
    let mut depth = 0usize;
    let mut args = Vec::new();
    let mut start = 0;
    for (at, byte) in text.bytes().enumerate() {
        if !quotes.is_code(byte) {
            continue;
        }
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' if depth == 0 => {
                args.push(&text[start..at]);
                return (args, true);
            }
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            // Four arguments are read; what follows them is one more piece.
            b',' if depth == 0 && args.len() < 4 => {
                args.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    args.push(&text[start..]);
    (args, false)
}

/// Where the `.` that joins the next value stands, outside strings and brackets.
fn concat_at(text: &str) -> Option<usize> {
    let mut quotes = Quotes::default();
    let mut depth = 0usize;
    text.bytes().position(|byte| {
        if !quotes.is_code(byte) {
            return false;
        }
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        byte == b'.' && depth == 0
    })
}

/// Where the first variable of a double-quoted string starts and the last one ends.
fn interpolation(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut found: Option<(usize, usize)> = None;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let end = match (byte, bytes.get(at + 1).copied()) {
            (b'\\', _) => {
                at += 2;
                continue;
            }
            (b'{', Some(b'$')) | (b'$', Some(b'{')) => braces_end(bytes, at),
            (b'$', Some(next)) if next.is_ascii_alphabetic() || next == b'_' => {
                variable_end(bytes, at + 1)
            }
            _ => {
                at += 1;
                continue;
            }
        };
        found = Some((found.map_or(at, |(from, _)| from), end));
        at = end;
    }
    found
}

/// Just past the `}` that closes the first `{` from `from`, or the end.
fn braces_end(bytes: &[u8], from: usize) -> usize {
    let mut depth = 0usize;
    for (at, &byte) in bytes.iter().enumerate().skip(from) {
        if byte == b'{' {
            depth += 1;
        } else if byte == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return at + 1;
            }
        }
    }
    bytes.len()
}

/// Just past the variable whose name starts at `from`, with one `->name` or `[key]`.
fn variable_end(bytes: &[u8], from: usize) -> usize {
    let word_end = |mut at: usize| {
        while bytes
            .get(at)
            .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii())
        {
            at += 1;
        }
        at
    };
    let mut end = word_end(from);
    if bytes.get(end..).is_some_and(|rest| rest.starts_with(b"->")) {
        let member = word_end(end + 2);
        if member > end + 2 {
            end = member;
        }
    }
    if bytes.get(end) == Some(&b'[') {
        // A key is short; an unclosed one must not be searched for to the end each time.
        if let Some(close) = bytes.iter().skip(end).take(64).position(|&b| b == b']') {
            end += close + 1;
        }
    }
    end
}

/// The hook a call names, from its first argument: a quoted string, or strings and other values
/// joined with `.`. One that does not start with a quote is not known.
fn parse_hook_name(argument: &str) -> Option<(String, Option<NamePattern>)> {
    let mut rest = argument.trim_start();
    if !rest.starts_with(['\'', '"']) {
        return None;
    }
    let mut name = String::new();
    let mut start = String::new();
    let mut end = String::new();
    let mut dynamic = false;
    let mut after_value = false;
    loop {
        if rest.starts_with(['\'', '"']) {
            let (literal, remainder) = extract_first_string_literal(rest)?;
            if literal.contains('\n') {
                return None;
            }
            let variables = if rest.starts_with('"') {
                interpolation(&literal)
            } else {
                None
            };
            name.push_str(&literal);
            match variables {
                Some((from, to)) => {
                    if !dynamic {
                        start.push_str(literal.get(..from).unwrap_or_default());
                        dynamic = true;
                    }
                    end = literal.get(to..).unwrap_or_default().to_string();
                }
                None if dynamic => end.push_str(&literal),
                None => start.push_str(&literal),
            }
            after_value = false;
            rest = remainder.trim_start();
        } else {
            if !after_value {
                name.push_str("{…}");
            }
            dynamic = true;
            after_value = true;
            end.clear();
            rest = concat_at(rest)
                .and_then(|at| rest.get(at..))
                .unwrap_or_default();
        }
        let Some(next) = rest.strip_prefix('.') else {
            break;
        };
        rest = next.trim_start();
    }
    Some((name, dynamic.then_some(NamePattern { start, end })))
}

fn scan_line_for_hooks(
    file_path: &Path,
    lines: &[&str],
    line_index: usize,
    class_name: Option<&str>,
    docblock: &mut Option<(String, Option<String>, Vec<HookParameter>)>,
    definitions: &mut Vec<HookDefinition>,
    listeners: &mut Vec<HookListener>,
) {
    let Some(&whole_line) = lines.get(line_index) else {
        return;
    };
    let line = prefix(whole_line, MAX_SCANNED_LINE_BYTES);
    let line_number = line_index + 1;
    let code = code_part(line);
    // Made for the first call that runs on, and shared by the others of the line.
    let mut joined: Option<String> = None;
    let mut hooks_on_line = 0;
    // A line keeps no more unreadable callback text than it is long (or one full piece), so that
    // a line of unfinished calls does not keep what follows it once for each.
    let mut unknown_left = line.len().max(MAX_UNKNOWN_BYTES);
    let patterns = [
        ("do_action", HookKind::Action, true),
        ("do_action_ref_array", HookKind::Action, true),
        ("apply_filters", HookKind::Filter, true),
        ("apply_filters_ref_array", HookKind::Filter, true),
        ("add_action", HookKind::Action, false),
        ("add_filter", HookKind::Filter, false),
    ];

    for &(keyword, kind, is_definition) in &patterns {
        let mut search_start = 0;
        while let Some(relative_pos) = line[search_start..].find(keyword) {
            if hooks_on_line >= MAX_HOOKS_PER_LINE {
                return;
            }
            let func_start = search_start + relative_pos;
            search_start = func_start + keyword.len();

            let before = if func_start > 0 {
                line[..func_start].chars().last()
            } else {
                None
            };
            if let Some(ch) = before {
                if ch.is_alphanumeric() || ch == '_' || ch == '>' || ch == ':' {
                    continue;
                }
            }

            let after_func = &line[func_start + keyword.len()..];
            let trimmed_after = after_func.trim_start();
            if !trimmed_after.starts_with('(') {
                continue;
            }

            let open_paren_idx =
                func_start + keyword.len() + (after_func.len() - trimmed_after.len());
            // A call written in a comment is read as far as its line goes.
            let in_code = open_paren_idx < code.len();
            let inside_call = if in_code { code } else { line };
            // Only a quoted name, or one on a later line, is worth reading the call for. A call
            // that is read counts towards the line's cap, whether its name can be read or not;
            // others must cost next to nothing.
            let first = inside_call[open_paren_idx + 1..].trim_start();
            if !(first.is_empty() || first.starts_with(['\'', '"'])) {
                continue;
            }
            hooks_on_line += 1;
            let (mut args, closed) = call_args(&inside_call[open_paren_idx + 1..]);
            if !closed && in_code && whole_line.len() <= MAX_SCANNED_LINE_BYTES {
                let joined = joined.get_or_insert_with(|| joined_call(lines, line_index));
                let inside_call = joined.get(open_paren_idx + 1..).unwrap_or_default();
                args = call_args(prefix(inside_call, MAX_CALL_BYTES)).0;
            }

            if let Some((hook_name, pattern)) =
                args.first().and_then(|first| parse_hook_name(first))
            {
                let column = open_paren_idx + 1;
                if is_definition {
                    // The docblock documents the first call after it; handing it over (not
                    // cloning it) keeps a line of many calls from multiplying it.
                    let (desc, since, params) = match docblock.take() {
                        Some((d, s, p)) => (Some(d), s, p),
                        None => (None, None, Vec::new()),
                    };

                    definitions.push(HookDefinition {
                        name: hook_name,
                        kind,
                        file_path: file_path.to_path_buf(),
                        line: line_number,
                        column,
                        docblock: desc,
                        since,
                        parameters: params,
                        pattern,
                    });
                } else {
                    let (mut callback, priority, accepted_args) =
                        parse_listener_args(&args, class_name);
                    if let CallbackTarget::Unknown(text) = &mut callback {
                        *text = prefix(text, MAX_UNKNOWN_BYTES.min(unknown_left)).to_string();
                        unknown_left -= text.len();
                    }
                    listeners.push(HookListener {
                        hook_name,
                        kind,
                        callback,
                        priority,
                        accepted_args,
                        file_path: file_path.to_path_buf(),
                        line: line_number,
                        column,
                        pattern,
                    });
                }
            }
        }
    }
}

fn extract_first_string_literal(input: &str) -> Option<(String, &str)> {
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

/// The callback, priority and argument count of a listener, from the arguments of its call.
fn parse_listener_args(args: &[&str], class_name: Option<&str>) -> (CallbackTarget, i32, usize) {
    let unknown = || CallbackTarget::Unknown(String::new());
    let callback = args.get(1).map_or_else(unknown, |argument| {
        let argument = argument.trim();
        // A closure may be `static`.
        let unbound = argument
            .strip_prefix("static")
            .map_or(argument, str::trim_start);
        if argument.starts_with('\'') || argument.starts_with('"') {
            extract_first_string_literal(argument)
                .map_or_else(unknown, |(name, _)| CallbackTarget::Function(name))
        } else if argument.starts_with('[')
            || argument
                .get(..6)
                .is_some_and(|head| head.eq_ignore_ascii_case("array("))
        {
            let (opening, closing) = if argument.starts_with('[') {
                (1, ']')
            } else {
                (6, ')')
            };
            // A callback array is short; do not search the rest of a long line for its end.
            prefix(argument, MAX_CALLBACK_ARRAY_BYTES)
                .find(closing)
                .and_then(|close| argument.get(opening..close))
                .map_or_else(unknown, |inside| parse_array_callback(inside, class_name))
        } else if unbound.starts_with("function") || unbound.starts_with("fn") {
            CallbackTarget::Closure
        } else {
            // One line in the list, whatever the call was spread over.
            let words: Vec<&str> = argument.split_whitespace().collect();
            CallbackTarget::Unknown(words.join(" "))
        }
    });
    let number = |index: usize| args.get(index)?.split_whitespace().next();
    let priority = number(2).and_then(|text| text.parse().ok()).unwrap_or(10);
    let accepted_args = number(3).and_then(|text| text.parse().ok()).unwrap_or(1);
    (callback, priority, accepted_args)
}

fn parse_array_callback(inside: &str, enclosing: Option<&str>) -> CallbackTarget {
    let parts: Vec<&str> = inside.split(',').map(|s| s.trim()).collect();
    if parts.len() < 2 {
        return CallbackTarget::Unknown(inside.to_string());
    }

    let class_part = parts[0];
    let method_part = parts[1];

    let method_name = if let Some((name, _)) = extract_first_string_literal(method_part) {
        name
    } else {
        method_part
            .trim_matches(|c| c == '\'' || c == '"')
            .to_string()
    };

    if class_part == "$this" {
        CallbackTarget::Method {
            class_name: enclosing.map(str::to_string),
            method_name,
            is_static: enclosing.is_some(),
        }
    } else {
        let class_name = if class_part.ends_with("::class") {
            class_part.trim_end_matches("::class").trim().to_string()
        } else if let Some((name, _)) = extract_first_string_literal(class_part) {
            name
        } else {
            class_part.to_string()
        };
        let class_name = match (class_name.as_str(), enclosing) {
            ("self" | "static" | "__CLASS__", Some(enclosing)) => enclosing.to_string(),
            _ => class_name,
        };

        CallbackTarget::Method {
            class_name: Some(class_name),
            method_name,
            is_static: true,
        }
    }
}

/// Reads the docblock starting at `start_index`. It runs while lines keep starting with `*` (or
/// open with `/**`), ends at the line with `*/` or after [`MAX_DOCBLOCK_LINES`], and never reads
/// past the first line that is not comment. Returns the docblock and the index of its last line.
fn parse_docblock_stream(
    lines: &[&str],
    start_index: usize,
) -> ((String, Option<String>, Vec<HookParameter>), usize) {
    let mut desc_lines = Vec::new();
    let mut desc_len = 0;
    let mut since = None;
    let mut parameters = Vec::new();

    let mut end = start_index;
    let mut i = start_index;
    while i < lines.len() && i - start_index < MAX_DOCBLOCK_LINES {
        let trimmed = lines[i].trim();
        if i > start_index && !trimmed.starts_with('*') {
            // Not part of the comment: this line is code, leave it to the caller.
            break;
        }
        end = i;
        // The closing `*/` goes first, or a bare ` */` line would leave a stray `/`.
        let cleaned = prefix(trimmed, MAX_DOCBLOCK_LINE_BYTES)
            .trim_start_matches("/**")
            .trim_end_matches("*/")
            .trim_start_matches('*')
            .trim();

        if cleaned.starts_with("@since") {
            since = cleaned.strip_prefix("@since").map(|s| s.trim().to_string());
        } else if cleaned.starts_with("@param") {
            if let Some(param_spec) = cleaned.strip_prefix("@param") {
                let parts: Vec<&str> = param_spec.trim().split_whitespace().collect();
                if parts.len() >= 2 && parameters.len() < MAX_DOCBLOCK_PARAMS {
                    let type_hint = parts[0].to_string();
                    let name = parts[1].trim_start_matches('$').to_string();
                    let description = if parts.len() > 2 {
                        Some(parts[2..].join(" "))
                    } else {
                        None
                    };
                    parameters.push(HookParameter {
                        name,
                        type_hint: Some(type_hint),
                        description,
                    });
                }
            }
        } else if !cleaned.is_empty()
            && !cleaned.starts_with('@')
            && desc_len < MAX_DOCBLOCK_DESCRIPTION
        {
            // Only what still fits: one huge line must not be kept whole.
            let piece = prefix(cleaned, MAX_DOCBLOCK_DESCRIPTION - desc_len);
            desc_len += piece.len();
            desc_lines.push(piece);
        }

        if trimmed.contains("*/") {
            break;
        }
        i += 1;
    }

    ((desc_lines.join(" "), since, parameters), end)
}

/// The plugin or theme folder under `wp-content` that holds `path`.
fn content_folder(path: &Path) -> Option<&str> {
    let parts: Vec<&str> = path
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .collect();
    let at = parts.iter().rposition(|part| *part == "wp-content")?;
    match parts.get(at + 1..) {
        Some(["plugins" | "themes" | "mu-plugins", folder, _, ..]) => Some(*folder),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_core_hooks_completion() {
        let index = WordPressIndex::new();
        let completions = index.completions("admin_");
        let names: Vec<&str> = completions.iter().map(|c| c.name.as_str()).collect();

        assert!(names.contains(&"admin_init"));
        assert!(names.contains(&"admin_menu"));
        assert!(names.contains(&"admin_enqueue_scripts"));
    }

    #[test]
    fn test_core_hooks_hover() {
        let index = WordPressIndex::new();
        let hover = index
            .hover("save_post")
            .expect("save_post hover should exist");

        assert_eq!(hover.name, "save_post");
        assert_eq!(hover.kind, HookKind::Action);
        assert_eq!(hover.since.as_deref(), Some("1.5.0"));
        assert_eq!(hover.parameters.len(), 3);
        assert_eq!(hover.parameters[0].name, "post_ID");
        assert_eq!(hover.parameters[1].type_hint.as_deref(), Some("WP_Post"));
    }

    #[test]
    fn test_scan_definitions_with_docblock() {
        let source = r#"<?php
/**
 * Fires before the post is rendered.
 *
 * @since 2.0.0
 * @param int $post_id Post ID number.
 * @param string $view Current template view.
 */
do_action('my_plugin_before_render', $post_id, 'compact');
"#;
        let mut index = WordPressIndex::new();
        index.index_source(PathBuf::from("plugin.php"), source);

        let defs = index.find_definitions("my_plugin_before_render");
        assert_eq!(defs.len(), 1);
        let def = defs[0];
        assert_eq!(def.name, "my_plugin_before_render");
        assert_eq!(def.kind, HookKind::Action);
        assert_eq!(def.since.as_deref(), Some("2.0.0"));
        assert_eq!(def.parameters.len(), 2);
        assert_eq!(def.parameters[0].name, "post_id");
        assert_eq!(def.parameters[0].type_hint.as_deref(), Some("int"));
    }

    #[test]
    fn test_scan_listeners_callbacks() {
        let source = r#"<?php
add_action('init', 'my_custom_init', 20, 2);
add_filter('the_content', [$this, 'filter_content']);
add_action('save_post', [MyHandler::class, 'handle_save'], 5);
add_action('wp_footer', function() { echo 'footer'; });
"#;
        let mut index = WordPressIndex::new();
        index.index_source(PathBuf::from("handlers.php"), source);

        let init_listeners = index.find_listeners("init");
        assert_eq!(init_listeners.len(), 1);
        assert_eq!(
            init_listeners[0].callback,
            CallbackTarget::Function("my_custom_init".to_string())
        );
        assert_eq!(init_listeners[0].priority, 20);
        assert_eq!(init_listeners[0].accepted_args, 2);

        let content_listeners = index.find_listeners("the_content");
        assert_eq!(content_listeners.len(), 1);
        assert_eq!(
            content_listeners[0].callback,
            CallbackTarget::Method {
                class_name: None,
                method_name: "filter_content".to_string(),
                is_static: false,
            }
        );

        let save_listeners = index.find_listeners("save_post");
        assert_eq!(save_listeners.len(), 1);
        assert_eq!(
            save_listeners[0].callback,
            CallbackTarget::Method {
                class_name: Some("MyHandler".to_string()),
                method_name: "handle_save".to_string(),
                is_static: true,
            }
        );
        assert_eq!(save_listeners[0].priority, 5);

        let footer_listeners = index.find_listeners("wp_footer");
        assert_eq!(footer_listeners.len(), 1);
        assert_eq!(footer_listeners[0].callback, CallbackTarget::Closure);
    }

    #[test]
    fn test_hooks_past_the_total_cap_are_not_indexed() {
        let hooks = |names: &[&str]| {
            format!(
                "<?php\n{}",
                names
                    .iter()
                    .map(|n| format!("do_action('{n}');\n"))
                    .collect::<String>()
            )
        };
        let mut index = WordPressIndex::with_hook_cap(3);
        index.index_source(PathBuf::from("a.php"), &hooks(&["a1", "a2"]));
        // Two more would make four: the whole file is left out, not cut.
        index.index_source(PathBuf::from("b.php"), &hooks(&["b1", "b2"]));
        assert!(index.contains_file(Path::new("a.php")));
        assert!(!index.contains_file(Path::new("b.php")));
        assert!(index.find_definitions("b1").is_empty());
        // One more still fits.
        index.index_source(PathBuf::from("c.php"), &hooks(&["c1"]));
        assert!(index.contains_file(Path::new("c.php")));
        // Re-indexing a file counts its old hooks out first, and removal gives room back.
        index.index_source(PathBuf::from("a.php"), &hooks(&["a1", "a2"]));
        assert!(index.contains_file(Path::new("a.php")));
        index.remove_dir(Path::new(""));
        index.index_source(PathBuf::from("b.php"), &hooks(&["b1", "b2", "b3"]));
        assert!(index.contains_file(Path::new("b.php")));
    }

    #[test]
    fn test_summaries_match_completions() {
        let mut index = WordPressIndex::new();
        index.index_source(
            PathBuf::from("p.php"),
            "<?php\n/** Docs. */\ndo_action('mine');\nadd_filter('mine', 'cb');\nadd_action('init', 'boot');\napply_filters('zz', 1);\n",
        );
        let summaries = index.hook_summaries();
        let completions = index.completions("");
        assert_eq!(
            summaries
                .iter()
                .map(|s| (&s.name, s.kind))
                .collect::<Vec<_>>(),
            completions
                .iter()
                .map(|c| (&c.name, c.kind))
                .collect::<Vec<_>>()
        );
        let mine = summaries.iter().find(|s| s.name == "mine").unwrap();
        assert_eq!((mine.definitions, mine.listeners), (1, 1));
        let init = summaries.iter().find(|s| s.name == "init").unwrap();
        assert_eq!((init.definitions, init.listeners), (0, 1));
    }

    #[test]
    fn test_file_removal() {
        let source = "<?php do_action('temp_hook');";
        let path = PathBuf::from("temp.php");
        let mut index = WordPressIndex::new();

        index.index_source(path.clone(), source);
        assert_eq!(index.find_definitions("temp_hook").len(), 1);

        index.remove_file(&path);
        assert_eq!(index.find_definitions("temp_hook").len(), 0);

        // What another file has of the same hook stays, and so does its count.
        let source = "<?php do_action('shared'); add_action('shared', 'cb');";
        let other = PathBuf::from("other.php");
        index.index_source(path.clone(), source);
        index.index_source(other.clone(), source);
        assert_eq!(index.hook_count, 4);
        index.remove_file(&path);
        assert_eq!(index.hook_count, 2);
        assert_eq!(index.find_definitions("shared")[0].file_path, other);
        assert_eq!(index.find_listeners("shared")[0].file_path, other);
        index.remove_file(&other);
        assert_eq!(index.hook_count, 0);
        assert!(!index.definitions_by_name.contains_key("shared"));
        assert!(!index.listeners_by_name.contains_key("shared"));
    }

    #[test]
    fn test_docblock_scan_is_linear_on_unterminated_comment_lines() {
        // Every `*` line used to rescan the rest of the file looking for `*/`.
        let source = format!("<?php\n{}", "*\ndo_action('a');\n".repeat(20_000));
        let started = std::time::Instant::now();
        let mut index = WordPressIndex::new();
        index.index_source(PathBuf::from("big.php"), &source);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(
            index.find_definitions("a").len(),
            MAX_HOOKS_PER_FILE,
            "scanning reaches the per-file cap, not just the first lines"
        );
    }

    #[test]
    fn test_docblock_stops_at_code_and_keeps_following_calls() {
        let source = "<?php\n/**\n * One.\n * @since 1.0\n*/\ndo_action('one');\n/**\n * Two.\ndo_action('two');\n";
        let (defs, _) = scan_php_source(Path::new("a.php"), source);
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].docblock.as_deref(), Some("One."));
        assert_eq!(defs[0].since.as_deref(), Some("1.0"));
        assert_eq!(
            defs[1].docblock.as_deref(),
            Some("Two."),
            "an unterminated docblock ends at the code line"
        );
    }

    #[test]
    fn test_huge_docblock_is_capped_without_losing_the_call() {
        let comment = format!(
            "/**\n{}",
            " * lots of words here\n".repeat(MAX_DOCBLOCK_LINES * 4)
        );
        let source = format!("<?php\n{comment}do_action('late');\n");
        let (defs, _) = scan_php_source(Path::new("a.php"), &source);
        assert_eq!(defs.len(), 1);
        let description = defs[0].docblock.as_deref().unwrap_or("");
        assert!(
            description.len() <= MAX_DOCBLOCK_DESCRIPTION + 64,
            "{}",
            description.len()
        );
    }

    #[test]
    fn test_oversized_files_are_not_indexed() {
        let mut index = WordPressIndex::new();
        let filler = " ".repeat(MAX_INDEXED_FILE_BYTES);
        index.index_source(
            PathBuf::from("min.php"),
            &format!("<?php do_action('big');{filler}"),
        );
        assert!(index.find_definitions("big").is_empty());
        index.index_source(PathBuf::from("ok.php"), "<?php do_action('small');");
        assert_eq!(index.find_definitions("small").len(), 1);
        // A file that grew past the cap drops its stale entries.
        index.index_source(
            PathBuf::from("ok.php"),
            &format!("<?php do_action('small');{filler}"),
        );
        assert!(index.find_definitions("small").is_empty());
    }

    #[test]
    fn test_long_docblock_description_is_capped() {
        let line = format!(" * {}\n", "x".repeat(200));
        let source = format!("<?php\n/**\n{}*/\ndo_action('long');\n", line.repeat(100));
        let (defs, _) = scan_php_source(Path::new("a.php"), &source);
        let description = defs[0].docblock.as_deref().unwrap_or("");
        assert!(!description.is_empty());
        assert!(
            description.len() <= MAX_DOCBLOCK_DESCRIPTION + 256,
            "{}",
            description.len()
        );
    }

    /// Bytes of docblock text an index keeps alive.
    fn retained_docblock_bytes(defs: &[HookDefinition]) -> usize {
        defs.iter()
            .map(|def| {
                def.docblock.as_deref().map_or(0, str::len)
                    + def
                        .parameters
                        .iter()
                        .map(|p| p.name.len() + p.description.as_deref().map_or(0, str::len))
                        .sum::<usize>()
            })
            .sum()
    }

    #[test]
    fn test_huge_docblock_line_is_not_multiplied_across_many_calls() {
        // A 1 MB docblock line, then one line with 80,000 calls: the old code kept the line
        // whole and cloned it into every definition.
        let source = format!(
            "<?php\n/**\n * {}\n * @param int $x {}\n */\n{}\n",
            "w".repeat(1_000_000),
            "d".repeat(1_000_000),
            "do_action('a');".repeat(80_000)
        );
        let (defs, _) = scan_php_source(Path::new("a.php"), &source);
        assert!(defs.len() <= MAX_HOOKS_PER_LINE, "{}", defs.len());
        assert!(
            retained_docblock_bytes(&defs)
                <= MAX_DOCBLOCK_DESCRIPTION + 4 * MAX_DOCBLOCK_LINE_BYTES,
            "{}",
            retained_docblock_bytes(&defs)
        );
        assert!(defs[0].docblock.is_some(), "the first call keeps the docs");
    }

    #[test]
    fn test_definitions_are_capped_per_file() {
        let source = "<?php\n".to_string() + &"do_action('a');\n".repeat(MAX_HOOKS_PER_FILE * 3);
        let (defs, listeners) = scan_php_source(Path::new("a.php"), &source);
        assert_eq!(defs.len() + listeners.len(), MAX_HOOKS_PER_FILE);
    }

    #[test]
    fn test_long_line_of_unfinished_listeners_is_bounded_work() {
        // `[` never closes: every call used to search the rest of the 2 MiB line.
        let unit = "add_action('a', [";
        let line = unit.repeat(2 * 1024 * 1024 / unit.len());
        let started = std::time::Instant::now();
        let (_, listeners) = scan_php_source(Path::new("a.php"), &format!("<?php\n{line}\n"));
        assert!(listeners.len() <= MAX_HOOKS_PER_LINE, "{}", listeners.len());
        // Quadratic work here is minutes; linear is milliseconds.
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn test_array_callback_detection_is_case_insensitive_and_bounded() {
        let (_, listeners) = scan_php_source(
            Path::new("a.php"),
            "<?php add_action('a', ARRAY('Foo', 'bar'));",
        );
        assert_eq!(
            listeners[0].callback,
            CallbackTarget::Method {
                class_name: Some("Foo".into()),
                method_name: "bar".into(),
                is_static: true
            }
        );
    }

    #[test]
    fn test_description_stops_exactly_at_its_budget() {
        let line = format!(" * {}\n", "x".repeat(MAX_DOCBLOCK_LINE_BYTES - 8));
        let source = format!("<?php\n/**\n{}*/\ndo_action('a');\n", line.repeat(40));
        let (defs, _) = scan_php_source(Path::new("a.php"), &source);
        let description = defs[0].docblock.as_deref().unwrap_or("");
        // The budget plus the spaces that join the pieces.
        assert!(
            description.len() <= MAX_DOCBLOCK_DESCRIPTION + 16,
            "{}",
            description.len()
        );
    }

    #[test]
    fn test_only_wordpress_itself_is_core() {
        for (root, file, source) in [
            ("/p", "/p/wp-content/plugins/acme/wp-admin/x.php", "acme"),
            (
                "/home/u/wp-admin/my-plugin",
                "/home/u/wp-admin/my-plugin/x.php",
                "my-plugin",
            ),
            ("/p", "/p/wp-admin/x.php", "core"),
            ("/p", "/p/wp-includes/x.php", "core"),
        ] {
            let mut index = WordPressIndex::new();
            index.add_root(Path::new(root));
            index.index_source(PathBuf::from(file), "<?php\ndo_action('zz_hook');\n");
            let found = index
                .hook_summaries()
                .into_iter()
                .find(|hook| hook.name == "zz_hook")
                .and_then(|hook| hook.source);
            assert_eq!(found.as_deref(), Some(source), "{file}");
        }
    }

    fn listeners_of(source: &str, hook: &str) -> Vec<HookListener> {
        let (_, listeners) = scan_php_source(Path::new("a.php"), source);
        listeners
            .into_iter()
            .filter(|listener| listener.hook_name == hook)
            .collect()
    }

    fn method(class_name: Option<&str>, method_name: &str, is_static: bool) -> CallbackTarget {
        CallbackTarget::Method {
            class_name: class_name.map(str::to_string),
            method_name: method_name.to_string(),
            is_static,
        }
    }

    #[test]
    fn test_this_in_a_class_or_trait_is_named_after_it() {
        for (declaration, class) in [
            ("class Assets {", "Assets"),
            ("final class Assets extends Base {", "Assets"),
            ("<?php abstract class Assets", "Assets"),
            ("trait Shares {", "Shares"),
        ] {
            let source = format!(
                "<?php\n{declaration}\n\tadd_action('wp_enqueue_scripts', [ $this, 'enqueue' ]);\n\tadd_action('init', array( $this, 'start' ));\n}}\n"
            );
            assert_eq!(
                listeners_of(&source, "wp_enqueue_scripts")[0].callback,
                method(Some(class), "enqueue", true),
                "{declaration}"
            );
            assert_eq!(
                listeners_of(&source, "init")[0].callback,
                method(Some(class), "start", true),
                "{declaration}"
            );
        }
    }

    #[test]
    fn test_self_static_and_class_constant_are_named_after_the_class() {
        for written in ["self::class", "static::class", "__CLASS__"] {
            let source =
                format!("<?php\nclass Assets {{\n\tadd_action('init', [ {written}, 'x' ]);\n}}\n");
            assert_eq!(
                listeners_of(&source, "init")[0].callback,
                method(Some("Assets"), "x", true),
                "{written}"
            );
        }
    }

    #[test]
    fn test_this_without_a_named_class_stays_as_it_was() {
        for source in [
            "<?php\nadd_action('init', [ $this, 'x' ]);\n",
            "<?php\nclass Outer {\n}\n$a = new class {\n\tadd_action('init', [ $this, 'x' ]);\n};\n",
            "<?php\nclass Outer {\n}\nreturn new class( 1 ) extends Base {\n\tadd_action('init', [ $this, 'x' ]);\n};\n",
            "<?php\nclass of things\nadd_action('init', [ $this, 'x' ]);\n",
        ] {
            assert_eq!(
                listeners_of(source, "init")[0].callback,
                method(None, "x", false),
                "{source}"
            );
        }
        // Words in a string do not end the class.
        let source =
            "<?php\nclass Real {\n$t = 'Add new class';\nadd_action('init', [ $this, 'x' ]);\n";
        assert_eq!(
            listeners_of(source, "init")[0].callback,
            method(Some("Real"), "x", true)
        );
    }

    #[test]
    fn test_a_hook_name_on_the_next_line_is_found() {
        let found = listeners_of("<?php\n\nadd_action(\n'init', 'boot' );\n", "init");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].callback, CallbackTarget::Function("boot".into()));
        assert_eq!(found[0].line, 3);

        let source = "<?php\nclass A {\n\tadd_filter( // why, (\n\t\t/* the hook */\n\t\t'the_title', # it's the title\n\t\tarray( $this, 'title' ), // )\n\t\t20,\n\t\t2\n\t);\n}\n";
        let found = listeners_of(source, "the_title");
        assert_eq!(found[0].callback, method(Some("A"), "title", true));
        assert_eq!((found[0].priority, found[0].accepted_args), (20, 2));
        assert_eq!(found[0].line, 3);

        // The priority is the one after the closure, not a number inside it.
        let source = "<?php\nadd_action('init', function () {\n\tfoo('a', 5);\n}, 20);\n";
        let found = listeners_of(source, "init");
        assert_eq!(found[0].callback, CallbackTarget::Closure);
        assert_eq!(found[0].priority, 20);
    }

    #[test]
    fn test_a_call_runs_over_eight_lines_and_four_kib_at_most() {
        let after = |blank: &str, lines: usize| {
            format!(
                "<?php\nadd_action(\n{}'init', 'boot' );\n",
                format!("{blank}\n").repeat(lines)
            )
        };
        assert_eq!(listeners_of(&after("", 6), "init").len(), 1, "8th line");
        assert_eq!(listeners_of(&after("", 7), "init").len(), 0, "9th line");
        let wide = " ".repeat(3000);
        assert_eq!(listeners_of(&after(&wide, 1), "init").len(), 1);
        assert_eq!(listeners_of(&after(&wide, 2), "init").len(), 0);
    }

    #[test]
    fn test_calls_without_a_name_cost_next_to_nothing() {
        let line = "add_action(".repeat(MAX_SCANNED_LINE_BYTES / 11);
        let source = format!("<?php\n{}", format!("{line}\n").repeat(200));
        let started = std::time::Instant::now();
        let (_, listeners) = scan_php_source(Path::new("a.php"), &source);
        assert_eq!(listeners.len(), 0);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    /// The name and pattern of the one definition of `call`.
    fn defined(call: &str) -> (String, Option<(String, String)>) {
        let (mut definitions, _) =
            scan_php_source(Path::new("a.php"), &format!("<?php\n{call};\n"));
        assert_eq!(definitions.len(), 1, "{call}");
        let definition = definitions.remove(0);
        let pattern = definition.pattern;
        (
            definition.name,
            pattern.map(|pattern| (pattern.start, pattern.end)),
        )
    }

    #[test]
    fn test_dynamic_hook_names_are_patterns() {
        for (call, name, start, end) in [
            (
                r#"do_action("save_post_{$post->post_type}", $id)"#,
                "save_post_{$post->post_type}",
                "save_post_",
                "",
            ),
            (
                "do_action('save_post_' . $type)",
                "save_post_{…}",
                "save_post_",
                "",
            ),
            (r#"do_action("{$hook}")"#, "{$hook}", "", ""),
            (
                r#"apply_filters("acf/$field->name/render")"#,
                "acf/$field->name/render",
                "acf/",
                "/render",
            ),
            (r#"do_action("load_${page}")"#, "load_${page}", "load_", ""),
            (
                "do_action('a_' . get_type( 'x.y', $b ) . '_' . self::END . '_z')",
                "a_{…}_{…}_z",
                "a_",
                "_z",
            ),
        ] {
            assert_eq!(
                defined(call),
                (name.into(), Some((start.into(), end.into()))),
                "{call}"
            );
        }
        for (call, name) in [
            ("do_action('init')", "init"),
            (r#"do_action("init")"#, "init"),
            (r#"do_action('a_{$b}')"#, "a_{$b}"),
            (r#"do_action("cost_\$usd")"#, r"cost_\$usd"),
            ("do_action('in' . 'it', $x)", "init"),
        ] {
            assert_eq!(defined(call), (name.into(), None), "{call}");
        }
    }

    #[test]
    fn test_a_pattern_also_lists_the_listeners_of_the_names_it_covers() {
        for (call, pattern) in [
            (
                r#"do_action("save_post_{$post->post_type}", $id)"#,
                "save_post_{$post->post_type}",
            ),
            ("do_action('save_post_' . $type)", "save_post_{…}"),
        ] {
            let mut index = WordPressIndex::new();
            index.index_source(
                PathBuf::from("a.php"),
                &format!(
                    "<?php\n{call};\nadd_action('save_post_product', 'f');\nadd_action('save_pages', 'g');\n"
                ),
            );
            let listed: Vec<_> = index
                .find_listeners(pattern)
                .iter()
                .map(|listener| (listener.hook_name.clone(), listener.callback.clone()))
                .collect();
            assert_eq!(
                listed,
                [(
                    "save_post_product".to_string(),
                    CallbackTarget::Function("f".into())
                )],
                "{call}"
            );
            let summaries = index.hook_summaries();
            let row = |name: &str| {
                let hook = summaries.iter().find(|hook| hook.name == name).expect(name);
                (hook.listeners, hook.pattern)
            };
            assert_eq!(row(pattern), (1, true), "{call}");
            assert_eq!(row("save_post_product"), (1, false), "{call}");
        }
    }

    #[test]
    fn test_a_pattern_matches_on_its_fixed_start_and_end() {
        let mut index = WordPressIndex::new();
        index.index_source(
            PathBuf::from("a.php"),
            "<?php\ndo_action(\"{$hook}\");\ndo_action('wp_' . $x);\ndo_action(\"acf/{$x}/render\");\nadd_action('wp_head', 'f');\nadd_action('acf/a/render', 'r');\nadd_action('acf/a/load', 'l');\nadd_action('acf/' . $y . '/render', 'd');\n",
        );
        let summaries = index.hook_summaries();
        let row = |name: &str| {
            let hook = summaries.iter().find(|hook| hook.name == name).expect(name);
            (hook.listeners, hook.uncounted, hook.pattern)
        };
        assert_eq!(row("{$hook}"), (0, true, true), "no fixed start");
        assert_eq!(row("wp_{…}"), (0, true, true), "three letters are too few");
        assert_eq!(row("acf/{$x}/render"), (1, false, true));
        assert_eq!(
            row("acf/{…}/render"),
            (2, false, true),
            "its own and one covered"
        );
        assert_eq!(index.find_listeners("{$hook}").len(), 0);
        assert_eq!(index.find_listeners("acf/{$x}/render").len(), 1);
    }

    /// Each name fails one of the two rules only, so that neither covers for the other: one is
    /// long enough and ends otherwise, one ends right and has nothing in between.
    #[test]
    fn test_a_pattern_needs_its_end_and_something_before_it() {
        for (name, covered) in [
            ("acf/a/render", 1),
            ("acf/a/validate_value", 0),
            ("acf//render", 0),
        ] {
            let mut index = WordPressIndex::new();
            index.index_source(
                PathBuf::from("a.php"),
                &format!("<?php\ndo_action(\"acf/{{$x}}/render\");\nadd_action('{name}', 'f');\n"),
            );
            assert_eq!(
                index.find_listeners("acf/{$x}/render").len(),
                covered,
                "{name}"
            );
            let summaries = index.hook_summaries();
            let hook = summaries
                .iter()
                .find(|hook| hook.name == "acf/{$x}/render")
                .expect("the pattern");
            assert_eq!(hook.listeners, covered, "{name}");
        }
    }

    #[test]
    fn test_patterns_look_only_at_the_names_under_their_start() {
        let mut definitions = Vec::new();
        let mut listeners = Vec::new();
        for pattern in 0..1_000 {
            definitions.push(HookDefinition {
                name: format!("hook_{pattern:04}_{{…}}"),
                kind: HookKind::Action,
                file_path: PathBuf::from("a.php"),
                line: 1,
                column: 1,
                docblock: None,
                since: None,
                parameters: Vec::new(),
                pattern: Some(NamePattern {
                    start: format!("hook_{pattern:04}_"),
                    end: String::new(),
                }),
            });
            for name in 0..100 {
                listeners.push(HookListener {
                    hook_name: format!("hook_{pattern:04}_{name:03}"),
                    kind: HookKind::Action,
                    callback: CallbackTarget::Closure,
                    priority: 10,
                    accepted_args: 1,
                    file_path: PathBuf::from("a.php"),
                    line: 1,
                    column: 1,
                    pattern: None,
                });
            }
        }
        let mut index = WordPressIndex::new();
        assert!(index.insert_scanned(PathBuf::from("a.php"), definitions, listeners));
        let started = std::time::Instant::now();
        let summaries = index.hook_summaries();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(
            summaries
                .iter()
                .filter(|hook| hook.pattern && hook.listeners == 100)
                .count(),
            1_000
        );
        let patterns = summaries
            .iter()
            .filter_map(|hook| Some((hook.name.as_str(), index.pattern_of(&hook.name)?)))
            .collect();
        assert_eq!(index.pattern_listeners(&patterns).1, 100_000);
    }

    #[test]
    fn test_the_core_version_is_read_from_version_php() {
        let version = |path: &str, source: &str| {
            let mut index = WordPressIndex::new();
            index.index_source(PathBuf::from(path), source);
            index.core_version().map(str::to_string)
        };
        let source = "<?php\n/**\n * @global string $wp_version\n */\n$wp_version = '6.8.1';\n";
        assert_eq!(
            version("/p/wp-includes/version.php", source).as_deref(),
            Some("6.8.1")
        );
        assert_eq!(version("/p/version.php", source), None);
        assert_eq!(
            version("/p/wp-content/plugins/x/wp-includes/version.php", source),
            None
        );
        for bad in [
            "<?php\n$wp_version = 'latest';\n",
            "<?php\n$wp_version = '6.8 <b>';\n",
            "<?php\n$wp_version = get_version();\n",
            "<?php\n$wp_version_old = '6.1';\n",
        ] {
            assert_eq!(version("/p/wp-includes/version.php", bad), None, "{bad}");
        }

        let mut index = WordPressIndex::new();
        index.index_source(PathBuf::from("/p/wp-includes/version.php"), source);
        index.remove_dir(Path::new("/p"));
        assert_eq!(index.core_version(), None);
    }

    #[test]
    fn test_a_static_closure_is_a_closure() {
        for written in ["static function () {\n\tdo_work();\n}", "static fn () => 1"] {
            let source = format!("<?php\nadd_action('init', {written}, 20);\n");
            let found = listeners_of(&source, "init");
            assert_eq!(found[0].callback, CallbackTarget::Closure, "{written}");
            assert_eq!(found[0].priority, 20, "{written}");
        }
    }

    #[test]
    fn test_unknown_callback_text_is_short_and_bounded_by_the_source() {
        let line = format!("{}{}", "add_action('a',x ".repeat(64), "y".repeat(2900));
        let source = format!("<?php\n{}", format!("{line}\n").repeat(156));
        let (_, listeners) = scan_php_source(Path::new("a.php"), &source);
        let kept: usize = listeners
            .iter()
            .map(|listener| match &listener.callback {
                CallbackTarget::Unknown(text) => text.len(),
                _ => 0,
            })
            .sum();
        assert!(kept <= source.len(), "{kept} of {}", source.len());

        // Cut between characters, not inside one.
        let source = format!("<?php\nadd_action('b', $x{});\n", "é".repeat(300));
        let CallbackTarget::Unknown(text) = &listeners_of(&source, "b")[0].callback else {
            panic!("not unknown");
        };
        assert!(
            text.starts_with("$xé") && text.len() <= 200,
            "{}",
            text.len()
        );
    }

    #[test]
    fn test_new_class_in_a_comment_or_string_does_not_end_the_class() {
        for declaration in [
            "class Real { // the new class",
            "class Real { # a new class {",
            "class Real { /* new class */",
            "class Real {\n\t$t = __('Add new class (beta)');",
            "class Real {\n\t/* new class { */",
        ] {
            let source =
                format!("<?php\n{declaration}\n\tadd_action('init', [ $this, 'x' ]);\n}}\n");
            assert_eq!(
                listeners_of(&source, "init")[0].callback,
                method(Some("Real"), "x", true),
                "{declaration}"
            );
        }
        // A real one after such words is still seen.
        let source = "<?php\nclass Real {\n}\nf('new class (a)', /* new class */ new class {\n\tadd_action('init', [ $this, 'x' ]);\n});\n";
        assert_eq!(
            listeners_of(source, "init")[0].callback,
            method(None, "x", false)
        );
    }

    #[test]
    fn test_a_call_without_a_readable_name_counts_towards_the_line_cap() {
        let found = |unreadable: usize| {
            let source = format!(
                "<?php\nadd_filter('ok', 'f'); {}{}\n",
                r"do_action('.\'".repeat(unreadable),
                r#"'.""#
            );
            let (definitions, listeners) = scan_php_source(Path::new("a.php"), &source);
            assert_eq!(definitions.len(), 0);
            listeners.len()
        };
        assert_eq!(found(63), 1);
        assert_eq!(found(64), 0);
    }

    #[test]
    fn test_patterns_with_the_same_start_and_end_are_counted_once() {
        let mut index = WordPressIndex::new();
        for (file, from) in [("a.php", 0), ("b.php", 8_000), ("c.php", 16_000)] {
            let source: String = (from..(from + 8_000).min(20_000))
                .map(|n| format!("add_action('hook_{n:05}', 'f');\n"))
                .collect();
            index.index_source(PathBuf::from(file), &format!("<?php\n{source}"));
        }
        let source: String = (0..101)
            .map(|n| format!("do_action(\"hook_{{$a{n:03}}}\");\n"))
            .collect();
        index.index_source(PathBuf::from("d.php"), &format!("<?php\n{source}"));
        let counts: Vec<usize> = index
            .hook_summaries()
            .into_iter()
            .filter(|hook| hook.pattern)
            .map(|hook| hook.listeners)
            .collect();
        assert_eq!(counts, [20_000; 101]);
    }

    #[test]
    fn test_class_keywords_ignore_case() {
        for declaration in [
            "Class Foo {",
            "FINAL CLASS Foo Extends Base",
            "Abstract class Foo IMPLEMENTS Bar {",
            "Trait Foo {",
        ] {
            let source =
                format!("<?php\n{declaration}\n\tadd_action('init', [ $this, 'x' ]);\n}}\n");
            assert_eq!(
                listeners_of(&source, "init")[0].callback,
                method(Some("Foo"), "x", true),
                "{declaration}"
            );
        }
        let source =
            "<?php\nclass A {\n}\n$a = New Class {\n\tadd_action('init', [ $this, 'x' ]);\n};\n";
        assert_eq!(
            listeners_of(source, "init")[0].callback,
            method(None, "x", false)
        );
    }

    #[test]
    fn test_class_lines_in_a_block_comment_are_not_read() {
        let real = |declaration: &str, between: &str| {
            let source = format!(
                "<?php\n{declaration}\n{between}\n\tfunction __construct() {{\n\t\tadd_action('init', [ $this, 'x' ]);\n\t}}\n}}\n"
            );
            listeners_of(&source, "init")[0].callback.clone()
        };
        for comment in [
            "\t/*\n\tClass constructor\n\t*/",
            "\t/**\n\tClass constructor\n\t*/",
            "\t/*\n\t// still inside\n\tTrait helpers\n\tand a new class\n\t*/",
            "\t$a = 1; /* why\n\tclass Other {\n\t*/",
        ] {
            assert_eq!(
                real("class Real {", comment),
                method(Some("Real"), "x", true),
                "{comment}"
            );
        }
        // `/*` in a string or a line comment opens nothing, and a closed comment is over.
        for before in [
            "$a = 'image/*';",
            "// see wp-content/*",
            "# wp-content/*",
            "/* one */",
            "/**\n * two\n */",
            "$a = '<ul>\n</ul>' . count( glob( $dir . '/*' ) );",
            "$t = <<<T\nDisallow: /wp-admin/*\nT;",
        ] {
            assert_eq!(
                real(&format!("{before}\nclass Real\n{{"), ""),
                method(Some("Real"), "x", true),
                "{before}"
            );
        }
    }

    #[test]
    fn test_the_enclosing_class_name_is_kept_short() {
        let name = "é".repeat(2000);
        let source = format!(
            "<?php\nclass A{name} {{\n\tadd_action('init', [ $this, 'x' ]);\n\tadd_action('b', [ self::class, 'y' ]);\n}}\n"
        );
        let (_, listeners) = scan_php_source(Path::new("a.php"), &source);
        assert_eq!(listeners.len(), 2);
        for listener in listeners {
            let CallbackTarget::Method {
                class_name: Some(class),
                ..
            } = &listener.callback
            else {
                panic!("not a method");
            };
            assert!(
                class.starts_with("Aé") && class.len() <= 200,
                "{}",
                class.len()
            );
        }
    }

    #[test]
    fn test_a_new_class_after_a_similar_word_is_still_found() {
        let source = "<?php\nclass Outer {\n}\nf(new Classic_Editor(), new class {\n\tadd_action('init', [ $this, 'x' ]);\n});\n";
        assert_eq!(
            listeners_of(source, "init")[0].callback,
            method(None, "x", false)
        );
    }
}
