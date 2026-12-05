//! Points PHPantom (built from `main`, plan 42) at the user's library roots through a
//! Zenith-only `.phpantom.toml` (`XDG_CONFIG_HOME` set in `lsp.phpantom.binary.env`), and at the Zenith-built binary through
//! `lsp.phpantom.binary.path`. Stub packages are not written: PHPantom discovers
//! Composer-installed ones per project, and a global path would let any opened repo poison it. Everything here is additive and idempotent: user content in
//! the file is never overwritten or reordered, and only entries Zenith added itself (recorded
//! in a sidecar file) are ever removed.

use crate::php_config::PHPANTOM_SERVER as PHPANTOM;
use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, ReadGlobal as _, Role, StatefulInteractiveElement as _, WeakEntity, div,
};
use project::{Fs, Project};
use settings::{ConfiguredLanguageServer, SettingsStore};
use std::{
    collections::BTreeMap,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use toml_edit::{Array, DocumentMut, Item, Table};
use ui::Label;
use workspace::{
    Workspace,
    notifications::{NotificationId, simple_message_notification::MessageNotification},
};

/// Two windows may sync at once; the file is read, edited and written as one step.
static SYNC_LOCK: Mutex<()> = Mutex::new(());

/// Each `sync` takes a ticket on the main thread; the background writes of Zenith's own config
/// run in any order, so [`write_own_config`] drops a write older than one already attempted.
static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);
/// The newest ticket attempted per config file (a failed newer write must not let an older list
/// land afterwards); the lock also makes the read-compare-write one step.
static OWN_CONFIG: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

fn next_ticket() -> u64 {
    NEXT_TICKET.fetch_add(1, Ordering::SeqCst)
}

/// `~/.local/share/zenith/tools/phpantom/current/phpantom_lsp`: the binary the owner or lead
/// built from `main` and symlinked as `current`.
fn binary_path(home: &Path) -> PathBuf {
    home.join(".local/share/zenith/tools/phpantom/current/phpantom_lsp")
}

/// Binary bundled inside `Zenith.app/Contents/MacOS/phpantom_lsp` (next to the app executable).
fn bundled_binary_path(exe_dir: Option<&Path>) -> Option<PathBuf> {
    exe_dir.map(|dir| dir.join("phpantom_lsp"))
}

/// Resolves the `phpantom_lsp` binary: prefers the user-installed binary under
/// `~/.local/share/zenith/tools/phpantom/current/phpantom_lsp`, falling back to the
/// binary bundled next to the Zenith executable.
fn resolve_binary_path(home: &Path, exe_dir: Option<&Path>) -> Option<PathBuf> {
    let user_installed = binary_path(home);
    if user_installed.is_file() {
        return Some(user_installed);
    }
    bundled_binary_path(exe_dir).filter(|path| path.is_file())
}

/// Whether `existing` (the user's `lsp.phpantom.binary.path`) is a path Zenith wrote that no
/// longer exists: the old `default_user_bin`, or a bundled `.../MacOS/phpantom_lsp` (app moved
/// or renamed). A path that still exists is kept, even a bundled one the user chose on purpose,
/// and a path the user set elsewhere is never stale.
fn is_stale_zenith_path(existing: &str, default_user_bin: &Path) -> bool {
    let existing = Path::new(existing);
    let is_bundle_path = existing
        .file_name()
        .is_some_and(|name| name == "phpantom_lsp")
        && existing
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|dir| dir == "MacOS");
    (existing == default_user_bin || is_bundle_path) && !existing.is_file()
}

/// Applies the binary path and `XDG_CONFIG_HOME` to the user's `lsp.phpantom.binary`: the path
/// only when unset or stale (see [`is_stale_zenith_path`]), the env only when not set.
fn apply_binary_settings(
    binary: &mut settings::BinarySettings,
    path: String,
    own: String,
    default_user_bin: &Path,
) {
    let replace_stale = binary
        .path
        .as_deref()
        .is_some_and(|existing| is_stale_zenith_path(existing, default_user_bin));
    if binary.path.is_none() || replace_stale {
        binary.path = Some(path);
    }
    binary
        .env
        .get_or_insert_default()
        .entry("XDG_CONFIG_HOME".into())
        .or_insert(own);
}

/// `existing` (the user's `lsp.phpantom.binary.path`) when starting PHPantom from it fails: the
/// file is gone and `sync` will not repair it (a stale Zenith path is rewritten when a binary
/// resolves). `None` when there is no path: the PHP extension then fetches its own build. Only an
/// absolute path can be judged: a bare command (`phpantom_lsp`) is looked up on `PATH` and `~/...`
/// is expanded by the settings loader, so neither is reported or wiped.
fn missing_binary(
    existing: Option<&str>,
    default_user_bin: &Path,
    resolved: Option<&Path>,
) -> Option<String> {
    let existing =
        existing.filter(|path| Path::new(path).is_absolute() && !Path::new(path).is_file())?;
    (resolved.is_none() || !is_stale_zenith_path(existing, default_user_bin))
        .then(|| existing.to_string())
}

/// The `languages.PHP.language_servers` list with PHPantom switched off. No list yet: Zenith's
/// default order without PHPantom.
fn without_phpantom(current: Option<&[ConfiguredLanguageServer]>) -> Vec<ConfiguredLanguageServer> {
    let mut servers: Vec<ConfiguredLanguageServer> = match current {
        Some(current) => current
            .iter()
            .filter(|server| &*server.name != PHPANTOM)
            .cloned()
            .collect(),
        None => ["!intelephense", "!phpactor", "!phptools", "..."]
            .map(ConfiguredLanguageServer::from)
            .into(),
    };
    servers.insert(0, ConfiguredLanguageServer::new_disabled(PHPANTOM));
    servers
}

fn phpantom_disabled(current: Option<&[ConfiguredLanguageServer]>) -> bool {
    current.is_some_and(|servers| {
        servers
            .iter()
            .any(|server| &*server.name == PHPANTOM && server.disabled)
    })
}

/// Drops `path` from the binary settings when it is still what is set there, so the PHP
/// extension installs its own PHPantom.
fn forget_binary_path(binary: &mut settings::BinarySettings, path: &str) {
    if binary.path.as_deref() == Some(path) {
        binary.path = None;
    }
}

/// A missing binary at the path Zenith itself wrote (see [`is_stale_zenith_path`]) is not the
/// user's choice: the path is dropped and PHPantom restarted, so the PHP extension fetches its own
/// and no spawn keeps failing while a notice waits for an answer. A path the user set is never
/// touched: they get the notice.
fn handle_missing(
    workspace: &WeakEntity<Workspace>,
    project: &Entity<Project>,
    path: String,
    default_user_bin: &Path,
    cx: &mut App,
) {
    if is_stale_zenith_path(&path, default_user_bin) {
        let fs = project.read(cx).fs().clone();
        install_phpantom(fs, project.clone(), Some(path), cx);
    } else {
        notify_missing(workspace, project, path, cx);
    }
}

struct MissingNotice;

/// Set once the notice was shown in this session; closing it does not bring it back.
struct MissingNoticeShown;

impl gpui::Global for MissingNoticeShown {}

/// Tells the user PHPantom cannot start, with the two ways out. Once per session.
fn notify_missing(
    workspace: &WeakEntity<Workspace>,
    project: &Entity<Project>,
    path: String,
    cx: &mut App,
) {
    if cx.has_global::<MissingNoticeShown>() {
        return;
    }
    // A workspace that is gone shows nothing, so it must not use up the session's one notice.
    if workspace
        .update(cx, |workspace, cx| {
            show_missing_notice(workspace, project.clone(), path, cx)
        })
        .is_ok()
    {
        cx.set_global(MissingNoticeShown);
    }
}

fn show_missing_notice(
    workspace: &mut Workspace,
    project: Entity<Project>,
    path: String,
    cx: &mut Context<Workspace>,
) {
    let fs = project.read(cx).fs().clone();
    let message = "PHPantom is not installed, so PHP code intelligence is off.";
    workspace.show_notification(NotificationId::unique::<MissingNotice>(), cx, |cx| {
        cx.new(|cx| {
            MessageNotification::new_from_builder(cx, move |_, _| {
                // One status the screen reader announces, with the two ways out as buttons.
                div()
                    .id("zenith-phpantom-notice")
                    .role(Role::Status)
                    .aria_label(message)
                    .child(Label::new(message))
                    .into_any_element()
            })
            .primary_message("Install")
            .primary_on_click({
                let fs = fs.clone();
                move |_, cx| install_phpantom(fs.clone(), project.clone(), Some(path.clone()), cx)
            })
            .secondary_message("Disable")
            .secondary_on_click(move |_, cx| disable_phpantom(fs.clone(), cx))
        })
    });
}

/// The notice's "Install" and the `InstallPhpantom` action: forgets the PHPantom path that no
/// longer exists (`missing`, or whatever absolute path the settings still hold that is not a
/// file), so the PHP extension installs its own, then restarts PHPantom.
pub(crate) fn install_phpantom(
    fs: Arc<dyn Fs>,
    project: Entity<Project>,
    missing: Option<String>,
    cx: &mut App,
) {
    let completion = settings::update_settings_file_with_completion(fs, cx, move |content, _| {
        if let Some(binary) = content
            .project
            .lsp
            .0
            .get_mut(PHPANTOM)
            .and_then(|lsp| lsp.binary.as_mut())
        {
            let path = missing.or_else(|| {
                let set = binary.path.as_deref()?;
                (Path::new(set).is_absolute() && !Path::new(set).is_file()).then(|| set.to_string())
            });
            if let Some(path) = path {
                forget_binary_path(binary, &path);
            }
        }
    });
    // On the app, not the notification: closing it must not cancel the restart.
    cx.spawn(async move |cx| {
        completion.await.ok();
        cx.update(|cx| crate::php_config::restart_phpantom(&project, cx));
    })
    .detach();
}

/// The notice's "Disable" and the `DisablePhpantom` action: PHPantom off for PHP.
pub(crate) fn disable_phpantom(fs: Arc<dyn Fs>, cx: &mut App) {
    settings::update_settings_file(fs, cx, |content, _| {
        let language = content.languages_mut().entry("PHP".into()).or_default();
        language.language_servers = Some(without_phpantom(language.language_servers.as_deref()));
    });
}

/// `XDG_CONFIG_HOME` Zenith gives its own PHPantom, so stock Zed's PHPantom (which reads
/// `~/.config/phpantom_lsp`) never sees Zenith's library list, and the other way round.
fn own_config_home(home: &Path) -> PathBuf {
    home.join(".local/share/zenith/tools/phpantom/config")
}

/// Writes Zenith's own `.phpantom.toml` (a file only Zenith owns) when its content changes;
/// `true` when it wrote. A write whose `ticket` is older than one already attempted is dropped
/// (`Ok(false)`), even if that newer attempt failed: the file never goes back to an older list.
fn write_own_config(home: &Path, include: &[String], ticket: u64) -> Result<bool, String> {
    let config = config_file(home, Some(own_config_home(home)));
    let mut tickets = OWN_CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let newest = tickets.entry(config.clone()).or_insert(0);
    if ticket < *newest {
        return Ok(false);
    }
    *newest = ticket;
    let mut doc = DocumentMut::new();
    let mut indexing = Table::new();
    indexing.insert(
        "include",
        Item::Value(include.iter().collect::<Array>().into()),
    );
    doc.insert("indexing", Item::Table(indexing));
    let text = doc.to_string();
    if std::fs::read_to_string(&config).ok().as_deref() == Some(text.as_str()) {
        return Ok(false);
    }
    if let Some(dir) = config.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }
    write_atomic(&config, &text).map(|()| true)
}

/// Entries Zenith added to the config file: `{"include": [...]}`. Older versions also
/// recorded `"stubs"`; those are removed from the config once, then forgotten.
fn managed_entries_file(home: &Path) -> PathBuf {
    home.join(".local/share/zenith/tools/phpantom/managed-entries.json")
}

/// `<XDG_CONFIG_HOME or ~/.config>/phpantom_lsp/.phpantom.toml`. PHPantom uses XDG on macOS
/// too, not `Library/Application Support`.
fn config_file(home: &Path, xdg: Option<PathBuf>) -> PathBuf {
    xdg.filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("phpantom_lsp/.phpantom.toml")
}

#[derive(Default, PartialEq)]
struct Managed {
    include: Vec<String>,
    /// Legacy `[stubs] paths` entries to migrate away; never populated by a new sync.
    legacy_stubs: Vec<String>,
}

fn load_managed(path: &Path) -> Managed {
    let value = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or_default();
    let list = |key: &str| -> Vec<String> {
        value
            .get(key)
            .and_then(|list| list.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    Managed {
        include: list("include"),
        legacy_stubs: list("stubs"),
    }
}

/// Writes `text` to a temp file next to `path`, then renames it over `path`: PHPantom polls
/// the file, and a torn read at startup would mean defaults for the whole session.
/// A symlinked file (dotfiles) is written at its target, so the link survives.
fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let resolved = std::fs::canonicalize(path).ok();
    let path = resolved.as_deref().unwrap_or(path);
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("creating {}: {error}", parent.display()))?;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    // Unique per call: every window of this process writes here.
    static TEMP: AtomicU64 = AtomicU64::new(0);
    name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = parent.join(name);
    std::fs::write(&temp, text)
        .and_then(|()| std::fs::rename(&temp, path))
        .map_err(|error| {
            std::fs::remove_file(&temp).ok();
            format!("writing {}: {error}", path.display())
        })
}

/// Adds `add` to the `key` array of `[table]`, removes the previously managed entries that
/// `keep` rejects, and returns the entries Zenith now manages. Entries already present
/// (the user's own) are not claimed, so they are never removed later.
fn sync_list(
    doc: &mut DocumentMut,
    table: &str,
    key: &str,
    add: &[String],
    previous: &[String],
    keep: impl Fn(&String) -> bool,
) -> Result<Vec<String>, String> {
    let removable: Vec<&String> = previous.iter().filter(|entry| !keep(entry)).collect();
    let mut managed: Vec<String> = previous
        .iter()
        .filter(|entry| keep(entry))
        .cloned()
        .collect();
    if add.is_empty() && removable.is_empty() {
        return Ok(managed);
    }
    if doc.get(table).is_none() {
        if add.is_empty() {
            return Ok(managed);
        }
        doc.insert(table, Item::Table(Table::new()));
    }
    let section = doc
        .get_mut(table)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| format!("`{table}` is not a table"))?;
    if section.get(key).is_none() {
        if add.is_empty() {
            return Ok(managed);
        }
        section.insert(key, Item::Value(Array::new().into()));
    }
    let array = section
        .get_mut(key)
        .and_then(Item::as_array_mut)
        .ok_or_else(|| format!("`{table}.{key}` is not an array"))?;
    array.retain(|value| {
        value
            .as_str()
            .is_none_or(|entry| !removable.iter().any(|removed| removed.as_str() == entry))
    });
    for path in add {
        if !array.iter().any(|value| value.as_str() == Some(path)) {
            array.push(path.as_str());
            if !managed.contains(path) {
                managed.push(path.clone());
            }
        }
    }
    Ok(managed)
}

/// Brings the global `.phpantom.toml` in line with the wanted `include` list. A file that does not parse is
/// left untouched. Writes only when the content changes.
fn sync_config(home: &Path, xdg: Option<PathBuf>, include: &[String]) -> Result<(), String> {
    let _guard = SYNC_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let config = config_file(home, xdg);
    let sidecar = managed_entries_file(home);
    let previous = load_managed(&sidecar);
    let text = match std::fs::read_to_string(&config) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("reading {}: {error}", config.display())),
    };
    let mut doc: DocumentMut = text.parse().map_err(|error| {
        format!(
            "{} is not valid TOML, left untouched: {error}",
            config.display()
        )
    })?;
    // One-time migration: drop only the stub entries an older Zenith added.
    if !previous.legacy_stubs.is_empty() {
        sync_list(
            &mut doc,
            "stubs",
            "paths",
            &[],
            &previous.legacy_stubs,
            |_| false,
        )
        .ok();
    }
    let managed = Managed {
        include: sync_list(
            &mut doc,
            "indexing",
            "include",
            include,
            &previous.include,
            |entry| include.contains(entry),
        )?,
        legacy_stubs: Vec::new(),
    };
    // Claim old and new entries before touching the config, and drop the old ones only
    // after it is written: a failed write then never leaves an entry nobody manages.
    let write_sidecar = |include: &[String], stubs: &[String]| {
        let json = if stubs.is_empty() {
            serde_json::json!({ "include": include })
        } else {
            serde_json::json!({ "include": include, "stubs": stubs })
        };
        write_atomic(&sidecar, &json.to_string())
    };
    let mut claimed = previous.include.clone();
    claimed.extend(
        managed
            .include
            .iter()
            .filter(|entry| !previous.include.contains(entry))
            .cloned(),
    );
    if claimed != previous.include {
        write_sidecar(&claimed, &previous.legacy_stubs)?;
    }
    let new_text = doc.to_string();
    if new_text != text {
        write_atomic(&config, &new_text)?;
    }
    if managed.include != claimed || !previous.legacy_stubs.is_empty() {
        write_sidecar(&managed.include, &[])?;
    }
    Ok(())
}

/// The include list this project's PHPantom was last given, so each project decides on its own
/// whether a change needs a restart (the file is shared, so "the file changed" is only true for
/// the first project to look).
#[derive(Default, Clone)]
pub(crate) struct AppliedInclude(Arc<Mutex<Option<Vec<String>>>>);

impl AppliedInclude {
    /// Records `include`; `true` when it differs from the previous one. The first call only
    /// records.
    #[cfg(test)]
    fn changed(&self, include: &[String]) -> bool {
        self.record(include).is_some_and(|old| old != include)
    }

    /// Records `include` and returns what was recorded before.
    fn record(&self, include: &[String]) -> Option<Vec<String>> {
        let mut applied = self.0.lock().unwrap_or_else(|e| e.into_inner());
        applied.replace(include.to_vec())
    }

    /// Whether PHPantom must restart once the list is written. `previous` is what
    /// [`record`](Self::record) returned. `write` is what `write_own_config` said: `Ok(true)`
    /// when the file changed (so a PHPantom that started before the write, e.g. after the list
    /// was edited while Zenith was closed, has a stale list), `Err` when it failed. A failed
    /// write puts `previous` back, so the retry still sees the change and restarts.
    fn restart_after_write(
        &self,
        include: &[String],
        previous: Option<Vec<String>>,
        write: Result<bool, ()>,
    ) -> bool {
        match write {
            Ok(file_changed) => previous.is_some_and(|old| old != include) || file_changed,
            Err(()) => {
                let mut applied = self.0.lock().unwrap_or_else(|e| e.into_inner());
                if applied.as_deref() == Some(include) {
                    *applied = previous;
                }
                false
            }
        }
    }
}

/// Runs [`sync_config`] on the background executor, then points `lsp.phpantom.binary.path` at
/// the Zenith-built binary when it exists and the user set no path. Called at startup, when
/// worktrees change and when settings change; cheap and idempotent.
pub(crate) fn sync(
    project: &Entity<Project>,
    workspace: &WeakEntity<Workspace>,
    applied: &mut AppliedInclude,
    cx: &mut App,
) {
    // User settings not loaded yet: the library list would read as empty and prune entries.
    let Some(user) = SettingsStore::global(cx).raw_user_settings() else {
        return;
    };
    let mut include: Vec<String> = Vec::new();
    for path in user
        .content
        .zenith
        .as_ref()
        .and_then(|zenith| zenith.external_libraries.as_ref())
        .and_then(|libraries| libraries.paths.as_ref())
        .into_iter()
        .flatten()
    {
        if Path::new(path).is_absolute() && !include.contains(path) {
            include.push(path.clone());
        }
    }
    let user_binary = user
        .content
        .project
        .lsp
        .0
        .get("phpantom")
        .and_then(|lsp| lsp.binary.as_ref());
    let existing_path = user_binary.and_then(|binary| binary.path.as_ref()).cloned();
    let binary_unset = existing_path.is_none();
    let phpantom_off = phpantom_disabled(
        user.content
            .project
            .all_languages
            .languages
            .0
            .get("PHP")
            .and_then(|php| php.language_servers.as_deref()),
    );
    let env_unset = user_binary
        .and_then(|binary| binary.env.as_ref())
        .is_none_or(|env| !env.contains_key("XDG_CONFIG_HOME"));
    let previous = applied.record(&include);
    let ticket = next_ticket();
    let applied = applied.clone();
    let applied_include = include.clone();
    let fs = project.read(cx).fs().clone();
    let home = crate::home_dir();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let project = project.clone();
    let workspace = workspace.clone();
    cx.spawn(async move |cx| {
        let default_user_bin = binary_path(&home);
        let (write, set_binary, missing, stale_default) = cx
            .background_spawn({
                let default_user_bin = default_user_bin.clone();
                async move {
                    // Reads the disk, so off the foreground executor.
                    let resolved_binary = resolve_binary_path(&home, exe_dir.as_deref());
                    let stale_default = existing_path
                        .as_deref()
                        .is_some_and(|existing| is_stale_zenith_path(existing, &default_user_bin));
                    // Take back what older Zenith versions added to the global (shared) file.
                    if let Err(error) = sync_config(&home, xdg, &[]) {
                        log::warn!("phpantom config: {error}");
                    }
                    let missing = if phpantom_off {
                        None
                    } else {
                        missing_binary(
                            existing_path.as_deref(),
                            &default_user_bin,
                            resolved_binary.as_deref(),
                        )
                    };
                    let write = write_own_config(&home, &applied_include, ticket)
                        .map_err(|error| log::warn!("phpantom config: {error}"));
                    let own = own_config_home(&home).display().to_string();
                    let set_binary = resolved_binary
                        .filter(|_| binary_unset || stale_default || env_unset)
                        .map(|binary| (binary.display().to_string(), own));
                    (write, set_binary, missing, stale_default)
                }
            })
            .await;
        // The library list changed since this project last saw it (the PHP modal or a settings
        // edit): PHPantom re-reads it on start. Every window restarts its own PHPantom.
        if applied.restart_after_write(&include, previous, write) {
            cx.update(|cx| crate::php_config::restart_phpantom(&project, cx));
        }
        if let Some(path) = missing {
            cx.update(|cx| handle_missing(&workspace, &project, path, &default_user_bin, cx));
        }
        if let Some((path, own)) = set_binary {
            let completion = cx.update(|cx| {
                let default_user_bin = default_user_bin.clone();
                settings::update_settings_file_with_completion(fs, cx, move |content, _| {
                    let lsp = content.project.lsp.0.entry("phpantom".into()).or_default();
                    let binary = lsp.binary.get_or_insert_default();
                    apply_binary_settings(binary, path, own, &default_user_bin);
                })
            });
            // The server that failed to start on the stale path starts again on the new one.
            if stale_default {
                completion.await.ok();
                cx.update(|cx| crate::php_config::restart_phpantom(&project, cx));
            }
        }
    })
    .detach();
}

#[cfg(all(test, unix))]
mod tests {
    use super::{
        AppliedInclude, config_file, is_stale_zenith_path, next_ticket, own_config_home,
        sync_config, write_own_config,
    };
    use project::Project;
    use settings::SettingsStore;
    use workspace::notifications::NotificationId;

    #[test]
    fn test_only_paths_zenith_wrote_can_go_stale() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let touch = |path: &std::path::Path| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        };
        let default_bin = root.join("home/.local/share/zenith/tools/phpantom/current/phpantom_lsp");
        let bundle = root.join("Zenith.app/Contents/MacOS/phpantom_lsp");
        let user_path = root.join("opt/bin/phpantom_lsp");
        let stale = |existing: &std::path::Path| {
            is_stale_zenith_path(existing.to_str().unwrap(), &default_bin)
        };

        // The user's own path, missing or not, is never replaced.
        assert!(!stale(&user_path), "custom missing");
        touch(&user_path);
        assert!(!stale(&user_path), "custom present");

        assert!(stale(&default_bin), "old default missing");
        touch(&default_bin);
        assert!(!stale(&default_bin), "old default present");

        assert!(stale(&bundle), "bundle path missing");
        touch(&bundle);
        // The user chose the bundled path while their own install exists: kept.
        assert!(
            !stale(&bundle),
            "bundle path present while a user install exists"
        );
    }

    fn settings_with(path: Option<&str>) -> settings::BinarySettings {
        settings::BinarySettings {
            path: path.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn test_apply_binary_settings_sets_unset_replaces_stale_keeps_custom() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let default_bin = root.join("current/phpantom_lsp");
        let stale_bundle = root.join("Old.app/Contents/MacOS/phpantom_lsp");
        let custom = root.join("custom/phpantom_lsp");
        std::fs::create_dir_all(custom.parent().unwrap()).unwrap();
        std::fs::write(&custom, "").unwrap();
        let new = "/Applications/Zenith.app/Contents/MacOS/phpantom_lsp";
        let run = |path: Option<&str>| {
            let mut binary = settings_with(path);
            super::apply_binary_settings(&mut binary, new.into(), "/own".into(), &default_bin);
            binary
        };

        let binary = run(None);
        assert_eq!(binary.path.as_deref(), Some(new), "unset");
        assert_eq!(
            binary
                .env
                .unwrap()
                .get("XDG_CONFIG_HOME")
                .map(String::as_str),
            Some("/own")
        );
        assert_eq!(
            run(stale_bundle.to_str()).path.as_deref(),
            Some(new),
            "stale bundle path"
        );
        assert_eq!(
            run(default_bin.to_str()).path.as_deref(),
            Some(new),
            "missing old default"
        );
        assert_eq!(
            run(custom.to_str()).path.as_deref(),
            custom.to_str(),
            "custom path kept"
        );
        // A bundled path that exists is kept even though another path is offered.
        let present_bundle = root.join("Chosen.app/Contents/MacOS/phpantom_lsp");
        std::fs::create_dir_all(present_bundle.parent().unwrap()).unwrap();
        std::fs::write(&present_bundle, "").unwrap();
        assert_eq!(
            run(present_bundle.to_str()).path.as_deref(),
            present_bundle.to_str(),
            "present bundle path kept"
        );
        // So is a custom path that does not exist: only Zenith's own paths are repaired.
        let missing_custom = root.join("gone/phpantom_lsp");
        assert_eq!(
            run(missing_custom.to_str()).path.as_deref(),
            missing_custom.to_str(),
            "missing custom path kept"
        );
        let mut with_env = settings_with(custom.to_str());
        with_env.env = Some([("XDG_CONFIG_HOME".to_string(), "/mine".to_string())].into());
        super::apply_binary_settings(&mut with_env, new.into(), "/own".into(), &default_bin);
        assert_eq!(
            with_env
                .env
                .unwrap()
                .get("XDG_CONFIG_HOME")
                .map(String::as_str),
            Some("/mine"),
            "the user's env kept"
        );
    }

    #[test]
    fn test_each_project_restarts_for_a_changed_list() {
        let a_list = vec!["/libs/a".to_string()];
        let b_list = vec!["/libs/a".to_string(), "/libs/b".to_string()];
        let (one, two) = (AppliedInclude::default(), AppliedInclude::default());
        assert!(!one.changed(&a_list) && !two.changed(&a_list), "first run");
        assert!(!one.changed(&a_list), "unchanged");
        // The shared file is rewritten once, but both projects see the new list.
        assert!(one.changed(&b_list));
        assert!(two.changed(&b_list));
        assert!(
            !one.changed(&b_list) && !two.changed(&b_list),
            "no restart loop"
        );
        assert!(one.changed(&[]), "an emptied list is a change");
    }

    #[test]
    fn test_restart_when_the_file_changed_under_a_running_phpantom() {
        let list = vec!["/libs/a".to_string()];
        let applied = AppliedInclude::default();
        let previous = applied.record(&list);
        assert!(previous.is_none(), "first call only records");
        // Edited while Zenith was closed: the write changed the file, PHPantom may be stale.
        assert!(applied.restart_after_write(&list, previous, Ok(true)));
        let previous = applied.record(&list);
        assert!(!applied.restart_after_write(&list, previous, Ok(false)));
        let previous = applied.record(&["/libs/b".to_string()]);
        assert!(applied.restart_after_write(&["/libs/b".to_string()], previous, Ok(false)));
    }

    #[test]
    fn test_a_failed_write_is_not_recorded_so_a_retry_restarts() {
        let (old, new) = (vec!["/libs/a".to_string()], vec!["/libs/b".to_string()]);
        let applied = AppliedInclude::default();
        applied.record(&old);
        let previous = applied.record(&new);
        assert!(!applied.restart_after_write(&new, previous, Err(())));
        // The file did not change meanwhile (another window wrote it): only the recorded
        // list tells this project its PHPantom is behind.
        let previous = applied.record(&new);
        assert!(applied.restart_after_write(&new, previous, Ok(false)));
        // A newer list recorded meanwhile is not rolled back.
        let newest = vec!["/libs/c".to_string()];
        let previous = applied.record(&new);
        applied.record(&newest);
        applied.restart_after_write(&new, previous, Err(()));
        assert!(!applied.changed(&newest));
    }

    #[test]
    fn test_concurrent_own_config_writes_all_succeed_and_the_newest_list_wins() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let handles: Vec<_> = (0..16)
            .map(|_| {
                let ticket = next_ticket();
                let home = home.to_path_buf();
                (
                    ticket,
                    std::thread::spawn(move || {
                        (0..20).all(|_| {
                            write_own_config(&home, &[format!("/libs/{ticket}")], ticket).is_ok()
                        })
                    }),
                )
            })
            .collect();
        let newest = handles.iter().map(|(ticket, _)| *ticket).max().unwrap();
        for (_, handle) in handles {
            assert!(handle.join().unwrap(), "a concurrent write failed");
        }
        let text = std::fs::read_to_string(config_file(home, Some(own_config_home(home)))).unwrap();
        assert!(text.contains(&format!("/libs/{newest}")), "{text}");
    }

    #[test]
    fn test_an_older_own_config_write_never_replaces_a_newer_one() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let (older, newer) = (next_ticket(), next_ticket());
        assert!(write_own_config(home, &["/libs/new".into()], newer).unwrap());
        assert!(!write_own_config(home, &["/libs/old".into()], older).unwrap());
        let text = std::fs::read_to_string(config_file(home, Some(own_config_home(home)))).unwrap();
        assert!(
            text.contains("/libs/new") && !text.contains("/libs/old"),
            "{text}"
        );
    }

    #[test]
    fn test_a_failed_newer_write_does_not_let_an_older_list_land() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let (older, newer) = (next_ticket(), next_ticket());
        let config = config_file(home, Some(own_config_home(home)));
        // A file where the config directory should be makes the newer write fail.
        std::fs::create_dir_all(config.parent().unwrap().parent().unwrap()).unwrap();
        std::fs::write(config.parent().unwrap(), "").unwrap();
        assert!(write_own_config(home, &["/libs/new".into()], newer).is_err());
        std::fs::remove_file(config.parent().unwrap()).unwrap();
        assert!(!write_own_config(home, &["/libs/old".into()], older).unwrap());
        assert!(!config.exists(), "the older list must not land");
        assert!(write_own_config(home, &["/libs/newest".into()], next_ticket()).unwrap());
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("/libs/newest")
        );
    }

    #[test]
    fn test_own_config_is_separate_from_the_global_one() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        assert!(write_own_config(home, &["/libs/wp".into()], next_ticket()).unwrap());
        assert!(
            !write_own_config(home, &["/libs/wp".into()], next_ticket()).unwrap(),
            "an unchanged list is not written, so PHPantom is not restarted"
        );
        let own = config_file(home, Some(own_config_home(home)));
        assert!(own.starts_with(home.join(".local/share/zenith")));
        let text = std::fs::read_to_string(&own).unwrap();
        assert!(text.contains("include = [\"/libs/wp\"]"), "{text}");
        assert!(
            !config_file(home, None).exists(),
            "the global file is not created"
        );
    }

    #[test]
    fn test_sync_keeps_user_entries_prunes_its_own_and_follows_symlinks() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let real = home.join("dotfiles/phpantom.toml");
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        std::fs::write(&real, "[indexing]\ninclude = [\"/mine\"]\n").unwrap();
        let config = config_file(home, None);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &config).unwrap();

        sync_config(home, None, &["/lib".into(), "/mine".into()]).unwrap();
        let text = std::fs::read_to_string(&real).unwrap();
        assert!(
            text.contains("\"/mine\"") && text.contains("\"/lib\""),
            "{text}"
        );
        assert!(std::fs::symlink_metadata(&config).unwrap().is_symlink());

        // Neither wanted any more: only the entry Zenith added goes.
        sync_config(home, None, &[]).unwrap();
        let text = std::fs::read_to_string(&real).unwrap();
        assert!(
            text.contains("\"/mine\"") && !text.contains("\"/lib\""),
            "{text}"
        );

        std::fs::write(&real, "not = [toml").unwrap();
        assert!(sync_config(home, None, &["/lib".into()]).is_err());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "not = [toml");
    }

    #[test]
    fn test_resolve_binary_path_prefers_user_then_bundled() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let exe_dir = dir.path().join("MacOS");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&exe_dir).unwrap();

        assert_eq!(super::resolve_binary_path(&home, Some(&exe_dir)), None);

        let bundled = exe_dir.join("phpantom_lsp");
        std::fs::write(&bundled, "").unwrap();
        assert_eq!(
            super::resolve_binary_path(&home, Some(&exe_dir)),
            Some(bundled)
        );

        let user_bin = super::binary_path(&home);
        std::fs::create_dir_all(user_bin.parent().unwrap()).unwrap();
        std::fs::write(&user_bin, "").unwrap();
        assert_eq!(
            super::resolve_binary_path(&home, Some(&exe_dir)),
            Some(user_bin)
        );
    }

    #[test]
    fn test_missing_binary_is_a_set_path_that_is_not_a_file_and_not_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let default_bin = dir.path().join("current/phpantom_lsp");
        let custom = dir.path().join("custom/phpantom_lsp");
        let present = dir.path().join("present");
        std::fs::write(&present, "").unwrap();
        let (default_str, custom_str) = (default_bin.to_str(), custom.to_str());
        let found = Some(present.as_path());
        // The owner's case: Zenith's own path, nothing installed.
        assert_eq!(
            super::missing_binary(default_str, &default_bin, None),
            default_str.map(str::to_string)
        );
        // A binary resolves: `sync` rewrites the stale Zenith path, nothing to report.
        assert_eq!(
            super::missing_binary(default_str, &default_bin, found),
            None
        );
        // A path the user chose is never rewritten: its spawn fails whatever resolved.
        assert_eq!(
            super::missing_binary(custom_str, &default_bin, found),
            custom_str.map(str::to_string)
        );
        // A path that works, or none at all (the extension fetches its own), is not missing.
        assert_eq!(
            super::missing_binary(present.to_str(), &default_bin, None),
            None
        );
        assert_eq!(super::missing_binary(None, &default_bin, None), None);
        // A bare command or a `~/` path cannot be judged here: never reported, never wiped.
        for relative in ["phpantom_lsp", "~/bin/phpantom_lsp", "bin/phpantom_lsp"] {
            assert_eq!(
                super::missing_binary(Some(relative), &default_bin, None),
                None,
                "{relative}"
            );
        }
    }

    fn names(servers: &[settings::ConfiguredLanguageServer]) -> Vec<String> {
        servers
            .iter()
            .map(|server| format!("{}{}", if server.disabled { "!" } else { "" }, server.name))
            .collect()
    }

    #[test]
    fn test_disabling_phpantom_keeps_the_rest_of_the_list() {
        let default = super::without_phpantom(None);
        assert_eq!(
            names(&default),
            [
                "!phpantom",
                "!intelephense",
                "!phpactor",
                "!phptools",
                "..."
            ]
        );
        let mine: Vec<settings::ConfiguredLanguageServer> =
            ["phpantom", "intelephense", "..."].map(Into::into).into();
        let off = super::without_phpantom(Some(&mine));
        assert_eq!(names(&off), ["!phpantom", "intelephense", "..."]);
        assert!(super::phpantom_disabled(Some(&off)));
        assert!(!super::phpantom_disabled(Some(&mine)));
        assert!(!super::phpantom_disabled(None));
        // Disabling twice does not stack entries.
        assert_eq!(names(&super::without_phpantom(Some(&off))), names(&off));
    }

    #[gpui::test]
    fn test_install_drops_only_the_stale_path_and_disable_writes_the_list(
        cx: &mut gpui::TestAppContext,
    ) {
        let old = r#"{"lsp":{"phpantom":{"binary":{"path":"/gone/phpantom_lsp","env":{"XDG_CONFIG_HOME":"/own"}}}}}"#;
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            let installed = store
                .new_text_for_update(old.into(), |content| {
                    let binary = content
                        .project
                        .lsp
                        .0
                        .get_mut("phpantom")
                        .and_then(|lsp| lsp.binary.as_mut())
                        .unwrap();
                    super::forget_binary_path(binary, "/other/phpantom_lsp");
                    super::forget_binary_path(binary, "/gone/phpantom_lsp");
                })
                .unwrap();
            assert!(!installed.contains("/gone/phpantom_lsp"), "{installed}");
            assert!(installed.contains("XDG_CONFIG_HOME"), "{installed}");
            let disabled = store
                .new_text_for_update("{}".into(), |content| {
                    let php = content.languages_mut().entry("PHP".into()).or_default();
                    php.language_servers =
                        Some(super::without_phpantom(php.language_servers.as_deref()));
                })
                .unwrap();
            assert!(disabled.contains("\"!phpantom\""), "{disabled}");
        });
    }

    #[gpui::test]
    async fn test_the_missing_notice_shows_once_per_session(cx: &mut gpui::TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        let weak = workspace.downgrade();
        let id = NotificationId::unique::<super::MissingNotice>();
        let shown = |cx: &mut gpui::VisualTestContext| {
            workspace.read_with(cx, |workspace, _| workspace.has_notification(&id))
        };
        assert!(!shown(cx));
        cx.update(|_, cx| super::notify_missing(&weak, &project, "/gone/phpantom_lsp".into(), cx));
        assert!(shown(cx), "the notice names the missing PHPantom");
        workspace.update(cx, |workspace, cx| workspace.dismiss_notification(&id, cx));
        cx.update(|_, cx| super::notify_missing(&weak, &project, "/gone/phpantom_lsp".into(), cx));
        assert!(!shown(cx), "closing it keeps it closed for the session");
    }

    #[gpui::test]
    async fn test_a_notice_for_a_gone_workspace_does_not_use_up_the_session(
        cx: &mut gpui::TestAppContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        let id = NotificationId::unique::<super::MissingNotice>();
        let gone = gpui::WeakEntity::<workspace::Workspace>::new_invalid();
        cx.update(|_, cx| super::notify_missing(&gone, &project, "/gone/phpantom_lsp".into(), cx));
        cx.update(|_, cx| {
            super::notify_missing(
                &workspace.downgrade(),
                &project,
                "/gone/phpantom_lsp".into(),
                cx,
            )
        });
        assert!(workspace.read_with(cx, |workspace, _| workspace.has_notification(&id)));
    }

    #[gpui::test]
    async fn test_a_missing_path_zenith_wrote_is_dropped_and_a_users_gets_the_notice(
        cx: &mut gpui::TestAppContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            app_state
        });
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        let weak = workspace.downgrade();
        let id = NotificationId::unique::<super::MissingNotice>();
        let default_bin = std::path::Path::new("/h/.local/share/zenith/tools/phpantom/current/p");
        let set = |path: &'static str| {
            let text = format!(r#"{{"lsp":{{"phpantom":{{"binary":{{"path":"{path}"}}}}}}}}"#);
            let fs = app_state.fs.clone();
            async move {
                let fake = fs.as_fake();
                if let Some(dir) = paths::settings_file().parent() {
                    fake.insert_tree(dir, serde_json::json!({})).await;
                }
                fake.insert_file(paths::settings_file(), text.into_bytes())
                    .await
            }
        };
        let saved = |fs: std::sync::Arc<dyn project::Fs>| async move {
            fs.load(paths::settings_file()).await.unwrap_or_default()
        };

        let zenith_path = "/h/.local/share/zenith/tools/phpantom/current/p";
        set(zenith_path).await;
        cx.update(|_, cx| {
            super::handle_missing(&weak, &project, zenith_path.into(), default_bin, cx)
        });
        cx.run_until_parked();
        let text = saved(app_state.fs.clone()).await;
        assert!(
            !text.contains(zenith_path),
            "path Zenith wrote is dropped: {text}"
        );
        assert!(
            !workspace.read_with(cx, |workspace, _| workspace.has_notification(&id)),
            "nothing to ask about"
        );

        let user_path = "/opt/gone/phpantom_lsp";
        set(user_path).await;
        cx.update(|_, cx| {
            super::handle_missing(&weak, &project, user_path.into(), default_bin, cx)
        });
        cx.run_until_parked();
        let text = saved(app_state.fs.clone()).await;
        assert!(text.contains(user_path), "the user's path stays: {text}");
        assert!(workspace.read_with(cx, |workspace, _| workspace.has_notification(&id)));
    }
}
