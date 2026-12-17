//! The model of the exec confirm (plan UI-56 56.6e-4): what the dialog shows for the settings a
//! pull would change that run commands or redirect traffic (`SettingsSync::pending_exec`), and
//! when the user may apply them. No drawing here; the view reads this and calls it.
//!
//! The text comes from the remote copy, so it is untrusted: everything shown goes through
//! [`visible`], which escapes every character outside printable ASCII (bidi overrides, zero-width
//! and control characters, and every other non-ASCII character), so the remote text cannot move,
//! hide or imitate other text of the dialog. The escapes are `\u{XXXX}` with at least four hex
//! digits; the shown values are JSON text, which writes a backslash as `\\` and never writes `\u`
//! followed by a brace, so a typed `\u{202E}` shows as `\\u{202E}` and is told apart from a real
//! escape.
//!
//! The rows are the changes, [`PAGE_ROWS`] to a page. `Apply` is possible only when every page
//! has been shown and every row whose remote value was cut for display (the `…[N chars hidden]…`
//! mark of `classify`; that mark is itself non-ASCII, so it shows escaped) has been opened with
//! its full value. [`ExecModel::approve`] then gives exactly the items for
//! `SettingsSync::approve_exec`; `Not now` declines every file in [`ExecModel::files`].
use std::{collections::HashSet, fmt::Write as _};

use crate::classify::ExecChange;

/// Rows (changes) on one page.
pub(super) const PAGE_ROWS: usize = 20;
/// Bytes of escaped text in one row of the full-value view.
pub(super) const ROW_CHARS: usize = 64;

/// The text to show for `text`: every character outside printable ASCII (0x20 to 0x7E) as
/// `\u{XXXX}` (uppercase hex, at least four digits).
pub(super) fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        push_visible(&mut out, ch);
    }
    out
}

fn push_visible(out: &mut String, ch: char) {
    if matches!(ch, ' '..='~') {
        out.push(ch);
    } else {
        // Writing into a `String` cannot fail.
        let _ = write!(out, "\\u{{{:04X}}}", u32::from(ch));
    }
}

/// [`visible`] text cut into rows of at most [`ROW_CHARS`] bytes. The escaped form is ASCII and
/// is what is split, and an escape is never split: it moves whole to the next row (the longest,
/// `\u{10FFFF}`, is 10 bytes), and neither is a backslash of the text together with the character
/// after it (at most 11 bytes), so a typed `\u{..}` cannot start a row as a real escape would.
/// The rows put together are `visible(text)`.
pub(super) fn split_rows(text: &str) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut token = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        token.clear();
        push_visible(&mut token, ch);
        // A backslash and the character after it are one token (the JSON escapes `\\`, `\n`):
        // split between rows, the typed text could pass for a real escape on the next row.
        if ch == '\\'
            && let Some(next) = chars.next()
        {
            push_visible(&mut token, next);
        }
        if row.len() + token.len() > ROW_CHARS {
            rows.push(std::mem::take(&mut row));
        }
        row.push_str(&token);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// One change on the current page, text already escaped. The view bases its "cut" badge and its
/// `Show full value` button on `cut` only, never on what the text says: the marker in a value is
/// remote text too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    /// The file the change is in.
    pub file: String,
    /// The setting's path (or `keymap.<keystroke>`).
    pub path: String,
    /// This Mac's value now; `None`: not set.
    pub local: Option<String>,
    /// The remote value; `None`: the remote copy removes it.
    pub remote: Option<String>,
    /// The remote value is cut for display: its full value must be opened before `Apply`.
    pub cut: bool,
    /// The full value has been opened.
    pub opened: bool,
}

struct Item {
    file: String,
    change: ExecChange,
    /// Cut for display. Also true when the shown text differs from the full value for another
    /// reason (a keymap action that is nested in a sequence gets a name in front): the safe side.
    cut: bool,
    opened: bool,
}

pub(super) struct ExecModel {
    items: Vec<Item>,
    /// The `(file, change)` pairs of `items`, as `approve_exec` takes them.
    shown: Vec<(String, ExecChange)>,
    page: usize,
    seen: Vec<bool>,
}

impl ExecModel {
    /// The model for `pending` (from `SettingsSync::pending_exec`); `None` when nothing waits.
    /// A change that appears twice is kept once, so `len()` is what `approve_exec` reports when
    /// it records everything.
    pub fn new(pending: Vec<(String, ExecChange)>) -> Option<Self> {
        let mut shown: Vec<(String, ExecChange)> = Vec::new();
        let mut seen: HashSet<(String, ExecChange)> = HashSet::new();
        for pair in pending {
            if seen.insert(pair.clone()) {
                shown.push(pair);
            }
        }
        if shown.is_empty() {
            return None;
        }
        let items = shown
            .iter()
            .map(|(file, change)| Item {
                file: file.clone(),
                cut: change.remote.as_deref() != change.remote_full(),
                change: change.clone(),
                opened: false,
            })
            .collect::<Vec<_>>();
        let mut seen = vec![false; items.len().div_ceil(PAGE_ROWS)];
        if let Some(first) = seen.first_mut() {
            *first = true;
        }
        Some(Self {
            items,
            shown,
            page: 0,
            seen,
        })
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn pages(&self) -> usize {
        self.seen.len()
    }

    /// The page on show, from 0.
    pub fn page(&self) -> usize {
        self.page
    }

    /// The change rows of the page on show.
    pub fn rows(&self) -> Vec<Row> {
        let start = self.page * PAGE_ROWS;
        self.items
            .iter()
            .skip(start)
            .take(PAGE_ROWS)
            .map(|item| Row {
                file: visible(&item.file),
                path: visible(item.change.shown_path()),
                local: item.change.local.as_deref().map(visible),
                remote: item.change.remote.as_deref().map(visible),
                cut: item.cut,
                opened: item.opened,
            })
            .collect()
    }

    /// Shows the next page and counts it as seen; false on the last page.
    pub fn next_page(&mut self) -> bool {
        self.go_to(self.page + 1)
    }

    /// Shows the previous page; false on the first page.
    pub fn prev_page(&mut self) -> bool {
        self.page
            .checked_sub(1)
            .is_some_and(|page| self.go_to(page))
    }

    fn go_to(&mut self, page: usize) -> bool {
        let Some(seen) = self.seen.get_mut(page) else {
            return false;
        };
        *seen = true;
        self.page = page;
        true
    }

    /// `Show full value` for `row` (its index on the page on show): marks it opened and gives the
    /// rows of its escaped full remote value (up to 256 KiB of JSON, so draw them as a list, only
    /// now). `None` for a row that is not there or has no remote value; nothing changes then.
    // The full-value view (56.6e-4c) calls this; until then the list only marks (`mark_opened`).
    #[allow(dead_code)]
    pub fn open_row(&mut self, row: usize) -> Option<Vec<String>> {
        let item = self.page_item_mut(row)?;
        let rows = split_rows(item.change.remote_full()?);
        item.opened = true;
        Some(rows)
    }

    /// `open_row` without the rows: marks the row opened and splits nothing. False (and nothing
    /// changes) for a row that is not there or has no remote value.
    pub fn mark_opened(&mut self, row: usize) -> bool {
        match self.page_item_mut(row) {
            Some(item) if item.change.remote_full().is_some() => {
                item.opened = true;
                true
            }
            _ => false,
        }
    }

    /// (cut, opened) of `row` of the page on show; `None` for a row that is not there.
    pub fn row_flags(&self, row: usize) -> Option<(bool, bool)> {
        let index = self.page.checked_mul(PAGE_ROWS)?.checked_add(row)?;
        self.items
            .get(index)
            .filter(|_| row < PAGE_ROWS)
            .map(|item| (item.cut, item.opened))
    }

    fn page_item_mut(&mut self, row: usize) -> Option<&mut Item> {
        self.items
            .get_mut(self.page.checked_mul(PAGE_ROWS)?.checked_add(row)?)
            .filter(|_| row < PAGE_ROWS)
    }

    /// Cut rows (on any page) whose full value is not opened yet.
    pub fn unopened(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.cut && !item.opened)
            .count()
    }

    /// Pages not shown yet.
    pub fn unseen_pages(&self) -> usize {
        self.seen.iter().filter(|seen| !**seen).count()
    }

    pub fn can_apply(&self) -> bool {
        self.unopened() == 0 && self.unseen_pages() == 0
    }

    /// What `SettingsSync::approve_exec` gets: all the changes the dialog holds, in order, and only
    /// when `Apply` is possible. A count lower than `len()` back from it means the dialog is
    /// stale and must be rebuilt from a fresh `pending_exec`.
    pub fn approve(&self) -> Option<&[(String, ExecChange)]> {
        self.can_apply().then_some(self.shown.as_slice())
    }

    /// Whether `pending` (a fresh `SettingsSync::pending_exec`) holds exactly the changes this
    /// model shows, in the same order (a change that appears twice counts once, as in `new`).
    /// The view asks this before it approves: a list that grew or shrank since it was drawn is
    /// not what the user looked at, and the counts alone would not tell (one change in, one out).
    pub fn is_current(&self, pending: &[(String, ExecChange)]) -> bool {
        let mut seen = HashSet::new();
        let mut shown = self.shown.iter();
        for item in pending {
            if seen.insert(item) && shown.next() != Some(item) {
                return false;
            }
        }
        shown.next().is_none()
    }

    /// The files to call `SettingsSync::decline_exec` for on `Not now`, each once, in order.
    pub fn files(&self) -> Vec<&str> {
        let mut files: Vec<&str> = Vec::new();
        for item in &self.items {
            if !files.contains(&item.file.as_str()) {
                files.push(&item.file);
            }
        }
        files
    }
}

#[cfg(test)]
mod tests;
