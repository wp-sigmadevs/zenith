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
//! its full value (the view marks it, [`ExecModel::mark_opened`], once every row of the remote
//! value was drawn). [`ExecModel::approve`] then gives exactly the items for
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

/// Bytes of [`visible`] text for `ch`: 1, or `\u{` + at least four hex digits + `}`.
fn visible_len(ch: char) -> usize {
    if matches!(ch, ' '..='~') {
        1
    } else {
        let digits = match u32::from(ch) {
            0..=0xFFFF => 4,
            0x1_0000..=0xF_FFFF => 5,
            _ => 6,
        };
        4 + digits
    }
}

/// Where each row of the full-value view starts, as a byte offset into the raw `text`: one pass,
/// no escaping, no row built. The rows are the ones [`split_rows`] makes: [`ROW_CHARS`] bytes of
/// [`visible`] text at most, an escape never split, and a backslash of the text kept together
/// with the character after it (so a typed `\u{..}` cannot start a row as a real escape would).
pub(super) fn row_starts(text: &str) -> Vec<u32> {
    let mut starts = Vec::new();
    let mut used = 0;
    let mut chars = text.char_indices();
    while let Some((at, ch)) = chars.next() {
        let mut len = visible_len(ch);
        if ch == '\\'
            && let Some((_, next)) = chars.next()
        {
            len += visible_len(next);
        }
        if starts.is_empty() || used + len > ROW_CHARS {
            // A value past 4 GiB cannot be a settings file; `FullText::row` shows nothing for it.
            starts.push(u32::try_from(at).unwrap_or(u32::MAX));
            used = 0;
        }
        used += len;
    }
    starts
}

/// One value of the full-value view: the raw text and where its rows start. A row is escaped when
/// it is drawn ([`FullText::row`]), so opening the view costs one pass over the text, however
/// long it is (up to 256 KiB of JSON, 4,096 rows; the view does not rely on that).
pub(super) struct FullText {
    raw: Box<str>,
    starts: Vec<u32>,
}

impl FullText {
    pub fn new(raw: &str) -> Self {
        Self {
            starts: row_starts(raw),
            raw: raw.into(),
        }
    }

    /// How many rows there are.
    pub fn count(&self) -> usize {
        self.starts.len()
    }

    /// The escaped text of row `ix` (`None`: no such row). The rows put together are
    /// `visible(raw)`.
    pub fn row(&self, ix: usize) -> Option<String> {
        let start = usize::try_from(*self.starts.get(ix)?).ok()?;
        let end = match self.starts.get(ix + 1) {
            Some(next) => usize::try_from(*next).ok()?,
            None => self.raw.len(),
        };
        self.raw.get(start..end).map(visible)
    }
}

/// [`visible`] text cut into rows of at most [`ROW_CHARS`] bytes, built whole: the reference
/// [`row_starts`] and [`FullText`] are held to in tests. The escaped form is ASCII and is what is
/// split, and an escape is never split: it moves whole to the next row (the longest, `\u{10FFFF}`,
/// is 10 bytes), and neither is a backslash of the text together with the character after it (at
/// most 11 bytes), so a typed `\u{..}` cannot start a row as a real escape would. The rows put
/// together are `visible(text)`.
#[cfg(test)]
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
    /// Cut for display. Also true when the shown text differs from the full value for another
    /// reason (a keymap action that is nested in a sequence gets a name in front): the safe side.
    cut: bool,
    /// The local value is cut for display (it is the user's own, so it never blocks `Apply`).
    local_cut: bool,
    opened: bool,
}

/// What the full-value view shows for one change: each side's full value (`None`: that side has
/// no value).
pub(super) struct Opened {
    pub remote: Option<FullText>,
    pub local: Option<FullText>,
}

pub(super) struct ExecModel {
    /// One for each of `shown`, in the same order.
    items: Vec<Item>,
    /// The `(file, change)` pairs, as `approve_exec` takes them.
    shown: Vec<(String, ExecChange)>,
    page: usize,
    seen: Vec<bool>,
}

impl ExecModel {
    /// The model for `pending` (from `SettingsSync::pending_exec`); `None` when nothing waits.
    /// A change that appears twice (same file, same fingerprint) is kept once, so `len()` is what
    /// `approve_exec` reports when it records everything.
    pub fn new(pending: Vec<(String, ExecChange)>) -> Option<Self> {
        let keep: Vec<bool> = {
            let mut seen = HashSet::new();
            pending
                .iter()
                .map(|(file, change)| seen.insert((file.as_str(), change.fingerprint())))
                .collect()
        };
        let shown: Vec<(String, ExecChange)> = pending
            .into_iter()
            .zip(keep)
            .filter_map(|(pair, keep)| keep.then_some(pair))
            .collect();
        if shown.is_empty() {
            return None;
        }
        let items = shown
            .iter()
            .map(|(_, change)| Item {
                cut: change.remote.as_deref() != change.remote_full(),
                local_cut: change.local.as_deref() != change.local_full(),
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
            .zip(&self.shown)
            .skip(start)
            .take(PAGE_ROWS)
            .map(|(item, (file, change))| Row {
                file: visible(file),
                path: visible(change.shown_path()),
                local: change.local.as_deref().map(visible),
                remote: change.remote.as_deref().map(visible),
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

    /// `Show full value` for `row` (its index on the page on show), with every row made now and
    /// marked opened: the rows of its escaped full remote value. `None` for a row that is not
    /// there or has no remote value; nothing changes then. The view uses [`ExecModel::open`] and
    /// [`ExecModel::mark_opened`] instead.
    #[cfg(test)]
    pub fn open_row(&mut self, row: usize) -> Option<Vec<String>> {
        let index = self.page_index(row)?;
        let rows = split_rows(self.shown.get(index)?.1.remote_full()?);
        self.items.get_mut(index)?.opened = true;
        Some(rows)
    }

    /// What the full-value view of `row` shows: nothing is marked opened (the view does that,
    /// [`ExecModel::mark_opened`], once the rows of the remote value were all drawn). `None` for a
    /// row that is not on the page or whose two values are both shown whole.
    pub fn open(&self, row: usize) -> Option<Opened> {
        let index = self.page_index(row)?;
        let item = self.items.get(index)?;
        if !item.cut && !item.local_cut {
            return None;
        }
        let change = &self.shown.get(index)?.1;
        Some(Opened {
            remote: change.remote_full().map(FullText::new),
            local: change.local_full().map(FullText::new),
        })
    }

    /// The local value of `row` of the page on show is cut for display.
    pub fn local_cut(&self, row: usize) -> bool {
        self.page_index(row)
            .and_then(|index| self.items.get(index))
            .is_some_and(|item| item.local_cut)
    }

    /// Marks `row` opened. False (and nothing changes) for a row that is not there or has no
    /// remote value.
    pub fn mark_opened(&mut self, row: usize) -> bool {
        let Some(index) = self.page_index(row) else {
            return false;
        };
        match (self.items.get_mut(index), self.shown.get(index)) {
            (Some(item), Some((_, change))) if change.remote_full().is_some() => {
                item.opened = true;
                true
            }
            _ => false,
        }
    }

    /// (cut, opened) of `row` of the page on show; `None` for a row that is not there.
    #[cfg(test)]
    pub fn row_flags(&self, row: usize) -> Option<(bool, bool)> {
        let index = self.page_index(row)?;
        self.items.get(index).map(|item| (item.cut, item.opened))
    }

    /// The index among all changes of `row` of the page on show.
    fn page_index(&self, row: usize) -> Option<usize> {
        let index = self.page.checked_mul(PAGE_ROWS)?.checked_add(row)?;
        (row < PAGE_ROWS && index < self.items.len()).then_some(index)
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
            if seen.insert((item.0.as_str(), item.1.fingerprint())) && shown.next() != Some(item) {
                return false;
            }
        }
        shown.next().is_none()
    }

    /// The files to call `SettingsSync::decline_exec` for on `Not now`, each once, in order.
    pub fn files(&self) -> Vec<&str> {
        let mut files: Vec<&str> = Vec::new();
        for (file, _) in &self.shown {
            if !files.contains(&file.as_str()) {
                files.push(file);
            }
        }
        files
    }
}

#[cfg(test)]
mod tests;
