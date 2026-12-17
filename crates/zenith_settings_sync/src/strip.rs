//! Strip secrets and machine-local keys, then re-scan (plan UI-56 T3, §4.4, 56.2).
use crate::{
    files::{FileKind, MAX_FILE_BYTES, PathError, check_path},
    jsonc::{self, Member, Value},
    secret_name::is_secret_name,
    value_scan::{args_have_secret, comment_has_secret, text_has_secret},
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StripError {
    #[error("File is too large to sync")]
    TooLarge,
    /// The position only: the parser's own message could quote the text.
    #[error("File is not valid settings JSON (line {line}, column {column})")]
    Malformed { line: usize, column: usize },
    #[error("File is nested too deeply to sync")]
    TooDeep,
    /// The path is sanitized by `safe_path`: it never carries control characters.
    #[error("Duplicate key at {0}: the file is not synced")]
    DuplicateKey(String),
    #[error("A secret was found at {0}: the file is not synced")]
    RefusedSecret(String),
    #[error(transparent)]
    Path(#[from] PathError),
    #[error("The file could not be processed")]
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldClass {
    Secret,
    MachineLocal,
}

/// A key the strip removed; named in the status so the user sees what stayed local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub path: String,
    pub class: FieldClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stripped {
    pub text: String,
    pub dropped: Vec<Dropped>,
}

/// Secret class by path (`*` = any key). Any key the secret-name rule flags is secret too.
const SECRET_PATHS: [&str; 9] = [
    "context_servers.*.env",
    "context_servers.*.headers",
    "context_servers.*.oauth",
    "agent_servers.*.env",
    "lsp.*.binary.env",
    "dap.*.env",
    "terminal.env",
    "language_models.*.api_key",
    "language_models.*.custom_headers",
];
/// Machine-local class: binary paths, connections and this machine's own sync settings.
const MACHINE_PATHS: [&str; 12] = [
    "zenith.sync",
    "lsp.*.binary",
    "dap.*.binary",
    "node",
    "journal.path",
    "ssh_connections",
    "wsl_connections",
    "dev_container_connections",
    "zenith.php_tools.php_binary",
    "zenith.open_project.window",
    "terminal.working_directory",
    "terminal.detect_venv",
];
/// Longest path an error or status line carries.
const MAX_PATH_CHARS: usize = 120;

/// Text safe to put in an error or a log line: letters, digits and `_ - . * [ ]` only, so a
/// key chosen by a remote writer cannot inject control characters (CWE-117).
pub(crate) fn sanitize(text: &str) -> String {
    text.chars()
        .take(MAX_PATH_CHARS)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '*' | '[' | ']') {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// A key that holds a token prefix is shown as `<key>`: the path in an error or status line
/// must not echo the secret it reports.
pub(crate) fn safe_segment(segment: &str) -> String {
    if text_has_secret(segment) {
        "<key>".to_string()
    } else {
        sanitize(segment)
    }
}

/// Like [`safe_segment`], but every other character stays as it is, for a caller that escapes it
/// itself (the exec confirm shows `\u{00E9}` where [`sanitize`] shows `?`). Not cut: the view
/// wraps it. `\` and `"` are doubled with a backslash, and a segment with a `.` in it (or none at
/// all) is quoted, so `{"a.b":1}` and `{"a":{"b":1}}` differ and a typed backslash is not an escape.
pub(crate) fn display_segment(segment: &str) -> String {
    if text_has_secret(segment) {
        return "<key>".to_string();
    }
    let mut out = String::with_capacity(segment.len() + 2);
    for ch in segment.chars() {
        if matches!(ch, '\\' | '"') {
            out.push('\\');
        }
        out.push(ch);
    }
    if segment.is_empty() || segment.contains('.') {
        out = format!("\"{out}\"");
    }
    out
}

/// [`safe_path`] with [`display_segment`]: raw characters, secrets still hidden, no length cap.
pub(crate) fn display_path(path: &[String]) -> String {
    let joined: Vec<String> = path
        .iter()
        .map(|segment| display_segment(segment))
        .collect();
    joined.join(".")
}

pub(crate) fn safe_path(path: &[String]) -> String {
    let joined: Vec<String> = path.iter().map(|segment| safe_segment(segment)).collect();
    joined.join(".").chars().take(MAX_PATH_CHARS).collect()
}

/// Release-channel and OS override keys: their value is a whole settings object.
const OVERRIDE_KEYS: [&str; 7] = [
    "dev", "nightly", "preview", "stable", "macos", "linux", "windows",
];

fn exact_match(pattern: &str, path: &[String]) -> bool {
    let mut segments = pattern.split('.');
    path.iter()
        .all(|key| segments.next().is_some_and(|s| s == "*" || s == key))
        && segments.next().is_none()
}

/// `pattern` matches `path`, or `path` once a leading override key (`macos.terminal.env`) or a
/// `profiles.<name>.settings` prefix is dropped, repeatedly: those hold whole settings objects
/// that Zed applies like the top level, so every rule must see through them.
pub(crate) fn path_matches(pattern: &str, path: &[String]) -> bool {
    let mut view = path;
    loop {
        if exact_match(pattern, view) {
            return true;
        }
        view = match view {
            [first, rest @ ..] if OVERRIDE_KEYS.contains(&first.as_str()) && !rest.is_empty() => {
                rest
            }
            [first, _, third, rest @ ..]
                if first == "profiles" && third == "settings" && !rest.is_empty() =>
            {
                rest
            }
            _ => return false,
        };
    }
}

pub(crate) fn classify(path: &[String], name_rule: bool) -> Option<FieldClass> {
    let secret = SECRET_PATHS.iter().any(|p| path_matches(p, path))
        || (name_rule && path.last().is_some_and(|key| is_secret_name(key)));
    if secret {
        return Some(FieldClass::Secret);
    }
    MACHINE_PATHS
        .iter()
        .any(|p| path_matches(p, path))
        .then_some(FieldClass::MachineLocal)
}

#[derive(Clone, Copy)]
enum Mode {
    /// `settings.json`: path and name rules, then the value scan.
    Settings { name_rule: bool },
    /// Keymap, snippets, themes: the value scan only.
    Plain,
}

/// Removes secret and machine-local keys from `settings.json` text and keeps everything else,
/// comments included. The result is re-parsed and re-scanned; a secret that is still there
/// refuses the file (fail closed), as does any value-scan hit (plan UI-56 T3).
pub fn strip_settings(text: &str) -> Result<Stripped, StripError> {
    process(text, Mode::Settings { name_rule: true })
}

/// Keymap, snippet and theme text: comments that hit are dropped, a string that hits refuses.
pub fn check_json_file(text: &str) -> Result<Stripped, StripError> {
    process(text, Mode::Plain)
}

/// A template is raw text: it is refused if it holds a secret, else sent as it is.
pub fn check_template(text: &str) -> Result<Stripped, StripError> {
    if text.len() > MAX_FILE_BYTES {
        return Err(StripError::TooLarge);
    }
    if text_has_secret(text) {
        return Err(StripError::RefusedSecret("template".into()));
    }
    Ok(Stripped {
        text: text.to_string(),
        dropped: Vec::new(),
    })
}

/// Validates the path and prepares the file for upload (or for the pull-side strip).
pub fn prepare_for_push(path: &str, text: &str) -> Result<Stripped, StripError> {
    match check_path(path)? {
        FileKind::Settings => strip_settings(text),
        FileKind::Keymap | FileKind::Snippet | FileKind::Theme => check_json_file(text),
        FileKind::Template => check_template(text),
    }
}

#[cfg(test)]
fn strip_inner(text: &str, name_rule: bool) -> Result<Stripped, StripError> {
    process(text, Mode::Settings { name_rule })
}

fn process(text: &str, mode: Mode) -> Result<Stripped, StripError> {
    let parsed = jsonc::parse(text)?;
    check_duplicates(&parsed.root, &mut Vec::new())?;
    let mut cuts = Vec::new();
    let mut dropped = Vec::new();
    if let Mode::Settings { name_rule } = mode {
        collect_cuts(
            &parsed.root,
            &mut Vec::new(),
            name_rule,
            &mut cuts,
            &mut dropped,
        );
    }
    for comment in &parsed.comments {
        if text
            .get(comment.start..comment.end)
            .is_none_or(comment_has_secret)
        {
            cuts.push((comment.start, comment.end));
        }
    }
    let out = apply_cuts(text, cuts)?;
    rescan(&out, mode)?;
    Ok(Stripped { text: out, dropped })
}

pub(crate) fn check_duplicates(value: &Value, path: &mut Vec<String>) -> Result<(), StripError> {
    match value {
        Value::Object(members) => {
            let mut seen = std::collections::HashSet::new();
            for member in members {
                path.push(member.key.clone());
                if !seen.insert(member.key.as_str()) {
                    return Err(StripError::DuplicateKey(safe_path(path)));
                }
                check_duplicates(&member.value, path)?;
                path.pop();
            }
        }
        Value::Array(items) => {
            for item in items {
                check_duplicates(item, path)?;
            }
        }
        Value::Str(_) | Value::Scalar(_) => {}
    }
    Ok(())
}

fn collect_cuts(
    value: &Value,
    path: &mut Vec<String>,
    name_rule: bool,
    cuts: &mut Vec<(usize, usize)>,
    dropped: &mut Vec<Dropped>,
) {
    match value {
        Value::Object(members) => {
            let mut removed = Vec::with_capacity(members.len());
            for member in members {
                path.push(member.key.clone());
                let class = classify(path, name_rule);
                if let Some(class) = class {
                    dropped.push(Dropped {
                        path: safe_path(path),
                        class,
                    });
                } else {
                    collect_cuts(&member.value, path, name_rule, cuts, dropped);
                }
                removed.push(class.is_some());
                path.pop();
            }
            cut_members(members, &removed, cuts);
        }
        Value::Array(items) => {
            for item in items {
                collect_cuts(item, path, name_rule, cuts, dropped);
            }
        }
        Value::Str(_) | Value::Scalar(_) => {}
    }
}

/// Cuts each removed member and one comma with it, so the object stays valid: its own comma, or
/// when it is last, the comma of the last member that stays.
pub(crate) fn cut_members(members: &[Member], removed: &[bool], cuts: &mut Vec<(usize, usize)>) {
    for (member, _) in members.iter().zip(removed).filter(|(_, r)| **r) {
        cuts.push((member.start, member.end));
        if let Some(comma) = member.comma {
            cuts.push((comma, comma + 1));
        }
    }
    let last_removed_without_comma = members
        .last()
        .zip(removed.last())
        .is_some_and(|(m, r)| *r && m.comma.is_none());
    if last_removed_without_comma {
        let kept_comma = members
            .iter()
            .zip(removed)
            .rev()
            .find(|(_, r)| !**r)
            .and_then(|(m, _)| m.comma);
        if let Some(comma) = kept_comma {
            cuts.push((comma, comma + 1));
        }
    }
}

fn apply_cuts(text: &str, mut cuts: Vec<(usize, usize)>) -> Result<String, StripError> {
    cuts.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for (start, end) in cuts {
        if start > pos {
            out.push_str(text.get(pos..start).ok_or(StripError::Internal)?);
        }
        pos = pos.max(end);
    }
    out.push_str(text.get(pos..).ok_or(StripError::Internal)?);
    Ok(out)
}

/// Parses the stripped text again and looks for what the strip should have removed, with the
/// name rule always on, then for value hits in every key, string and argument list.
fn rescan(text: &str, mode: Mode) -> Result<(), StripError> {
    let parsed = jsonc::parse(text)?;
    check_duplicates(&parsed.root, &mut Vec::new())?;
    for comment in &parsed.comments {
        if text
            .get(comment.start..comment.end)
            .is_none_or(comment_has_secret)
        {
            return Err(StripError::RefusedSecret("comment".into()));
        }
    }
    let settings = matches!(mode, Mode::Settings { .. });
    rescan_value(&parsed.root, &mut Vec::new(), settings)
}

fn rescan_value(value: &Value, path: &mut Vec<String>, settings: bool) -> Result<(), StripError> {
    let refused = |path: &[String]| StripError::RefusedSecret(safe_path(path));
    match value {
        Value::Object(members) => {
            for member in members {
                path.push(member.key.clone());
                if (settings && classify(path, true).is_some()) || text_has_secret(&member.key) {
                    return Err(refused(path));
                }
                rescan_value(&member.value, path, settings)?;
                path.pop();
            }
        }
        Value::Array(items) => {
            let strings: Vec<&str> = items
                .iter()
                .filter_map(|item| match item {
                    Value::Str(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            if args_have_secret(&strings) {
                return Err(refused(path));
            }
            for item in items {
                rescan_value(item, path, settings)?;
            }
        }
        Value::Str(text) => {
            if text_has_secret(text) {
                return Err(refused(path));
            }
        }
        Value::Scalar(_) => {}
    }
    Ok(())
}

/// The first secret or machine-local member that `after` adds or changes against `before`, as a
/// safe key path; `None` when every such member is already in `before` with the same value
/// (removals are fine). Both texts are read unstripped: a pulled file that the app migrates can
/// move a value under a name the strip rules drop (`profiles.<p>.terminal.env` becomes
/// `profiles.<p>.settings.terminal.env`), and that must not reach the file unnoticed. Array
/// items share their array's path. Never carries a value.
pub(crate) fn hidden_added(before: &str, after: &str) -> Result<Option<String>, StripError> {
    let before = jsonc::parse(before)?;
    check_duplicates(&before.root, &mut Vec::new())?;
    let after = jsonc::parse(after)?;
    check_duplicates(&after.root, &mut Vec::new())?;
    let mut known = std::collections::HashSet::new();
    collect_hidden(&before.root, &mut Vec::new(), &mut known);
    Ok(first_hidden_added(&after.root, &mut Vec::new(), &known))
}

type HiddenSet = std::collections::HashSet<(Vec<String>, String)>;

fn collect_hidden(value: &Value, path: &mut Vec<String>, out: &mut HiddenSet) {
    match value {
        Value::Object(members) => {
            for member in members {
                path.push(member.key.clone());
                if classify(path, true).is_some() {
                    out.insert((path.clone(), jsonc::to_json(&member.value).to_string()));
                } else {
                    collect_hidden(&member.value, path, out);
                }
                path.pop();
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_hidden(item, path, out);
            }
        }
        Value::Str(_) | Value::Scalar(_) => {}
    }
}

fn first_hidden_added(value: &Value, path: &mut Vec<String>, known: &HiddenSet) -> Option<String> {
    match value {
        Value::Object(members) => {
            for member in members {
                path.push(member.key.clone());
                let found = if classify(path, true).is_some() {
                    let key = (path.clone(), jsonc::to_json(&member.value).to_string());
                    (!known.contains(&key)).then(|| safe_path(path))
                } else {
                    first_hidden_added(&member.value, path, known)
                };
                path.pop();
                if found.is_some() {
                    return found;
                }
            }
            None
        }
        Value::Array(items) => items
            .iter()
            .find_map(|item| first_hidden_added(item, path, known)),
        Value::Str(_) | Value::Scalar(_) => None,
    }
}
