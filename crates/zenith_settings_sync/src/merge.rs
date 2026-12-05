//! Three-way merge of JSON files by key path (plan UI-56 §5.3, 56.3).
//!
//! The result is the LOCAL text with the remote-only changes applied as text edits, so the
//! user's comments and layout survive. Local secret and machine-local keys (`hide`) are never
//! touched: the remote text is stripped before it gets here, so it has none of them.
use crate::{
    jsonc::{self, Member, Parsed, Value, to_json},
    strip::{StripError, check_duplicates, classify, cut_members, safe_path, strip_settings},
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Local,
    Remote,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Merged {
    pub text: String,
    /// Key paths changed differently on both sides; the side `pick` chose is in `text`.
    pub conflicts: Vec<String>,
    /// Hidden local paths (secret or machine-local) that the merge removed because the remote
    /// removed or replaced their parent. The caller must not do this silently.
    pub lost_hidden: Vec<String>,
}

/// `text` holds local secrets: `Debug` shows its length only.
impl std::fmt::Debug for Merged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Merged")
            .field("text_bytes", &self.text.len())
            .field("conflicts", &self.conflicts)
            .field("lost_hidden", &self.lost_hidden)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MergeError {
    #[error(transparent)]
    Strip(#[from] StripError),
    /// The edits could not be made safely; the caller treats the file as a conflict.
    #[error("The two versions could not be merged automatically")]
    Unmergeable,
}

type Edit = (usize, usize, String);

/// Merges `remote` into `local` relative to `base`. `hide` skips keys the strip rules drop
/// (settings.json). `pick` decides each conflicting key path; it is also told every conflict
/// through `Merged::conflicts`.
pub(crate) fn merge_json(
    base: &str,
    local: &str,
    remote: &str,
    hide: bool,
    pick: &dyn Fn(&str) -> Side,
) -> Result<Merged, MergeError> {
    let (b, l, r) = (
        jsonc::parse(base)?,
        jsonc::parse(local)?,
        jsonc::parse(remote)?,
    );
    for parsed in [&b, &l, &r] {
        check_duplicates(&parsed.root, &mut Vec::new())?;
    }
    // The remote must already be stripped: a machine-local or secret key in it would be inserted
    // whole when its parent is new to the local file.
    if hide && !strip_settings(remote)?.dropped.is_empty() {
        return Err(MergeError::Unmergeable);
    }
    let mut cx = Merge {
        local,
        remote,
        hide,
        pick,
        edits: Vec::new(),
        conflicts: Vec::new(),
        lost: Vec::new(),
        expect: Vec::new(),
        expect_root: None,
    };
    match (&l.root, &r.root) {
        (Value::Object(lm), Value::Object(rm)) => {
            let bm = match &b.root {
                Value::Object(members) => members.as_slice(),
                _ => &[],
            };
            if lm.is_empty() && bm.is_empty() {
                // `{}` has no member to insert after: put every remote member after the `{`.
                let at = l.root_open + 1;
                for member in rm {
                    cx.edits.push((at, at, format!("{},", cx.slice(member))));
                }
                cx.expect_root = Some(to_json(&r.root));
            } else {
                cx.object(&mut Vec::new(), bm, lm, rm)?;
            }
        }
        _ => cx.root_other(&b, &l, &r),
    }
    cx.finish(local)
}

struct Merge<'a> {
    local: &'a str,
    remote: &'a str,
    hide: bool,
    pick: &'a dyn Fn(&str) -> Side,
    edits: Vec<Edit>,
    conflicts: Vec<String>,
    lost: Vec<String>,
    /// Paths whose final visible value is known, checked after the edits are applied.
    expect: Vec<(Vec<String>, Option<serde_json::Value>)>,
    expect_root: Option<serde_json::Value>,
}

fn json(value: Option<&Value>) -> Option<serde_json::Value> {
    value.map(to_json)
}

fn is_empty_object(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Object(members)) if members.is_empty())
}

impl Merge<'_> {
    fn slice(&self, member: &Member) -> &str {
        self.remote
            .get(member.start..member.end)
            .unwrap_or_default()
    }

    fn conflict(&mut self, path: &[String]) -> Side {
        let name = safe_path(path);
        let side = (self.pick)(&name);
        self.conflicts.push(name);
        side
    }

    fn object(
        &mut self,
        path: &mut Vec<String>,
        base: &[Member],
        local: &[Member],
        remote: &[Member],
    ) -> Result<(), MergeError> {
        let find = |members: &[Member], key: &str| members.iter().position(|m| m.key == key);
        let mut removed = vec![false; local.len()];
        let mut inserts: Vec<&Member> = Vec::new();
        let remote_only = remote
            .iter()
            .filter(|r| find(local, &r.key).is_none())
            .map(|r| r.key.as_str());
        let keys: Vec<&str> = local
            .iter()
            .map(|m| m.key.as_str())
            .chain(remote_only)
            .collect();
        for key in keys {
            path.push(key.to_string());
            if self.hide && classify(path, true).is_some() {
                path.pop();
                continue;
            }
            let (li, ri) = (find(local, key), find(remote, key));
            let (l, r) = (
                li.and_then(|i| local.get(i)),
                ri.and_then(|i| remote.get(i)),
            );
            let b = find(base, key).and_then(|i| base.get(i));
            let (lj, rj, bj) = (
                json(l.map(|m| &m.value)),
                json(r.map(|m| &m.value)),
                json(b.map(|m| &m.value)),
            );
            if lj != rj && rj != bj {
                let local_untouched =
                    lj == bj || (b.is_none() && is_empty_object(l.map(|m| &m.value)));
                let take = if local_untouched {
                    true
                } else if let (Some(l), Some(r)) = (l, r)
                    && let (Value::Object(lm), Value::Object(rm)) = (&l.value, &r.value)
                {
                    let bm = match b.map(|m| &m.value) {
                        Some(Value::Object(members)) => members.as_slice(),
                        _ => &[],
                    };
                    self.object(path, bm, lm, rm)?;
                    false
                } else {
                    self.conflict(path) == Side::Remote
                };
                if take {
                    if self.hide
                        && let Some(member) = l
                    {
                        hidden_under(&member.value, path, &mut self.lost);
                    }
                    match (li, r) {
                        (Some(i), Some(r)) => {
                            let edit = (local[i].start, local[i].end, self.slice(r).to_string());
                            self.edits.push(edit);
                        }
                        (Some(i), None) => removed[i] = true,
                        (None, Some(r)) => inserts.push(r),
                        (None, None) => {}
                    }
                    self.expect.push((path.clone(), rj));
                }
            }
            path.pop();
        }
        let mut cuts = Vec::new();
        cut_members(local, &removed, &mut cuts);
        self.edits.extend(
            cuts.into_iter()
                .map(|(start, end)| (start, end, String::new())),
        );
        if !inserts.is_empty() {
            let at = local
                .iter()
                .zip(&removed)
                .rev()
                .find(|(_, removed)| !**removed)
                .map(|(member, _)| member.end)
                .ok_or(MergeError::Unmergeable)?;
            for member in inserts {
                let edit = (at, at, format!(", {}", self.slice(member)));
                self.edits.push(edit);
            }
        }
        Ok(())
    }

    /// Roots that are not two objects: a keymap array merges per index when all three have the
    /// same length, otherwise as one value.
    fn root_other(&mut self, base: &Parsed, local: &Parsed, remote: &Parsed) {
        let (bj, lj, rj) = (
            to_json(&base.root),
            to_json(&local.root),
            to_json(&remote.root),
        );
        let whole = (0, self.local.len(), self.remote.to_string());
        if lj == rj || rj == bj {
            return;
        }
        if let (Value::Array(bi), Value::Array(li), Value::Array(ri)) =
            (&base.root, &local.root, &remote.root)
            && bi.len() == li.len()
            && li.len() == ri.len()
            && local.root_items.len() == li.len()
            && remote.root_items.len() == ri.len()
        {
            let mut expected = Vec::with_capacity(li.len());
            for (i, ((b, l), r)) in bi.iter().zip(li).zip(ri).enumerate() {
                let (b, l, r) = (to_json(b), to_json(l), to_json(r));
                let take = if l == r || r == b {
                    false
                } else if l == b {
                    true
                } else {
                    self.conflict(&[format!("[{i}]")]) == Side::Remote
                };
                if take
                    && let (Some(&(ls, le)), Some(&(rs, re))) =
                        (local.root_items.get(i), remote.root_items.get(i))
                {
                    let text = self.remote.get(rs..re).unwrap_or_default().to_string();
                    self.edits.push((ls, le, text));
                }
                expected.push(if take { r } else { l });
            }
            self.expect_root = Some(serde_json::Value::Array(expected));
        } else if lj == bj || self.conflict(&["[]".to_string()]) == Side::Remote {
            self.edits.push(whole);
            self.expect_root = Some(rj);
        }
    }

    fn finish(mut self, local: &str) -> Result<Merged, MergeError> {
        self.edits.sort_by_key(|(start, end, _)| (*start, *end));
        let mut text = String::with_capacity(local.len());
        let mut pos = 0;
        for (start, end, new) in &self.edits {
            if *start < pos || start > end {
                return Err(MergeError::Unmergeable);
            }
            text.push_str(local.get(pos..*start).ok_or(MergeError::Unmergeable)?);
            text.push_str(new);
            pos = *end;
        }
        text.push_str(local.get(pos..).ok_or(MergeError::Unmergeable)?);
        // Fail closed: the edited text must parse and hold exactly the values we meant.
        let parsed = jsonc::parse(&text).map_err(|_| MergeError::Unmergeable)?;
        check_duplicates(&parsed.root, &mut Vec::new()).map_err(|_| MergeError::Unmergeable)?;
        if let Some(want) = &self.expect_root
            && to_json(&parsed.root) != *want
        {
            return Err(MergeError::Unmergeable);
        }
        for (path, want) in &self.expect {
            if lookup(&parsed.root, path).map(to_json) != *want {
                return Err(MergeError::Unmergeable);
            }
        }
        Ok(Merged {
            text,
            conflicts: self.conflicts,
            lost_hidden: self.lost,
        })
    }
}

fn lookup<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(root, |value, key| match value {
        Value::Object(members) => members.iter().find(|m| &m.key == key).map(|m| &m.value),
        _ => None,
    })
}

/// Collects the hidden (secret or machine-local) paths below `value`, as `strip` finds them.
fn hidden_under(value: &Value, path: &mut Vec<String>, out: &mut Vec<String>) {
    match value {
        Value::Object(members) => {
            for member in members {
                path.push(member.key.clone());
                if classify(path, true).is_some() {
                    out.push(safe_path(path));
                } else {
                    hidden_under(&member.value, path, out);
                }
                path.pop();
            }
        }
        Value::Array(items) => {
            for item in items {
                hidden_under(item, path, out);
            }
        }
        Value::Str(_) | Value::Scalar(_) => {}
    }
}
