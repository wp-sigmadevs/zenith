use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    future::Future,
    ops::Range,
    path::{Component, Path},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use editor::{Editor, EditorEvent, HighlightKey, SelectionEffects, scroll::Autoscroll};
use file_icons::FileIcons;
use fs::Fs;
use git::{
    blame::BlameEntry,
    repository::{DiffType, get_git_committer},
};
use gpui::{
    Action, Anchor as Corner, AnyElement, AnyView, App, AppContext as _, AsyncApp, Context, Entity,
    EntityId, EventEmitter, FocusHandle, Focusable, FontWeight, FutureExt as _, Global,
    HighlightStyle, Hsla, Instant, IntoElement, KeyDownEvent, ParentElement, Pixels, PromptLevel,
    Render, Role, ScrollStrategy, Styled, StyledText, Subscription, Task, TextLayout,
    UniformListScrollHandle, WeakEntity, Window, actions, container_query, px, relative,
    uniform_list,
};
use language::{Buffer, BufferEvent, BufferSnapshot};
use project::{
    Project, ProjectItem as _, ProjectPath, SearchResults, WorktreeId,
    buffer_store::BufferStoreEvent,
    git_store::{GitStoreEvent, Repository, RepositoryEvent},
    project_settings::ProjectSettings,
    search::{SearchQuery, SearchResult},
    trusted_worktrees::{TrustedWorktrees, TrustedWorktreesEvent},
};
use regex::{Regex, RegexBuilder};
use settings::{RegisterSetting, Settings, SettingsContent, SettingsStore, ZenithTodoScope};
use text::{Anchor, Point, ToOffset as _, ToPoint as _};
use theme::Theme;
use time::{OffsetDateTime, UtcOffset};
use ui::{ContextMenu, IconPosition, PopoverMenu, prelude::*};
use util::{ResultExt as _, paths::PathMatcher};
use workspace::{
    Workspace,
    dock::{DockPosition, Panel, PanelEvent, RailsActive},
};
use zenith_ui::{
    Count, EmptyState, FocusNextControl, FocusPreviousControl, FocusRingExt as _, Progress,
    Segmented, Select, Spinner, TextField, Tone, ToolSwitch, ZBanner, ZButton, ZTooltip,
    move_focus, tokens as T, tool_chevron, tool_row, tool_row_muted,
};

actions!(
    zenith_todo,
    [
        /// Toggles focus on the TODO panel.
        ToggleFocus,
        /// Scans the project again for TODO comments.
        Refresh,
        /// Opens the next TODO item.
        NextTodo,
        /// Opens the previous TODO item.
        PreviousTodo,
        /// Expands every group in the TODO tool window.
        ExpandAll,
        /// Collapses every group in the TODO tool window.
        CollapseAll,
        /// Stops the running TODO scan and keeps the rows it has.
        StopScan,
    ]
);

const DEFAULT_PATTERNS: [&str; 6] = [
    r"\bTODO\b",
    r"\bFIXME\b",
    r"\bHACK\b",
    r"\bXXX\b",
    "@todo",
    "shortcut:",
];

// Files larger than this are not coloured; scanning them on every edit would lag.
const MAX_HIGHLIGHT_BYTES: usize = 1_000_000;

// A scan shows its rows in batches of at most this many files or matches, at most this often.
const BATCH_FILES: usize = 200;
const BATCH_MATCHES: usize = 2_000;
const SHOW_EVERY: Duration = Duration::from_millis(100);

// Blame is one git process per file: only the first files of the list get authors.
const BLAME_FILES: usize = 200;
const MAX_BLAME_BYTES: usize = 1_000_000;
// Matches on longer lines are left out: every row keeps its line, and the comment check is
// quadratic in it.
const MAX_LINE_BYTES: usize = 10_000;
const CAP_NOTICE: &str = "Author and age are known for the first 200 files.";

#[derive(Clone, Debug, PartialEq, RegisterSetting)]
pub struct TodoSettings {
    pub patterns: Vec<String>,
    pub highlight: bool,
    pub scope: Scope,
    pub dock: DockPosition,
    pub enabled: bool,
}

impl Settings for TodoSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let todo = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.todo.as_ref());
        Self {
            patterns: todo
                .and_then(|todo| todo.patterns.clone())
                .unwrap_or_default(),
            highlight: todo.and_then(|todo| todo.highlight).unwrap_or(true),
            scope: match todo.and_then(|todo| todo.scope) {
                Some(ZenithTodoScope::CurrentFile) => Scope::CurrentFile,
                Some(ZenithTodoScope::ChangedFiles) => Scope::ChangedFiles,
                Some(ZenithTodoScope::Project) | None => Scope::Project,
            },
            dock: match todo.and_then(|todo| todo.dock) {
                Some(settings::DockPosition::Left) => DockPosition::Left,
                Some(settings::DockPosition::Right) => DockPosition::Right,
                Some(settings::DockPosition::Bottom) | None => DockPosition::Bottom,
            },
            enabled: todo.and_then(|todo| todo.enabled).unwrap_or(true),
        }
    }
}

/// One regex for all patterns; an empty list falls back to the defaults.
fn combined_pattern(patterns: &[String]) -> String {
    let patterns: Vec<&str> = patterns
        .iter()
        .map(String::as_str)
        .filter(|pattern| !pattern.trim().is_empty())
        .collect();
    let patterns = if patterns.is_empty() {
        DEFAULT_PATTERNS.to_vec()
    } else {
        patterns
    };
    patterns
        .iter()
        .map(|pattern| format!("(?:{pattern})"))
        .collect::<Vec<_>>()
        .join("|")
}

/// Marks that `init` ran, so the commit hook stays off when the feature is compiled out of `zenith`.
/// Keeps the projects of the open workspaces, to find whose repository a commit is in.
#[derive(Default)]
struct Installed(Vec<WeakEntity<Project>>);

impl Global for Installed {}

pub fn init(cx: &mut App) {
    TodoSettings::register(cx);
    cx.set_global(Installed::default());
    cx.observe_new(|editor: &mut Editor, _, cx| {
        if editor.mode().is_full() && editor.project().is_some() {
            install_highlighter(editor, cx);
        }
    })
    .detach();
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let project = workspace.project().downgrade();
        let installed = cx.global_mut::<Installed>();
        installed.0.retain(|project| project.upgrade().is_some());
        installed.0.push(project);
        workspace.register_action(|workspace, _: &ToggleFocus, window, cx| {
            workspace.toggle_panel_focus::<TodoPanel>(window, cx);
        });
        let Some(window) = window else {
            return;
        };
        // shortcut: read once per workspace, so toggling `enabled` shows or hides the panel in new windows only; add/remove on settings change if that bites.
        if !TodoSettings::get_global(cx).enabled {
            return;
        }
        let panel = cx.new(|cx| TodoPanel::new(workspace, window, cx));
        workspace.add_panel(panel, window, cx);
    })
    .detach();
}

/// Text before a match that marks it as a comment, for languages whose grammar has no
/// comment override scope (e.g. the PHP extension).
fn has_comment_marker(prefix: &str) -> bool {
    if prefix.trim_start().starts_with('*') {
        return true;
    }
    // One walk that carries the open quote: a crafted line can be all markers.
    let mut open: Option<char> = None;
    let mut escaped = false;
    for (index, character) in prefix.char_indices() {
        let comment_opens = open.is_none()
            && prefix.get(index..).is_some_and(|rest| {
                ["//", "#", "/*", "<!--", "{#"]
                    .iter()
                    .any(|marker| rest.starts_with(marker))
            });
        if comment_opens {
            return true;
        }
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if let Some(quote) = open {
            if character == quote {
                open = None;
            }
        } else if character == '"' || character == '\'' {
            open = Some(character);
        }
    }
    false
}

/// Whether text ending here leaves a `"` or `'` string open; backslash escapes are skipped.
fn inside_string(text: &str) -> bool {
    let mut open: Option<char> = None;
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if let Some(quote) = open {
            if character == quote {
                open = None;
            }
        } else if character == '"' || character == '\'' {
            open = Some(character);
        }
    }
    open.is_some()
}

/// Whether a match at `offset` sits in a comment: the grammar's comment scope, or a
/// comment marker before it on the line.
fn is_comment(snapshot: &BufferSnapshot, offset: usize, line_prefix: &str) -> bool {
    snapshot
        .language_scope_at(offset)
        .and_then(|scope| {
            scope
                .override_name()
                .map(|name| name.starts_with("comment"))
        })
        .unwrap_or(false)
        || has_comment_marker(line_prefix)
}

/// Colour slot per marker: 0 FIXME, 1 HACK, 2 TODO, 3 shortcut and custom markers, 4 XXX,
/// 5 @todo.
fn colour_class(label: &str) -> usize {
    match label {
        "FIXME" => 0,
        "HACK" => 1,
        "TODO" => 2,
        "XXX" => 4,
        "@TODO" => 5,
        _ => 3,
    }
}

const COLOUR_CLASSES: usize = 6;

/// Board 33's colour of a slot: the swatch, and the base of the tag and editor washes.
fn marker_colour(class: usize, theme: &Theme) -> Hsla {
    let colors = theme.colors();
    let status = theme.status();
    match class {
        0 => Tone::Error.mark(theme),
        1 => status.warning,
        2 => colors.text_accent,
        4 => colors.text_muted,
        5 => T::rgb(T::LANG_HTTP),
        _ => status.success,
    }
}

/// How a marker is written on the board: `@todo` and `shortcut:` keep their spelling.
fn display_label(label: &str) -> SharedString {
    match label {
        "SHORTCUT" => "shortcut:".into(),
        "@TODO" => "@todo".into(),
        other => other.to_string().into(),
    }
}

/// The markers that get a switch, in board order: every configured pattern that is a plain
/// word, and every marker found.
fn switch_labels<'a>(
    patterns: &[String],
    found: impl Iterator<Item = &'a SharedString>,
) -> Vec<SharedString> {
    const ORDER: [&str; 6] = ["TODO", "FIXME", "HACK", "XXX", "SHORTCUT", "@TODO"];
    let mut configured: Vec<&str> = patterns
        .iter()
        .map(String::as_str)
        .filter(|pattern| !pattern.trim().is_empty())
        .collect();
    if configured.is_empty() {
        configured = DEFAULT_PATTERNS.to_vec();
    }
    let mut labels: Vec<SharedString> = configured
        .into_iter()
        .filter_map(|pattern| {
            let word = pattern.replace(r"\b", "");
            let plain = !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_alphanumeric() || "@:_-".contains(c));
            plain.then(|| pattern_label(&word))
        })
        .chain(found.cloned())
        .collect();
    let rank = |label: &SharedString| {
        ORDER
            .iter()
            .position(|known| *known == label.as_ref())
            .unwrap_or(ORDER.len())
    };
    labels.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.cmp(b)));
    labels.dedup();
    labels
}

/// A comment line without its comment syntax and leading marker. A marker inside a sentence
/// stays, so the sentence still reads.
fn display_text(line: &str, start: usize, end: usize) -> String {
    let before = line.get(..start).unwrap_or_default();
    let indent = before.len() - before.trim_start().len();
    let body_start = if before.trim_start().starts_with('*') {
        indent + 1
    } else {
        // The first and the last of each opener, as (start, end).
        let openers: Vec<(usize, usize)> = ["//", "#", "/*", "<!--", "{#"]
            .iter()
            .flat_map(|opener| {
                before
                    .match_indices(opener)
                    .find(|(index, _)| !inside_string(&before[..*index]))
                    .into_iter()
                    .chain(
                        before
                            .rmatch_indices(opener)
                            .next()
                            .filter(|(index, _)| !inside_string(&before[..*index])),
                    )
                    .map(|(index, opener)| (index, index + opener.len()))
            })
            .collect();
        // The opener right before the marker wins. Otherwise the earliest one, where a `#`
        // followed by a letter or digit (`#333`, `this.#n`) is code, not a comment.
        openers
            .iter()
            .filter(|(_, body)| {
                before.get(*body..).is_some_and(|between| {
                    between
                        .chars()
                        .all(|c| matches!(c, '*' | '!' | '/') || c.is_whitespace())
                })
            })
            .max()
            .or_else(|| {
                openers
                    .iter()
                    .filter(|(index, body)| {
                        before.get(*index..*body) != Some("#")
                            || !before
                                .get(*body..)
                                .is_some_and(|rest| rest.starts_with(char::is_alphanumeric))
                    })
                    .min()
            })
            .map_or(0, |&(_, body)| body)
    };
    let without_closer = |text: &str| {
        let text = text.trim();
        ["*/", "-->", "#}"]
            .iter()
            .find_map(|closer| text.strip_suffix(closer))
            .unwrap_or(text)
            .trim()
            .to_string()
    };
    let skip = |c: char| matches!(c, '*' | '!' | '/') || c.is_whitespace();
    let lead = line
        .get(body_start..start)
        .unwrap_or_default()
        .trim_matches(skip);
    if lead.is_empty() {
        let after = without_closer(line.get(end..).unwrap_or_default());
        let after = after.trim_start_matches(':').trim_start();
        let after = after.strip_prefix("- ").unwrap_or(after);
        if !after.is_empty() {
            return after.to_string();
        }
    }
    without_closer(
        line.get(body_start..)
            .unwrap_or_default()
            .trim_start_matches(skip),
    )
}

/// Byte ranges and colour classes of the markers inside comments.
fn find_markers(snapshot: &BufferSnapshot, regex: &Regex) -> Vec<(Range<usize>, usize)> {
    let text = snapshot.text();
    regex
        .find_iter(&text)
        .filter_map(|found| {
            let row = snapshot.offset_to_point(found.start()).row;
            let line_start = snapshot.point_to_offset(Point::new(row, 0));
            let prefix = text.get(line_start..found.start()).unwrap_or_default();
            is_comment(snapshot, found.start(), prefix)
                .then(|| (found.range(), colour_class(&pattern_label(found.as_str()))))
        })
        .collect()
}

fn build_regex(pattern: &str) -> Option<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .log_err()
}

/// Colours TODO markers in a full editor; reruns on edits, reparse and settings changes.
fn install_highlighter(editor: &Editor, cx: &mut Context<Editor>) {
    let mut pending = Task::ready(());
    cx.subscribe_self(move |editor, event: &EditorEvent, cx| {
        if matches!(event, EditorEvent::BufferEdited | EditorEvent::Reparsed(_)) {
            // Replacing the task drops, and so cancels, the previous run.
            drop(std::mem::replace(
                &mut pending,
                schedule_highlight(editor, cx),
            ));
        }
    })
    .detach();
    let mut last_settings = TodoSettings::get_global(cx).clone();
    let mut pending_settings = Task::ready(());
    cx.observe_global::<SettingsStore>(move |editor, cx| {
        let settings = TodoSettings::get_global(cx);
        if *settings != last_settings {
            last_settings = settings.clone();
            drop(std::mem::replace(
                &mut pending_settings,
                schedule_highlight(editor, cx),
            ));
        }
    })
    .detach();
    schedule_highlight(editor, cx).detach();
}

// Takes the editor by reference: during `observe_new` and its own events it is mid-update,
// so reading it back through `cx.entity()` panics.
fn schedule_highlight(editor: &Editor, cx: &mut Context<Editor>) -> Task<()> {
    let settings = TodoSettings::get_global(cx);
    let buffer = editor.buffer().read(cx).as_singleton();
    let regex = (settings.enabled && settings.highlight)
        .then(|| build_regex(&combined_pattern(&settings.patterns)))
        .flatten();
    let (Some(buffer), Some(regex)) = (buffer, regex) else {
        return cx.spawn(async move |editor, cx| {
            editor
                .update(cx, |editor, cx| apply_markers(editor, Vec::new(), cx))
                .log_err();
        });
    };
    let snapshot = buffer.read(cx).snapshot();
    cx.spawn(async move |editor, cx| {
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        let (snapshot, markers) = cx
            .background_spawn(async move {
                let markers = if snapshot.len() > MAX_HIGHLIGHT_BYTES {
                    Vec::new()
                } else {
                    find_markers(&snapshot, &regex)
                };
                (snapshot, markers)
            })
            .await;
        editor
            .update(cx, |editor, cx| {
                let markers = markers
                    .into_iter()
                    .map(|(range, class)| {
                        (
                            snapshot.anchor_after(range.start)..snapshot.anchor_before(range.end),
                            class,
                        )
                    })
                    .collect();
                apply_markers(editor, markers, cx)
            })
            .log_err();
    })
}

fn apply_markers(
    editor: &mut Editor,
    markers: Vec<(Range<Anchor>, usize)>,
    cx: &mut Context<Editor>,
) {
    let multibuffer_snapshot = editor.buffer().read(cx).snapshot(cx);
    let background = cx.theme().colors().editor_background;
    for class in 0..COLOUR_CLASSES {
        let mark = marker_colour(class, cx.theme());
        // Board 33: a 20 % wash behind the marker, the text readable on it.
        let wash = mark.opacity(0.2);
        let colour = T::readable_on(mark, T::composite(wash, background));
        let ranges: Vec<_> = markers
            .iter()
            .filter(|(_, marker_class)| *marker_class == class)
            .filter_map(|(range, _)| {
                Some(
                    multibuffer_snapshot.anchor_in_buffer(range.start)?
                        ..multibuffer_snapshot.anchor_in_buffer(range.end)?,
                )
            })
            .collect();
        let key = HighlightKey::ZenithTodo(class);
        if ranges.is_empty() {
            editor.clear_highlights(key, cx);
        } else {
            editor.highlight_text(
                key,
                ranges,
                HighlightStyle {
                    color: Some(colour),
                    background_color: Some(wash),
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..HighlightStyle::default()
                },
                cx,
            );
        }
    }
}

/// The group name for a matched marker: `todo:` and `Todo` both group under `TODO`. Only the
/// leading marker word counts, so a pattern that matches past it (`TODO.*`) makes one group.
fn pattern_label(matched: &str) -> SharedString {
    let end = matched
        .find(|c: char| !(c.is_alphanumeric() || "@_-".contains(c)))
        .unwrap_or(matched.len());
    let word = match matched.get(..end) {
        Some(word) if !word.is_empty() => word,
        _ => matched.trim_end_matches(':'),
    };
    word.to_uppercase().into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Project,
    CurrentFile,
    ChangedFiles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GroupBy {
    File,
    Pattern,
}

/// One visible line of the tree; `Item` indexes `TodoPanel::items`.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Row {
    Group(SharedString, usize),
    Item(usize),
}

/// "Found 12 TODO items in 2 files", or what replaces it while scanning or when there is
/// nothing to scan.
fn summary_text(
    items: usize,
    files: usize,
    limit_reached: bool,
    scanning: bool,
    message: Option<&str>,
) -> String {
    if scanning {
        return "Scanning…".to_string();
    }
    if let Some(message) = message {
        return message.to_string();
    }
    let plural = |count: usize, one: &str, many: &str| {
        if count == 1 {
            one.to_string()
        } else {
            many.to_string()
        }
    };
    format!(
        "Found {items} TODO {} in {files} {}{}",
        plural(items, "item", "items"),
        plural(files, "file", "files"),
        if limit_reached {
            " (limit reached)"
        } else {
            ""
        }
    )
}

/// "1 item" / "12 items".
fn items_label(count: usize) -> String {
    if count == 1 {
        "1 item".to_string()
    } else {
        format!("{count} items")
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The second line of the "filtered empty" state.
fn hidden_text(items: usize, files: usize) -> String {
    format!(
        "{} in {} {} hidden by the active filters.",
        plural(items, "item", "items"),
        plural(files, "file", "files"),
        if items == 1 { "is" } else { "are" }
    )
}

struct TodoItem {
    buffer: Entity<Buffer>,
    path: SharedString,
    /// The path inside its worktree, as the file row shows it.
    relative: SharedString,
    anchor: Anchor,
    row: u32,
    pattern: SharedString,
    text: SharedString,
    /// `text` without comment syntax and marker, as the row draws it.
    display: SharedString,
    /// Author and unix time of the line, once the file is blamed.
    blame: Option<(SharedString, i64)>,
}

const DAY: i64 = 24 * 60 * 60;

/// When a TODO line was last changed, for the age filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Age {
    Any,
    Week,
    Month,
    #[cfg(test)]
    Year,
    OlderThan90Days,
    OlderThanYear,
}

impl Age {
    const MENU: [(Age, &'static str); 5] = [
        (Age::Any, "Any"),
        (Age::Week, "Last 7 days"),
        (Age::Month, "Last 30 days"),
        (Age::OlderThan90Days, "Older than 90 days"),
        (Age::OlderThanYear, "Older than 1 year"),
    ];

    fn max_seconds(self) -> Option<i64> {
        match self {
            Age::Week => Some(7 * DAY),
            Age::Month => Some(30 * DAY),
            #[cfg(test)]
            Age::Year => Some(365 * DAY),
            Age::Any | Age::OlderThan90Days | Age::OlderThanYear => None,
        }
    }

    /// The age a line has to be over.
    fn min_seconds(self) -> Option<i64> {
        match self {
            Age::OlderThan90Days => Some(90 * DAY),
            Age::OlderThanYear => Some(365 * DAY),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        Self::MENU
            .iter()
            .find(|(age, _)| *age == self)
            .map_or("Any", |(_, label)| label)
    }

    /// The text after "Age: " on the removable chip.
    fn chip(self) -> &'static str {
        match self {
            Age::OlderThan90Days => "> 90 days",
            Age::OlderThanYear => "> 1 year",
            other => other.label(),
        }
    }
}

/// Whole days since `time`, and whether that is stale (over 90).
fn age_days(time: i64, now: i64) -> (i64, bool) {
    let days = (now - time).max(0) / DAY;
    (days, days > 90)
}

const NOT_COMMITTED: &str = "Not committed yet";

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// Author and time of `row`, from entries in line order; blame leaves uncommitted lines out,
/// so those are new.
fn line_blame(entries: &[BlameEntry], row: u32, now: i64) -> (SharedString, i64) {
    let after = entries.partition_point(|entry| entry.range.start <= row);
    let found = after
        .checked_sub(1)
        .and_then(|ix| entries.get(ix))
        .filter(|entry| entry.range.contains(&row));
    match found {
        Some(entry) => (
            entry.author.clone().unwrap_or_default().into(),
            entry.author_time.unwrap_or(now),
        ),
        None => (NOT_COMMITTED.into(), now),
    }
}

/// How your own lines name their author.
const YOU: &str = "You";
/// A commit author who is literally named `You`, and is not you.
const OTHER_YOU: &str = "You (commit author)";

/// The global git identity.
#[derive(Clone, Default)]
struct Me {
    name: Option<String>,
    mail: Option<String>,
}

impl Me {
    fn is_known(&self) -> bool {
        self.name.is_some() || self.mail.is_some()
    }
}

/// An address without the `<…>` that blame keeps around it.
fn bare_mail(mail: &str) -> &str {
    mail.trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
}

/// Whether a blamed line is yours: the same name, or the same address in any case.
fn is_me(entry: &BlameEntry, me: &Me) -> bool {
    let name = me
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let mail = me
        .mail
        .as_deref()
        .map(bare_mail)
        .filter(|mail| !mail.is_empty());
    name.is_some_and(|name| {
        entry
            .author
            .as_deref()
            .is_some_and(|author| author.trim() == name)
    }) || mail.is_some_and(|mail| {
        entry
            .author_mail
            .as_deref()
            .is_some_and(|other| bare_mail(other).eq_ignore_ascii_case(mail))
    })
}

/// Names your lines `You` and puts the entries in the order `line_blame` needs.
fn prepare_blame(mut entries: Vec<BlameEntry>, me: &Me) -> Vec<BlameEntry> {
    for entry in &mut entries {
        if is_me(entry, me) {
            entry.author = Some(YOU.to_string());
        } else if entry
            .author
            .as_deref()
            .is_some_and(|name| name.trim() == YOU)
        {
            entry.author = Some(OTHER_YOU.to_string());
        }
    }
    entries.sort_by_key(|entry| entry.range.start);
    entries
}

/// Whether an item passes the author and age filters; an unblamed item passes only when
/// no filter is set.
fn passes_filters(
    blame: Option<&(SharedString, i64)>,
    author: Option<&str>,
    age: Age,
    now: i64,
) -> bool {
    if author.is_none() && age == Age::Any {
        return true;
    }
    let Some((item_author, time)) = blame else {
        return false;
    };
    author.is_none_or(|author| item_author.as_ref() == author)
        && age.max_seconds().is_none_or(|max| now - time <= max)
        && age.min_seconds().is_none_or(|min| now - time > min)
}

/// What a row stands for, to find it again when the rows change.
enum RowId {
    Group(SharedString),
    Item(Entity<Buffer>, Anchor),
}

/// A file's blame and the buffer version it was taken at; `None` entries mean the file
/// has no blame (not in a repository, or blame failed).
struct FileBlame {
    version: clock::Global,
    entries: Option<Vec<BlameEntry>>,
    /// Refresh was pressed since: shown until it is read again.
    outdated: bool,
}

// The banner waits this long after its last trigger, and reads no diff longer than this.
const BANNER_DELAY: Duration = Duration::from_millis(500);
const MAX_BANNER_DIFF: usize = 5_000_000;

/// What the banner says about the TODOs the next commit adds.
struct Banner {
    /// The added lines, as `new_todo_lines` gives them; × closes this set only.
    lines: Vec<(String, String)>,
    title: SharedString,
    message: SharedString,
    detail: SharedString,
}

/// The banner for `diff`; `None` when it adds no TODO or is too long to read here.
fn banner(diff: &str, regex: &Regex) -> Option<Banner> {
    if diff.len() > MAX_BANNER_DIFF {
        return None;
    }
    let lines = new_todo_lines(diff, regex);
    if lines.is_empty() {
        return None;
    }
    // A line counts once, under its first marker in a comment.
    let mut counts: BTreeMap<SharedString, usize> = BTreeMap::new();
    for (_, text) in &lines {
        let marker = regex
            .find_iter(text)
            .find(|found| has_comment_marker(text.get(..found.start()).unwrap_or_default()));
        if let Some(found) = marker {
            *counts
                .entry(display_label(&pattern_label(found.as_str())))
                .or_default() += 1;
        }
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    // Stable, so equal counts stay in name order.
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let markers = counts
        .iter()
        .map(|(label, count)| format!("{count} {label}"))
        .collect::<Vec<_>>()
        .join(", ");
    let files = lines
        .iter()
        .map(|(path, _)| path.as_str())
        .collect::<HashSet<_>>()
        .len();
    let title = format!(
        "This commit adds {}",
        plural(lines.len(), "TODO item", "TODO items")
    );
    let message = format!(
        "({markers}) in {}.",
        plural(files, "changed file", "changed files")
    );
    let them = if lines.len() == 1 { "it" } else { "them" };
    let detail = format!("Review {them} before committing. Existing items are not counted.");
    Some(Banner {
        lines,
        title: title.into(),
        message: message.into(),
        detail: detail.into(),
    })
}

/// `folder` is `root` or below it, by name: a `..` or `.` step could name any place.
fn folder_inside(folder: &Path, root: &Path) -> bool {
    folder.starts_with(root)
        && !folder
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
}

/// Whether git may run for this worktree: `git blame` and `git diff` can run programs named
/// in the repository's config. The rule of `zenith_php_tools::worktree_trust`, copied so as
/// not to depend on it. True when the trust feature is off.
///
/// Upstream trusts a single-file worktree once any folder is trusted, and an invisible one
/// always, so for those two the folder must lie inside a trusted directory worktree.
fn worktree_trusted(project: &Entity<Project>, worktree_id: WorktreeId, cx: &mut App) -> bool {
    let Some(store) = TrustedWorktrees::try_get_global(cx) else {
        return true;
    };
    let worktree_store = project.read(cx).worktree_store();
    let trust_all = ProjectSettings::get_global(cx).session.trust_all_worktrees;
    store.update(cx, |store, cx| {
        if !store.can_trust(&worktree_store, worktree_id, cx) {
            return false;
        }
        let Some(worktree) = worktree_store.read(cx).worktree_for_id(worktree_id, cx) else {
            return false;
        };
        let (visible, single_file, abs_path) = {
            let worktree = worktree.read(cx);
            (
                worktree.is_visible(),
                worktree.is_single_file(),
                worktree.abs_path(),
            )
        };
        if trust_all || (visible && !single_file) {
            return true;
        }
        let folder = if single_file {
            abs_path.parent().unwrap_or(&abs_path)
        } else {
            &abs_path
        };
        let folders: Vec<_> = worktree_store
            .read(cx)
            .visible_worktrees(cx)
            .filter(|other| !other.read(cx).is_single_file())
            .map(|other| (other.read(cx).id(), other.read(cx).abs_path()))
            .filter(|(id, root)| *id != worktree_id && folder_inside(folder, root))
            .collect();
        folders
            .into_iter()
            .any(|(id, _)| store.can_trust(&worktree_store, id, cx))
    })
}

/// Every visible worktree has to be trusted before git reads them.
fn project_trusted(project: &Entity<Project>, cx: &mut App) -> bool {
    let ids: Vec<_> = project
        .read(cx)
        .visible_worktrees(cx)
        .map(|worktree| worktree.read(cx).id())
        .collect();
    ids.into_iter().all(|id| worktree_trusted(project, id, cx))
}

/// Whether a local project that is not trusted holds this repository. A remote project's git
/// runs on its host, and a repository of no known project is checked as before.
fn in_untrusted_project(repository: &Entity<Repository>, cx: &mut App) -> bool {
    let project = cx
        .global::<Installed>()
        .0
        .iter()
        .filter_map(WeakEntity::upgrade)
        .find(|project| {
            let git_store = project.read(cx).git_store().read(cx);
            git_store
                .repositories()
                .values()
                .any(|other| other == repository)
        });
    project.is_some_and(|project| project.read(cx).is_local() && !project_trusted(&project, cx))
}

/// A scan in progress: rows are swapped file by file as results arrive.
struct Scan {
    /// Files the search has reported.
    seen: HashSet<EntityId>,
    /// Files saved since the scan began; their rows come from the save.
    saved: HashSet<EntityId>,
    /// There were no rows to keep, so the scan's state has its own block.
    first: bool,
    /// The files the search will go through, as the worktrees count them.
    files: usize,
}

pub struct TodoPanel {
    project: Entity<Project>,
    workspace: WeakEntity<Workspace>,
    focus_handle: FocusHandle,
    fs: Arc<dyn Fs>,
    scope: Scope,
    group_by: GroupBy,
    items: Vec<TodoItem>,
    rows: Vec<Row>,
    /// Group keys that are collapsed.
    collapsed: HashSet<SharedString>,
    /// Items that pass the filters, set in `rebuild_rows`.
    visible: Vec<usize>,
    /// The pattern row's switches and their counts, set in `rebuild_rows`.
    switches: Vec<(SharedString, usize)>,
    /// Markers switched off in the pattern row.
    hidden_patterns: HashSet<SharedString>,
    filter: Entity<TextField>,
    text_filter: String,
    /// The list's own Tab stop; the row keys are handled there.
    list_focus: FocusHandle,
    /// The time of the last finished scan.
    updated: Option<SharedString>,
    _subscriptions: [Subscription; 2],
    selected: Option<usize>,
    /// The selected row as of the last change of the rows or the selection.
    selected_id: Option<RowId>,
    scroll_handle: UniformListScrollHandle,
    scanned: bool,
    scan: Option<Scan>,
    /// Stop ended the last scan before its end.
    stopped: bool,
    limit_reached: bool,
    message: Option<SharedString>,
    scan_task: Task<()>,
    buffer_tasks: HashMap<EntityId, Task<()>>,
    blame: HashMap<EntityId, FileBlame>,
    blame_task: Task<()>,
    /// Some listed files have not been blamed yet.
    blaming: bool,
    author_filter: Option<SharedString>,
    age_filter: Age,
    /// The authors of the items, for the author menu.
    authors: BTreeSet<SharedString>,
    /// The panel is shown; blame runs only then.
    active: bool,
    /// The files that get authors, and whether some are left out.
    blamed_files: HashSet<EntityId>,
    blame_capped: bool,
    /// `None` until it has been asked for.
    me: Option<Me>,
    #[cfg(test)]
    rebuilds: usize,
    banner: Option<Banner>,
    /// The lines of the banner that × closed.
    closed_banner: Vec<(String, String)>,
    banner_task: Task<()>,
    /// A diff is with git, and whether something changed since it was asked for.
    banner_reading: bool,
    banner_again: bool,
    /// Diffs asked of git.
    #[cfg(test)]
    diffs: usize,
}

impl TodoPanel {
    fn new(workspace: &Workspace, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project = workspace.project().clone();
        let buffer_store = project.read(cx).buffer_store().clone();
        cx.subscribe(&buffer_store, |_, _, event, cx| {
            if let BufferStoreEvent::BufferAdded(buffer) = event {
                cx.subscribe(buffer, |this: &mut Self, buffer, event, cx| {
                    if matches!(event, BufferEvent::Saved) && this.scanned {
                        this.rescan_buffer(buffer, cx);
                        this.schedule_banner(cx);
                    }
                })
                .detach();
            }
        })
        .detach();
        let git_store = project.read(cx).git_store().clone();
        cx.subscribe(&git_store, |this, _, event, cx| {
            // A commit, or another repository, changes what the next commit adds.
            if matches!(
                event,
                GitStoreEvent::ActiveRepositoryChanged(_)
                    | GitStoreEvent::RepositoryUpdated(_, RepositoryEvent::HeadChanged, true)
            ) {
                if matches!(event, GitStoreEvent::ActiveRepositoryChanged(_)) {
                    // A git that hangs in the last repository must not hold this one back.
                    this.banner_task = Task::ready(());
                    this.banner_reading = false;
                    this.banner_again = false;
                }
                this.schedule_banner(cx);
            }
        })
        .detach();
        if let Some(trust) = TrustedWorktrees::try_get_global(cx) {
            // What was left out for lack of trust is read once it is granted.
            cx.subscribe(&trust, |this, _, event, cx| {
                if matches!(event, TrustedWorktreesEvent::Trusted(..)) {
                    this.refresh_blame(cx);
                    this.schedule_banner(cx);
                }
            })
            .detach();
        }
        let settings = TodoSettings::get_global(cx).clone();
        let mut last_settings = settings.clone();
        cx.observe_global::<SettingsStore>(move |this, cx| {
            let settings = TodoSettings::get_global(cx).clone();
            let rescan = settings.patterns != last_settings.patterns
                || settings.scope != last_settings.scope;
            if settings.scope != last_settings.scope {
                this.scope = settings.scope;
            }
            let patterns = settings.patterns != last_settings.patterns;
            last_settings = settings;
            if rescan && this.scanned {
                this.rescan(cx);
            }
            if patterns {
                this.schedule_banner(cx);
            }
        })
        .detach();
        if let Some(workspace_entity) = workspace.weak_handle().upgrade() {
            cx.subscribe(&workspace_entity, |this, _, event, cx| {
                if matches!(event, workspace::Event::ActiveItemChanged)
                    && this.scanned
                    && this.scope == Scope::CurrentFile
                {
                    this.rescan(cx);
                }
            })
            .detach();
        }
        let focus_handle = cx.focus_handle();
        let list_focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let forward_focus = cx.on_focus(&focus_handle, window, |this, window, cx| {
            window.focus(&this.list_focus, cx);
        });
        let filter = cx.new(|cx| {
            TextField::filter(window, cx, "Filter text")
                .aria_label("Filter text")
                .tab_index(0)
        });
        let panel = cx.weak_entity();
        let filter_changed = filter.update(cx, |filter, cx| {
            filter.on_change(
                move |text, _, cx| {
                    panel
                        .update(cx, |panel, cx| panel.set_text_filter(text, cx))
                        .log_err();
                },
                window,
                cx,
            )
        });
        Self {
            project,
            workspace: workspace.weak_handle(),
            fs: workspace.app_state().fs.clone(),
            focus_handle,
            list_focus,
            filter,
            text_filter: String::new(),
            visible: Vec::new(),
            switches: switch_labels(&settings.patterns, std::iter::empty())
                .into_iter()
                .map(|label| (label, 0))
                .collect(),
            hidden_patterns: HashSet::default(),
            updated: None,
            _subscriptions: [forward_focus, filter_changed],
            scope: settings.scope,
            group_by: GroupBy::File,
            items: Vec::new(),
            rows: Vec::new(),
            collapsed: HashSet::new(),
            selected: Some(0),
            selected_id: None,
            scroll_handle: UniformListScrollHandle::new(),
            scanned: false,
            scan: None,
            stopped: false,
            limit_reached: false,
            message: None,
            scan_task: Task::ready(()),
            buffer_tasks: HashMap::default(),
            blame: HashMap::default(),
            blame_task: Task::ready(()),
            blaming: false,
            author_filter: None,
            age_filter: Age::Any,
            authors: BTreeSet::new(),
            active: false,
            blamed_files: HashSet::new(),
            blame_capped: false,
            me: None,
            #[cfg(test)]
            rebuilds: 0,
            banner: None,
            closed_banner: Vec::new(),
            banner_task: Task::ready(()),
            banner_reading: false,
            banner_again: false,
            #[cfg(test)]
            diffs: 0,
        }
    }

    fn set_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.scope = scope;
        self.rescan(cx);
    }

    fn active_buffer(&self, cx: &App) -> Option<Entity<Buffer>> {
        self.workspace
            .upgrade()?
            .read(cx)
            .active_item_as::<Editor>(cx)?
            .read(cx)
            .buffer()
            .read(cx)
            .as_singleton()
    }

    fn changed_paths(&self, cx: &App) -> HashSet<ProjectPath> {
        let git_store = self.project.read(cx).git_store().read(cx);
        git_store
            .repositories()
            .values()
            .flat_map(|repository| {
                let repository = repository.read(cx);
                repository
                    .cached_status()
                    .filter(|entry| !entry.status.is_deleted())
                    .filter_map(|entry| repository.repo_path_to_project_path(&entry.repo_path, cx))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Starts a project search for the configured patterns, limited to `buffers` when given.
    fn search(
        &self,
        buffers: Option<Vec<Entity<Buffer>>>,
        cx: &mut Context<Self>,
    ) -> Result<SearchResults<SearchResult>, SharedString> {
        let pattern = combined_pattern(&TodoSettings::get_global(cx).patterns);
        let query = SearchQuery::regex(
            pattern,
            false,
            false,
            false,
            true,
            PathMatcher::default(),
            PathMatcher::default(),
            false,
            buffers,
        )
        .map_err(|error| SharedString::from(error.to_string()))?;
        Ok(self
            .project
            .update(cx, |project, cx| project.search(query, cx)))
    }

    /// Scans the scope again. Rows stay until the search reports their file.
    fn rescan(&mut self, cx: &mut Context<Self>) {
        self.scanned = true;
        self.message = None;
        self.scan_task = Task::ready(());
        self.blame_task = Task::ready(());
        self.buffer_tasks.clear();
        self.scan = None;
        self.stopped = false;
        let scope = self.scope;
        let current = match scope {
            Scope::CurrentFile => self.active_buffer(cx),
            Scope::Project | Scope::ChangedFiles => None,
        };
        let changed_paths = (scope == Scope::ChangedFiles).then(|| self.changed_paths(cx));
        // Rows outside a new scope leave at once.
        self.items.retain(|item| match scope {
            Scope::Project => true,
            Scope::CurrentFile => current.as_ref() == Some(&item.buffer),
            Scope::ChangedFiles => item.buffer.read(cx).project_path(cx).is_some_and(|path| {
                changed_paths
                    .as_ref()
                    .is_some_and(|paths| paths.contains(&path))
            }),
        });
        self.rebuild_rows(cx);
        let buffers = match scope {
            Scope::CurrentFile => match current {
                Some(buffer) => Some(vec![buffer]),
                None => {
                    self.finish(Vec::new(), false, Some("No file is open.".into()), cx);
                    return;
                }
            },
            Scope::Project | Scope::ChangedFiles => None,
        };
        if changed_paths.as_ref().is_some_and(|paths| paths.is_empty()) {
            self.finish(Vec::new(), false, Some("No changed files.".into()), cx);
            return;
        }
        let search = match self.search(buffers, cx) {
            Ok(search) => search,
            Err(error) => {
                self.finish(Vec::new(), false, Some(error), cx);
                return;
            }
        };
        self.scan = Some(Scan {
            seen: HashSet::new(),
            saved: HashSet::new(),
            first: self.items.is_empty(),
            files: self.file_total(cx),
        });
        cx.notify();
        self.scan_task = cx.spawn(async move |this, cx| {
            let SearchResults { task_handle, rx } = search;
            // Dropping the handle ends the search.
            let _search = task_handle;
            let mut pending: Matches = Vec::new();
            let mut matches = 0;
            let mut limit_reached = false;
            let mut shown: Option<Instant> = None;
            loop {
                let full = pending.len() >= BATCH_FILES || matches >= BATCH_MATCHES;
                let next = if pending.is_empty() {
                    Ok(rx.recv().await)
                } else if full {
                    Err(())
                } else {
                    let now = cx.background_executor().now();
                    let wait =
                        shown.map_or(Duration::ZERO, |at| SHOW_EVERY.saturating_sub(now - at));
                    rx.recv()
                        .with_timeout(wait, cx.background_executor())
                        .await
                        .map_err(|_| ())
                };
                match next {
                    Ok(Ok(SearchResult::Buffer { buffer, ranges })) => {
                        matches += ranges.len();
                        pending.push((buffer, ranges));
                    }
                    Ok(Ok(SearchResult::LimitReached)) => limit_reached = true,
                    Ok(Ok(SearchResult::WaitingForScan)) => {}
                    // The worktrees are read, so their count is complete.
                    Ok(Ok(SearchResult::Searching)) => {
                        if this
                            .update(cx, |this, cx| this.count_files(cx))
                            .log_err()
                            .is_none()
                        {
                            return;
                        }
                    }
                    // The search is over.
                    Ok(Err(_)) => break,
                    Err(()) => {
                        let found = std::mem::take(&mut pending);
                        if Self::show_found(&this, found, changed_paths.as_ref(), cx)
                            .await
                            .is_none()
                        {
                            return;
                        }
                        matches = 0;
                        shown = Some(cx.background_executor().now());
                    }
                }
            }
            if Self::show_found(&this, pending, changed_paths.as_ref(), cx)
                .await
                .is_none()
            {
                return;
            }
            this.update(cx, |this, cx| this.end_scan(limit_reached, cx))
                .log_err();
        });
    }

    fn file_total(&self, cx: &App) -> usize {
        self.project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| worktree.read(cx).visible_file_count())
            .sum()
    }

    fn count_files(&mut self, cx: &mut Context<Self>) {
        let files = self.file_total(cx);
        if let Some(scan) = &mut self.scan {
            scan.files = files;
            cx.notify();
        }
    }

    /// Builds the rows of `found` in the background and swaps them in. `None` when the panel
    /// is gone.
    async fn show_found(
        this: &WeakEntity<Self>,
        found: Matches,
        changed_paths: Option<&HashSet<ProjectPath>>,
        cx: &mut AsyncApp,
    ) -> Option<()> {
        if found.is_empty() {
            return Some(());
        }
        let found = this
            .update(cx, |_, cx| {
                found
                    .into_iter()
                    .filter(|(buffer, _)| {
                        changed_paths.is_none_or(|paths| {
                            buffer
                                .read(cx)
                                .project_path(cx)
                                .is_some_and(|path| paths.contains(&path))
                        })
                    })
                    .filter_map(|(buffer, ranges)| Found::read(buffer, ranges, cx))
                    .collect::<Vec<_>>()
            })
            .log_err()?;
        let files = cx
            .background_spawn(async move {
                found
                    .into_iter()
                    .map(|found| (found.buffer.entity_id(), found.items()))
                    .collect::<Vec<_>>()
            })
            .await;
        this.update(cx, |this, cx| this.add_files(files, cx))
            .log_err()
    }

    /// Swaps in the rows of the files a scan reports; a file saved since keeps its own.
    fn add_files(&mut self, files: Vec<(EntityId, Vec<TodoItem>)>, cx: &mut Context<Self>) {
        let Some(scan) = self.scan.as_mut() else {
            return;
        };
        let mut reported = HashSet::new();
        let mut added = Vec::new();
        for (id, items) in files {
            if scan.saved.contains(&id) {
                continue;
            }
            scan.seen.insert(id);
            reported.insert(id);
            added.extend(items);
        }
        if reported.is_empty() {
            return;
        }
        self.items
            .retain(|item| !reported.contains(&item.buffer.entity_id()));
        self.items.extend(added);
        sort_items(&mut self.items);
        self.apply_blame_to(Some(&reported), cx);
        self.rebuild_rows(cx);
    }

    /// The files the scan never reported have no items any more.
    fn end_scan(&mut self, limit_reached: bool, cx: &mut Context<Self>) {
        let Some(scan) = self.scan.take() else {
            return;
        };
        let mut items = std::mem::take(&mut self.items);
        items.retain(|item| {
            let id = item.buffer.entity_id();
            scan.seen.contains(&id) || scan.saved.contains(&id)
        });
        self.finish(items, limit_reached, None, cx);
    }

    /// Ends a scan early and keeps the rows it has.
    fn stop_scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.scan.take().is_none() {
            return;
        }
        self.scan_task = Task::ready(());
        self.stopped = true;
        self.refresh_blame(cx);
        self.apply_blame(cx);
        self.rebuild_rows(cx);
        window.focus(&self.list_focus, cx);
    }

    /// An explicit Refresh: a commit changes blame but not the buffer version, so all blame is
    /// read again. The old one shows until then.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.blame_task = Task::ready(());
        for blame in self.blame.values_mut() {
            blame.outdated = true;
        }
        self.rescan(cx);
        self.schedule_banner(cx);
    }

    fn trusted(&self, cx: &mut Context<Self>) -> bool {
        project_trusted(&self.project, cx)
    }

    /// The diff of what the next commit would hold, and the markers to look for. `None` when
    /// there is none to read or it may not be read.
    fn commit_diff(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<(impl Future<Output = Option<String>> + use<>, Regex)> {
        let settings = TodoSettings::get_global(cx);
        if !settings.enabled {
            return None;
        }
        let regex = build_regex(&combined_pattern(&settings.patterns))?;
        // `git diff` can run a program named in the repository's config.
        if !self.trusted(cx) {
            return None;
        }
        let repository = self
            .project
            .read(cx)
            .git_store()
            .read(cx)
            .active_repository()?;
        let summary = repository.read(cx).status_summary();
        let staged = summary.index.added + summary.index.modified + summary.index.deleted > 0
            || summary.conflict > 0;
        let diff_type = if staged {
            DiffType::HeadToIndex
        } else {
            DiffType::HeadToWorktree
        };
        #[cfg(test)]
        {
            self.diffs += 1;
        }
        let diff = repository.update(cx, |repository, cx| repository.diff(diff_type, cx));
        let diff = async move { diff.await.ok().and_then(|diff| diff.log_err()) };
        Some((diff, regex))
    }

    /// Reads the banner again, after a pause so that many saves make one diff. Never while
    /// the panel is hidden.
    fn schedule_banner(&mut self, cx: &mut Context<Self>) {
        // A diff cannot be cancelled: one is with git at a time, then one more for what came
        // since.
        if self.banner_reading {
            self.banner_again = true;
            return;
        }
        self.banner_task = Task::ready(());
        if !self.active {
            return;
        }
        self.banner_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BANNER_DELAY).await;
            let Ok(request) = this.update(cx, |this, cx| {
                let request = this.commit_diff(cx);
                this.banner_reading = request.is_some();
                request
            }) else {
                return;
            };
            let found = match request {
                Some((diff, regex)) => match diff.await {
                    Some(diff) => {
                        cx.background_spawn(async move { banner(&diff, &regex) })
                            .await
                    }
                    None => None,
                },
                None => None,
            };
            this.update(cx, |this, cx| {
                this.banner = found;
                cx.notify();
                this.banner_reading = false;
                if std::mem::take(&mut this.banner_again) {
                    this.schedule_banner(cx);
                }
            })
            .log_err();
        });
    }

    fn render_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let banner = self
            .banner
            .as_ref()
            .filter(|banner| banner.lines != self.closed_banner)?;
        let panel = cx.weak_entity();
        let review = div()
            .flex_none()
            .debug_selector(|| "zenith-todo-review".into())
            .child(
                ZButton::secondary("zenith-todo-review", "Review")
                    .aria_description(banner.title.clone())
                    .on_click(move |_, window, cx| {
                        panel
                            .update(cx, |panel, cx| {
                                panel.set_scope(Scope::ChangedFiles, cx);
                                window.focus(&panel.list_focus, cx);
                            })
                            .log_err();
                    }),
            );
        let dismiss = h_flex()
            .id("zenith-todo-dismiss")
            .debug_selector(|| "zenith-todo-dismiss".into())
            .role(Role::Button)
            .aria_label("Dismiss")
            .aria_description(banner.title.clone())
            .tab_index(0)
            .focus_ring(T::R_CTL, cx)
            .cursor_pointer()
            .flex_none()
            .justify_center()
            .w(px(30.))
            .h(T::H_BTN)
            .rounded(T::R_CTL)
            .on_click(cx.listener(|this, _, window, cx| {
                this.closed_banner = this
                    .banner
                    .as_ref()
                    .map(|banner| banner.lines.clone())
                    .unwrap_or_default();
                // The banner goes away with its button.
                window.focus(&this.list_focus, cx);
                cx.notify();
            }))
            .child(
                Icon::new(IconName::Close)
                    .size(IconSize::Custom(rems(12. / 16.)))
                    .color(Color::Muted),
            );
        let strip = ZBanner::new(Tone::Warn, banner.message.clone())
            .title(banner.title.clone())
            .detail(banner.detail.clone())
            .strip()
            .action(review)
            .action(dismiss);
        Some(
            div()
                .flex_none()
                .debug_selector(|| "zenith-todo-banner".into())
                .child(strip)
                .into_any_element(),
        )
    }

    /// After a save, searches only the saved file and swaps its rows in place.
    fn rescan_buffer(&mut self, buffer: Entity<Buffer>, cx: &mut Context<Self>) {
        let buffer_id = buffer.entity_id();
        // A running scan may hold rows from before the save.
        if let Some(scan) = &mut self.scan {
            scan.saved.insert(buffer_id);
        }
        let in_scope = match self.scope {
            Scope::Project => true,
            Scope::CurrentFile => self.active_buffer(cx).as_ref() == Some(&buffer),
            // shortcut: git status may lag the save, so a newly changed file shows after Refresh; rescan on git events if that bites.
            Scope::ChangedFiles => buffer
                .read(cx)
                .project_path(cx)
                .is_some_and(|path| self.changed_paths(cx).contains(&path)),
        };
        if !in_scope {
            // An earlier save's search would put the rows back.
            self.buffer_tasks.remove(&buffer_id);
            self.items
                .retain(|item| item.buffer.entity_id() != buffer_id);
            // The rows index into `items`.
            self.rebuild_rows(cx);
            return;
        }
        let Ok(search) = self.search(Some(vec![buffer]), cx) else {
            return;
        };
        let task = cx.spawn(async move |this, cx| {
            let found = collect(search).await;
            let Ok(found) = this.update(cx, |_, cx| {
                found
                    .into_iter()
                    .filter_map(|(buffer, ranges)| Found::read(buffer, ranges, cx))
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            let new = cx
                .background_spawn(async move {
                    found.into_iter().flat_map(Found::items).collect::<Vec<_>>()
                })
                .await;
            this.update(cx, |this, cx| {
                let mut items: Vec<TodoItem> = std::mem::take(&mut this.items)
                    .into_iter()
                    .filter(|item| item.buffer.entity_id() != buffer_id)
                    .collect();
                items.extend(new);
                if this.scan.is_some() {
                    // The scan goes on: only this file's rows change.
                    sort_items(&mut items);
                    this.items = items;
                    this.apply_blame_to(Some(&HashSet::from([buffer_id])), cx);
                    this.rebuild_rows(cx);
                } else {
                    let (limit_reached, message) = (this.limit_reached, this.message.clone());
                    this.finish(items, limit_reached, message, cx);
                }
                this.buffer_tasks.remove(&buffer_id);
            })
            .log_err();
        });
        self.buffer_tasks.insert(buffer_id, task);
    }

    fn finish(
        &mut self,
        mut items: Vec<TodoItem>,
        limit_reached: bool,
        message: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        sort_items(&mut items);
        self.items = items;
        self.limit_reached = limit_reached;
        self.message = message;
        self.scan = None;
        if self.message.is_none() {
            let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
            let now = OffsetDateTime::now_utc().to_offset(offset);
            self.updated = Some(time_format::format_time(now).into());
        }
        // First, so that files past the cap lose their authors.
        self.refresh_blame(cx);
        self.apply_blame(cx);
        self.rebuild_rows(cx);
    }

    /// Fills each item's author and time from blame taken at the buffer's current version.
    fn apply_blame(&mut self, cx: &App) {
        self.apply_blame_to(None, cx);
    }

    /// The same for the items of `files` only; `None` is every file.
    fn apply_blame_to(&mut self, files: Option<&HashSet<EntityId>>, cx: &App) {
        let now = unix_now();
        for item in &mut self.items {
            if files.is_some_and(|files| !files.contains(&item.buffer.entity_id())) {
                continue;
            }
            let buffer = item.buffer.read(cx);
            item.blame = self
                .blame
                .get(&item.buffer.entity_id())
                .filter(|blame| blame.version == buffer.version())
                .and_then(|blame| blame.entries.as_deref())
                // `item.row` is from the last scan; the text may have moved since.
                .map(|entries| line_blame(entries, item.anchor.to_point(buffer).row, now));
        }
    }

    /// Stores one file's blame and puts it on that file's items.
    fn deliver_blame(&mut self, buffer: &Entity<Buffer>, blame: FileBlame, cx: &App) {
        let buffer_id = buffer.entity_id();
        self.blame.insert(buffer_id, blame);
        self.apply_blame_to(Some(&HashSet::from([buffer_id])), cx);
        let authors = self
            .items
            .iter()
            .filter(|item| item.buffer.entity_id() == buffer_id)
            .filter_map(|item| item.blame.as_ref().map(|(author, _)| author.clone()));
        self.authors.extend(authors);
    }

    fn collect_authors(&mut self) {
        self.authors = self
            .items
            .iter()
            .filter_map(|item| item.blame.as_ref().map(|(author, _)| author.clone()))
            .collect();
    }

    /// Whether the rows do not depend on authors and ages.
    fn unfiltered_by_blame(&self) -> bool {
        self.author_filter.is_none() && self.age_filter == Age::Any
    }

    /// Blames, one file after another in the background, those of the first `BLAME_FILES`
    /// result files whose blame is missing or older than the buffer. Nothing runs while the
    /// panel is hidden.
    fn refresh_blame(&mut self, cx: &mut Context<Self>) {
        self.blame_task = Task::ready(());
        self.blamed_files.clear();
        self.blame_capped = false;
        let mut stale = Vec::new();
        for item in &self.items {
            let buffer_id = item.buffer.entity_id();
            if self.blamed_files.contains(&buffer_id) {
                continue;
            }
            if self.blamed_files.len() == BLAME_FILES {
                self.blame_capped = true;
                break;
            }
            self.blamed_files.insert(buffer_id);
            if self.blame.get(&buffer_id).is_none_or(|blame| {
                blame.outdated || blame.version != item.buffer.read(cx).version()
            }) {
                stale.push(item.buffer.clone());
            }
        }
        self.blame
            .retain(|buffer_id, _| self.blamed_files.contains(buffer_id));
        // A running scan blames when it ends.
        self.blaming = !stale.is_empty() && self.active && self.scan.is_none();
        if !self.blaming {
            return;
        }
        let project = self.project.clone();
        self.blame_task = cx.spawn(async move |this, cx| {
            // Who you are, before the first authors arrive.
            let Ok(me) = this.update(cx, |this, _| this.me.clone()) else {
                return;
            };
            let me = match me {
                Some(me) => me,
                None => {
                    let committer = get_git_committer(cx).await;
                    let me = Me {
                        name: committer.name,
                        mail: committer.email,
                    };
                    if this
                        .update(cx, |this, _| this.me = Some(me.clone()))
                        .is_err()
                    {
                        return;
                    }
                    me
                }
            };
            let mut rebuilt: Option<Instant> = None;
            for buffer in stale {
                let request = cx.update(|cx| {
                    // Trust is asked for each file, so that taking it away ends the pass.
                    let worktree_id = buffer.read(cx).file().map(|file| file.worktree_id(cx));
                    if !worktree_id.is_some_and(|id| worktree_trusted(&project, id, cx)) {
                        return None;
                    }
                    let version = buffer.read(cx).version();
                    let in_repository = project
                        .read(cx)
                        .git_store()
                        .read(cx)
                        .repository_and_path_for_buffer_id(buffer.read(cx).remote_id(), cx)
                        .is_some();
                    let blame = if in_repository && buffer.read(cx).len() <= MAX_BLAME_BYTES {
                        project.update(cx, |project, cx| project.blame_buffer(&buffer, None, cx))
                    } else {
                        Task::ready(Ok(None))
                    };
                    Some((version, blame))
                });
                let Some((version, blame)) = request else {
                    // Still due: the next pass asks again. No authors are awaited meanwhile.
                    let skipped = this.update(cx, |this, _| {
                        this.blamed_files.remove(&buffer.entity_id());
                    });
                    if skipped.is_err() {
                        return;
                    }
                    continue;
                };
                let entries = match blame.await.log_err().flatten() {
                    Some(blame) => {
                        let me = me.clone();
                        Some(
                            cx.background_spawn(async move { prepare_blame(blame.entries, &me) })
                                .await,
                        )
                    }
                    None => None,
                };
                let updated = this.update(cx, |this, cx| {
                    let blame = FileBlame {
                        version,
                        entries,
                        outdated: false,
                    };
                    this.deliver_blame(&buffer, blame, cx);
                    if this.unfiltered_by_blame() {
                        cx.notify();
                        return;
                    }
                    let now = cx.background_executor().now();
                    if rebuilt.is_none_or(|at| now - at >= SHOW_EVERY) {
                        rebuilt = Some(now);
                        this.rebuild_rows(cx);
                    }
                });
                if updated.is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.blaming = false;
                if this.unfiltered_by_blame() {
                    this.collect_authors();
                    cx.notify();
                } else {
                    this.rebuild_rows(cx);
                }
            })
            .ok();
        });
    }

    fn set_author_filter(&mut self, author: Option<SharedString>, cx: &mut Context<Self>) {
        self.author_filter = author;
        self.rebuild_rows(cx);
    }

    fn set_age_filter(&mut self, age: Age, cx: &mut Context<Self>) {
        self.age_filter = age;
        self.rebuild_rows(cx);
    }

    fn set_text_filter(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text_filter = text.to_lowercase();
        self.rebuild_rows(cx);
    }

    fn toggle_pattern(&mut self, label: SharedString, cx: &mut Context<Self>) {
        // A marker with no items reads as off and has nothing to switch.
        if !self.items.iter().any(|item| item.pattern == label) {
            return;
        }
        if !self.hidden_patterns.remove(&label) {
            self.hidden_patterns.insert(label);
        }
        self.rebuild_rows(cx);
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.author_filter = None;
        self.age_filter = Age::Any;
        self.hidden_patterns.clear();
        self.text_filter.clear();
        self.filter
            .update(cx, |filter, cx| filter.set_text("", window, cx));
        window.focus(&self.list_focus, cx);
        // The whole list again, from its start.
        self.selected = Some(0);
        self.selected_id = None;
        self.rebuild_rows(cx);
    }

    /// Indices of the items that pass every filter.
    fn filtered(&self) -> Vec<usize> {
        let now = unix_now();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                !self.hidden_patterns.contains(&item.pattern)
                    && (self.text_filter.is_empty()
                        || item.display.to_lowercase().contains(&self.text_filter))
                    && passes_filters(
                        item.blame.as_ref(),
                        self.author_filter.as_deref(),
                        self.age_filter,
                        now,
                    )
            })
            .map(|(ix, _)| ix)
            .collect()
    }

    fn file_count<'a>(items: impl Iterator<Item = &'a TodoItem>) -> usize {
        items.map(|item| &item.path).collect::<HashSet<_>>().len()
    }

    fn summary(&self) -> String {
        // Counts of nothing would read as a finished scan.
        if self.stopped && self.items.is_empty() {
            return "Scan stopped".to_string();
        }
        summary_text(
            self.visible.len(),
            Self::file_count(self.visible.iter().map(|&ix| &self.items[ix])),
            self.limit_reached,
            self.scan.is_some(),
            self.message.as_deref(),
        )
    }

    /// The text beside Refresh.
    fn status_text(&self) -> Option<String> {
        // Current File rescans on every tab change and would flicker.
        let scan = self
            .scan
            .as_ref()
            .filter(|_| self.scope != Scope::CurrentFile);
        if let Some(scan) = scan {
            // While the block says it, the toolbar does not: it is announced once.
            (!scan.first).then(|| scanning_text(scan.files))
        } else if self.stopped {
            Some("Scan stopped".to_string())
        } else if self.limit_reached {
            Some(self.summary())
        } else {
            self.updated
                .as_ref()
                .map(|time| format!("Updated {time} on save"))
        }
    }

    fn rebuild_rows(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.rebuilds += 1;
        }
        self.visible = self.filtered();
        self.collect_authors();
        let mut counts: HashMap<&SharedString, usize> = HashMap::new();
        for item in &self.items {
            *counts.entry(&item.pattern).or_default() += 1;
        }
        self.switches = switch_labels(
            &TodoSettings::get_global(cx).patterns,
            counts.keys().copied(),
        )
        .into_iter()
        .map(|label| {
            let count = counts.get(&label).copied().unwrap_or_default();
            (label, count)
        })
        .collect();
        let mut rows = Vec::new();
        for (key, indices) in self.groups() {
            rows.push(Row::Group(key.clone(), indices.len()));
            if !self.collapsed.contains(&key) {
                rows.extend(indices.into_iter().map(Row::Item));
            }
        }
        self.rows = rows;
        // The selection stays on its row. Where that row is gone, it stays at its place.
        let last = self.rows.len().saturating_sub(1);
        let same = self.selected_id.as_ref().and_then(|id| self.find(id, cx));
        self.selected = Some(same.unwrap_or_else(|| self.selected.map_or(0, |ix| ix.min(last))));
        // Its row may come back: to an empty list, or once the authors of its file are read.
        // A first scan's early batches do not have it yet; the end of the scan or Stop pins it.
        let first = self.scan.as_ref().is_some_and(|scan| scan.first);
        if same.is_some() || !(self.rows.is_empty() || first || self.awaits_authors(cx)) {
            self.selected_id = self.selected.and_then(|ix| self.row_id(ix));
        }
        cx.notify();
    }

    /// Whether the author or age filter hides the selected row only because its file has no
    /// authors for the text as it is now.
    fn awaits_authors(&self, cx: &App) -> bool {
        if self.author_filter.is_none() && self.age_filter == Age::Any {
            return false;
        }
        let Some(id) = &self.selected_id else {
            return false;
        };
        self.items.iter().any(|item| {
            let same = match id {
                RowId::Group(key) => self.group_key(item) == key,
                RowId::Item(buffer, _) => item.buffer == *buffer,
            };
            let buffer_id = item.buffer.entity_id();
            // A file past the cap never gets authors, so nothing is awaited for it.
            same && self.blamed_files.contains(&buffer_id)
                && self
                    .blame
                    .get(&buffer_id)
                    .is_none_or(|blame| blame.version != item.buffer.read(cx).version())
        })
    }

    fn row_id(&self, ix: usize) -> Option<RowId> {
        Some(match self.rows.get(ix)? {
            Row::Group(key, _) => RowId::Group(key.clone()),
            Row::Item(ix) => {
                let item = &self.items[*ix];
                RowId::Item(item.buffer.clone(), item.anchor)
            }
        })
    }

    fn find(&self, id: &RowId, cx: &App) -> Option<usize> {
        match id {
            RowId::Group(key) => self
                .rows
                .iter()
                .position(|row| matches!(row, Row::Group(group, _) if group == key)),
            // A scan makes new anchors, so their places in the text are compared.
            RowId::Item(buffer, anchor) => {
                let snapshot = buffer.read(cx).snapshot();
                let point = anchor.to_point(&snapshot);
                self.rows.iter().position(|row| match row {
                    Row::Item(ix) => {
                        let item = &self.items[*ix];
                        item.buffer == *buffer && item.anchor.to_point(&snapshot) == point
                    }
                    Row::Group(..) => false,
                })
            }
        }
    }

    fn toggle_node(&mut self, key: SharedString, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
        self.rebuild_rows(cx);
    }

    fn expand_all(&mut self, _: &ExpandAll, _: &mut Window, cx: &mut Context<Self>) {
        self.collapsed.clear();
        self.rebuild_rows(cx);
    }

    fn collapse_all(&mut self, _: &CollapseAll, _: &mut Window, cx: &mut Context<Self>) {
        self.collapsed = self.groups().into_keys().collect();
        self.rebuild_rows(cx);
    }

    fn set_group_by(&mut self, group_by: GroupBy, cx: &mut Context<Self>) {
        self.group_by = group_by;
        self.collapsed.clear();
        self.rebuild_rows(cx);
    }

    /// The list's keys. The crate does not depend on `menu`, so they are read here and not as
    /// the `menu` actions the keymap names.
    fn row_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.list_focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        let selected = self.selected.unwrap_or(0);
        let last = self.rows.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "up" if !self.rows.is_empty() => self.select(selected.saturating_sub(1), cx),
            "down" if !self.rows.is_empty() => self.select((selected + 1).min(last), cx),
            "left" => self.select_parent(cx),
            "right" => self.select_child(cx),
            "enter" => self.activate(selected, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Escape: hand the keyboard back to the editor.
    fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| workspace.focus_center_pane(window, cx));
        }
    }

    /// Left: an item goes to its group, an open group closes.
    fn select_parent(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.selected.filter(|&ix| ix < self.rows.len()) else {
            return;
        };
        match self.rows[ix].clone() {
            Row::Group(key, _) => {
                self.select(ix, cx);
                if self.collapsed.insert(key) {
                    self.rebuild_rows(cx);
                }
            }
            Row::Item(_) => {
                if let Some(group) = self.rows[..ix]
                    .iter()
                    .rposition(|row| matches!(row, Row::Group(..)))
                {
                    self.select(group, cx);
                }
            }
        }
    }

    /// Right: a closed group opens.
    fn select_child(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else {
            return;
        };
        if let Some(Row::Group(key, _)) = self.rows.get(ix).cloned() {
            self.select(ix, cx);
            if self.collapsed.remove(&key) {
                self.rebuild_rows(cx);
            }
        }
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = Some(ix);
        self.selected_id = self.row_id(ix);
        self.scroll_handle
            .scroll_to_item(ix, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Selects and opens the next or previous item row after the selection.
    fn step_item(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.selected.unwrap_or(0);
        let target = if forward {
            (from + 1..self.rows.len()).find(|&ix| matches!(self.rows[ix], Row::Item(_)))
        } else {
            (0..from)
                .rev()
                .find(|&ix| matches!(self.rows[ix], Row::Item(_)))
        };
        if let Some(ix) = target {
            self.activate(ix, window, cx);
        }
    }

    /// Click: a node toggles, an item is selected and opened.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select(ix, cx);
        match self.rows.get(ix).cloned() {
            Some(Row::Group(key, _)) => self.toggle_node(key, cx),
            Some(Row::Item(item_ix)) => {
                if let Some(item) = self.items.get(item_ix) {
                    self.open(item.buffer.clone(), item.anchor, window, cx);
                }
            }
            None => {}
        }
    }

    /// Plain text of a row.
    fn row_text(&self, row: &Row) -> String {
        match row {
            Row::Group(key, count) => {
                format!("{} {}", group_name(key, self.group_by), items_label(*count))
            }
            Row::Item(ix) => {
                let item = &self.items[*ix];
                format!("{} {}", item.row + 1, item.text)
            }
        }
    }

    /// What a screen reader hears.
    fn row_label(&self, row: &Row, cx: &App) -> String {
        match row {
            Row::Group(key, count) if self.group_by == GroupBy::File => {
                let name = group_name(key, self.group_by);
                let path = self.file_path(key, cx).unwrap_or_else(|| key.clone());
                let items = items_label(*count);
                // At the root of the project the path is the name.
                if path == name {
                    format!("{name}, {items}")
                } else {
                    format!("{name}, {path}, {items}")
                }
            }
            Row::Group(..) => self.row_text(row),
            Row::Item(ix) => {
                let item = &self.items[*ix];
                let marker = display_label(&item.pattern);
                let mut label = format!(
                    "{}: {}, line {}",
                    marker.trim_end_matches(':'),
                    item.display,
                    item.row + 1
                );
                if self.group_by == GroupBy::Pattern {
                    label = format!("{label}, {}", item.path);
                }
                if let Some((author, time)) = &item.blame {
                    let (days, stale) = age_days(*time, unix_now());
                    let age = plural(days as usize, "day", "days");
                    let stale = if stale { ", stale" } else { "" };
                    label = format!("{label}, {author}, {age} old{stale}");
                }
                label
            }
        }
    }

    fn open(&self, buffer: Entity<Buffer>, anchor: Anchor, window: &mut Window, cx: &mut App) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        workspace.update(cx, |workspace, cx| {
            let editor = workspace
                .open_project_item::<Editor>(None, buffer, true, true, true, true, window, cx);
            editor.update(cx, |editor, cx| {
                let multibuffer_snapshot = editor.buffer().read(cx).snapshot(cx);
                let Some(anchor) = multibuffer_snapshot.anchor_in_buffer(anchor) else {
                    return;
                };
                editor.change_selections(
                    SelectionEffects::scroll(Autoscroll::center()).unfold(),
                    window,
                    cx,
                    |selections| selections.select_ranges([anchor..anchor]),
                );
            });
        });
    }

    /// Item indices per group, in item order (path, then line).
    fn groups(&self) -> BTreeMap<SharedString, Vec<usize>> {
        let mut groups: BTreeMap<SharedString, Vec<usize>> = BTreeMap::new();
        for &ix in &self.visible {
            let item = &self.items[ix];
            groups
                .entry(self.group_key(item).clone())
                .or_default()
                .push(ix);
        }
        groups
    }

    fn group_key<'a>(&self, item: &'a TodoItem) -> &'a SharedString {
        match self.group_by {
            GroupBy::File => &item.path,
            GroupBy::Pattern => &item.pattern,
        }
    }
}

/// A group's heading: the file name for files, the marker for patterns.
fn group_name(key: &str, group_by: GroupBy) -> String {
    match group_by {
        GroupBy::File => Path::new(key).file_name().map_or_else(
            || key.to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        GroupBy::Pattern => key.to_string(),
    }
}

type Matches = Vec<(Entity<Buffer>, Vec<Range<Anchor>>)>;

/// Every match of `search`, for one saved file.
async fn collect(search: SearchResults<SearchResult>) -> Matches {
    let SearchResults { task_handle, rx } = search;
    // Dropping the handle ends the search.
    let _search = task_handle;
    let mut found = Vec::new();
    while let Ok(result) = rx.recv().await {
        if let SearchResult::Buffer { buffer, ranges } = result {
            found.push((buffer, ranges));
        }
    }
    found
}

fn sort_items(items: &mut [TodoItem]) {
    items.sort_by(|a, b| a.path.cmp(&b.path).then(a.row.cmp(&b.row)));
}

/// A file's matches and what its rows need: read on the main thread, turned into rows in the
/// background.
struct Found {
    buffer: Entity<Buffer>,
    snapshot: BufferSnapshot,
    ranges: Vec<Range<Anchor>>,
    path: SharedString,
    relative: SharedString,
}

impl Found {
    fn read(buffer: Entity<Buffer>, ranges: Vec<Range<Anchor>>, cx: &App) -> Option<Self> {
        let snapshot = buffer.read(cx).snapshot();
        let file = buffer.read(cx).file()?;
        let path: SharedString = file.full_path(cx).to_string_lossy().into_owned().into();
        let mut relative: SharedString =
            file.path().display(file.path_style(cx)).into_owned().into();
        // A file opened on its own is the root of its worktree.
        if relative.is_empty() {
            relative = path.clone();
        }
        Some(Self {
            buffer,
            snapshot,
            ranges,
            path,
            relative,
        })
    }

    fn items(self) -> Vec<TodoItem> {
        let Self {
            buffer,
            snapshot,
            ranges,
            path,
            relative,
        } = self;
        ranges
            .into_iter()
            .filter_map(|range| {
                // The marker was deleted since the search.
                if range.start.to_offset(&snapshot) == range.end.to_offset(&snapshot) {
                    return None;
                }
                let point = range.start.to_point(&snapshot);
                if snapshot.line_len(point.row) as usize > MAX_LINE_BYTES {
                    return None;
                }
                let line: String = snapshot
                    .text_for_range(
                        Point::new(point.row, 0)
                            ..Point::new(point.row, snapshot.line_len(point.row)),
                    )
                    .collect();
                let prefix = line.get(..point.column as usize).unwrap_or_default();
                if !is_comment(&snapshot, range.start.to_offset(&snapshot), prefix) {
                    return None;
                }
                let matched: String = snapshot.text_for_range(range.clone()).collect();
                let end = range.end.to_point(&snapshot).column;
                let display = display_text(&line, point.column as usize, end as usize);
                Some(TodoItem {
                    relative: relative.clone(),
                    display: display.into(),
                    buffer: buffer.clone(),
                    path: path.clone(),
                    anchor: range.start,
                    row: point.row,
                    pattern: pattern_label(&matched),
                    text: line.trim().to_string().into(),
                    blame: None,
                })
            })
            .collect()
    }
}

const READING_AUTHORS: &str = "Reading authors…";

const SCAN_NOTE: &str =
    "Respects .gitignore and file_scan_exclusions. Results appear as files finish.";
const SCAN_NOTE_CODE: &str = "file_scan_exclusions";

/// "Scanning 1,204 files"; no number while the worktrees report none.
fn scanning_text(files: usize) -> String {
    match files {
        0 => "Scanning…".to_string(),
        1 => "Scanning 1 file".to_string(),
        _ => format!(
            "Scanning {} files",
            ui::utils::format_number_with_commas(files as u128)
        ),
    }
}

fn scan_head(files: usize) -> impl IntoElement {
    let text = scanning_text(files);
    h_flex()
        .id("zenith-todo-scan-head")
        .debug_selector(|| "zenith-todo-scan-head".into())
        .role(Role::Status)
        .aria_label(text.clone())
        .flex_none()
        .gap(px(8.))
        .child(Spinner::new("Scanning").size(px(15.)))
        .child(
            Label::new(text)
                .size(LabelSize::Custom(T::FS_BASE))
                .weight(FontWeight::SEMIBOLD),
        )
}

fn scan_bar(files: usize) -> impl IntoElement {
    div()
        .flex_none()
        .debug_selector(|| "zenith-todo-scan-bar".into())
        .child(Progress::indeterminate(
            "zenith-todo-progress",
            scanning_text(files),
        ))
}

/// Says that the files past the cap have no author.
fn cap_notice(cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .id("zenith-todo-cap")
        .debug_selector(|| "zenith-todo-cap".into())
        .role(Role::Status)
        .aria_label(CAP_NOTICE)
        .flex_none()
        .h(rems(30. / 16.))
        .px(px(12.))
        .items_center()
        .border_t_1()
        .border_color(T::separator_for(cx.theme()))
        .child(small(CAP_NOTICE))
}

fn scan_note(cx: &App) -> impl IntoElement + use<> {
    let font = theme::theme_settings(cx).buffer_font(cx).family.clone();
    let code = SCAN_NOTE
        .find(SCAN_NOTE_CODE)
        .map(|start| (start..start + SCAN_NOTE_CODE.len(), font));
    div()
        .id("zenith-todo-scan-note")
        .role(Role::Label)
        .aria_label(SCAN_NOTE)
        .flex_none()
        .text_size(T::FS_SMALL)
        .text_color(cx.theme().colors().text_muted)
        .child(StyledText::new(SCAN_NOTE).with_font_family_overrides(code))
}

/// Board 33: the fixed columns of an item row.
const TAG_WIDTH: f32 = 62.;
const AUTHOR_WIDTH: f32 = 150.;
const AGE_WIDTH: f32 = 104.;
const LINE_WIDTH: f32 = 56.;
/// The item text never gets narrower than this.
const TEXT_MIN_WIDTH: f32 = 80.;
/// A row at least this wide draws every column: the fixed parts (458 px) and 120 px of text.
const AUTHOR_FROM_WIDTH: f32 = 578.;
/// Below `AUTHOR_FROM_WIDTH` the author goes first; below this the age goes too.
const AGE_FROM_WIDTH: f32 = AUTHOR_FROM_WIDTH - AUTHOR_WIDTH - 8.;

const SCOPES: [(Scope, &str); 3] = [
    (Scope::CurrentFile, "Current File"),
    (Scope::Project, "Project"),
    (Scope::ChangedFiles, "Changed Files"),
];
const GROUPS: [(GroupBy, &str); 2] = [(GroupBy::File, "File"), (GroupBy::Pattern, "Pattern")];

/// A cut item's tooltip holds up to this many characters of it.
const TOOLTIP_CHARS: usize = 400;

/// The tooltip of an item's text: the whole of it where the row cut it, else nothing.
fn cut_text_tooltip(
    layout: TextLayout,
    text: SharedString,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| {
        if layout.text().as_str() == &*text {
            return cx.new(|_| gpui::Empty).into();
        }
        let shown: SharedString = match text.char_indices().nth(TOOLTIP_CHARS) {
            Some((end, _)) => format!("{}…", text.get(..end).unwrap_or_default()).into(),
            None => text.clone(),
        };
        ZTooltip::text(shown)(window, cx)
    }
}

/// The text and clock colours of a stale age, against the fill the row is drawn on.
fn stale_colors(warning: Hsla, panel: Hsla, selected_fill: Option<Hsla>) -> (Hsla, Hsla) {
    let under = selected_fill.map_or(panel, |fill| T::composite(fill, panel));
    (
        T::readable_on(warning, under),
        T::readable_on_min(warning, under, T::MIN_ICON_CONTRAST),
    )
}

fn small(text: impl Into<SharedString>) -> Label {
    Label::new(text)
        .size(LabelSize::Custom(T::FS_SMALL))
        .color(Color::Muted)
}

/// Board 33's 18 px round initials. The author's name picks one of the board's three fills.
fn avatar(author: &str, theme: &Theme) -> Option<AnyElement> {
    if author == NOT_COMMITTED {
        return None;
    }
    let initials = zenith_ui::avatar::initials(&[author])?;
    let fills = [
        theme.colors().text_accent,
        T::agent_for(theme),
        theme.status().success,
    ];
    // Yours is always the first fill, the board's blue.
    let pick = if author == YOU {
        0
    } else {
        author.bytes().map(usize::from).sum::<usize>() % fills.len()
    };
    Some(
        h_flex()
            .debug_selector(|| "zenith-todo-avatar".into())
            .flex_none()
            .justify_center()
            .size(px(18.))
            .rounded_full()
            .bg(fills[pick])
            .child(
                Label::new(initials)
                    .size(LabelSize::Custom(T::FS_PILL))
                    .weight(FontWeight::BOLD)
                    .color(Color::Custom(T::bg_ring_for(theme))),
            )
            .into_any_element(),
    )
}

impl TodoPanel {
    /// Board 33's 34 px toolbar.
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = cx.weak_entity();
        let scope = Segmented::new(
            "zenith-todo-scope",
            "Scope",
            SCOPES.map(|(_, label)| label),
            SCOPES
                .iter()
                .position(|(scope, _)| *scope == self.scope)
                .unwrap_or_default(),
        )
        .check()
        .wrap()
        .on_select({
            let panel = panel.clone();
            move |index, _, cx| {
                let Some(&(scope, _)) = SCOPES.get(index) else {
                    return;
                };
                panel
                    .update(cx, |panel, cx| {
                        if panel.scope != scope {
                            panel.set_scope(scope, cx);
                        }
                    })
                    .log_err();
            }
        });
        let group_by = Segmented::new(
            "zenith-todo-group-by",
            "Group by",
            GROUPS.map(|(_, label)| label),
            GROUPS
                .iter()
                .position(|(group, _)| *group == self.group_by)
                .unwrap_or_default(),
        )
        .check()
        .wrap()
        .on_select(move |index, _, cx| {
            let Some(&(group_by, _)) = GROUPS.get(index) else {
                return;
            };
            panel
                .update(cx, |panel, cx| {
                    if panel.group_by != group_by {
                        panel.set_group_by(group_by, cx);
                    }
                })
                .log_err();
        });
        h_flex()
            .id("zenith-todo-toolbar")
            .debug_selector(|| "zenith-todo-header".into())
            .role(Role::Toolbar)
            .aria_label("TODO toolbar")
            .min_h(rems(34. / 16.))
            .flex_none()
            .px(px(10.))
            .py(px(2.))
            .gap(px(6.))
            .items_center()
            .border_t_1()
            .border_b_1()
            .border_color(T::separator_for(cx.theme()))
            // A side dock is narrower than the controls: they wrap, so that all are in sight.
            .flex_wrap()
            // With the rails on, the dock's tab row carries the title.
            .when(!cx.has_global::<RailsActive>(), |this| {
                this.child(
                    Label::new("TODO")
                        .size(LabelSize::Custom(T::FS_HEAD))
                        .weight(FontWeight::SEMIBOLD),
                )
            })
            .child(scope)
            .child(group_by)
            .child(self.render_author_filter(cx))
            .child(self.render_age_filter(cx))
            .child(
                h_flex()
                    .ml_auto()
                    .min_w_0()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(6.))
                    .when_some(self.status_text(), |this, text| {
                        this.child(
                            div()
                                .id("zenith-todo-status")
                                .role(Role::Status)
                                .aria_label(text.clone())
                                .min_w_0()
                                .child(small(text)),
                        )
                    })
                    // The first scan has its Stop under the rows.
                    .when(
                        self.scan.as_ref().is_some_and(|scan| !scan.first)
                            && self.scope != Scope::CurrentFile,
                        |this| this.child(self.render_stop(cx)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(|| "zenith-todo-refresh".into())
                            .child(
                                ZButton::secondary("zenith-todo-refresh", "Refresh")
                                    .icon(IconName::RotateCw)
                                    .on_click({
                                        let panel = cx.weak_entity();
                                        move |_, _, cx| {
                                            panel
                                                .update(cx, |panel, cx| panel.refresh(cx))
                                                .log_err();
                                        }
                                    }),
                            ),
                    ),
            )
    }

    fn render_stop(&self, cx: &mut Context<Self>) -> AnyElement {
        let panel = cx.weak_entity();
        h_flex()
            .flex_none()
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "zenith-todo-stop".into())
                    .child(
                        ZButton::secondary("zenith-todo-stop", "Stop")
                            .icon(IconName::Stop)
                            .on_click(move |_, window, cx| {
                                panel
                                    .update(cx, |panel, cx| panel.stop_scan(window, cx))
                                    .log_err();
                            }),
                    ),
            )
            .into_any_element()
    }

    /// The author menu's entries, `None` for Anyone: then you, the other authors seen in the
    /// results, and uncommitted lines.
    fn author_entries(&self) -> Vec<Option<SharedString>> {
        let mut authors = self.authors.clone();
        let uncommitted = authors.remove(NOT_COMMITTED);
        let you = self.me.as_ref().is_some_and(Me::is_known);
        if you {
            authors.remove(YOU);
        }
        std::iter::once(None)
            .chain(you.then(|| Some(SharedString::from(YOU))))
            .chain(authors.into_iter().map(Some))
            .chain(uncommitted.then(|| Some(NOT_COMMITTED.into())))
            .collect()
    }

    fn render_author_filter(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let authors = self.author_entries();
        let selected = self.author_filter.clone();
        let value = selected.clone().unwrap_or_else(|| "Anyone".into());
        let panel = cx.weak_entity();
        PopoverMenu::new("zenith-todo-author-menu")
            .anchor(Corner::TopLeft)
            .trigger(
                Select::new("zenith-todo-author", "Filter by author", value)
                    .toolbar()
                    .prefix("Author:"),
            )
            .menu(move |window, cx| {
                let (authors, selected, panel) = (authors.clone(), selected.clone(), panel.clone());
                Some(ContextMenu::build(window, cx, move |menu, _, _| {
                    let mut menu = menu
                        .fixed_width(px(196.).into())
                        .header("Author (git blame)");
                    for author in authors {
                        let label = author.clone().unwrap_or_else(|| "Anyone".into());
                        let panel = panel.clone();
                        menu = menu.toggleable_entry(
                            label,
                            author == selected,
                            IconPosition::Start,
                            None,
                            move |_, cx| {
                                panel
                                    .update(cx, |panel, cx| {
                                        panel.set_author_filter(author.clone(), cx)
                                    })
                                    .log_err();
                            },
                        );
                    }
                    menu
                }))
            })
    }

    fn render_age_filter(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.age_filter;
        let panel = cx.weak_entity();
        PopoverMenu::new("zenith-todo-age-menu")
            .anchor(Corner::TopLeft)
            .trigger(
                Select::new("zenith-todo-age", "Filter by age", selected.label())
                    .toolbar()
                    .prefix("Age:"),
            )
            .menu(move |window, cx| {
                let panel = panel.clone();
                Some(ContextMenu::build(window, cx, move |menu, _, _| {
                    let mut menu = menu.fixed_width(px(196.).into()).header("Age");
                    for (age, label) in Age::MENU {
                        let panel = panel.clone();
                        menu = menu.toggleable_entry(
                            label,
                            age == selected,
                            IconPosition::Start,
                            None,
                            move |_, cx| {
                                panel
                                    .update(cx, |panel, cx| panel.set_age_filter(age, cx))
                                    .log_err();
                            },
                        );
                    }
                    menu
                }))
            })
    }

    /// Board 33's 36 px row: a switch per marker and the text filter.
    fn render_patterns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let switches: Vec<_> = self
            .switches
            .iter()
            .cloned()
            .map(|(label, count)| {
                let on = count > 0 && !self.hidden_patterns.contains(&label);
                let selector = format!("zenith-todo-pattern-{label}");
                let id = SharedString::from(selector.clone());
                let name = display_label(&label);
                let colour = marker_colour(colour_class(&label), cx.theme());
                let panel = cx.weak_entity();
                div().flex_none().debug_selector(move || selector).child(
                    ToolSwitch::new(id, on)
                        .swatch(colour)
                        .label(name)
                        .count(count)
                        .on_toggle(move |_, _, cx| {
                            panel
                                .update(cx, |panel, cx| panel.toggle_pattern(label.clone(), cx))
                                .log_err();
                        }),
                )
            })
            .collect();
        h_flex()
            .id("zenith-todo-patterns")
            .debug_selector(|| "zenith-todo-patterns".into())
            .role(Role::Group)
            .aria_label("Pattern filter")
            .min_h(rems(36. / 16.))
            .flex_none()
            .px(px(10.))
            .py(px(4.))
            .gap(px(6.))
            .border_b_1()
            .border_color(T::separator_for(cx.theme()))
            .flex_wrap()
            .children(switches)
            .child(
                div()
                    .flex_none()
                    .ml_auto()
                    .w(px(220.))
                    .max_w_full()
                    .debug_selector(|| "zenith-todo-filter".into())
                    .child(self.filter.clone()),
            )
    }

    /// The path a file row shows: inside the worktree, or with its name when there are several.
    fn file_path(&self, key: &SharedString, cx: &App) -> Option<SharedString> {
        // Items are sorted by path.
        let ix = self.items.partition_point(|item| item.path < *key);
        let item = self.items.get(ix).filter(|item| item.path == *key)?;
        let several = self.project.read(cx).visible_worktrees(cx).count() > 1;
        Some(if several {
            item.path.clone()
        } else {
            item.relative.clone()
        })
    }

    /// One 24 px slot of the list.
    fn render_row(&self, ix: usize, width: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let row = self.rows[ix].clone();
        let selected = self.selected == Some(ix);
        let element = tool_row(("zenith-todo-row", ix), selected, cx)
            .role(Role::TreeItem)
            .aria_label(self.row_label(&row, cx))
            .when(selected, |row| row.aria_active_descendant())
            .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)));
        let muted = tool_row_muted(selected, cx);
        match row {
            Row::Group(key, count) => {
                let file = self.group_by == GroupBy::File;
                let icon = file
                    .then(|| FileIcons::get_icon(Path::new(key.as_ref()), cx))
                    .flatten()
                    .map(|path| Icon::from_path(path).size(IconSize::Small));
                let path = file.then(|| self.file_path(&key, cx)).flatten();
                let expanded = !self.collapsed.contains(&key);
                let tint = T::bg_ring_for(cx.theme()).opacity(0.45);
                // The tint spans the panel; the selection is inset by 6 px.
                let element = element
                    .aria_expanded(expanded)
                    .map(|row| {
                        if selected {
                            row.px(px(4.))
                        } else {
                            row.px(px(10.)).rounded_none().bg(tint)
                        }
                    })
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(move || format!("zenith-todo-chevron-{ix}"))
                            .child(tool_chevron(expanded)),
                    )
                    .children(icon)
                    .child(
                        Label::new(group_name(&key, self.group_by))
                            .size(LabelSize::Custom(T::FS_BASE))
                            .weight(FontWeight::SEMIBOLD),
                    )
                    .when_some(path, |row, path| {
                        row.child(small(path).color(muted).truncate())
                    })
                    .child(Count::new(count).neutral());
                div()
                    .size_full()
                    .when(selected, |slot| slot.px(px(6.)))
                    .child(element)
                    .into_any_element()
            }
            Row::Item(item_ix) => {
                let todo = &self.items[item_ix];
                let theme = cx.theme();
                let mark = marker_colour(colour_class(&todo.pattern), theme);
                let wash = mark.opacity(0.16);
                let column = |name: &'static str, width: f32| {
                    h_flex()
                        .debug_selector(move || format!("zenith-todo-{name}-{ix}"))
                        .flex_none()
                        .w(px(width))
                };
                let tag = column("tag", TAG_WIDTH).child(
                    h_flex()
                        .h(rems(18. / 16.))
                        .px(px(6.))
                        .rounded(T::R_BADGE)
                        .bg(wash)
                        .child(
                            Label::new(display_label(&todo.pattern))
                                .size(LabelSize::Custom(T::FS_PILL))
                                .weight(FontWeight::SEMIBOLD)
                                .color(Color::Custom(T::readable_on_wash(theme, mark, wash))),
                        ),
                );
                let show_author = width >= px(AUTHOR_FROM_WIDTH);
                let show_age = width >= px(AGE_FROM_WIDTH);
                let author = show_author.then(|| {
                    column("author", AUTHOR_WIDTH).gap(px(6.)).when_some(
                        todo.blame.as_ref(),
                        |cell, (author, _)| {
                            cell.children(avatar(author, theme))
                                .child(small(author.clone()).color(muted).truncate())
                        },
                    )
                });
                let age = column("age", AGE_WIDTH).gap(px(4.)).when_some(
                    todo.blame.as_ref(),
                    |cell, (_, time)| {
                        let (days, stale) = age_days(*time, unix_now());
                        if !stale {
                            return cell.child(small(format!("{days} d")).color(muted));
                        }
                        // Stale is said by the clock and the word, not by the colour alone.
                        let colors = theme.colors();
                        let (text, clock) = stale_colors(
                            theme.status().warning,
                            colors.panel_background,
                            selected.then_some(colors.ghost_element_selected),
                        );
                        cell.child(
                            div()
                                .flex_none()
                                .debug_selector(move || format!("zenith-todo-stale-{ix}"))
                                .child(
                                    Icon::new(IconName::Clock)
                                        .size(IconSize::XSmall)
                                        .color(Color::Custom(clock)),
                                ),
                        )
                        .child(
                            small(format!("{days} d"))
                                .weight(FontWeight::SEMIBOLD)
                                .color(Color::Custom(text)),
                        )
                        .child(small("stale").color(Color::Custom(text)))
                    },
                );
                let age = show_age.then_some(age);
                let line = if self.group_by == GroupBy::Pattern {
                    // The path truncates before the text does; the line number stays.
                    h_flex()
                        .debug_selector(move || format!("zenith-todo-line-{ix}"))
                        .min_w(px(if show_age { LINE_WIDTH } else { 0. }))
                        .max_w(relative(0.35))
                        .justify_end()
                        .child(
                            div().min_w_0().child(
                                small(todo.path.clone())
                                    .color(muted)
                                    .buffer_font(cx)
                                    .truncate(),
                            ),
                        )
                        .child(
                            div().flex_none().child(
                                small(format!(":{}", todo.row + 1))
                                    .color(muted)
                                    .buffer_font(cx),
                            ),
                        )
                } else {
                    let line = if show_age {
                        column("line", LINE_WIDTH)
                    } else {
                        h_flex()
                            .debug_selector(move || format!("zenith-todo-line-{ix}"))
                            .flex_none()
                    };
                    line.justify_end().child(
                        small(format!("L{}", todo.row + 1))
                            .color(muted)
                            .buffer_font(cx),
                    )
                };
                let shown = StyledText::new(todo.display.clone());
                let tooltip = cut_text_tooltip(shown.layout().clone(), todo.display.clone());
                let weight = theme::theme_settings(cx).ui_font(cx).weight;
                let element = element
                    .pl(px(38.))
                    .pr(px(4.))
                    .gap(px(8.))
                    .child(tag)
                    .child(
                        div()
                            .id(("zenith-todo-text", ix))
                            .flex_1()
                            .min_w(px(TEXT_MIN_WIDTH))
                            .debug_selector(move || format!("zenith-todo-text-{ix}"))
                            .truncate()
                            .text_size(T::FS_BASE)
                            .font_weight(weight)
                            .text_color(theme.colors().text)
                            .tooltip(tooltip)
                            .child(shown),
                    )
                    .children(author)
                    .children(age)
                    .child(line);
                div()
                    .size_full()
                    .px(px(6.))
                    .child(element)
                    .into_any_element()
            }
        }
    }

    /// A removable chip for one active filter.
    fn filter_chip(
        &self,
        id: &'static str,
        label: String,
        cx: &mut Context<Self>,
        remove: fn(&mut Self, &mut Context<Self>),
    ) -> AnyElement {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Button)
            .aria_label(format!("Remove {label}"))
            .tab_index(0)
            .focus_ring(T::R_CTL, cx)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                remove(this, cx);
                // The chip goes away with its filter.
                window.focus(&this.list_focus, cx);
            }))
            .child(
                h_flex()
                    .h(T::H_BTN)
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(T::R_CTL)
                    .bg(cx.theme().colors().element_selected)
                    .child(
                        Label::new(label)
                            .size(LabelSize::Custom(T::FS_SMALL))
                            .weight(FontWeight::MEDIUM),
                    )
                    .child(Icon::new(IconName::Close).size(IconSize::Custom(rems(11. / 16.)))),
            )
            .into_any_element()
    }

    /// Board 33 "filters match nothing".
    fn render_filtered_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        // A running scan reads authors only at its end.
        let reading = (self.blaming || self.scan.is_some())
            && (self.author_filter.is_some() || self.age_filter != Age::Any);
        let hidden = hidden_text(self.items.len(), Self::file_count(self.items.iter()));
        let author = self.author_filter.clone().map(|author| {
            self.filter_chip(
                "zenith-todo-chip-author",
                format!("Author: {author}"),
                cx,
                |this, cx| this.set_author_filter(None, cx),
            )
        });
        let age = (self.age_filter != Age::Any).then(|| {
            self.filter_chip(
                "zenith-todo-chip-age",
                format!("Age: {}", self.age_filter.chip()),
                cx,
                |this, cx| this.set_age_filter(Age::Any, cx),
            )
        });
        let panel = cx.weak_entity();
        v_flex()
            .id("zenith-todo-filtered")
            .size_full()
            // The bottom dock is short.
            .overflow_y_scroll()
            .p(px(12.))
            .gap(px(10.))
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(author)
                    .children(age),
            )
            .child(
                div()
                    .id("zenith-todo-empty")
                    .flex_none()
                    .role(Role::Status)
                    .aria_label(if reading {
                        READING_AUTHORS.to_string()
                    } else {
                        format!("No TODO items match. {hidden}")
                    })
                    .child(
                        if reading {
                            EmptyState::new(IconName::ZenithListChecks, READING_AUTHORS)
                        } else {
                            EmptyState::new(IconName::ZenithListChecks, "No TODO items match")
                                .description(hidden)
                        }
                        .action(
                            ZButton::secondary("zenith-todo-clear-filters", "Clear filters")
                                .on_click(move |_, window, cx| {
                                    panel
                                        .update(cx, |panel, cx| panel.clear_filters(window, cx))
                                        .log_err();
                                }),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// The tree, or what stands in for it. Holds the list's Tab stop and row keys.
    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if !self.items.is_empty() && self.visible.is_empty() {
            self.render_filtered_empty(cx)
        } else if self.rows.is_empty() && self.scan.as_ref().is_some_and(|scan| scan.first) {
            // The block above says what is going on.
            div().into_any_element()
        } else if self.rows.is_empty() {
            let message = self.summary();
            h_flex()
                .id("zenith-todo-message")
                .role(Role::Status)
                .aria_label(message.clone())
                .size_full()
                .justify_center()
                .child(small(message))
                .into_any_element()
        } else {
            uniform_list(
                "zenith-todo-rows",
                self.rows.len(),
                cx.processor(|_, range: Range<usize>, _, cx| {
                    let panel = cx.entity();
                    range
                        .map(|ix| {
                            let panel = panel.clone();
                            div()
                                .w_full()
                                .h(T::H_ROW)
                                .debug_selector(move || format!("zenith-todo-row-{ix}"))
                                // A side dock is too narrow for every column.
                                .child(container_query(move |size, _, cx| {
                                    panel.update(cx, |this, cx| this.render_row(ix, size.width, cx))
                                }))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll_handle)
            .flex_1()
            .pt(px(2.))
            .into_any_element()
        };
        v_flex()
            .id("zenith-todo-list")
            .role(Role::Tree)
            .aria_label("TODO items")
            // An empty tree has no row to say why.
            // A filter that hides every row has its own words.
            .when(self.items.is_empty(), |list| {
                list.aria_description(self.summary())
            })
            .track_focus(&self.list_focus)
            .focus_ring_inset(cx)
            .on_key_down(cx.listener(Self::row_key))
            .flex_1()
            .min_h_0()
            .child(content)
    }

    /// The list, with the scan's state around it while the first scan has no rows to keep.
    fn render_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let files = self
            .scan
            .as_ref()
            .filter(|scan| scan.first && self.scope != Scope::CurrentFile)
            .map(|scan| scan.files);
        v_flex()
            .flex_1()
            .min_h_0()
            .when(files.is_some(), |body| {
                body.py(px(16.)).px(px(14.)).gap(px(10.))
            })
            .when_some(files, |body, files| {
                body.child(scan_head(files))
                    .child(scan_bar(files))
                    .child(scan_note(cx))
            })
            .child(self.render_list(cx))
            .children(files.map(|_| self.render_stop(cx)))
    }
}

impl Render for TodoPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Built by name: the crate does not depend on `menu`. An open dropdown handles the
        // action first, so Escape there only closes the menu.
        let cancel = cx.build_action("menu::Cancel", None).log_err();
        let panel = cx.weak_entity();
        v_flex()
            .when_some(cancel, |root, cancel| {
                root.on_boxed_action(cancel.as_ref(), move |_, window, cx| {
                    panel
                        .update(cx, |panel, cx| panel.focus_editor(window, cx))
                        .log_err();
                })
            })
            .key_context("TodoPanel")
            .tab_group()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &FocusNextControl, window, cx| {
                move_focus(&this.focus_handle, true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousControl, window, cx| {
                move_focus(&this.focus_handle, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(cx.listener(|this, _: &StopScan, window, cx| this.stop_scan(window, cx)))
            .on_action(
                cx.listener(|this, _: &NextTodo, window, cx| this.step_item(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousTodo, window, cx| this.step_item(false, window, cx)),
            )
            .on_action(cx.listener(Self::expand_all))
            .on_action(cx.listener(Self::collapse_all))
            .size_full()
            .child(self.render_toolbar(cx))
            .child(self.render_patterns(cx))
            .children(self.render_banner(cx))
            .child(self.render_body(cx))
            // Without blame, as outside git, no file has a known author.
            .when(
                self.blame_capped && self.blame.values().any(|blame| blame.entries.is_some()),
                |root| root.child(cap_notice(cx)),
            )
    }
}

/// Added lines of a unified diff that carry a marker inside a comment, as (path, line).
/// A marker line that the same diff also removes was moved, not added.
fn new_todo_lines(diff: &str, regex: &Regex) -> Vec<(String, String)> {
    let has_marker = |line: &str| {
        line.len() <= MAX_LINE_BYTES
            && regex
                .find_iter(line)
                .any(|found| has_comment_marker(line.get(..found.start()).unwrap_or_default()))
    };
    let mut path = String::new();
    let mut in_header = false;
    let mut added = Vec::new();
    let mut removed = HashSet::new();
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            in_header = true;
        } else if line.starts_with("@@") {
            in_header = false;
        } else if in_header {
            if let Some(new_path) = line.strip_prefix("+++ ") {
                path = new_path.strip_prefix("b/").unwrap_or(new_path).to_string();
            }
        } else if let Some(text) = line.strip_prefix('+') {
            if has_marker(text) {
                added.push((path.clone(), text.trim().to_string()));
            }
        } else if let Some(text) = line.strip_prefix('-') {
            if has_marker(text) {
                removed.insert(text.trim().to_string());
            }
        }
    }
    added.retain(|(_, text)| !removed.contains(text));
    added
}

thread_local! {
    /// Set while `hold_commit` resumes a commit the user confirmed, so it is not held again.
    static COMMIT_CONFIRMED: Cell<bool> = const { Cell::new(false) };
}

/// Commit hook for the git panel: returns `true` when it holds the commit to check the
/// changes for new TODOs. It then calls `resume` when none are found or the user picks
/// "Commit Anyway", and opens the TODO panel on "Review".
pub fn hold_commit(
    repository: &Entity<Repository>,
    staged: bool,
    window: &mut Window,
    cx: &mut App,
    resume: impl FnOnce(&mut Window, &mut App) + 'static,
) -> bool {
    if COMMIT_CONFIRMED.get() || !cx.has_global::<Installed>() {
        return false;
    }
    let settings = TodoSettings::get_global(cx);
    if !settings.enabled {
        return false;
    }
    let Some(regex) = build_regex(&combined_pattern(&settings.patterns)) else {
        return false;
    };
    // `git diff` can run programs the repository's config names; the commit goes on unchecked.
    if in_untrusted_project(repository, cx) {
        return false;
    }
    let diff_type = if staged {
        DiffType::HeadToIndex
    } else {
        DiffType::HeadToWorktree
    };
    let diff = repository.update(cx, |repository, cx| repository.diff(diff_type, cx));
    window
        .spawn(cx, async move |cx| {
            // A failed diff must not block the commit; it is logged and the commit goes on.
            let new_todos = diff
                .await
                .ok()
                .and_then(|diff| diff.log_err())
                .map(|diff| new_todo_lines(&diff, &regex))
                .unwrap_or_default();
            let answer = if new_todos.is_empty() {
                Some(0)
            } else {
                let message = match new_todos.len() {
                    1 => "This commit adds a TODO comment.".to_string(),
                    count => format!("This commit adds {count} TODO comments."),
                };
                let detail = new_todos
                    .iter()
                    .take(5)
                    .map(|(path, text)| format!("{path}: {text}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                let prompt = cx.update(|window, cx| {
                    window.prompt(
                        PromptLevel::Warning,
                        &message,
                        Some(&detail),
                        &["Commit Anyway", "Review"],
                        cx,
                    )
                })?;
                prompt.await.ok()
            };
            cx.update(|window, cx| match answer {
                Some(0) => {
                    COMMIT_CONFIRMED.set(true);
                    resume(window, cx);
                    COMMIT_CONFIRMED.set(false);
                }
                Some(_) => review_changed_todos(window, cx),
                None => {}
            })
        })
        .detach_and_log_err(cx);
    true
}

/// Opens the TODO panel on the Changed Files scope.
fn review_changed_todos(window: &mut Window, cx: &mut App) {
    let Some(workspace) = Workspace::for_window(window, cx) else {
        return;
    };
    let panel = workspace.update(cx, |workspace, cx| {
        workspace.focus_panel::<TodoPanel>(window, cx)
    });
    if let Some(panel) = panel {
        panel.update(cx, |panel, cx| panel.set_scope(Scope::ChangedFiles, cx));
    }
}

impl Focusable for TodoPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<PanelEvent> for TodoPanel {}

impl Panel for TodoPanel {
    fn persistent_name() -> &'static str {
        "TODO Panel"
    }

    fn panel_key() -> &'static str {
        "TodoPanel"
    }

    fn position(&self, _: &Window, cx: &App) -> DockPosition {
        TodoSettings::get_global(cx).dock
    }

    fn position_is_valid(&self, _: DockPosition) -> bool {
        true
    }

    fn set_position(&mut self, position: DockPosition, _: &mut Window, cx: &mut Context<Self>) {
        settings::update_settings_file(self.fs.clone(), cx, move |settings, _| {
            let dock = match position {
                DockPosition::Left => settings::DockPosition::Left,
                DockPosition::Bottom => settings::DockPosition::Bottom,
                DockPosition::Right => settings::DockPosition::Right,
            };
            settings
                .zenith
                .get_or_insert_default()
                .todo
                .get_or_insert_default()
                .dock = Some(dock);
        });
    }

    fn default_size(&self, _: &Window, _: &App) -> Pixels {
        px(240.)
    }

    fn icon(&self, _: &Window, _: &App) -> Option<IconName> {
        Some(IconName::ZenithListChecks)
    }

    fn icon_tooltip(&self, _: &Window, _: &App) -> Option<&'static str> {
        Some("TODO")
    }

    fn icon_label(&self, _: &Window, _: &App) -> Option<String> {
        (!self.items.is_empty()).then(|| self.items.len().to_string())
    }

    fn toggle_action(&self) -> Box<dyn Action> {
        Box::new(ToggleFocus)
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The dock repeats itself.
        if active == self.active {
            return;
        }
        self.active = active;
        if !active {
            self.blame_task = Task::ready(());
            self.blaming = false;
            // A diff already with git is left to land, so that no second one queues behind it.
            if !self.banner_reading {
                self.banner_task = Task::ready(());
            }
            self.banner_again = false;
            return;
        }
        self.schedule_banner(cx);
        if self.scanned {
            self.refresh_blame(cx);
            // Hiding may have cut a blame pass short of its last rebuild.
            self.rebuild_rows(cx);
        } else {
            // The dock calls this inside a workspace update, which `rescan` reads.
            cx.defer_in(window, |this, _, cx| {
                if !this.scanned {
                    this.rescan(cx);
                }
            });
        }
    }

    fn activation_priority(&self) -> u32 {
        8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_markers() {
        for prefix in [
            "// ",
            "    # ",
            "/* ",
            " * ",
            "<!-- ",
            "{# ",
            "$a = 1; // ",
            "$s = 'x'; # ",
            "// don't ",
        ] {
            assert!(has_comment_marker(prefix), "{prefix:?}");
        }
        for prefix in [
            "",
            "let todo_list = ",
            "fn ",
            "$s = \"# ",
            "url = 'http://",
            "$s = \"a\\\" // ",
        ] {
            assert!(!has_comment_marker(prefix), "{prefix:?}");
        }
    }

    #[test]
    fn pattern_matches_markers_only() {
        let regex = build_regex(&combined_pattern(&[])).expect("valid pattern");
        for text in [
            "TODO: x",
            "fixme",
            "HACK",
            "xxx",
            "@todo",
            "shortcut: limit",
        ] {
            assert!(regex.is_match(text), "{text:?}");
        }
        for text in ["TODO_LIST", "todos", "hacker"] {
            assert!(!regex.is_match(text), "{text:?}");
        }
    }

    #[test]
    fn pattern_labels_group_case_and_colon() {
        assert_eq!(pattern_label("todo"), pattern_label("TODO"));
        assert_eq!(pattern_label("Fixme"), "FIXME");
        assert_eq!(pattern_label("shortcut:"), "SHORTCUT");
        assert_eq!(pattern_label("@todo"), "@TODO");
    }

    #[test]
    fn custom_patterns_replace_defaults() {
        let regex =
            build_regex(&combined_pattern(&["NOTE".into(), " ".into()])).expect("valid pattern");
        assert!(regex.is_match("note: x"));
        assert!(!regex.is_match("TODO"));
        assert!(!regex.is_match(" "));
    }

    #[test]
    fn colour_per_marker() {
        assert_eq!(colour_class("FIXME"), 0);
        assert_eq!(colour_class("HACK"), 1);
        assert_eq!(colour_class("TODO"), 2);
        assert_eq!(colour_class("SHORTCUT"), 3);
    }

    // Opening a file creates an editor inside `observe_new`; the highlighter must not read
    // that editor back (it panicked at startup in `3ed32bfd4e`).
    #[gpui::test]
    async fn opening_a_file_colours_its_markers(cx: &mut gpui::TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/project",
                serde_json::json!({ "a.txt": "// TODO: one\nplain todo\n" }),
            )
            .await;
        let project =
            Project::test(app_state.fs.clone(), [std::path::Path::new("/project")], cx).await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let editor = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            let (_, ranges) = editor
                .text_highlights(HighlightKey::ZenithTodo(2), cx)
                .expect("TODO coloured");
            assert_eq!(ranges.len(), 1);
        });
    }

    #[gpui::test]
    fn markers_only_inside_comments(cx: &mut gpui::TestAppContext) {
        let buffer = cx.new(|cx| {
            Buffer::local(
                "let todo = 1; // TODO: one\n/* FIXME two */\nlet s = \"HACK\";\n",
                cx,
            )
        });
        let snapshot = buffer.read_with(cx, |buffer, _| buffer.snapshot());
        let regex = build_regex(&combined_pattern(&[])).expect("valid pattern");
        let found: Vec<(String, usize)> = find_markers(&snapshot, &regex)
            .into_iter()
            .map(|(range, class)| (snapshot.text_for_range(range).collect(), class))
            .collect();
        assert_eq!(found, [("TODO".into(), 2), ("FIXME".into(), 0)]);
    }

    #[test]
    fn summary_wording() {
        assert_eq!(
            summary_text(12, 2, false, false, None),
            "Found 12 TODO items in 2 files"
        );
        assert_eq!(
            summary_text(1, 1, false, false, None),
            "Found 1 TODO item in 1 file"
        );
        assert_eq!(
            summary_text(0, 0, true, false, None),
            "Found 0 TODO items in 0 files (limit reached)"
        );
        assert_eq!(summary_text(3, 1, false, true, Some("x")), "Scanning…");
        assert_eq!(
            summary_text(0, 0, false, false, Some("No file is open.")),
            "No file is open."
        );
    }

    async fn panel_fixture(
        cx: &mut gpui::TestAppContext,
    ) -> (
        Entity<workspace::Workspace>,
        Entity<TodoPanel>,
        &mut gpui::VisualTestContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/project",
                serde_json::json!({
                    "a.txt": "// TODO: one\n// FIXME: two\n",
                    "b.txt": "// TODO: three\n",
                }),
            )
            .await;
        let project =
            Project::test(app_state.fs.clone(), [std::path::Path::new("/project")], cx).await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.focus_panel::<TodoPanel>(window, cx)
            })
            .expect("panel is registered");
        cx.run_until_parked();
        (workspace, panel, cx)
    }

    fn texts(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
        panel.read_with(cx, |panel, _| {
            panel.rows.iter().map(|row| panel.row_text(row)).collect()
        })
    }

    #[gpui::test]
    async fn tree_has_file_nodes(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        assert_eq!(
            texts(&panel, cx),
            [
                "a.txt 2 items",
                "1 // TODO: one",
                "2 // FIXME: two",
                "b.txt 1 item",
                "1 // TODO: three",
            ]
        );
        panel.update_in(cx, |panel, window, cx| {
            panel.collapse_all(&CollapseAll, window, cx)
        });
        assert_eq!(texts(&panel, cx), ["a.txt 2 items", "b.txt 1 item"]);
        panel.update_in(cx, |panel, window, cx| {
            panel.expand_all(&ExpandAll, window, cx)
        });
        assert_eq!(texts(&panel, cx).len(), 5);
    }

    #[gpui::test]
    async fn current_file_tab_scopes_to_the_active_editor(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens");
        cx.run_until_parked();
        panel.update(cx, |panel, cx| panel.set_scope(Scope::CurrentFile, cx));
        cx.run_until_parked();
        assert_eq!(
            texts(&panel, cx),
            ["a.txt 2 items", "1 // TODO: one", "2 // FIXME: two"]
        );
    }

    #[gpui::test]
    async fn next_todo_walks_the_item_rows(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let selected = |panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext| {
            panel.read_with(cx, |panel, _| panel.selected)
        };
        panel.update_in(cx, |panel, window, cx| panel.step_item(true, window, cx));
        cx.run_until_parked();
        assert_eq!(selected(&panel, cx), Some(1));
        panel.update_in(cx, |panel, window, cx| panel.step_item(true, window, cx));
        panel.update_in(cx, |panel, window, cx| panel.step_item(true, window, cx));
        cx.run_until_parked();
        assert_eq!(selected(&panel, cx), Some(4));
        panel.update_in(cx, |panel, window, cx| panel.step_item(false, window, cx));
        cx.run_until_parked();
        assert_eq!(selected(&panel, cx), Some(2));
    }

    #[test]
    fn filters_by_author_and_age() {
        let now = 1_000_000_000;
        let day = 24 * 60 * 60;
        let alice = Some((SharedString::from("Alice"), now - 3 * day));
        let bob = Some((SharedString::from("Bob"), now - 40 * day));
        assert!(passes_filters(None, None, Age::Any, now));
        assert!(!passes_filters(None, Some("Alice"), Age::Any, now));
        assert!(!passes_filters(None, None, Age::Year, now));
        assert!(passes_filters(
            alice.as_ref(),
            Some("Alice"),
            Age::Week,
            now
        ));
        assert!(!passes_filters(bob.as_ref(), Some("Alice"), Age::Any, now));
        assert!(!passes_filters(bob.as_ref(), None, Age::Month, now));
        assert!(passes_filters(bob.as_ref(), None, Age::Year, now));
        assert!(passes_filters(bob.as_ref(), Some("Bob"), Age::Any, now));
    }

    #[test]
    fn blame_lines_without_a_commit_are_new() {
        let entry = BlameEntry {
            sha: "0123456789abcdef0123456789abcdef01234567"
                .parse()
                .expect("valid sha"),
            range: 2..4,
            original_line_number: 3,
            author: Some("Alice".into()),
            author_mail: None,
            author_time: Some(500),
            author_tz: None,
            committer_name: None,
            committer_email: None,
            committer_time: None,
            committer_tz: None,
            summary: None,
            previous: None,
            filename: "a.rs".into(),
            boundary: false,
        };
        let entries = [entry];
        assert_eq!(line_blame(&entries, 3, 900), ("Alice".into(), 500));
        assert_eq!(line_blame(&entries, 4, 900), (NOT_COMMITTED.into(), 900));
    }

    #[test]
    fn new_todos_in_a_diff() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n\
            index 1111111..2222222 100644\n\
            --- a/src/a.rs\n\
            +++ b/src/a.rs\n\
            @@ -1,2 +1,4 @@\n\
            \x20fn a() {} // TODO: old\n\
            +// TODO: new one\n\
            +let todo = 1;\n\
            -// FIXME: moved\n\
            +    // FIXME: moved\n\
            +++ y // HACK\n\
            diff --git a/new.php b/new.php\n\
            new file mode 100644\n\
            --- /dev/null\n\
            +++ b/new.php\n\
            @@ -0,0 +1 @@\n\
            +<?php # @todo x\n";
        let regex = build_regex(&combined_pattern(&[])).expect("valid pattern");
        let found = new_todo_lines(diff, &regex);
        let expected = [
            ("src/a.rs", "// TODO: new one"),
            ("src/a.rs", "++ y // HACK"),
            ("new.php", "<?php # @todo x"),
        ]
        .map(|(path, text)| (path.to_string(), text.to_string()));
        assert_eq!(found, expected);
    }

    #[gpui::test]
    async fn disabled_means_no_panel_and_no_colours(cx: &mut gpui::TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .todo
                        .get_or_insert_default()
                        .enabled = Some(false);
                });
            });
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree("/project", serde_json::json!({ "a.txt": "// TODO: one\n" }))
            .await;
        let project =
            Project::test(app_state.fs.clone(), [std::path::Path::new("/project")], cx).await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<TodoPanel>(window, cx)
        });
        assert!(panel.is_none());
        let editor = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            assert!(
                editor
                    .text_highlights(HighlightKey::ZenithTodo(2), cx)
                    .is_none()
            );
        });
    }

    #[gpui::test]
    async fn rows_are_24_px_and_the_toolbar_34_px(cx: &mut gpui::TestAppContext) {
        let (_, _, cx) = panel_fixture(cx).await;
        cx.update(|_, cx| {
            cx.set_global(workspace::dock::RailsActive);
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(16.0.into())
                });
            });
        });
        cx.run_until_parked();
        let height = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector).expect(selector).size.height
        };
        // A file row, a marker row and a file row.
        assert_eq!(height(cx, "zenith-todo-row-0"), px(24.));
        assert_eq!(height(cx, "zenith-todo-row-2"), px(24.));
        assert_eq!(height(cx, "zenith-todo-row-3"), px(24.));
        assert_eq!(height(cx, "zenith-todo-header"), px(34.));
    }

    #[gpui::test]
    async fn the_toolbar_lines_show_on_the_light_theme(cx: &mut gpui::TestAppContext) {
        let (_, _, cx) = panel_fixture(cx).await;
        // The colour of the toolbar's top line under the theme `name`.
        let top_line = |cx: &mut gpui::VisualTestContext, file: &[u8], name: &str| {
            cx.update(|window, cx| {
                let registry = theme::ThemeRegistry::global(cx);
                theme_settings::load_user_theme(&registry, file).unwrap();
                theme::GlobalTheme::update_theme(cx, registry.get(name).unwrap());
                window.refresh();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let header = cx.debug_bounds("zenith-todo-header").expect("toolbar");
            // gpui paints a plain border as fills of the whole box, each masked to one edge.
            cx.update(|window, _| {
                let scale = window.scale_factor();
                window
                    .painted_quads()
                    .into_iter()
                    .find(|quad| {
                        let (bounds, mask) = (quad.bounds, quad.content_mask.bounds);
                        (bounds.origin.y.0 / scale - f32::from(header.origin.y)).abs() < 1.
                            && (bounds.size.width.0 / scale - f32::from(header.size.width)).abs()
                                < 1.
                            && (bounds.size.height.0 / scale - f32::from(header.size.height)).abs()
                                < 1.
                            && (mask.origin.y.0 / scale - f32::from(header.origin.y)).abs() < 1.
                            && mask.size.height.0 / scale <= 2.
                    })
                    .expect("the toolbar's top line is painted")
                    .background
                    .as_solid()
                    .expect("a solid line")
            })
        };
        let light = include_bytes!("../../../assets/themes/one/one.json");
        let line = top_line(cx, light, "One Light");
        cx.update(|_, cx| {
            assert_ne!(line, cx.theme().colors().panel_background);
            assert_eq!(line, cx.theme().colors().border_variant);
        });
        let dark = include_bytes!("../../../assets/themes/zenith/zenith.json");
        let line = top_line(cx, dark, "Zenith Dark");
        cx.update(|_, cx| {
            assert_ne!(line, cx.theme().colors().panel_background);
            assert_eq!(line, cx.theme().colors().border);
        });
    }

    const DAY_S: i64 = 24 * 60 * 60;

    fn load_keymaps(cx: &mut gpui::VisualTestContext) {
        cx.update(|_, cx| {
            for json in [
                include_str!("../../../assets/keymaps/default-macos.json"),
                include_str!("../../../assets/keymaps/zenith.json"),
            ] {
                match settings::KeymapFile::load(json, cx) {
                    settings::KeymapFileLoadResult::Success { key_bindings }
                    | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                        cx.bind_keys(key_bindings)
                    }
                    settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                        panic!("{error:#}")
                    }
                }
            }
        });
    }

    fn press(cx: &mut gpui::VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).expect("keystroke"),
        });
        cx.run_until_parked();
    }

    /// A menu takes the focus two frames after it opens.
    fn settle(cx: &mut gpui::VisualTestContext) {
        for _ in 0..2 {
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
    }

    /// Draws every view anew: a cached panel that is reused leaves its nodes out of the tree.
    fn draw_a11y(cx: &mut gpui::VisualTestContext) {
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    /// The accessible name of the focused node.
    fn focused_label(cx: &mut gpui::VisualTestContext) -> String {
        draw_a11y(cx);
        cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .find(|(id, _)| *id == update.focus)
                .and_then(|(_, node)| node.label())
                .unwrap_or_default()
                .to_string()
        })
    }

    fn a11y_tree(cx: &mut gpui::VisualTestContext) -> String {
        draw_a11y(cx);
        cx.update(|window, _| window.debug_a11y_tree_json())
            .expect("a tree")
    }

    fn tab_to(cx: &mut gpui::VisualTestContext, label: &str) {
        for _ in 0..20 {
            if focused_label(cx) == label {
                return;
            }
            press(cx, "tab");
        }
        panic!("Tab never reached {label:?}");
    }

    fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    }

    fn opened(workspace: &Entity<workspace::Workspace>, cx: &mut gpui::VisualTestContext) -> bool {
        workspace.read_with(cx, |workspace, cx| workspace.active_item(cx).is_some())
    }

    #[gpui::test]
    async fn tab_walks_the_controls_in_the_boards_order(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        assert_eq!(focused_label(cx), "a.txt, 2 items");
        let mut walked = Vec::new();
        for _ in 0..13 {
            press(cx, "tab");
            walked.push(focused_label(cx));
        }
        assert_eq!(
            walked,
            [
                "Project",
                "File",
                "Filter by author",
                "Filter by age",
                "Refresh",
                "TODO 2",
                "FIXME 1",
                "HACK 0",
                "XXX 0",
                "shortcut: 0",
                "@todo 0",
                "Filter text",
                "a.txt, 2 items",
            ]
        );
        press(cx, "tab");
        press(cx, "shift-tab");
        assert_eq!(focused_label(cx), "a.txt, 2 items");
        assert_eq!(panel.read_with(cx, |panel, _| panel.selected), Some(0));
    }

    #[gpui::test]
    async fn keys_on_a_toolbar_control_run_it_and_leave_the_rows(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        press(cx, "down");
        tab_to(cx, "TODO 2");
        press(cx, "enter");
        assert_eq!(
            texts(&panel, cx),
            ["a.txt 1 item", "2 // FIXME: two"],
            "Enter on the TODO switch turns it off"
        );
        assert!(!opened(&workspace, cx));
        // Left and Right belong to the focused control, not to the tree.
        tab_to(cx, "Project");
        press(cx, "right");
        assert_eq!(focused_label(cx), "Changed Files");
        assert!(a11y_tree(cx).contains("\"No changed files.\""));
        press(cx, "left");
        press(cx, "left");
        assert_eq!(focused_label(cx), "Current File");
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.scope),
            Scope::CurrentFile
        );
    }

    #[gpui::test]
    async fn arrows_and_enter_work_the_tree(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        let selected = |cx: &mut gpui::VisualTestContext| {
            panel.read_with(cx, |panel, _| panel.selected.expect("a selection"))
        };
        press(cx, "down");
        press(cx, "down");
        assert_eq!(selected(cx), 2);
        press(cx, "up");
        assert_eq!(selected(cx), 1);
        // Left goes to the file, then closes it; Right opens it.
        press(cx, "left");
        assert_eq!(selected(cx), 0);
        press(cx, "left");
        assert_eq!(
            texts(&panel, cx),
            ["a.txt 2 items", "b.txt 1 item", "1 // TODO: three"]
        );
        press(cx, "right");
        assert_eq!(texts(&panel, cx).len(), 5);
        press(cx, "down");
        assert!(!opened(&workspace, cx));
        press(cx, "enter");
        assert!(opened(&workspace, cx));
    }

    #[gpui::test]
    async fn pattern_switches_filter_the_rows(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        click(cx, "zenith-todo-pattern-FIXME");
        assert_eq!(
            texts(&panel, cx),
            [
                "a.txt 1 item",
                "1 // TODO: one",
                "b.txt 1 item",
                "1 // TODO: three",
            ]
        );
        click(cx, "zenith-todo-pattern-FIXME");
        assert_eq!(texts(&panel, cx).len(), 5);
        // A marker with no items cannot be switched.
        click(cx, "zenith-todo-pattern-XXX");
        panel.read_with(cx, |panel, _| assert!(panel.hidden_patterns.is_empty()));
    }

    #[gpui::test]
    async fn the_text_filter_and_clear_filters(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        tab_to(cx, "Filter text");
        cx.simulate_input("THREE");
        cx.run_until_parked();
        assert_eq!(texts(&panel, cx), ["b.txt 1 item", "1 // TODO: three"]);
        cx.simulate_input("x");
        cx.run_until_parked();
        assert!(texts(&panel, cx).is_empty());
        assert!(
            a11y_tree(cx).contains(
                "No TODO items match. 3 items in 2 files are hidden by the active filters."
            )
        );
        tab_to(cx, "Clear filters");
        press(cx, "enter");
        assert_eq!(texts(&panel, cx).len(), 5);
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.filter.read(cx).text(cx), "");
        });
        assert_eq!(focused_label(cx), "a.txt, 2 items");
    }

    #[gpui::test]
    async fn a_filter_chip_removes_its_filter(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        // Unblamed lines do not pass an age filter.
        panel.update(cx, |panel, cx| {
            panel.set_age_filter(Age::OlderThan90Days, cx)
        });
        cx.run_until_parked();
        assert!(texts(&panel, cx).is_empty());
        assert!(a11y_tree(cx).contains("Remove Age: > 90 days"));
        click(cx, "zenith-todo-chip-age");
        assert_eq!(texts(&panel, cx).len(), 5);
    }

    /// Gives the first two items an author and an age in days.
    fn set_blame(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) {
        panel.update(cx, |panel, cx| {
            let now = unix_now();
            panel.items[0].blame = Some(("Nadia Karim".into(), now - 143 * DAY_S));
            panel.items[1].blame = Some((NOT_COMMITTED.into(), now - 2 * DAY_S));
            panel.rebuild_rows(cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn the_bars_and_item_columns_are_the_boards(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        cx.update(|_, cx| {
            cx.set_global(workspace::dock::RailsActive);
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(16.0.into())
                });
            });
        });
        set_blame(&panel, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let mut bounds =
            |selector: &'static str| cx.debug_bounds(selector).expect("a drawn element");
        let header = bounds("zenith-todo-header");
        assert_eq!(bounds("zenith-todo-patterns").size.height, px(36.));
        assert_eq!(bounds("zenith-todo-filter").size.width, px(220.));
        assert_eq!(
            bounds("zenith-todo-chevron-0").left() - header.left(),
            px(10.)
        );
        let tag = bounds("zenith-todo-tag-1");
        assert_eq!(tag.left() - header.left(), px(44.));
        assert_eq!(tag.size.width, px(62.));
        let (author, age, line) = (
            bounds("zenith-todo-author-1"),
            bounds("zenith-todo-age-1"),
            bounds("zenith-todo-line-1"),
        );
        assert_eq!(author.size.width, px(150.));
        assert_eq!(age.size.width, px(104.));
        assert_eq!(line.size.width, px(56.));
        assert_eq!(age.left() - author.right(), px(8.));
        assert_eq!(line.left() - age.right(), px(8.));
        assert_eq!(header.right() - line.right(), px(10.));
        assert_eq!(
            bounds("zenith-todo-avatar").size,
            gpui::size(px(18.), px(18.))
        );
        assert_eq!(
            bounds("zenith-todo-stale-1").size,
            gpui::size(px(12.), px(12.))
        );
        // Two days old is not stale.
        assert!(cx.debug_bounds("zenith-todo-stale-2").is_none());
    }

    #[gpui::test]
    async fn a_row_is_spoken_with_its_author_and_age(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        set_blame(&panel, cx);
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.row_label(&panel.rows[0], cx), "a.txt, 2 items");
            assert_eq!(
                panel.row_label(&panel.rows[1], cx),
                "TODO: one, line 1, Nadia Karim, 143 days old, stale"
            );
            assert_eq!(
                panel.row_label(&panel.rows[2], cx),
                "FIXME: two, line 2, Not committed yet, 2 days old"
            );
        });
        let count = panel.update_in(cx, |panel, window, cx| panel.icon_label(window, cx));
        assert_eq!(count.as_deref(), Some("3"));
        panel.update(cx, |panel, cx| {
            panel.items[0].blame = Some(("Nadia Karim".into(), unix_now() - DAY_S));
            panel.set_group_by(GroupBy::Pattern, cx);
        });
        panel.read_with(cx, |panel, cx| {
            // The rows: FIXME, its item, TODO, its two items.
            assert_eq!(
                panel.row_label(&panel.rows[3], cx),
                "TODO: one, line 1, project/a.txt, Nadia Karim, 1 day old"
            );
        });
    }

    #[gpui::test]
    async fn the_toolbar_says_when_it_was_updated(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let status = panel.read_with(cx, |panel, _| panel.status_text().expect("a status"));
        assert!(
            status.starts_with("Updated ") && status.ends_with(" on save"),
            "{status}"
        );
        panel.update(cx, |panel, _| panel.limit_reached = true);
        panel.read_with(cx, |panel, _| {
            assert_eq!(
                panel.status_text().as_deref(),
                Some("Found 3 TODO items in 2 files (limit reached)")
            );
        });
    }

    #[gpui::test]
    async fn the_author_dropdown_opens_from_the_keyboard(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        set_blame(&panel, cx);
        tab_to(cx, "Filter by author");
        assert!(!a11y_tree(cx).contains("\"Nadia Karim\""));
        press(cx, "enter");
        let tree = a11y_tree(cx);
        for entry in ["\"Anyone\"", "\"Nadia Karim\"", "\"Not committed yet\""] {
            assert!(tree.contains(entry), "{entry}: {tree}");
        }
    }

    #[gpui::test]
    async fn a_save_outside_the_scope_drops_its_rows(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            let buffer = panel.items[0].buffer.clone();
            panel.scope = Scope::CurrentFile;
            panel.rescan_buffer(buffer, cx);
        });
        assert_eq!(texts(&panel, cx), ["b.txt 1 item", "1 // TODO: three"]);
    }

    #[gpui::test]
    async fn a_file_row_shows_the_path_in_the_project(cx: &mut gpui::TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/project",
                serde_json::json!({ "includes": { "Core": { "Assets.php": "// TODO: x\n" } } }),
            )
            .await;
        let project =
            Project::test(app_state.fs.clone(), [std::path::Path::new("/project")], cx).await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.focus_panel::<TodoPanel>(window, cx)
            })
            .expect("panel is registered");
        cx.run_until_parked();
        panel.read_with(cx, |panel, cx| {
            let key = panel.items[0].path.clone();
            assert_eq!(
                panel.file_path(&key, cx).as_deref(),
                Some("includes/Core/Assets.php")
            );
            assert_eq!(
                panel.row_label(&panel.rows[0], cx),
                "Assets.php, includes/Core/Assets.php, 1 item"
            );
        });
    }

    #[gpui::test]
    async fn the_editor_washes_each_marker_in_its_colour(cx: &mut gpui::TestAppContext) {
        let (workspace, _, cx) = panel_fixture(cx).await;
        let editor = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            let (style, _) = editor
                .text_highlights(HighlightKey::ZenithTodo(0), cx)
                .expect("FIXME coloured");
            assert_eq!(style.font_weight, Some(FontWeight::SEMIBOLD));
            assert_eq!(style.background_color.map(|wash| wash.a), Some(0.2));
        });
    }

    fn hex(colour: Hsla) -> u32 {
        let colour = gpui::Rgba::from(colour);
        let byte = |channel: f32| (channel * 255.).round() as u32;
        byte(colour.r) << 16 | byte(colour.g) << 8 | byte(colour.b)
    }

    #[gpui::test]
    async fn marker_colours_are_the_boards(cx: &mut gpui::TestAppContext) {
        let (_, _, cx) = panel_fixture(cx).await;
        cx.update(|_, cx| {
            let registry = theme::ThemeRegistry::global(cx);
            let dark = include_bytes!("../../../assets/themes/zenith/zenith.json");
            theme_settings::load_user_theme(&registry, dark).expect("Zenith themes");
            let theme = registry.get("Zenith Dark").expect("Zenith Dark");
            let colours: Vec<u32> = (0..COLOUR_CLASSES)
                .map(|class| hex(marker_colour(class, &theme)))
                .collect();
            // FIXME, HACK, TODO, shortcut, XXX, @todo.
            assert_eq!(
                colours,
                [0xf44747, 0xe2b13c, 0x8fb6ff, 0x7cbf92, 0xb4b7be, 0x4fb3be]
            );
        });
    }

    #[test]
    fn switches_are_in_board_order_and_spelling() {
        assert_eq!(colour_class("XXX"), 4);
        assert_eq!(colour_class("@TODO"), 5);
        let labels = |patterns: &[String], found: &[SharedString]| {
            switch_labels(patterns, found.iter())
                .iter()
                .map(|label| display_label(label).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&[], &[]),
            ["TODO", "FIXME", "HACK", "XXX", "shortcut:", "@todo"]
        );
        let custom = [r"\bNOTE\b".to_string(), "a|b".to_string()];
        assert_eq!(labels(&custom, &["B".into(), "NOTE".into()]), ["B", "NOTE"]);
    }

    #[test]
    fn row_text_drops_comment_syntax_and_marker() {
        let shown = |line: &str, marker: &str| {
            let start = line.find(marker).expect("marker");
            display_text(line, start, start + marker.len())
        };
        assert_eq!(shown("// TODO: one", "TODO"), "one");
        assert_eq!(shown("/* FIXME two */", "FIXME"), "two");
        assert_eq!(shown("    * @todo document it", "@todo"), "document it");
        assert_eq!(shown("$s = '//'; # HACK - later", "HACK"), "later");
        assert_eq!(shown("<!-- XXX: markup -->", "XXX"), "markup");
        assert_eq!(shown("// shortcut: no hash", "shortcut:"), "no hash");
        // A marker inside a sentence stays.
        assert_eq!(shown("// add a TODO here", "TODO"), "add a TODO here");
        // Nothing but the marker.
        assert_eq!(shown("// TODO", "TODO"), "TODO");
        // A `#` in the code before the comment is not the opener.
        assert_eq!(shown("color: #333; /* TODO: use var */", "TODO"), "use var");
        assert_eq!(shown("this.#n = 0; // TODO: reset", "TODO"), "reset");
    }

    #[test]
    fn ages_and_age_filters() {
        let now = 1_000_000_000;
        assert_eq!(age_days(now - 2 * DAY_S, now), (2, false));
        assert_eq!(age_days(now - 90 * DAY_S, now), (90, false));
        assert_eq!(age_days(now - 143 * DAY_S, now), (143, true));
        let aged = |days: i64| Some((SharedString::from("Alice"), now - days * DAY_S));
        let passes = |days, age| passes_filters(aged(days).as_ref(), None, age, now);
        assert!(passes(100, Age::OlderThan90Days));
        assert!(!passes(40, Age::OlderThan90Days));
        assert!(passes(400, Age::OlderThanYear));
        assert!(!passes(100, Age::OlderThanYear));
        assert_eq!(
            Age::MENU.map(|(_, label)| label),
            [
                "Any",
                "Last 7 days",
                "Last 30 days",
                "Older than 90 days",
                "Older than 1 year",
            ]
        );
    }

    #[test]
    fn hidden_wording() {
        assert_eq!(
            hidden_text(3, 2),
            "3 items in 2 files are hidden by the active filters."
        );
        assert_eq!(
            hidden_text(1, 1),
            "1 item in 1 file is hidden by the active filters."
        );
    }

    #[gpui::test]
    async fn a_side_dock_keeps_room_for_the_text(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .todo
                        .get_or_insert_default()
                        .dock = Some(settings::DockPosition::Right);
                });
            });
        });
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<TodoPanel>(window, cx);
        });
        set_blame(&panel, cx);
        for group_by in [GroupBy::File, GroupBy::Pattern] {
            panel.update(cx, |panel, cx| panel.set_group_by(group_by, cx));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let header = cx.debug_bounds("zenith-todo-header").expect("toolbar");
            assert!(header.size.width <= px(241.), "{header:?}");
            let text = cx.debug_bounds("zenith-todo-text-1").expect("item text");
            assert!(text.size.width >= px(80.), "{text:?}");
            let line = cx.debug_bounds("zenith-todo-line-1").expect("line");
            assert!(line.right() <= header.right(), "{line:?}");
            assert!(cx.debug_bounds("zenith-todo-author-1").is_none());
            assert!(cx.debug_bounds("zenith-todo-age-1").is_none());
        }
    }

    /// Puts the panel in the right dock, `width` px wide, and draws it.
    fn side_dock(
        workspace: &Entity<workspace::Workspace>,
        width: f32,
        cx: &mut gpui::VisualTestContext,
    ) {
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .todo
                        .get_or_insert_default()
                        .dock = Some(settings::DockPosition::Right);
                });
            });
        });
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<TodoPanel>(window, cx);
            let size = workspace::dock::PanelSizeState {
                size: Some(px(width)),
                flex: None,
            };
            assert!(workspace.set_panel_size_state::<TodoPanel>(size, window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    #[gpui::test]
    async fn a_side_dock_wraps_the_toolbar_rows(cx: &mut gpui::TestAppContext) {
        let (workspace, _, cx) = panel_fixture(cx).await;
        for width in [240., 300., 360.] {
            side_dock(&workspace, width, cx);
            let header = cx.debug_bounds("zenith-todo-header").expect("toolbar");
            assert!(
                header.size.width > px(width - 3.) && header.size.width <= px(width + 1.),
                "not a {width} px panel: {header:?}"
            );
            for selector in [
                "zenith-segmented-Current File",
                "zenith-segmented-Project",
                "zenith-segmented-Changed Files",
                "zenith-segmented-File",
                "zenith-segmented-Pattern",
                "zenith-select-chevron",
                "zenith-todo-refresh",
                "zenith-todo-pattern-TODO",
                "zenith-todo-pattern-FIXME",
                "zenith-todo-pattern-XXX",
                "zenith-todo-pattern-@TODO",
                "zenith-todo-filter",
            ] {
                let control = cx.debug_bounds(selector).expect(selector);
                assert!(
                    control.left() >= header.left() && control.right() <= header.right(),
                    "{selector} is cut off at {width} px: {control:?} in {header:?}"
                );
            }
        }
    }

    #[test]
    fn a_stale_age_reads_on_the_fill_of_its_row() {
        // One Light's warning, panel and selection.
        let colour = |hex| Hsla::from(gpui::rgb(hex));
        let (warning, panel, selection) = (colour(0xa48819), colour(0xebebec), colour(0xcacaca));
        let (text, clock) = stale_colors(warning, panel, Some(selection));
        assert!(T::contrast(text, selection) >= 4.5, "{text:?}");
        assert!(T::contrast(clock, selection) >= 3.0, "{clock:?}");
        let (text, clock) = stale_colors(warning, panel, None);
        assert!(T::contrast(text, panel) >= 4.5, "{text:?}");
        assert!(T::contrast(clock, panel) >= 3.0, "{clock:?}");
        // One Dark's colours read as they are, selected or not.
        let (warning, panel, selection) = (colour(0xdec184), colour(0x2f343e), colour(0x454a56));
        assert_eq!(
            stale_colors(warning, panel, Some(selection)),
            (warning, warning)
        );
    }

    #[gpui::test]
    async fn only_a_cut_item_text_has_a_tooltip(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        side_dock(&workspace, 240., cx);
        panel.update(cx, |panel, cx| {
            panel.items[0].display = "this text is far too long for a narrow panel".into();
            panel.rebuild_rows(cx);
        });
        cx.run_until_parked();
        let hover = |selector: &'static str, cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        };
        hover("zenith-todo-text-1", cx);
        assert!(
            cx.debug_bounds("zenith-tooltip-this text is far too long for a narrow panel")
                .is_some()
        );
        hover("zenith-todo-text-2", cx);
        assert!(cx.debug_bounds("zenith-tooltip-two").is_none());
    }

    #[gpui::test]
    async fn the_selected_row_is_the_spoken_focus(cx: &mut gpui::TestAppContext) {
        let (_, _, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        press(cx, "down");
        assert_eq!(focused_label(cx), "TODO: one, line 1");
    }

    #[gpui::test]
    async fn escape_hands_the_keyboard_to_the_editor(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        set_blame(&panel, cx);
        let editor = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        cx.run_until_parked();
        load_keymaps(cx);
        let editor_focused = |cx: &mut gpui::VisualTestContext| {
            editor.update_in(cx, |editor, window, cx| {
                editor.focus_handle(cx).is_focused(window)
            })
        };
        let focus_panel = |cx: &mut gpui::VisualTestContext| {
            panel.update_in(cx, |panel, window, cx| {
                window.focus(&panel.focus_handle, cx)
            });
            cx.run_until_parked();
        };
        // From a control, the filter and the list.
        for label in ["Refresh", "Filter text", "a.txt, 2 items"] {
            focus_panel(cx);
            tab_to(cx, label);
            press(cx, "escape");
            assert!(editor_focused(cx), "escape from {label}");
        }
        // With a menu open, Escape closes only the menu.
        focus_panel(cx);
        tab_to(cx, "Filter by author");
        press(cx, "enter");
        assert!(a11y_tree(cx).contains("\"Nadia Karim\""));
        settle(cx);
        assert_ne!(focused_label(cx), "Filter by author");
        press(cx, "escape");
        assert!(!a11y_tree(cx).contains("\"Nadia Karim\""));
        assert!(!editor_focused(cx));
        assert_eq!(focused_label(cx), "Filter by author");
    }

    #[gpui::test]
    async fn the_scan_status_is_announced(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            panel.limit_reached = true;
            cx.notify();
        });
        cx.run_until_parked();
        // The list has rows, so only the toolbar's status says this.
        assert!(a11y_tree(cx).contains("\"Found 3 TODO items in 2 files (limit reached)\""));
    }

    fn entry(author: &str) -> BlameEntry {
        BlameEntry {
            sha: "0123456789abcdef0123456789abcdef01234567"
                .parse()
                .expect("valid sha"),
            range: 0..2,
            original_line_number: 1,
            author: Some(author.into()),
            author_mail: None,
            author_time: Some(500),
            author_tz: None,
            committer_name: None,
            committer_email: None,
            committer_time: None,
            committer_tz: None,
            summary: None,
            previous: None,
            filename: "a.txt".into(),
            boundary: false,
        }
    }

    #[gpui::test]
    async fn refresh_reads_blame_again(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let fs = panel.read_with(cx, |panel, _| panel.fs.clone()).as_fake();
        fs.insert_tree("/project/.git", serde_json::json!({})).await;
        cx.run_until_parked();
        fs.set_blame_for_repo(
            Path::new("/project/.git"),
            vec![(
                git::repository::repo_path("a.txt"),
                git::blame::Blame {
                    entries: vec![entry("Right Author")],
                    ..Default::default()
                },
            )],
        );
        let author = |cx: &mut gpui::VisualTestContext| {
            panel.read_with(cx, |panel, _| {
                panel.items[0].blame.as_ref().map(|(name, _)| name.clone())
            })
        };
        panel.update(cx, |panel, cx| {
            let buffer = panel.items[0].buffer.clone();
            let version = buffer.read(cx).version();
            panel.blame.insert(
                buffer.entity_id(),
                FileBlame {
                    version,
                    entries: Some(vec![entry("Wrong Author")]),
                    outdated: false,
                },
            );
            panel.apply_blame(cx);
        });
        assert_eq!(author(cx), Some("Wrong Author".into()));
        // The old author shows until the new one is read.
        panel.update(cx, |panel, cx| {
            panel.refresh(cx);
            let items = std::mem::take(&mut panel.items);
            panel.finish(items, false, None, cx);
            let (name, _) = panel.items[0].blame.as_ref().expect("still blamed");
            assert_eq!(name, "Wrong Author");
        });
        cx.run_until_parked();
        assert_eq!(author(cx), Some("Right Author".into()));
        panel.update(cx, |panel, _| {
            for blame in panel.blame.values_mut() {
                blame.entries = Some(vec![entry("Wrong Author")]);
            }
        });
        click(cx, "zenith-todo-refresh");
        assert_eq!(author(cx), Some("Right Author".into()));

        // A line added above, not saved: the item keeps its own author.
        let mut second = entry("Second Author");
        second.range = 1..2;
        let mut first = entry("First Author");
        first.range = 0..1;
        panel.update(cx, |panel, cx| {
            let buffer = panel.items[0].buffer.clone();
            buffer.update(cx, |buffer, cx| buffer.edit([(0..0, "\n")], None, cx));
            first.range = 1..2;
            second.range = 2..3;
            let blame = FileBlame {
                version: buffer.read(cx).version(),
                entries: Some(vec![first, second]),
                outdated: false,
            };
            panel.blame.insert(buffer.entity_id(), blame);
            panel.apply_blame(cx);
        });
        assert_eq!(author(cx), Some("First Author".into()));
    }

    #[gpui::test]
    async fn an_author_filter_waits_for_the_authors(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            panel.blaming = true;
            panel.set_age_filter(Age::Week, cx);
        });
        cx.run_until_parked();
        assert!(a11y_tree(cx).contains(READING_AUTHORS));
        panel.update(cx, |panel, cx| {
            let items = std::mem::take(&mut panel.items);
            panel.finish(items, false, None, cx);
        });
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        assert!(!tree.contains(READING_AUTHORS));
        assert!(tree.contains("No TODO items match"));
    }

    /// What the blame task does for one file, blamed at `version`.
    fn read_authors(
        panel: &mut TodoPanel,
        buffer: &Entity<Buffer>,
        version: clock::Global,
        cx: &mut Context<TodoPanel>,
    ) {
        let blame = FileBlame {
            version,
            entries: Some(vec![entry("Nadia")]),
            outdated: false,
        };
        panel.blame.insert(buffer.entity_id(), blame);
        panel.apply_blame(cx);
        panel.rebuild_rows(cx);
    }

    /// Shows Nadia's items, selects `row`, then edits a.txt and saves it: it has no authors until
    /// they are read again, so its rows are gone.
    fn save_under_an_author_filter(
        panel: &Entity<TodoPanel>,
        row: usize,
        cx: &mut gpui::VisualTestContext,
    ) -> Entity<Buffer> {
        let (a, b) = panel.read_with(cx, |panel, _| {
            (panel.items[0].buffer.clone(), panel.items[2].buffer.clone())
        });
        panel.update(cx, |panel, cx| {
            for buffer in [&a, &b] {
                read_authors(panel, buffer, buffer.read(cx).version(), cx);
            }
            panel.set_author_filter(Some("Nadia".into()), cx);
            panel.select(row, cx);
        });
        type_at_the_end(&a, cx);
        panel.update(cx, |panel, cx| {
            save(panel, cx);
            assert_eq!(panel.row_text(&panel.rows[0]), "b.txt 1 item");
        });
        a
    }

    fn type_at_the_end(buffer: &Entity<Buffer>, cx: &mut gpui::VisualTestContext) {
        buffer.update(cx, |buffer, cx| {
            let end = buffer.len();
            buffer.edit([(end..end, "x\n")], None, cx)
        });
    }

    fn save(panel: &mut TodoPanel, cx: &mut Context<TodoPanel>) {
        let items = std::mem::take(&mut panel.items);
        panel.finish(items, false, None, cx);
    }

    fn selected_text(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) -> String {
        panel.read_with(cx, |panel, _| {
            panel.row_text(&panel.rows[panel.selected.expect("a row is selected")])
        })
    }

    #[gpui::test]
    async fn the_selection_waits_for_the_authors_of_a_saved_file(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let a = save_under_an_author_filter(&panel, 1, cx);
        panel.update(cx, |panel, cx| {
            read_authors(panel, &a, a.read(cx).version(), cx)
        });
        assert_eq!(selected_text(&panel, cx), "1 // TODO: one");
    }

    #[gpui::test]
    async fn the_selection_waits_when_typing_goes_on_after_a_save(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        // The item, and the group it is in.
        for (row, text) in [(1, "1 // TODO: one"), (0, "a.txt 2 items")] {
            let a = save_under_an_author_filter(&panel, row, cx);
            let saved = a.read_with(cx, |buffer, _| buffer.version());
            type_at_the_end(&a, cx);
            panel.update(cx, |panel, cx| {
                // The authors arrive for the text as it was saved, and the task ends.
                read_authors(panel, &a, saved, cx);
                panel.blaming = false;
                panel.rebuild_rows(cx);
                assert_eq!(panel.rows.len(), 2);
                save(panel, cx);
                read_authors(panel, &a, a.read(cx).version(), cx);
            });
            assert_eq!(selected_text(&panel, cx), text);
        }
    }

    #[gpui::test]
    async fn left_and_right_take_the_selection_from_a_row_that_is_gone(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_, panel, cx) = panel_fixture(cx).await;
        for closes in [true, false] {
            let a = save_under_an_author_filter(&panel, 0, cx);
            panel.update(cx, |panel, cx| {
                if closes {
                    panel.select_parent(cx);
                } else {
                    panel.select_child(cx);
                }
                read_authors(panel, &a, a.read(cx).version(), cx);
            });
            assert_eq!(selected_text(&panel, cx), "b.txt 1 item");
        }
    }

    #[gpui::test]
    async fn the_selection_stays_on_its_item(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let selected = |cx: &mut gpui::VisualTestContext| {
            panel.read_with(cx, |panel, _| {
                panel.selected.map(|ix| panel.row_text(&panel.rows[ix]))
            })
        };
        panel.update(cx, |panel, cx| panel.select(4, cx));
        assert_eq!(selected(cx).as_deref(), Some("1 // TODO: three"));
        // A new item above it, and a line above it in its own file.
        let (a, b) = panel.read_with(cx, |panel, _| {
            (panel.items[0].buffer.clone(), panel.items[2].buffer.clone())
        });
        for (buffer, text) in [(a, "// TODO: zero\n"), (b, "\n")] {
            buffer.update(cx, |buffer, cx| buffer.edit([(0..0, text)], None, cx));
            panel.update(cx, |panel, cx| panel.rescan_buffer(buffer, cx));
            cx.run_until_parked();
        }
        assert_eq!(selected(cx).as_deref(), Some("2 // TODO: three"));
        // The list empties and fills again.
        for text in ["nothing", ""] {
            panel.update(cx, |panel, cx| panel.set_text_filter(text, cx));
        }
        assert_eq!(selected(cx).as_deref(), Some("2 // TODO: three"));
        panel.update(cx, |panel, cx| panel.select(4, cx));
        assert_eq!(selected(cx).as_deref(), Some("b.txt 1 item"));
        panel.update(cx, |panel, cx| {
            panel.toggle_node(panel.items[0].path.clone(), cx)
        });
        assert_eq!(selected(cx).as_deref(), Some("b.txt 1 item"));
    }

    #[gpui::test]
    async fn a_file_opened_on_its_own_shows_its_path(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        let fs = panel.read_with(cx, |panel, _| panel.fs.clone()).as_fake();
        fs.insert_tree("/other", serde_json::json!({ "notes.txt": "// TODO: x\n" }))
            .await;
        workspace
            .update_in(cx, |workspace, window, cx| {
                let options = workspace::OpenOptions::default();
                workspace.open_abs_path("/other/notes.txt".into(), options, window, cx)
            })
            .await
            .expect("the file opens");
        panel.update(cx, |panel, cx| panel.set_scope(Scope::CurrentFile, cx));
        cx.run_until_parked();
        panel.read_with(cx, |panel, cx| {
            assert_eq!(
                panel.row_label(&panel.rows[0], cx),
                "notes.txt, /other/notes.txt, 1 item"
            );
        });
    }

    #[gpui::test]
    async fn a_pattern_past_the_marker_makes_one_switch(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .todo
                        .get_or_insert_default()
                        .patterns = Some(vec![r"\bTODO\b.*".into()]);
                });
            });
        });
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.switches, [(SharedString::from("TODO"), 2)]);
        });
    }

    #[gpui::test]
    async fn opening_on_the_current_file_scope_does_not_panic(cx: &mut gpui::TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .todo
                        .get_or_insert_default()
                        .scope = Some(ZenithTodoScope::CurrentFile);
                });
            });
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree("/project", serde_json::json!({ "a.txt": "// TODO: one\n" }))
            .await;
        let project =
            Project::test(app_state.fs.clone(), [std::path::Path::new("/project")], cx).await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens");
        let panel = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.focus_panel::<TodoPanel>(window, cx)
            })
            .expect("panel is registered");
        cx.run_until_parked();
        assert_eq!(texts(&panel, cx), ["a.txt 1 item", "1 // TODO: one"]);
    }

    /// A scanned panel on a repository that holds `files`, each line 1 blamed on Nadia.
    async fn repo_panel(
        files: Vec<(String, String)>,
        cx: &mut gpui::TestAppContext,
    ) -> (
        Entity<workspace::Workspace>,
        Entity<TodoPanel>,
        &mut gpui::VisualTestContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            app_state
        });
        let fs = app_state.fs.as_fake();
        let mut tree = serde_json::Map::new();
        tree.insert(".git".to_string(), serde_json::json!({}));
        for (name, text) in &files {
            tree.insert(name.clone(), serde_json::Value::String(text.clone()));
        }
        fs.insert_tree("/project", serde_json::Value::Object(tree))
            .await;
        fs.set_blame_for_repo(
            Path::new("/project/.git"),
            files
                .iter()
                .map(|(name, _)| {
                    let blame = git::blame::Blame {
                        entries: vec![entry("Nadia")],
                        ..Default::default()
                    };
                    (git::repository::repo_path(name), blame)
                })
                .collect(),
        );
        let project =
            Project::test(app_state.fs.clone(), [std::path::Path::new("/project")], cx).await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.focus_panel::<TodoPanel>(window, cx)
            })
            .expect("panel is registered");
        cx.run_until_parked();
        // The repository may be found after the first scan.
        panel.update(cx, |panel, cx| panel.refresh(cx));
        cx.run_until_parked();
        (workspace, panel, cx)
    }

    /// `count` files `f000.txt`…, one TODO each.
    fn numbered(count: usize) -> Vec<(String, String)> {
        (0..count)
            .map(|ix| (format!("f{ix:03}.txt"), "// TODO: x\n".to_string()))
            .collect()
    }

    /// The rows of the markers at `ranges` in `buffer`, as a scan builds them.
    fn found(buffer: &Entity<Buffer>, ranges: &[(usize, usize)], cx: &App) -> Vec<TodoItem> {
        let snapshot = buffer.read(cx).snapshot();
        let ranges = ranges
            .iter()
            .map(|&(start, end)| snapshot.anchor_after(start)..snapshot.anchor_before(end))
            .collect();
        Found::read(buffer.clone(), ranges, cx)
            .expect("a file")
            .items()
    }

    fn buffers(
        panel: &Entity<TodoPanel>,
        cx: &mut gpui::VisualTestContext,
    ) -> (Entity<Buffer>, Entity<Buffer>) {
        panel.read_with(cx, |panel, _| {
            (panel.items[0].buffer.clone(), panel.items[2].buffer.clone())
        })
    }

    /// Starts a scan that never reports; the test stands in for the search.
    fn hold_scan(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) {
        panel.update(cx, |panel, cx| {
            panel.rescan(cx);
            panel.scan_task = Task::ready(());
        });
    }

    #[gpui::test]
    async fn a_scan_shows_rows_before_it_ends(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(300), cx).await;
        panel.update(cx, |panel, cx| {
            panel.items.clear();
            panel.rebuild_rows(cx);
            panel.rescan(cx);
        });
        let executor = cx.executor();
        let mut early = false;
        while executor.tick() {
            early |= panel.read_with(cx, |panel, _| {
                panel.scan.is_some() && !panel.items.is_empty()
            });
        }
        cx.run_until_parked();
        assert!(early, "rows only came at the end");
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.items.len(), 300);
            assert!(panel.scan.is_none());
        });
    }

    #[gpui::test]
    async fn a_save_during_a_scan_keeps_its_rows(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let (a, b) = buffers(&panel, cx);
        let stale = panel.update(cx, |_, cx| found(&a, &[(3, 7)], cx));
        hold_scan(&panel, cx);
        a.update(cx, |buffer, cx| {
            let len = buffer.len();
            buffer.edit([(0..len, "// TODO: new\n")], None, cx)
        });
        panel.update(cx, |panel, cx| panel.rescan_buffer(a.clone(), cx));
        cx.run_until_parked();
        // The save does not end the scan.
        panel.read_with(cx, |panel, _| assert!(panel.scan.is_some()));
        panel.update(cx, |panel, cx| {
            panel.add_files(vec![(a.entity_id(), stale)], cx);
            let fresh = found(&b, &[(3, 7)], cx);
            panel.add_files(vec![(b.entity_id(), fresh)], cx);
            panel.end_scan(false, cx);
        });
        assert_eq!(
            texts(&panel, cx),
            [
                "a.txt 1 item",
                "1 // TODO: new",
                "b.txt 1 item",
                "1 // TODO: three",
            ]
        );
    }

    #[gpui::test]
    async fn a_file_the_scan_does_not_report_leaves(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let (a, _) = buffers(&panel, cx);
        hold_scan(&panel, cx);
        panel.update(cx, |panel, cx| {
            let items = found(&a, &[(3, 7), (16, 21)], cx);
            panel.add_files(vec![(a.entity_id(), items)], cx);
            panel.end_scan(false, cx);
        });
        assert_eq!(
            texts(&panel, cx),
            ["a.txt 2 items", "1 // TODO: one", "2 // FIXME: two"]
        );
    }

    #[gpui::test]
    async fn the_selection_stays_on_its_row_while_files_stream_in(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let (a, _) = buffers(&panel, cx);
        hold_scan(&panel, cx);
        panel.update(cx, |panel, cx| {
            panel.select(4, cx);
            let items = found(&a, &[(3, 7)], cx);
            panel.add_files(vec![(a.entity_id(), items)], cx);
        });
        assert_eq!(selected_text(&panel, cx), "1 // TODO: three");
        assert_eq!(texts(&panel, cx).len(), 4);
        // Rows added above the selected one move it down.
        panel.update(cx, |panel, cx| {
            panel.select(2, cx);
            let items = found(&a, &[(3, 7), (16, 21)], cx);
            panel.add_files(vec![(a.entity_id(), items)], cx);
        });
        assert_eq!(selected_text(&panel, cx), "b.txt 1 item");
    }

    #[gpui::test]
    async fn stop_keeps_the_rows_and_says_so(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update_in(cx, |panel, window, cx| {
            panel.rescan(cx);
            panel.stop_scan(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(texts(&panel, cx).len(), 5);
        panel.read_with(cx, |panel, _| {
            assert!(panel.scan.is_none());
            assert_eq!(panel.status_text().as_deref(), Some("Scan stopped"));
        });
    }

    #[gpui::test]
    async fn an_old_scan_does_not_report_into_a_new_scope(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            panel.rescan(cx);
            panel.set_scope(Scope::CurrentFile, cx);
        });
        cx.run_until_parked();
        assert!(texts(&panel, cx).is_empty());
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.summary(), "No file is open.");
        });
    }

    #[gpui::test]
    async fn rows_outside_a_new_scope_leave_at_once(cx: &mut gpui::TestAppContext) {
        let (workspace, panel, cx) = panel_fixture(cx).await;
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    "/project/a.txt".into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens");
        cx.run_until_parked();
        panel.update(cx, |panel, cx| panel.set_scope(Scope::CurrentFile, cx));
        assert_eq!(
            texts(&panel, cx),
            ["a.txt 2 items", "1 // TODO: one", "2 // FIXME: two"]
        );
        panel.read_with(cx, |panel, _| {
            let status = panel.status_text().expect("a status");
            assert!(status.starts_with("Updated "), "{status}");
        });
    }

    #[test]
    fn scanning_wording() {
        assert_eq!(scanning_text(0), "Scanning…");
        assert_eq!(scanning_text(1), "Scanning 1 file");
        assert_eq!(scanning_text(1204), "Scanning 1,204 files");
    }

    #[gpui::test]
    async fn the_first_scan_shows_its_state_and_keeps_the_focus(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(16.0.into())
                });
            });
        });
        panel.update(cx, |panel, cx| {
            panel.items.clear();
            panel.rebuild_rows(cx);
        });
        hold_scan(&panel, cx);
        cx.run_until_parked();
        assert!(a11y_tree(cx).contains("\"Scanning 2 files\""));
        let bar = cx.debug_bounds("zenith-todo-scan-bar").expect("the bar");
        assert_eq!(bar.size.height, px(4.));
        let stop = cx.debug_bounds("zenith-todo-stop").expect("Stop");
        assert_eq!(stop.size.height, px(24.));
        panel.update_in(cx, |panel, window, _| {
            assert!(panel.list_focus.is_focused(window));
        });
    }

    #[gpui::test]
    async fn a_scan_with_rows_has_stop_beside_refresh(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        hold_scan(&panel, cx);
        tab_to(cx, "Filter by age");
        press(cx, "tab");
        assert_eq!(focused_label(cx), "Stop");
        press(cx, "tab");
        assert_eq!(focused_label(cx), "Refresh");
        assert!(cx.debug_bounds("zenith-todo-scan-head").is_none());
    }

    #[gpui::test]
    async fn stop_hands_the_focus_to_the_list(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        hold_scan(&panel, cx);
        tab_to(cx, "Stop");
        press(cx, "enter");
        assert_eq!(focused_label(cx), "a.txt, 2 items");
        assert!(a11y_tree(cx).contains("\"Scan stopped\""));
    }

    #[gpui::test]
    async fn the_list_has_the_focus_when_a_scan_ends_under_stop(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        let (a, b) = buffers(&panel, cx);
        hold_scan(&panel, cx);
        tab_to(cx, "Stop");
        panel.update(cx, |panel, cx| {
            let items = found(&a, &[(3, 7), (16, 21)], cx);
            panel.add_files(vec![(a.entity_id(), items)], cx);
            let items = found(&b, &[(3, 7)], cx);
            panel.add_files(vec![(b.entity_id(), items)], cx);
            panel.end_scan(false, cx);
        });
        draw_a11y(cx);
        cx.run_until_parked();
        assert_eq!(focused_label(cx), "a.txt, 2 items");
    }

    fn outdate(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) {
        panel.update(cx, |panel, _| {
            for blame in panel.blame.values_mut() {
                blame.outdated = true;
            }
        });
    }

    /// How many cached blames are out of date, of how many.
    fn outdated(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) -> (usize, usize) {
        panel.read_with(cx, |panel, _| {
            let old = panel.blame.values().filter(|blame| blame.outdated).count();
            (old, panel.blame.len())
        })
    }

    #[gpui::test]
    async fn blame_stops_at_200_files_and_says_so(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(201), cx).await;
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.blame.len(), 200);
            assert!(panel.items[199].blame.is_some());
            assert!(panel.items[200].blame.is_none());
        });
        assert!(a11y_tree(cx).contains("\"Author and age are known for the first 200 files.\""));
    }

    #[gpui::test]
    async fn blame_of_200_files_has_no_notice(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(200), cx).await;
        panel.read_with(cx, |panel, _| assert_eq!(panel.blame.len(), 200));
        assert!(!a11y_tree(cx).contains("Author and age are known"));
    }

    #[gpui::test]
    async fn a_large_file_is_not_blamed(cx: &mut gpui::TestAppContext) {
        let big = format!("// TODO: x\n{}", "x".repeat(1_000_000));
        let files = vec![
            ("big.txt".to_string(), big),
            ("s.txt".to_string(), "// TODO: x\n".to_string()),
        ];
        let (_, panel, cx) = repo_panel(files, cx).await;
        panel.read_with(cx, |panel, _| {
            let big = &panel.blame[&panel.items[0].buffer.entity_id()];
            assert!(big.entries.is_none());
            assert!(panel.items[0].blame.is_none());
            let author = panel.items[1].blame.as_ref().map(|(name, _)| name.clone());
            assert_eq!(author, Some("Nadia".into()));
        });
    }

    #[gpui::test]
    async fn a_blamed_file_updates_its_own_items(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            panel.items[2].blame = Some(("Sentinel".into(), 0));
            let buffer = panel.items[0].buffer.clone();
            let blame = FileBlame {
                version: buffer.read(cx).version(),
                entries: Some(vec![entry("Nadia")]),
                outdated: false,
            };
            panel.deliver_blame(&buffer, blame, cx);
            assert_eq!(panel.items[0].blame, Some(("Nadia".into(), 500)));
            assert_eq!(panel.items[2].blame, Some(("Sentinel".into(), 0)));
        });
    }

    #[gpui::test]
    async fn hiding_the_panel_stops_blame_and_showing_resumes_it(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(3), cx).await;
        outdate(&panel, cx);
        panel.update_in(cx, |panel, window, cx| {
            panel.refresh_blame(cx);
            panel.set_active(false, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(outdated(&panel, cx), (3, 3));
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        cx.run_until_parked();
        assert_eq!(outdated(&panel, cx), (0, 3));
    }

    #[gpui::test]
    async fn a_new_scan_stops_blame(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(3), cx).await;
        outdate(&panel, cx);
        panel.update(cx, |panel, cx| panel.refresh_blame(cx));
        hold_scan(&panel, cx);
        cx.run_until_parked();
        assert_eq!(outdated(&panel, cx), (3, 3));
    }

    #[gpui::test]
    async fn a_filtered_list_is_not_rebuilt_for_every_blamed_file(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(200), cx).await;
        panel.update(cx, |panel, cx| {
            panel.set_author_filter(Some("Nadia".into()), cx)
        });
        outdate(&panel, cx);
        panel.update(cx, |panel, cx| {
            panel.rebuilds = 0;
            panel.refresh_blame(cx);
        });
        cx.run_until_parked();
        // The first file, and the end.
        panel.read_with(cx, |panel, _| assert_eq!(panel.rebuilds, 2));
    }

    #[gpui::test]
    async fn the_selection_does_not_wait_for_a_file_past_the_cap(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(201), cx).await;
        panel.update(cx, |panel, cx| {
            // The item of the last file.
            panel.select(401, cx);
            panel.set_author_filter(Some("Nadia".into()), cx);
            assert!(!panel.awaits_authors(cx));
        });
    }

    #[test]
    fn the_blame_of_a_line_is_found_among_several() {
        let mut first = entry("First");
        first.range = 1..2;
        let mut second = entry("Second");
        second.range = 2..3;
        let entries = prepare_blame(vec![second, first], &Me::default());
        let authors: Vec<_> = (0..4).map(|row| line_blame(&entries, row, 900).0).collect();
        assert_eq!(
            authors,
            [NOT_COMMITTED, "First", "Second", NOT_COMMITTED].map(SharedString::from)
        );
    }

    #[test]
    fn your_lines_match_by_name_or_address() {
        let me = Me {
            name: Some("Nadia Karim".into()),
            mail: Some("nadia@x.test".into()),
        };
        let line = |name: &str, mail: &str| {
            let mut line = entry(name);
            line.author_mail = Some(mail.into());
            line
        };
        assert!(is_me(&line("Nadia Karim", "<other@x.test>"), &me));
        assert!(is_me(&line("N. K.", "<NADIA@x.test>"), &me));
        assert!(!is_me(&line("N. K.", "<other@x.test>"), &me));
        assert!(!is_me(
            &line("Nadia Karim", "<nadia@x.test>"),
            &Me::default()
        ));
        let entries = prepare_blame(vec![line("N. K.", "<nadia@x.test>")], &me);
        assert_eq!(line_blame(&entries, 0, 900), (YOU.into(), 500));
    }

    #[gpui::test]
    async fn the_author_menu_lists_you_first(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        panel.update(cx, |panel, _| {
            panel.me = Some(Me {
                name: Some("Sam".into()),
                mail: None,
            });
        });
        set_blame(&panel, cx);
        let entries = |cx: &mut gpui::VisualTestContext| {
            panel.read_with(cx, |panel, _| panel.author_entries())
        };
        assert_eq!(
            entries(cx),
            [
                None,
                Some("You".into()),
                Some("Nadia Karim".into()),
                Some(NOT_COMMITTED.into()),
            ]
        );
        tab_to(cx, "Filter by author");
        press(cx, "enter");
        assert!(a11y_tree(cx).contains("\"You\""));
        panel.update(cx, |panel, _| panel.me = Some(Me::default()));
        assert_eq!(
            entries(cx),
            [None, Some("Nadia Karim".into()), Some(NOT_COMMITTED.into()),]
        );
    }

    /// A diff that adds `lines` to one file.
    fn adds(path: &str, lines: &[&str]) -> String {
        let mut diff = format!("diff --git a/{path} b/{path}\n+++ b/{path}\n@@ -0,0 +1 @@\n");
        for line in lines {
            diff.push('+');
            diff.push_str(line);
            diff.push('\n');
        }
        diff
    }

    fn banner_of(diff: &str) -> Option<Banner> {
        let regex = build_regex(&combined_pattern(&[])).expect("valid pattern");
        banner(diff, &regex)
    }

    #[test]
    fn the_banner_counts_markers_and_files() {
        let diff = format!(
            "{}{}",
            adds("src/a.rs", &["// TODO: new one", "++ y // HACK"]),
            adds("new.php", &["<?php # @todo x"])
        );
        let found = banner_of(&diff).expect("a banner");
        assert_eq!(found.title, "This commit adds 3 TODO items");
        assert_eq!(
            found.message,
            "(1 @todo, 1 HACK, 1 TODO) in 2 changed files."
        );
    }

    #[test]
    fn the_banner_wording_and_order() {
        let one = banner_of(&adds("a.rs", &["// TODO: a"])).expect("a banner");
        assert_eq!(one.title, "This commit adds 1 TODO item");
        assert_eq!(one.message, "(1 TODO) in 1 changed file.");
        assert_eq!(
            one.detail,
            "Review it before committing. Existing items are not counted."
        );
        let lines = ["// HACK: h", "// TODO: a", "// TODO: b", "// TODO: c"];
        let many = banner_of(&adds("a.rs", &lines)).expect("a banner");
        assert_eq!(many.message, "(3 TODO, 1 HACK) in 1 changed file.");
        assert_eq!(
            many.detail,
            "Review them before committing. Existing items are not counted."
        );
        let two = banner_of(&adds("a.rs", &["// TODO: a", "// FIXME: b"])).expect("a banner");
        assert_eq!(two.message, "(1 FIXME, 1 TODO) in 1 changed file.");
        assert!(banner_of(&adds("a.rs", &["let a = 1;"])).is_none());
    }

    #[test]
    fn a_very_long_diff_has_no_banner() {
        let mut diff = adds("a.rs", &["// TODO: a"]);
        diff.push_str(&" ".repeat(5_000_001 - diff.len()));
        assert_eq!(diff.len(), 5_000_001);
        assert!(banner_of(&diff).is_none());
    }

    fn show_banner(panel: &Entity<TodoPanel>, path: &str, cx: &mut gpui::VisualTestContext) {
        panel.update(cx, |panel, cx| {
            panel.banner = banner_of(&adds(path, &["// TODO: a"]));
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn drawn(cx: &mut gpui::VisualTestContext, selector: &'static str) -> bool {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.debug_bounds(selector).is_some()
    }

    #[gpui::test]
    async fn a_closed_banner_returns_only_for_other_lines(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        show_banner(&panel, "a.rs", cx);
        click(cx, "zenith-todo-dismiss");
        assert!(!drawn(cx, "zenith-todo-banner"));
        panel.update_in(cx, |panel, window, _| {
            assert!(panel.list_focus.is_focused(window));
        });
        show_banner(&panel, "a.rs", cx);
        assert!(!drawn(cx, "zenith-todo-banner"));
        show_banner(&panel, "b.rs", cx);
        assert!(drawn(cx, "zenith-todo-banner"));
    }

    #[gpui::test]
    async fn review_shows_the_changed_files(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        show_banner(&panel, "a.rs", cx);
        click(cx, "zenith-todo-review");
        panel.update_in(cx, |panel, window, _| {
            assert_eq!(panel.scope, Scope::ChangedFiles);
            assert!(panel.list_focus.is_focused(window));
        });
    }

    /// Edits and saves the first listed file.
    async fn save_first(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) {
        let (project, buffer) = panel.read_with(cx, |panel, _| {
            (panel.project.clone(), panel.items[0].buffer.clone())
        });
        type_at_the_end(&buffer, cx);
        project
            .update(cx, |project, cx| project.save_buffer(buffer, cx))
            .await
            .expect("the file saves");
        cx.run_until_parked();
    }

    fn pass_the_banner_delay(cx: &mut gpui::VisualTestContext) {
        cx.executor().advance_clock(BANNER_DELAY);
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn many_saves_make_one_diff_and_a_hidden_panel_none(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(1), cx).await;
        panel.update(cx, |panel, _| panel.diffs = 0);
        for _ in 0..3 {
            save_first(&panel, cx).await;
        }
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 1));
        panel.update_in(cx, |panel, window, cx| {
            panel.diffs = 0;
            panel.set_active(false, window, cx);
        });
        save_first(&panel, cx).await;
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 0));
    }

    #[gpui::test]
    async fn an_untrusted_project_is_never_diffed(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| project::trusted_worktrees::init(Default::default(), cx));
        let (_, panel, cx) = repo_panel(numbered(1), cx).await;
        save_first(&panel, cx).await;
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, cx| {
            let git_store = panel.project.read(cx).git_store().read(cx);
            assert!(git_store.active_repository().is_some());
            assert_eq!(panel.diffs, 0);
        });
    }

    /// Turns the trust feature on; call it before the panel is made.
    fn require_trust(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| project::trusted_worktrees::init(Default::default(), cx));
    }

    /// The trust store, the panel's worktree store and its first worktree.
    fn trust_parts(
        panel: &Entity<TodoPanel>,
        cx: &mut gpui::VisualTestContext,
    ) -> (
        Entity<project::trusted_worktrees::TrustedWorktreesStore>,
        Entity<project::worktree_store::WorktreeStore>,
        WorktreeId,
    ) {
        let store = cx
            .update(|_, cx| TrustedWorktrees::try_get_global(cx))
            .expect("the trust feature is on");
        let (worktree_store, id) = panel.read_with(cx, |panel, cx| {
            let project = panel.project.read(cx);
            let worktree = project.visible_worktrees(cx).next().expect("a worktree");
            (project.worktree_store(), worktree.read(cx).id())
        });
        (store, worktree_store, id)
    }

    fn trust_the_worktree(panel: &Entity<TodoPanel>, cx: &mut gpui::VisualTestContext) {
        let (store, worktree_store, id) = trust_parts(panel, cx);
        store.update(cx, |store, cx| {
            let paths = [project::trusted_worktrees::PathTrust::Worktree(id)];
            store.trust(&worktree_store, paths.into_iter().collect(), cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn a_lone_file_is_not_diffed_for_trust_given_elsewhere(cx: &mut gpui::TestAppContext) {
        require_trust(cx);
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            init(cx);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/project",
                serde_json::json!({ ".git": {}, "a.txt": "// TODO: one\n" }),
            )
            .await;
        let project = Project::test(
            app_state.fs.clone(),
            [std::path::Path::new("/project/a.txt")],
            cx,
        )
        .await;
        let (multi_workspace, cx) = cx
            .add_window_view(|window, cx| workspace::MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let panel = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.focus_panel::<TodoPanel>(window, cx)
            })
            .expect("panel is registered");
        cx.run_until_parked();
        let (store, worktree_store, _) = trust_parts(&panel, cx);
        store.update(cx, |store, cx| {
            let elsewhere = project::trusted_worktrees::PathTrust::AbsPath("/elsewhere".into());
            store.trust(&worktree_store, [elsewhere].into_iter().collect(), cx);
        });
        save_first(&panel, cx).await;
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, cx| {
            let git_store = panel.project.read(cx).git_store().read(cx);
            assert!(git_store.active_repository().is_some());
            assert_eq!(panel.diffs, 0);
            assert!(panel.blame.is_empty());
        });
    }

    #[gpui::test]
    async fn blame_waits_for_trust(cx: &mut gpui::TestAppContext) {
        require_trust(cx);
        let (_, panel, cx) = repo_panel(numbered(2), cx).await;
        panel.read_with(cx, |panel, _| {
            assert!(panel.blame.is_empty());
            assert!(panel.items.iter().all(|item| item.blame.is_none()));
            assert!(!panel.blaming);
        });
        trust_the_worktree(&panel, cx);
        panel.read_with(cx, |panel, _| {
            let authors: Vec<_> = panel
                .items
                .iter()
                .filter_map(|item| item.blame.as_ref().map(|(name, _)| name.clone()))
                .collect();
            assert_eq!(authors, ["Nadia", "Nadia"].map(SharedString::from));
        });
    }

    #[gpui::test]
    async fn trust_taken_away_ends_the_blame_pass(cx: &mut gpui::TestAppContext) {
        require_trust(cx);
        let (_, panel, cx) = repo_panel(numbered(3), cx).await;
        trust_the_worktree(&panel, cx);
        outdate(&panel, cx);
        panel.update(cx, |panel, cx| panel.refresh_blame(cx));
        let executor = cx.executor();
        while outdated(&panel, cx).0 == 3 {
            assert!(executor.tick(), "no file was blamed");
        }
        // The second file is under way; the third has not been asked for.
        let (store, worktree_store, id) = trust_parts(&panel, cx);
        store.update(cx, |store, cx| {
            let paths = [project::trusted_worktrees::PathTrust::Worktree(id)];
            store.restrict(worktree_store.downgrade(), paths.into_iter().collect(), cx);
        });
        cx.run_until_parked();
        assert_eq!(outdated(&panel, cx), (1, 3));
    }

    #[gpui::test]
    async fn an_early_batch_does_not_take_the_kept_selection(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let (a, b) = buffers(&panel, cx);
        panel.update(cx, |panel, cx| {
            panel.select(4, cx);
            // No repository, so no changed files: the list empties.
            panel.set_scope(Scope::ChangedFiles, cx);
            panel.scope = Scope::Project;
        });
        hold_scan(&panel, cx);
        panel.update(cx, |panel, cx| {
            let items = found(&a, &[(3, 7), (16, 21)], cx);
            panel.add_files(vec![(a.entity_id(), items)], cx);
            let items = found(&b, &[(3, 7)], cx);
            panel.add_files(vec![(b.entity_id(), items)], cx);
        });
        assert_eq!(selected_text(&panel, cx), "1 // TODO: three");
    }

    #[gpui::test]
    async fn a_new_list_selects_its_top_row_whatever_arrives_first(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let (a, b) = buffers(&panel, cx);
        panel.update(cx, |panel, cx| {
            panel.items.clear();
            panel.selected = Some(0);
            panel.selected_id = None;
            panel.rebuild_rows(cx);
        });
        hold_scan(&panel, cx);
        panel.update(cx, |panel, cx| {
            let items = found(&b, &[(3, 7)], cx);
            panel.add_files(vec![(b.entity_id(), items)], cx);
            let items = found(&a, &[(3, 7), (16, 21)], cx);
            panel.add_files(vec![(a.entity_id(), items)], cx);
        });
        assert_eq!(selected_text(&panel, cx), "a.txt 2 items");
    }

    #[gpui::test]
    async fn a_match_on_a_very_long_line_is_left_out(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let (a, _) = buffers(&panel, cx);
        a.update(cx, |buffer, cx| {
            let len = buffer.len();
            let text = format!("// TODO: {}\n// TODO: y\n", "x".repeat(10_000));
            buffer.edit([(0..len, text)], None, cx)
        });
        let texts: Vec<_> = panel.update(cx, |_, cx| {
            found(&a, &[(3, 7), (10_013, 10_017)], cx)
                .into_iter()
                .map(|item| item.text)
                .collect()
        });
        assert_eq!(texts, ["// TODO: y"].map(SharedString::from));
    }

    #[test]
    fn a_very_long_added_line_is_not_checked() {
        let long = format!("// TODO: {}", "x".repeat(10_000));
        let regex = build_regex(&combined_pattern(&[])).expect("valid pattern");
        let found = new_todo_lines(&adds("a.rs", &[long.as_str(), "// TODO: y"]), &regex);
        assert_eq!(found, [("a.rs".to_string(), "// TODO: y".to_string())]);
    }

    /// Puts a scan task that never ends in place; the result dies with that task.
    fn watch_scan_task(
        panel: &Entity<TodoPanel>,
        cx: &mut gpui::VisualTestContext,
    ) -> std::rc::Weak<()> {
        let held = std::rc::Rc::new(());
        let watch = std::rc::Rc::downgrade(&held);
        panel.update(cx, |panel, cx| {
            panel.rescan(cx);
            panel.scan_task = cx.spawn(async move |_, _| {
                let _held = held;
                std::future::pending::<()>().await;
            });
        });
        cx.run_until_parked();
        assert!(watch.upgrade().is_some());
        watch
    }

    #[gpui::test]
    async fn stop_and_a_new_scope_drop_the_scan_task(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let watch = watch_scan_task(&panel, cx);
        panel.update_in(cx, |panel, window, cx| panel.stop_scan(window, cx));
        cx.run_until_parked();
        assert!(watch.upgrade().is_none(), "Stop");
        let watch = watch_scan_task(&panel, cx);
        // No file is open.
        panel.update(cx, |panel, cx| panel.set_scope(Scope::CurrentFile, cx));
        cx.run_until_parked();
        assert!(watch.upgrade().is_none(), "a new scope");
    }

    #[gpui::test]
    async fn a_hidden_panel_blames_nothing(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(3), cx).await;
        outdate(&panel, cx);
        panel.update_in(cx, |panel, window, cx| {
            panel.set_active(false, window, cx);
            panel.refresh_blame(cx);
        });
        cx.run_until_parked();
        assert_eq!(outdated(&panel, cx), (3, 3));
    }

    #[gpui::test]
    async fn a_running_scan_blames_nothing(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(3), cx).await;
        outdate(&panel, cx);
        hold_scan(&panel, cx);
        panel.update(cx, |panel, cx| panel.refresh_blame(cx));
        cx.run_until_parked();
        assert_eq!(outdated(&panel, cx), (3, 3));
    }

    #[gpui::test]
    async fn new_patterns_read_the_banner_again(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(1), cx).await;
        pass_the_banner_delay(cx);
        panel.update(cx, |panel, _| panel.diffs = 0);
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .todo
                        .get_or_insert_default()
                        .patterns = Some(vec!["NOTE".into()]);
                });
            });
        });
        cx.run_until_parked();
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 1));
    }

    #[gpui::test]
    async fn one_diff_is_with_git_at_a_time(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(1), cx).await;
        pass_the_banner_delay(cx);
        let repository = panel.update(cx, |panel, cx| {
            panel.diffs = 0;
            let git_store = panel.project.read(cx).git_store().read(cx);
            git_store.active_repository().expect("a repository")
        });
        // A slow job ahead in git's queue keeps the diff waiting.
        let _slow = repository.update(cx, |repository, _| {
            repository.send_job("slow", None, |_, cx| async move {
                cx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await
            })
        });
        panel.update(cx, |panel, cx| panel.schedule_banner(cx));
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 1));
        for _ in 0..3 {
            panel.update(cx, |panel, cx| panel.schedule_banner(cx));
            pass_the_banner_delay(cx);
        }
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 1));
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.diffs, 2);
            assert!(!panel.banner_reading);
        });
    }

    #[gpui::test]
    async fn a_save_outside_the_scope_ends_the_earlier_search(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            let buffer = panel.items[0].buffer.clone();
            let id = buffer.entity_id();
            panel.buffer_tasks.insert(id, Task::ready(()));
            panel.scope = Scope::CurrentFile;
            panel.rescan_buffer(buffer, cx);
            assert!(!panel.buffer_tasks.contains_key(&id));
        });
    }

    #[test]
    fn an_author_named_you_is_not_you() {
        let authors = |me: &Me| {
            prepare_blame(vec![entry("You")], me)
                .into_iter()
                .filter_map(|entry| entry.author)
                .collect::<Vec<_>>()
        };
        assert_eq!(authors(&Me::default()), ["You (commit author)"]);
        let me = Me {
            name: Some("You".into()),
            mail: None,
        };
        assert_eq!(authors(&me), ["You"]);
    }

    #[gpui::test]
    async fn an_empty_list_says_why(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        assert!(!a11y_tree(cx).contains("\"No file is open.\""));
        panel.update(cx, |panel, cx| panel.set_scope(Scope::CurrentFile, cx));
        cx.run_until_parked();
        draw_a11y(cx);
        let described = cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .any(|(_, node)| node.description() == Some("No file is open."))
        });
        assert!(described);
    }

    #[gpui::test]
    async fn the_banner_buttons_work_from_the_keyboard(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        show_banner(&panel, "a.rs", cx);
        tab_to(cx, "Dismiss");
        press(cx, "enter");
        assert!(!drawn(cx, "zenith-todo-banner"));
        assert_eq!(focused_label(cx), "a.txt, 2 items");
        show_banner(&panel, "b.rs", cx);
        tab_to(cx, "Review");
        press(cx, "enter");
        panel.update_in(cx, |panel, window, _| {
            assert_eq!(panel.scope, Scope::ChangedFiles);
            assert!(panel.list_focus.is_focused(window));
        });
    }

    #[gpui::test]
    async fn the_list_has_the_focus_when_the_banner_leaves(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        load_keymaps(cx);
        show_banner(&panel, "a.rs", cx);
        tab_to(cx, "Review");
        panel.update(cx, |panel, cx| {
            panel.banner = None;
            cx.notify();
        });
        draw_a11y(cx);
        cx.run_until_parked();
        assert_eq!(focused_label(cx), "a.txt, 2 items");
    }

    #[gpui::test]
    async fn a_scan_stopped_before_any_result_says_only_that(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        panel.update(cx, |panel, cx| {
            panel.items.clear();
            panel.rebuild_rows(cx);
        });
        hold_scan(&panel, cx);
        panel.update_in(cx, |panel, window, cx| panel.stop_scan(window, cx));
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert_eq!(panel.summary(), "Scan stopped"));
        assert!(!a11y_tree(cx).contains("Found 0"));
    }

    #[gpui::test]
    async fn the_stop_scan_action_stops_a_running_scan_only(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        cx.dispatch_action(StopScan);
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert!(!panel.stopped));
        hold_scan(&panel, cx);
        cx.run_until_parked();
        cx.dispatch_action(StopScan);
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert!(panel.scan.is_none());
            assert!(panel.stopped);
        });
    }

    #[gpui::test]
    async fn no_cap_notice_without_blame(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        let fs = panel.read_with(cx, |panel, _| panel.fs.clone()).as_fake();
        let more = numbered(200)
            .into_iter()
            .map(|(name, text)| (name, serde_json::Value::String(text)))
            .collect();
        fs.insert_tree("/project/more", serde_json::Value::Object(more))
            .await;
        cx.run_until_parked();
        panel.update(cx, |panel, cx| panel.refresh(cx));
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| assert!(panel.blame_capped));
        assert!(!a11y_tree(cx).contains("Author and age are known"));
    }

    #[gpui::test]
    async fn a_click_on_the_banner_keeps_the_list_keys(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = panel_fixture(cx).await;
        show_banner(&panel, "a.rs", cx);
        assert!(drawn(cx, "zenith-todo-banner"));
        let bounds = cx.debug_bounds("zenith-todo-banner").expect("the banner");
        let left = gpui::point(bounds.origin.x + px(4.), bounds.center().y);
        cx.simulate_click(left, gpui::Modifiers::none());
        cx.run_until_parked();
        draw_a11y(cx);
        cx.run_until_parked();
        panel.update_in(cx, |panel, window, _| {
            assert!(panel.list_focus.is_focused(window));
        });
    }

    #[gpui::test]
    async fn another_repository_does_not_wait_for_a_hung_diff(cx: &mut gpui::TestAppContext) {
        let (_, panel, cx) = repo_panel(numbered(1), cx).await;
        pass_the_banner_delay(cx);
        let (git_store, repository) = panel.update(cx, |panel, cx| {
            panel.diffs = 0;
            let git_store = panel.project.read(cx).git_store().clone();
            let repository = git_store.read(cx).active_repository();
            (git_store, repository.expect("a repository"))
        });
        // A job that never ends keeps the diff waiting.
        let _hung = repository.update(cx, |repository, _| {
            repository.send_job("hung", None, |_, _| std::future::pending::<()>())
        });
        panel.update(cx, |panel, cx| panel.schedule_banner(cx));
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 1));
        git_store.update(cx, |_, cx| {
            cx.emit(GitStoreEvent::ActiveRepositoryChanged(None))
        });
        cx.run_until_parked();
        pass_the_banner_delay(cx);
        panel.read_with(cx, |panel, _| assert_eq!(panel.diffs, 2));
    }

    #[test]
    fn markers_inside_strings_of_a_crafted_line_are_not_comments() {
        let crafted = "'//' \"#\" '{#' \"<!--\" ".repeat(400);
        assert!(!has_comment_marker(&crafted));
        assert!(has_comment_marker(&format!("{crafted}/* ")));
    }

    #[gpui::test]
    async fn a_commit_in_an_untrusted_project_is_not_checked(cx: &mut gpui::TestAppContext) {
        require_trust(cx);
        let (_, panel, cx) = repo_panel(numbered(1), cx).await;
        let repository = panel.read_with(cx, |panel, cx| {
            let git_store = panel.project.read(cx).git_store().read(cx);
            git_store.active_repository().expect("a repository")
        });
        let held = cx.update(|window, cx| hold_commit(&repository, false, window, cx, |_, _| {}));
        assert!(!held);
        trust_the_worktree(&panel, cx);
        let held = cx.update(|window, cx| hold_commit(&repository, false, window, cx, |_, _| {}));
        assert!(held);
        cx.run_until_parked();
    }
}
