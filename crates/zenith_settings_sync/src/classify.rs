//! Which pulled values run commands or redirect traffic (plan UI-56 §4.4, T8, R0 R2).
use crate::{
    jsonc::{self, Member, Value, to_json},
    secret_name::name_segments,
    state::sha256_hex,
    strip::{
        StripError, check_duplicates, display_path, display_segment, path_matches, safe_path,
        safe_segment,
    },
};

#[cfg(test)]
mod tests;

/// One executable-class value that differs between local and remote.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ExecChange {
    pub path: String,
    /// `path` with its characters as they are (secrets still hidden), for a view that escapes
    /// them itself: `?` in `path` stands for any character, so two keys can look the same.
    shown_path: String,
    pub local: Option<String>,
    pub remote: Option<String>,
    /// The whole local value, uncut, for the `Show full value` view. Never in `Debug`.
    local_full: Option<String>,
    /// The whole remote value, uncut, for the `Show full value` row. Never in `Debug`.
    remote_full: Option<String>,
    /// SHA-256 over each raw path segment and array index (separate parts), the full values and (keymap) the context and key. `path`,
    /// `local` and `remote` are cut and sanitised for display, so two different changes can show
    /// the same; an approval must match this too. Never shown, never in `Debug`.
    fingerprint: String,
}

impl ExecChange {
    /// The remote value as it is, where `remote` is cut for display. `None` when the remote has
    /// no such value.
    pub fn remote_full(&self) -> Option<&str> {
        self.remote_full.as_deref()
    }

    /// The local value as it is, where `local` is cut for display. `None` when this Mac has no
    /// such value.
    pub fn local_full(&self) -> Option<&str> {
        self.local_full.as_deref()
    }

    /// The fingerprint: what two changes are the same by (see the field). Never shown.
    pub(crate) fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// The path with its characters as they are, secrets hidden; escape it before showing it.
    pub fn shown_path(&self) -> &str {
        &self.shown_path
    }
}

#[cfg(test)]
impl ExecChange {
    /// This change with `full` as its uncut remote value: a value larger than a settings file can
    /// hold (`MAX_FILE_BYTES`), for views that must cope with far more rows than a file gives.
    pub(crate) fn with_remote_full(mut self, full: String) -> Self {
        self.remote_full = Some(full);
        self
    }

    /// This change with `full` as its uncut local value (see `with_remote_full`).
    pub(crate) fn with_local_full(mut self, full: String) -> Self {
        self.local_full = Some(full);
        self
    }
}

impl std::fmt::Debug for ExecChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecChange")
            .field("path", &self.path)
            .field("local", &self.local)
            .field("remote", &self.remote)
            .finish_non_exhaustive()
    }
}

/// Length-prefixed parts, so no choice of part text can make two different changes collide.
fn fingerprint(parts: &[&str]) -> String {
    sha256_hex(
        &parts
            .iter()
            .map(|part| format!("{}:{part}", part.len()))
            .collect::<String>(),
    )
}

/// `-` for an absent value, `+` and the full JSON otherwise (null differs from absent).
fn full(value: Option<&serde_json::Value>) -> String {
    value.map_or_else(|| "-".to_string(), |value| format!("+{value}"))
}

/// Settings that run a command, redirect traffic or widen what an agent may do (plan §4.4).
const EXEC_PATHS: [&str; 24] = [
    "terminal.shell",
    "context_servers.*.command",
    "context_servers.*.url",
    "agent_servers.*",
    "formatter",
    "languages.*.formatter",
    "language_models.*.api_url",
    "edit_predictions.*.api_url",
    "proxy",
    "server_url",
    "edit_predictions.*.proxy",
    "edit_predictions.*.proxy_no_verify",
    "agent.tool_permissions",
    "agent.sandbox_permissions",
    "auto_install_extensions",
    "agent.always_allow_tool_actions",
    "agent.profiles.*.always_allow_tool_actions",
    "agent.profiles.*.tool_permissions",
    "session.trust_all_worktrees",
    "prettier.plugins",
    "languages.*.prettier.plugins",
    "zenith.scratches.runners",
    "zenith.scratches.directory",
    "copilot.enterprise_uri",
];
/// A key with one of these words in its name is executable-class at any depth, so a setting
/// added upstream after this list was written still asks first (R0 R2d).
const EXEC_NAMES: [&str; 30] = [
    "command",
    "cmd",
    "program",
    "shell",
    "binary",
    "executable",
    "path",
    "args",
    "arguments",
    "url",
    "proxy",
    "env",
    "paths",
    "commands",
    "urls",
    "uri",
    "uris",
    "bin",
    "exe",
    "exec",
    "script",
    "scripts",
    "runner",
    "runners",
    "plugin",
    "plugins",
    "hook",
    "hooks",
    "interpreter",
    "runtime",
];
/// Keymap actions that type into a terminal, start a task or approve an agent tool call.
const DANGEROUS_ACTIONS: [&str; 8] = [
    "terminal::SendText",
    "terminal::SendKeystroke",
    "workspace::SendKeystrokes",
    "task::Spawn",
    "agent::AllowAlways",
    "agent::AllowOnce",
    "agent::AuthorizeToolCall",
    SEQUENCE,
];
/// Zed expands `["action::Sequence", [<action>, ...]]` into its actions, nested to any depth, so
/// a sequence is flagged whatever it holds (fail closed) and its inner actions are searched to
/// name the dangerous one in the prompt.
const SEQUENCE: &str = "action::Sequence";
/// Sequences nested deeper than this are flagged without looking further.
const MAX_SEQUENCE_DEPTH: usize = 8;
/// A shown value longer than this is cut to its first and last half, so a prompt never has to
/// render a huge remote string and padding cannot hide the tail of a command.
const MAX_SHOWN_CHARS: usize = 200;

/// The executable-class values of `remote` that differ from `local`. Both are stripped
/// `settings.json` texts; `local` is the current local text (not the merge base), so a remote
/// value equal to what runs today is no change (R0 R2a). A key present on one side only counts.
pub fn exec_changes(local: &str, remote: &str) -> Result<Vec<ExecChange>, StripError> {
    let (local, remote) = (parse_checked(local)?, parse_checked(remote)?);
    let mut changes = Vec::new();
    walk(
        &mut Vec::new(),
        &mut Vec::new(),
        Some(&local),
        Some(&remote),
        &mut changes,
    );
    Ok(changes)
}

/// Keymap bindings whose action is dangerous and not already in `local` (same context, key and
/// action).
pub fn keymap_exec_changes(local: &str, remote: &str) -> Result<Vec<ExecChange>, StripError> {
    let local = dangerous_bindings(&parse_checked(local)?);
    let remote = dangerous_bindings(&parse_checked(remote)?);
    Ok(remote
        .iter()
        .filter(|binding| !local.contains(binding))
        .map(|binding| {
            let before = local
                .iter()
                .find(|l| l.context == binding.context && l.keystroke == binding.keystroke);
            ExecChange {
                path: format!("keymap.{}", safe_segment(&binding.keystroke)),
                shown_path: format!("keymap.{}", display_segment(&binding.keystroke)),
                local: before.map(shown_binding),
                remote: Some(shown_binding(binding)),
                local_full: before.map(|b| b.action.to_string()),
                remote_full: Some(binding.action.to_string()),
                fingerprint: fingerprint(&[
                    "keymap",
                    &binding.context,
                    &binding.keystroke,
                    &full(before.map(|b| &b.action)),
                    &full(Some(&binding.action)),
                ]),
            }
        })
        .collect())
}

/// The action as shown, led by the dangerous inner action's name when it sits in a sequence.
fn shown_binding(binding: &Binding) -> String {
    let shown = shown(&binding.action);
    if action_name(&binding.action) == Some(binding.named.as_str()) {
        shown
    } else {
        format!("[{}] {shown}", binding.named)
    }
}

fn parse_checked(text: &str) -> Result<Value, StripError> {
    let parsed = jsonc::parse(text)?;
    check_duplicates(&parsed.root, &mut Vec::new())?;
    Ok(parsed.root)
}

fn shown(value: &serde_json::Value) -> String {
    let chars: Vec<char> = value.to_string().chars().collect();
    if chars.len() <= MAX_SHOWN_CHARS {
        return chars.into_iter().collect();
    }
    let half = MAX_SHOWN_CHARS / 2;
    let head: String = chars.iter().take(half).collect();
    let tail: String = chars.iter().skip(chars.len() - half).collect();
    format!(
        "{head} …[{} chars hidden]… {tail}",
        chars.len() - MAX_SHOWN_CHARS
    )
}

fn is_exec(path: &[String]) -> bool {
    EXEC_PATHS.iter().any(|p| path_matches(p, path))
        || path.last().is_some_and(|key| {
            name_segments(key)
                .iter()
                .any(|segment| EXEC_NAMES.contains(&segment.as_str()))
        })
}

fn members(value: Option<&Value>) -> &[Member] {
    match value {
        Some(Value::Object(members)) => members,
        _ => &[],
    }
}

fn find<'a>(members: &'a [Member], key: &str) -> Option<&'a Value> {
    members.iter().find(|m| m.key == key).map(|m| &m.value)
}

fn items(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

/// `fp` is `path` with array indices added, each part tagged as a key (`k…`) or an index
/// (`i…`) so a key can never read as an index: the shown path leaves indices out, the
/// fingerprint must not.
fn walk(
    path: &mut Vec<String>,
    fp: &mut Vec<String>,
    local: Option<&Value>,
    remote: Option<&Value>,
    changes: &mut Vec<ExecChange>,
) {
    let (local_members, remote_members) = (members(local), members(remote));
    let remote_only = remote_members
        .iter()
        .filter(|r| !local_members.iter().any(|l| l.key == r.key));
    for key in local_members.iter().chain(remote_only).map(|m| &m.key) {
        let (local_value, remote_value) = (find(local_members, key), find(remote_members, key));
        path.push(key.clone());
        fp.push(format!("k{key}"));
        if is_exec(path) {
            let (before, after) = (local_value.map(to_json), remote_value.map(to_json));
            if before != after {
                changes.push(ExecChange {
                    path: safe_path(path),
                    shown_path: display_path(path),
                    local: before.as_ref().map(shown),
                    remote: after.as_ref().map(shown),
                    local_full: before.as_ref().map(ToString::to_string),
                    remote_full: after.as_ref().map(ToString::to_string),
                    fingerprint: fingerprint(
                        &std::iter::once("settings")
                            .chain(fp.iter().map(String::as_str))
                            .chain([&*full(before.as_ref()), &*full(after.as_ref())])
                            .collect::<Vec<_>>(),
                    ),
                });
            }
        } else {
            walk(path, fp, local_value, remote_value, changes);
        }
        fp.pop();
        path.pop();
    }
    let (local_items, remote_items) = (items(local), items(remote));
    for ix in 0..local_items.len().max(remote_items.len()) {
        fp.push(format!("i{ix}"));
        walk(path, fp, local_items.get(ix), remote_items.get(ix), changes);
        fp.pop();
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Binding {
    context: String,
    keystroke: String,
    action: serde_json::Value,
    /// The dangerous action to name in the prompt: the innermost one found in a sequence.
    named: String,
}

fn action_name(action: &serde_json::Value) -> Option<&str> {
    action
        .as_str()
        .or_else(|| action.get(0).and_then(serde_json::Value::as_str))
}

/// The name of the dangerous action `action` runs, or `None` when it is harmless. A sequence is
/// always dangerous: it names its first dangerous inner action that is not itself a sequence (an
/// empty inner sequence must not hide a later `terminal::SendText`), or itself when it holds none or
/// is nested past `MAX_SEQUENCE_DEPTH`.
fn dangerous_action(action: &serde_json::Value, depth: usize) -> Option<String> {
    let name = action_name(action)?;
    if name != SEQUENCE {
        return DANGEROUS_ACTIONS.contains(&name).then(|| name.to_string());
    }
    let inner = (depth < MAX_SEQUENCE_DEPTH)
        .then(|| action.get(1).and_then(serde_json::Value::as_array))
        .flatten()
        .and_then(|actions| {
            actions
                .iter()
                .filter_map(|inner| dangerous_action(inner, depth + 1))
                .find(|name| name != SEQUENCE)
        });
    Some(inner.unwrap_or_else(|| SEQUENCE.to_string()))
}

fn dangerous_bindings(root: &Value) -> Vec<Binding> {
    let mut found = Vec::new();
    for section in items(Some(root)) {
        let section = members(Some(section));
        let context = section
            .iter()
            .find(|m| m.key == "context")
            .and_then(|m| match &m.value {
                Value::Str(context) => Some(context.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let bindings = section
            .iter()
            .find(|m| m.key == "bindings")
            .map(|m| &m.value);
        for binding in members(bindings) {
            let action = to_json(&binding.value);
            if let Some(named) = dangerous_action(&action, 0) {
                found.push(Binding {
                    context: context.clone(),
                    keystroke: binding.key.clone(),
                    action,
                    named,
                });
            }
        }
    }
    found
}
