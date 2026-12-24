//! The push shrink guard (plan UI-56 56.6e-3c, SG-1): a push that would shrink the shared copy is
//! held for the user. A recreated template file (after a deleted `settings.json`, or after `Keep
//! local` moved the base) is a "local change" to the engine and would otherwise overwrite every
//! synced key on every Mac. Pure: stripped texts in, a verdict out. A `Shrink` holds counts and
//! key names only, never a value, so its `Debug` is safe to log.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

use crate::{
    files::FileKind,
    jsonc::{self, Member, Value, to_json},
    strip::safe_segment,
};

#[cfg(test)]
mod tests;

/// Fewer lost keys (removed plus changed) than this is not a shrink unless half the file went.
const LOST_MIN: usize = 3;
/// Most key names a `Shrink` carries.
const NAMES_MAX: usize = 20;

/// How much a push would take away from the remote file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shrink {
    /// `settings.json` only: the removed top-level keys, sorted and made safe to show (at most
    /// 20). Empty for the keymap, where the count tells enough.
    pub names: Vec<String>,
    /// Remote entries the local file lacks.
    pub removed: usize,
    /// Entries both files hold with different values.
    pub changed: usize,
    /// Entries in the remote file.
    pub total: usize,
    /// The run stopped a push because of this (a plain `Push` turned into a conflict), as opposed
    /// to a conflict that was open anyway.
    pub held: bool,
}

type Entries = BTreeMap<Vec<String>, serde_json::Value>;

/// The stock file the app writes back when `settings.json` is gone.
const TEMPLATE: &str = include_str!("../../../assets/settings/initial_user_settings.json");

/// Top-level keys of [`TEMPLATE`]. A local file with nothing beyond them, over a remote that has
/// a key it lacks, is a recreated template: it shrinks the remote whatever the counts.
fn template_keys() -> &'static BTreeSet<String> {
    static KEYS: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
        entries(FileKind::Settings, TEMPLATE)
            .into_keys()
            .filter_map(|key| key.into_iter().next())
            .collect()
    });
    &KEYS
}

/// The verdict for pushing `local` over `remote` (both stripped texts), or `None` when the push
/// does not shrink the file (or the kind is not guarded). `held` is false; the caller sets it.
pub(crate) fn shrink_of(kind: FileKind, local: &str, remote: &str) -> Option<Shrink> {
    if !matches!(kind, FileKind::Settings | FileKind::Keymap) {
        return None;
    }
    let remote = entries(kind, remote);
    let local = entries(kind, local);
    let removed: Vec<&Vec<String>> = remote
        .keys()
        .filter(|key| !local.contains_key(*key))
        .collect();
    let changed = remote
        .iter()
        .filter(|(key, value)| local.get(*key).is_some_and(|mine| mine != *value))
        .count();
    let total = remote.len();
    let recreated = kind == FileKind::Settings
        && local.keys().all(|key| {
            key.first()
                .is_some_and(|name| template_keys().contains(name))
        });
    let shrinks = !removed.is_empty()
        && (removed.len() + changed >= LOST_MIN || 2 * removed.len() >= total || recreated);
    if !shrinks {
        return None;
    }
    let mut names: Vec<String> = if kind == FileKind::Settings {
        removed
            .iter()
            .filter_map(|key| key.first())
            .map(|key| safe_segment(key))
            .collect()
    } else {
        Vec::new()
    };
    names.sort();
    names.truncate(NAMES_MAX);
    Some(Shrink {
        names,
        removed: removed.len(),
        changed,
        total,
        held: false,
    })
}

/// Settings: top-level key -> value. Keymap: `[field, context, keystroke]` -> action. Text that
/// is blank, does not parse or has the wrong root type has no entries.
fn entries(kind: FileKind, text: &str) -> Entries {
    let Ok(parsed) = jsonc::parse(text) else {
        return Entries::new();
    };
    let mut found = Entries::new();
    match (kind, &parsed.root) {
        (FileKind::Settings, Value::Object(members)) => {
            for member in members {
                found.insert(vec![member.key.clone()], to_json(&member.value));
            }
        }
        (FileKind::Keymap, Value::Array(sections)) => {
            for section in sections {
                keymap_section(section, &mut found);
            }
        }
        _ => {}
    }
    found
}

fn keymap_section(section: &Value, found: &mut Entries) {
    let Value::Object(members) = section else {
        return;
    };
    let context = member(members, "context")
        .and_then(|value| match value {
            Value::Str(context) => Some(context.clone()),
            _ => None,
        })
        .unwrap_or_default();
    for field in ["bindings", "unbind"] {
        if let Some(Value::Object(bindings)) = member(members, field) {
            for binding in bindings {
                found.insert(
                    vec![field.to_string(), context.clone(), binding.key.clone()],
                    to_json(&binding.value),
                );
            }
        }
    }
}

fn member<'a>(members: &'a [Member], key: &str) -> Option<&'a Value> {
    members.iter().find(|m| m.key == key).map(|m| &m.value)
}
