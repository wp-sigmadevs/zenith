//! PhpStorm's Find in Files / Replace in Files popup (⌘⇧F / ⌘⇧R): a header with the
//! live match count and the file mask, a query box with case, word and regex toggles,
//! an In Project / Directory scope, the matching lines, an editable preview of the picked
//! one, and a hand-off to the project search tab ("Open in Find Window") that does
//! the replacing.

use std::{
    cell::Cell,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use editor::{
    Editor, EditorEvent, SelectionEffects, display_map::HighlightKey, scroll::Autoscroll,
};
use file_icons::FileIcons;
use gpui::{
    AccessibleAction, App, Bounds, BoxShadow, ClickEvent, Context, DismissEvent, Div,
    DragMoveEvent, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle, IntoElement,
    MouseButton, MouseDownEvent, MouseUpEvent, Orientation, ParentElement, Pixels, Render, Role,
    ScrollStrategy, SharedString, Styled, StyledText, Subscription, Task, TextStyleRefinement,
    UniformListScrollHandle, WeakEntity, Window, canvas, div, prelude::*, px, uniform_list,
};
use language::{BufferEvent, BufferSnapshot, HighlightId, LanguageAwareStyling};
use open_path_prompt::file_finder_settings::FileFinderSettings;
use project::{
    Project, ProjectPath,
    search::{SearchQuery, SearchResult},
};
use settings::{SeedQuerySetting, Settings as _};
use text::{Point, ToPoint as _};
use ui::{
    Button, ButtonLike, ButtonStyle, Checkbox, CommonAnimationExt, ContextMenu, ContextMenuEntry,
    DocumentationSide, IconButton, IconPosition, Label, PopoverMenu, PopoverMenuHandle, ScrollAxes,
    Scrollbars, TintColor, Tooltip, WithScrollbar, prelude::*,
};
use util::paths::PathMatcher;
use workspace::{
    DismissDecision, ModalView, Workspace, pane::DeploySearch, searchable::SearchableItem,
};

use zenith_ui::{InlineMessage, KeyCaps, Pill, Tone, ZButton, ZButtonVariant, tokens as T};

use super::{
    CycleFindContext, CycleFindScope, FocusPreviousField, ToggleFileMaskHistory, ToggleFindCase,
    ToggleFindMask, ToggleFindRegex, ToggleFindWord, TogglePinFindPopup,
    find_view::{
        CONTROL_CONTEXT, Chip, ChipFace, count_text, files_pill, footer_hint, plural_files,
        row_label, short_pattern_error, splitter_label, state_card, toggle_chip,
    },
    mask_history,
    popup::{Frame, NoDragPreview, PopupKind, preview_height, set_preview_height},
    style::{
        FIND_FIELD_HEIGHT, FIND_QUERY_HEIGHT, FIND_QUERY_ROW_HEIGHT, FIND_ROW_HEIGHT,
        FOOTER_HEIGHT, HEADER_HEIGHT, MIN_LIST_ROWS, MIN_PREVIEW_HEIGHT, PADDING, PREVIEW_HEIGHT,
        ROW_HEIGHT, SPLITTER_HEIGHT, SPLITTER_HIT_HEIGHT, VISIBLE_ROWS, popup_band,
    },
    text_3,
};

/// Ties the splitter's hover line and grip to its hover.
const SPLITTER_GROUP: &str = "zenith-find-splitter-group";

/// Marks a splitter drag, which resizes the preview.
struct ResizePreview;

/// A splitter drag in progress: where the pointer and the preview were at
/// mouse-down, and the tallest the preview may grow (known once it moves).
#[derive(Clone, Copy)]
struct SplitDrag {
    y: Pixels,
    height: Pixels,
    max: Option<Pixels>,
}

/// One line of the result list: a file's header, or one of its hits (by hit index).
/// Only the list draws these; selection, tests and the preview use hit indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    File { first_hit: usize, count: usize },
    Hit(usize),
}

/// The list's rows: each run of hits from one file, under a header that counts them.
/// `hits` are sorted by path, so a file's hits are next to each other.
fn group_rows(hits: &[Hit]) -> Vec<Row> {
    let mut rows = Vec::with_capacity(hits.len() + hits.len() / 2);
    let mut first = 0;
    while first < hits.len() {
        let count = hits[first..]
            .iter()
            .take_while(|hit| hit.project_path == hits[first].project_path)
            .count();
        rows.push(Row::File {
            first_hit: first,
            count,
        });
        rows.extend((first..first + count).map(Row::Hit));
        first += count;
    }
    rows
}

/// The preview height `wanted`, held between the least it keeps and `max`.
fn clamp_preview(wanted: Pixels, max: Pixels) -> Pixels {
    let min = px(MIN_PREVIEW_HEIGHT);
    wanted.clamp(min, max.max(min))
}

/// More hits than this say "refine the query", not "scroll".
/// How far an arrow key moves the splitter.
const SPLITTER_STEP: f32 = 10.;
/// Home and End nudge by more than any window holds; the clamp stops them at the ends.
const SPLITTER_MAX_NUDGE: f32 = 100_000.;

const MAX_HITS: usize = 300;

/// Changed Files opens this many files at most; more are searched no further.
const MAX_CHANGED_FILES: usize = 200;

/// Where the search looks: the scope dropdown's entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Scope {
    Project,
    /// The project plus the ignored folders libraries live in (`vendor/`, `node_modules/`).
    ProjectAndLibraries,
    /// The worktree of the file that was active when the popup opened.
    Module,
    /// PhpStorm's named scopes; "Open Files" is the one this popup offers.
    OpenFiles,
    /// The files git reports as changed.
    Changed,
    Directory,
}

impl Scope {
    /// The dropdown's order, as the board draws it.
    const ALL: [Self; 6] = [
        Self::Project,
        Self::ProjectAndLibraries,
        Self::Module,
        Self::OpenFiles,
        Self::Changed,
        Self::Directory,
    ];

    /// The order the cycle key walks: the built order (Open Files last, so the cycle still
    /// wraps from it to Project) with the two new scopes slotted in.
    const CYCLE: [Self; 6] = [
        Self::Project,
        Self::ProjectAndLibraries,
        Self::Module,
        Self::Directory,
        Self::Changed,
        Self::OpenFiles,
    ];

    /// The menu entry.
    fn label(self) -> &'static str {
        match self {
            Self::Project => "Project Files",
            Self::ProjectAndLibraries => "Project and External Libraries",
            Self::Module => "Module",
            Self::Directory => "Directory…",
            Self::OpenFiles => "Open Files",
            Self::Changed => "Changed Files (Git)",
        }
    }

    /// The scope button's text: the board says "Project" there.
    fn short_label(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::ProjectAndLibraries => "Libraries",
            Self::Module => "Module",
            Self::Directory => "Directory",
            Self::OpenFiles => "Open Files",
            Self::Changed => "Changed Files",
        }
    }
}

/// What the result list says while it has no rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ListState {
    /// Nothing typed.
    Ready,
    Searching,
    /// The regex does not compile.
    PatternError,
    NoMatches,
}

/// What a match sits in, by the line heuristic of [`span_at`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Span {
    Code,
    Comment,
    String,
}

/// Which matches count, from PhpStorm's funnel menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum SearchContext {
    #[default]
    Anywhere,
    InComments,
    InStringLiterals,
    ExceptComments,
    ExceptStringLiterals,
    ExceptCommentsAndStringLiterals,
}

impl SearchContext {
    const ALL: [Self; 6] = [
        Self::Anywhere,
        Self::InComments,
        Self::InStringLiterals,
        Self::ExceptComments,
        Self::ExceptStringLiterals,
        Self::ExceptCommentsAndStringLiterals,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Anywhere => "Anywhere",
            Self::InComments => "In Comments",
            Self::InStringLiterals => "In String Literals",
            Self::ExceptComments => "Except Comments",
            Self::ExceptStringLiterals => "Except String Literals",
            Self::ExceptCommentsAndStringLiterals => "Except Comments and String Literals",
        }
    }

    fn allows(self, span: Span) -> bool {
        match self {
            Self::Anywhere => true,
            Self::InComments => span == Span::Comment,
            Self::InStringLiterals => span == Span::String,
            Self::ExceptComments => span != Span::Comment,
            Self::ExceptStringLiterals => span != Span::String,
            Self::ExceptCommentsAndStringLiterals => span == Span::Code,
        }
    }

    fn next(self) -> Self {
        let ix = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Self::ALL[(ix + 1) % Self::ALL.len()]
    }
}

pub struct FindInFilesModal {
    query: Entity<Editor>,
    mask: Entity<Editor>,
    directory: Entity<Editor>,
    replace: Option<Entity<Editor>>,
    workspace: WeakEntity<Workspace>,
    project: Entity<Project>,
    previous_focus: FocusHandle,
    /// The picked hit's file in an ordinary editor under the list: edits go to the
    /// project's buffer, so open tabs see them too.
    preview: Option<Entity<Editor>>,
    /// The preview was typed in since it was last saved.
    preview_edited: bool,
    _preview_edits: Option<Subscription>,
    /// Redraw the rows when a buffer they come from gets its language or a parse.
    _syntax_watch: Vec<Subscription>,
    scroll: UniformListScrollHandle,
    hits: Vec<Hit>,
    /// `hits` grouped by file, built once per result set.
    rows: Vec<Row>,
    selected: usize,
    /// The search stopped at [`MAX_HITS`].
    capped: bool,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    /// The file mask only narrows the search while its box is ticked.
    mask_enabled: bool,
    /// The dropdown of recently used masks.
    mask_menu: PopoverMenuHandle<ContextMenu>,
    scope: Scope,
    /// The funnel: which kinds of match are listed.
    context: SearchContext,
    /// Pinned, the popup stays open when focus leaves it or the pointer clicks outside.
    pinned: bool,
    /// Set when the popup is closed on purpose (Esc, opening a hit), which pinning
    /// does not hold back.
    closing: bool,
    /// The worktree the Module tab searches: that of the file active at open.
    module_root: Option<String>,
    /// The tabs open at that moment: what the Scope tab searches.
    open_buffers: Vec<Entity<language::Buffer>>,
    /// What the Changed Files scope searches: the changed files, opened. Empty in other scopes.
    changed_buffers: Vec<Entity<language::Buffer>>,
    /// How many files git reports as changed when that scope was picked (before the cap).
    changed_count: usize,
    /// The changed files are still being opened: a search now would find nothing.
    changed_loading: bool,
    _changed_load: Task<()>,
    /// Enter sends the results to a project search tab instead of opening one hit.
    open_in_tab: bool,
    search: Task<()>,
    /// A search is running: the header and an empty list say so instead of "No matches".
    searching: bool,
    /// How long the last finished search took: the footer's "38 ms". Cleared when a search starts.
    searched_in: Option<Duration>,
    /// Why the query does not compile as a regex (regex on only): the field turns red, the list
    /// says what is wrong.
    pattern_error: Option<String>,
    /// The card: dragging the header moves it, the corner grip resizes it.
    frame: Frame,
    /// The splitter, so the arrow keys can resize the preview.
    splitter_focus: FocusHandle,
    /// The chips and buttons that are Tab stops, in the order Tab walks them.
    case_focus: FocusHandle,
    word_focus: FocusHandle,
    regex_focus: FocusHandle,
    scope_focus: FocusHandle,
    mask_toggle_focus: FocusHandle,
    history_focus: FocusHandle,
    /// The header's scope dropdown.
    scope_menu: PopoverMenuHandle<ContextMenu>,
    /// Where the result list was last painted, to bound the preview's growth.
    list: Rc<Cell<Option<Bounds<Pixels>>>>,
    split_drag: Option<SplitDrag>,
    #[cfg(test)]
    previewed: Option<(ProjectPath, u32)>,
    _subscriptions: Vec<Subscription>,
}

impl ModalView for FindInFilesModal {
    fn on_before_dismiss(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DismissDecision {
        let dismiss = !self.pinned || self.closing;
        if dismiss {
            self.save_preview(window, cx);
        }
        DismissDecision::Dismiss(dismiss)
    }
}
impl EventEmitter<DismissEvent> for FindInFilesModal {}

impl Focusable for FindInFilesModal {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.read(cx).focus_handle(cx)
    }
}

/// The empty list's text while a search runs; it also gets the spinner.
const SEARCHING: &str = "Searching…";

impl FindInFilesModal {
    pub fn open(
        workspace: &mut Workspace,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let previous_focus = window
            .focused(cx)
            .unwrap_or_else(|| workspace.focus_handle(cx));
        let workspace_handle = cx.entity().downgrade();
        let project = workspace.project().clone();
        // Opening again closes it, as for every modal, pinned or not.
        if let Some(open) = workspace.active_modal::<Self>(cx) {
            open.update(cx, |open, _| open.closing = true);
        }
        mask_history::load(cx);
        let module_root = module_root(workspace, cx);
        let open_buffers: Vec<_> = workspace
            .items_of_type::<Editor>(cx)
            .filter_map(|editor| editor.read(cx).buffer().read(cx).as_singleton())
            .collect();
        // The selection, else the word at the caret, like PhpStorm's Find in Files.
        let seed = workspace
            .active_item_as::<Editor>(cx)
            .map(|editor| {
                editor.update(cx, |editor, cx| {
                    SearchableItem::query_suggestion(
                        editor,
                        Some(SeedQuerySetting::Always),
                        window,
                        cx,
                    )
                })
            })
            .filter(|text| !text.contains('\n'))
            .unwrap_or_default();
        workspace.toggle_modal(window, cx, move |window, cx| {
            let mut modal = Self::new(
                workspace_handle,
                project,
                replace,
                previous_focus,
                seed,
                window,
                cx,
            );
            modal.module_root = module_root;
            modal.open_buffers = open_buffers;
            modal
        });
    }

    fn new(
        workspace: WeakEntity<Workspace>,
        project: Entity<Project>,
        replace: bool,
        previous_focus: FocusHandle,
        seed: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut editor = Editor::single_line(window, cx);
                editor.set_placeholder_text(placeholder, window, cx);
                editor
            })
        };
        let query = field("Search all files…", window, cx);
        let mask = field("File mask, e.g. *.php, !vendor/**", window, cx);
        // Board 17 types the query and the mask in the code font.
        let buffer_font = theme::theme_settings(cx).buffer_font(cx).clone();
        for (editor, size) in [(&query, T::FS_CODE), (&mask, T::FS_BASE)] {
            editor.update(cx, |editor, _| {
                editor.set_text_style_refinement(TextStyleRefinement {
                    font_family: Some(buffer_font.family.clone()),
                    font_features: Some(buffer_font.features.clone()),
                    font_size: Some(size.into()),
                    ..Default::default()
                })
            });
        }
        let directory = field("Directory, relative to the project", window, cx);
        let replace_field = replace.then(|| field("Replace with", window, cx));

        let mut subscriptions = Vec::new();
        for editor in [&query, &mask, &directory] {
            let is_mask = editor == &mask;
            subscriptions.push(cx.subscribe_in(
                editor,
                window,
                move |this, editor, event: &EditorEvent, window, cx| {
                    if matches!(event, EditorEvent::BufferEdited) {
                        // Typing a mask switches it on, as in PhpStorm.
                        if is_mask && !editor.read(cx).text(cx).trim().is_empty() {
                            this.mask_enabled = true;
                        }
                        this.refresh(window, cx);
                    }
                },
            ));
        }
        if !seed.is_empty() {
            query.update(cx, |editor, cx| {
                editor.set_text(seed, window, cx);
                // Selected, so typing replaces it.
                editor.select_all(&editor::actions::SelectAll, window, cx);
            });
        }
        // The window outside the popup stays live, so a pinned popup can be kept
        // while right-clicking a folder in the Project panel.
        let id = cx.entity_id();
        workspace::zenith_set_click_through(id, true, cx);
        subscriptions
            .push(cx.on_release(move |_, cx| workspace::zenith_set_click_through(id, false, cx)));
        Self {
            query,
            mask,
            directory,
            replace: replace_field,
            workspace,
            project,
            previous_focus,
            preview: None,
            preview_edited: false,
            _preview_edits: None,
            _syntax_watch: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            hits: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            capped: false,
            case_sensitive: false,
            whole_word: false,
            regex: false,
            mask_enabled: false,
            mask_menu: PopoverMenuHandle::default(),
            scope: Scope::Project,
            context: SearchContext::default(),
            pinned: false,
            closing: false,
            module_root: None,
            open_buffers: Vec::new(),
            changed_buffers: Vec::new(),
            changed_count: 0,
            changed_loading: false,
            _changed_load: Task::ready(()),
            open_in_tab: false,
            search: Task::ready(()),
            searching: false,
            searched_in: None,
            pattern_error: None,
            frame: Frame::with_replace_row(replace),
            splitter_focus: cx.focus_handle(),
            case_focus: cx.focus_handle(),
            word_focus: cx.focus_handle(),
            regex_focus: cx.focus_handle(),
            scope_focus: cx.focus_handle(),
            mask_toggle_focus: cx.focus_handle(),
            history_focus: cx.focus_handle(),
            scope_menu: PopoverMenuHandle::default(),
            list: Rc::default(),
            split_drag: None,
            #[cfg(test)]
            previewed: None,
            _subscriptions: subscriptions,
        }
    }

    /// The Module tab's worktree name, when it has to be in the globs: with one
    /// worktree the module is the whole project.
    fn module_prefix(&self, cx: &App) -> Option<&str> {
        let root = self.module_root.as_deref()?;
        (self.scope == Scope::Module && self.project.read(cx).visible_worktrees(cx).count() > 1)
            .then_some(root)
    }

    /// The include globs: the mask when it is ticked, inside the directory or
    /// module when that scope is picked.
    fn include_globs(&self, cx: &App) -> Vec<String> {
        let mask = if self.mask_enabled {
            self.mask.read(cx).text(cx)
        } else {
            String::new()
        };
        let directory = if self.scope == Scope::Directory {
            self.directory_target(cx).0
        } else {
            self.module_prefix(cx).unwrap_or_default().to_string()
        };
        include_globs(&mask, &directory)
    }

    /// With several worktrees the Module tab matches globs against paths that start
    /// with the worktree's name, as the project search tab does.
    fn match_full_paths(&self, cx: &App) -> bool {
        self.module_prefix(cx).is_some()
            || (self.scope == Scope::Directory && self.directory_target(cx).1)
    }

    /// The Directory field as the search wants it, and whether it starts with a worktree name.
    fn directory_target(&self, cx: &App) -> (String, bool) {
        let roots: Vec<(PathBuf, String)> = self
            .project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| {
                let worktree = worktree.read(cx);
                (
                    worktree.abs_path().to_path_buf(),
                    worktree.root_name_str().to_string(),
                )
            })
            .collect();
        directory_target(&self.directory.read(cx).text(cx), &roots)
    }

    /// Open Files searches the tabs that were open, Changed Files the changed files, nothing else.
    fn scope_buffers(&self) -> Option<Vec<Entity<language::Buffer>>> {
        match self.scope {
            Scope::OpenFiles => Some(self.open_buffers.clone()),
            Scope::Changed => Some(self.changed_buffers.clone()),
            _ => None,
        }
    }

    /// Whether ignored files are searched. The two file lists are exact: a vendor tab that is
    /// open, or a tracked file git ignores by folder, is meant to be searched.
    fn include_ignored(&self) -> bool {
        matches!(
            self.scope,
            Scope::ProjectAndLibraries | Scope::OpenFiles | Scope::Changed
        )
    }

    /// The files git reports as changed (modified, new, conflicted; not deleted or ignored),
    /// at most one more than [`MAX_CHANGED_FILES`]: enough to know the list is cut.
    fn changed_paths(&self, cx: &App) -> Vec<ProjectPath> {
        let mut paths: Vec<ProjectPath> = Vec::new();
        for repository in self.project.read(cx).repositories(cx).values() {
            let repository = repository.read(cx);
            paths.extend(
                repository
                    .cached_status()
                    .filter(|entry| entry.status.has_changes() && !entry.status.is_deleted())
                    .filter_map(|entry| repository.repo_path_to_project_path(&entry.repo_path, cx))
                    .take(MAX_CHANGED_FILES + 1),
            );
        }
        paths.sort();
        paths.dedup();
        paths.truncate(MAX_CHANGED_FILES + 1);
        paths
    }

    /// Whether the Changed Files list is cut at [`MAX_CHANGED_FILES`].
    fn changed_capped(&self) -> bool {
        self.scope == Scope::Changed && self.changed_count > MAX_CHANGED_FILES
    }

    /// Forgets the changed files: they are opened only while their scope is picked.
    fn drop_changed(&mut self) {
        self.changed_buffers.clear();
        self.changed_loading = false;
        self._changed_load = Task::ready(());
    }

    /// Opens the changed files, then searches them: nothing is opened before the scope is picked.
    fn load_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.changed_paths(cx);
        self.changed_count = paths.len();
        self.changed_loading = true;
        let opening: Vec<_> = self.project.update(cx, |project, cx| {
            paths
                .into_iter()
                .take(MAX_CHANGED_FILES)
                .map(|path| project.open_buffer(path, cx))
                .collect()
        });
        self._changed_load = cx.spawn_in(window, async move |this, cx| {
            let mut buffers = Vec::new();
            for open in opening {
                // A file that vanished since git looked is simply not searched.
                if let Ok(buffer) = open.await {
                    buffers.push(buffer);
                }
            }
            this.update_in(cx, |this, window, cx| {
                this.changed_buffers = buffers;
                this.changed_loading = false;
                this.refresh(window, cx);
                cx.notify();
            })
            .ok();
        });
    }

    /// Searches again with the current query, options and scope.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.query.read(cx).text(cx);
        let path_style = self.project.read(cx).path_style(cx);
        let globs = self.include_globs(cx);
        let full_paths = self.match_full_paths(cx);
        let buffers = self.scope_buffers();
        let include_ignored = self.include_ignored();
        let context = self.context;
        // The hits of the previous query stay until the new ones arrive.
        self.search = Task::ready(());
        self.searched_in = None;
        self.pattern_error = None;
        let started = cx.background_executor().now();
        let executor = cx.background_executor().clone();
        // The changed files are still being opened: say so rather than "No matches"; the
        // search runs once they are.
        if self.changed_loading && !query.trim().is_empty() {
            self.set_hits(Vec::new(), false, window, cx);
            self.searching = true;
            return;
        }
        let mut pattern_error = None;
        let built = (!query.trim().is_empty())
            .then(|| PathMatcher::new(globs, path_style).ok())
            .flatten()
            .and_then(|include| {
                if self.regex {
                    match SearchQuery::regex(
                        query,
                        self.whole_word,
                        self.case_sensitive,
                        include_ignored,
                        false,
                        include,
                        PathMatcher::default(),
                        full_paths,
                        buffers,
                    ) {
                        Ok(built) => Some(built),
                        Err(error) => {
                            pattern_error = Some(short_pattern_error(&error.to_string()));
                            None
                        }
                    }
                } else {
                    SearchQuery::text(
                        query,
                        self.whole_word,
                        self.case_sensitive,
                        include_ignored,
                        include,
                        PathMatcher::default(),
                        full_paths,
                        buffers,
                    )
                    .ok()
                }
            });
        self.pattern_error = pattern_error;
        let Some(built) = built else {
            self.set_hits(Vec::new(), false, window, cx);
            return;
        };
        let results = self
            .project
            .update(cx, |project, cx| project.search(built, cx));
        self.searching = true;
        cx.notify();
        self.search = cx.spawn_in(window, async move |this, cx| {
            let _search = results.task_handle;
            let mut hits: Vec<Hit> = Vec::new();
            let mut capped = false;
            while let Ok(result) = results.rx.recv().await {
                let SearchResult::Buffer { buffer, ranges } = result else {
                    continue;
                };
                let source = cx.update(|_, cx| HitSource::new(&buffer, cx));
                let Ok(source) = source else { return };
                let Some(source) = source else { continue };
                // Lines and their syntax colours are read off the main thread.
                let found = cx
                    .background_spawn(async move { source.hits(&ranges, context) })
                    .await;
                hits.extend(found);
                if hits.len() >= MAX_HITS {
                    hits.truncate(MAX_HITS);
                    capped = true;
                    break;
                }
            }
            // Files arrive in any order; list them by path.
            hits.sort_by(|a, b| {
                a.project_path
                    .cmp(&b.project_path)
                    .then(a.point.row.cmp(&b.point.row))
            });
            this.update_in(cx, |this, window, cx| {
                this.set_hits(hits, capped, window, cx);
                this.searched_in = Some(executor.now().saturating_duration_since(started));
                cx.notify();
            })
            .ok();
        });
    }

    fn set_hits(
        &mut self,
        hits: Vec<Hit>,
        capped: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.searching = false;
        self._syntax_watch = watch_syntax(&hits, cx);
        self.rows = group_rows(&hits);
        self.hits = hits;
        self.capped = capped;
        self.select(0, window, cx);
    }

    fn select(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let moved_up = ix < self.selected;
        if let Some(row) = self.row_of_hit(ix) {
            // Going up into a file's first hit (or to the very first) shows its header too.
            let header = matches!(self.rows.get(row.wrapping_sub(1)), Some(Row::File { .. }))
                && (moved_up || ix == 0);
            self.scroll
                .scroll_to_item(if header { row - 1 } else { row }, ScrollStrategy::Nearest);
        }
        self.pick(ix, window, cx);
    }

    /// Makes hit `ix` the picked one without moving the list: a click is on a row that is
    /// already under the pointer, and the second click of a double-click must land on it.
    fn pick(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = ix;
        self.update_preview(window, cx);
        cx.notify();
    }

    /// Where hit `ix` sits in the list: its position among the rows.
    fn row_of_hit(&self, ix: usize) -> Option<usize> {
        self.rows.iter().position(|row| *row == Row::Hit(ix))
    }

    /// The preview header's second line: the hit's folder and line, "" with no hit.
    pub(crate) fn preview_title(&self) -> String {
        let Some(hit) = self.hits.get(self.selected) else {
            return String::new();
        };
        let line = hit.point.row + 1;
        if hit.directory.is_empty() {
            format!("line {line}")
        } else {
            format!("{} · line {line}", hit.directory)
        }
    }

    #[cfg(test)]
    pub(crate) fn list_offset(&self) -> gpui::Point<Pixels> {
        self.scroll.0.borrow().base_handle.offset()
    }

    #[cfg(test)]
    pub(crate) fn set_list_offset(&self, y: Pixels) {
        self.scroll
            .0
            .borrow()
            .base_handle
            .set_offset(gpui::point(px(0.), y));
    }

    #[cfg(test)]
    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Points the preview at the picked hit, saving what was typed in it first.
    fn update_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_preview(window, cx);
        let Some(hit) = self.hits.get(self.selected).cloned() else {
            self.preview = None;
            #[cfg(test)]
            {
                self.previewed = None;
            }
            return;
        };
        #[cfg(test)]
        {
            self.previewed = Some((hit.project_path.clone(), hit.point.row));
        }
        let same_file = self.preview.clone().filter(|editor| {
            editor.read(cx).buffer().read(cx).as_singleton().as_ref() == Some(&hit.buffer)
        });
        let editor = match same_file {
            Some(editor) => editor,
            None => {
                let editor = cx.new(|cx| {
                    Editor::for_buffer(hit.buffer.clone(), Some(self.project.clone()), window, cx)
                });
                self._preview_edits =
                    Some(cx.subscribe(&editor, |this, _, event: &EditorEvent, _| {
                        if matches!(event, EditorEvent::BufferEdited) {
                            this.preview_edited = true;
                        }
                    }));
                self.preview = Some(editor.clone());
                editor
            }
        };
        let text = hit.buffer.read(cx).text_snapshot();
        let start = hit.anchors.start.to_point(&text);
        let end = hit.anchors.end.to_point(&text);
        editor.update(cx, |editor, cx| {
            let snapshot = editor.buffer().read(cx).snapshot(cx);
            let range = snapshot.anchor_after(start)..snapshot.anchor_before(end);
            editor.highlight_background(
                HighlightKey::PickerPreview,
                &[range],
                |_, theme| theme.colors().search_match_background,
                cx,
            );
            editor.change_selections(
                SelectionEffects::scroll(Autoscroll::center()),
                window,
                cx,
                |selections| selections.select_ranges([start..start]),
            );
        });
    }

    fn preview_buffer(&self, cx: &App) -> Option<Entity<language::Buffer>> {
        self.preview
            .as_ref()?
            .read(cx)
            .buffer()
            .read(cx)
            .as_singleton()
    }

    fn preview_focused(&self, window: &Window, cx: &App) -> bool {
        self.preview.as_ref().is_some_and(|editor| {
            editor
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
        })
    }

    /// Saves the preview's file if it was typed in, as PhpStorm keeps no unsaved
    /// edits: on switching hits and on closing.
    fn save_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.preview_edited) {
            return;
        }
        if let Some(buffer) = self.preview_buffer(cx) {
            self.save_buffer(buffer, window, cx);
        }
    }

    fn save_buffer(
        &self,
        buffer: Entity<language::Buffer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (dirty, conflict) = {
            let buffer = buffer.read(cx);
            (buffer.is_dirty(), buffer.has_conflict())
        };
        if !dirty {
            return;
        }
        if conflict {
            // Changed on disk too: open it in a tab, which keeps the edits and asks
            // before overwriting. Deferred, as the workspace may be mid-update here.
            let Some(file) = buffer.read(cx).file() else {
                return;
            };
            let project_path = ProjectPath {
                worktree_id: file.worktree_id(cx),
                path: file.path().clone(),
            };
            let workspace = self.workspace.clone();
            cx.spawn_in(window, async move |_, cx| {
                let open = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.open_path(project_path, None, false, window, cx)
                })?;
                open.await?;
                // Held until the tab has it: the project keeps only a weak handle.
                drop(buffer);
                anyhow::Ok(())
            })
            .detach_and_log_err(cx);
            return;
        }
        self.project
            .update(cx, |project, cx| project.save_buffer(buffer, cx))
            .detach_and_log_err(cx);
    }

    /// ⌘S in the preview saves its file; elsewhere it does what it does in the workspace.
    fn save(&mut self, _: &workspace::Save, window: &mut Window, cx: &mut Context<Self>) {
        if !self.preview_focused(window, cx) {
            cx.propagate();
            return;
        }
        self.preview_edited = false;
        if let Some(buffer) = self.preview_buffer(cx) {
            self.save_buffer(buffer, window, cx);
        }
    }

    fn select_next(&mut self, _: &menu::SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        if self.splitter_focus.is_focused(window) {
            self.nudge_splitter(-px(SPLITTER_STEP), window, cx);
            return;
        }
        // The picker's arrow keys reach the preview too; there they move the caret.
        if self.preview_focused(window, cx) {
            cx.propagate();
            return;
        }
        // In the mask box the arrows open its history, as in a combo box.
        if self.mask.read(cx).focus_handle(cx).is_focused(window) {
            self.mask_menu.toggle(window, cx);
            return;
        }
        if !self.hits.is_empty() {
            self.select((self.selected + 1) % self.hits.len(), window, cx);
        }
    }

    fn select_previous(
        &mut self,
        _: &menu::SelectPrevious,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.splitter_focus.is_focused(window) {
            self.nudge_splitter(px(SPLITTER_STEP), window, cx);
            return;
        }
        if self.preview_focused(window, cx) {
            cx.propagate();
            return;
        }
        if self.mask.read(cx).focus_handle(cx).is_focused(window) {
            self.mask_menu.toggle(window, cx);
            return;
        }
        if !self.hits.is_empty() {
            let len = self.hits.len();
            self.select((self.selected + len - 1) % len, window, cx);
        }
    }

    fn select_first(&mut self, _: &menu::SelectFirst, window: &mut Window, cx: &mut Context<Self>) {
        if self.splitter_focus.is_focused(window) {
            // The clamp holds it at the tallest the list leaves.
            self.nudge_splitter(px(SPLITTER_MAX_NUDGE), window, cx);
            return;
        }
        self.select(0, window, cx);
    }

    fn select_last(&mut self, _: &menu::SelectLast, window: &mut Window, cx: &mut Context<Self>) {
        if self.splitter_focus.is_focused(window) {
            self.nudge_splitter(-px(SPLITTER_MAX_NUDGE), window, cx);
            return;
        }
        self.select(self.hits.len().saturating_sub(1), window, cx);
    }

    /// Esc in the preview goes back to the search box; anywhere else it closes.
    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview_focused(window, cx) {
            window.focus(&self.query.read(cx).focus_handle(cx), cx);
            return;
        }
        self.close(cx);
    }

    /// Closes the popup even when it is pinned.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.closing = true;
        cx.emit(DismissEvent);
    }

    fn toggle_pin(&mut self, _: &TogglePinFindPopup, _: &mut Window, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        cx.notify();
    }

    fn cycle_scope(&mut self, _: &CycleFindScope, window: &mut Window, cx: &mut Context<Self>) {
        let usable = |scope: &Scope| *scope != Scope::Module || self.module_root.is_some();
        let tabs: Vec<Scope> = Scope::CYCLE.into_iter().filter(usable).collect();
        let ix = tabs
            .iter()
            .position(|scope| *scope == self.scope)
            .unwrap_or(0);
        self.set_scope(tabs[(ix + 1) % tabs.len()], window, cx);
    }

    fn set_scope(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        // The changed files are opened only while their scope is picked.
        self.drop_changed();
        if scope == Scope::Changed {
            // Counted before the search runs, so that it waits for the files.
            self.changed_loading = true;
        }
        self.toggle(window, cx, |this| this.scope = scope);
        if scope == Scope::Changed {
            self.load_changed(window, cx);
        }
        // The menu that picked it closes after this: the keyboard goes to the box that fits.
        let target = if scope == Scope::Directory {
            self.directory.read(cx).focus_handle(cx)
        } else {
            self.query.read(cx).focus_handle(cx)
        };
        window.focus(&target, cx);
    }

    fn cycle_context(&mut self, _: &CycleFindContext, window: &mut Window, cx: &mut Context<Self>) {
        self.set_context(self.context.next(), window, cx);
    }

    fn set_context(&mut self, context: SearchContext, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(window, cx, |this| this.context = context);
    }

    fn secondary_confirm(
        &mut self,
        _: &menu::SecondaryConfirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_in_find_window(window, cx);
    }

    /// The boxes, chips, buttons and the splitter, in Tab order, with the names tests use.
    fn controls(&self, cx: &App) -> Vec<(&'static str, FocusHandle)> {
        let mut controls = vec![
            ("query", self.query.read(cx).focus_handle(cx)),
            ("case", self.case_focus.clone()),
            ("word", self.word_focus.clone()),
            ("regex", self.regex_focus.clone()),
        ];
        controls.extend(
            self.replace
                .iter()
                .map(|e| ("replace", e.read(cx).focus_handle(cx))),
        );
        controls.push(("scope", self.scope_focus.clone()));
        controls.push(("mask-toggle", self.mask_toggle_focus.clone()));
        controls.push(("mask", self.mask.read(cx).focus_handle(cx)));
        controls.push(("history", self.history_focus.clone()));
        // The Directory row is drawn under the Include row.
        if self.scope == Scope::Directory {
            controls.push(("directory", self.directory.read(cx).focus_handle(cx)));
        }
        // The splitter is the last stop: the preview is not one (Tab indents the real file there
        // and closing saves it), so Tab wraps to the query.
        controls.push(("splitter", self.splitter_focus.clone()));
        controls
    }

    fn fields(&self, cx: &App) -> Vec<FocusHandle> {
        self.controls(cx)
            .into_iter()
            .map(|(_, handle)| handle)
            .collect()
    }

    /// Tab moves between the boxes, since the search box has no use for it.
    fn focus_next_field(
        &mut self,
        _: &picker::ConfirmCompletion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Tab indents in the preview.
        if self.preview_focused(window, cx) {
            cx.propagate();
            return;
        }
        let fields = self.fields(cx);
        let current = fields.iter().position(|field| field.is_focused(window));
        let next = current.map_or(0, |ix| (ix + 1) % fields.len());
        window.focus(&fields[next], cx);
    }

    /// Shift-Tab on the splitter, which is not an editor: the box before it.
    fn focus_previous_field(
        &mut self,
        _: &FocusPreviousField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fields = self.fields(cx);
        let current = fields.iter().position(|field| field.is_focused(window));
        let previous = current.map_or(fields.len() - 1, |ix| {
            (ix + fields.len() - 1) % fields.len()
        });
        window.focus(&fields[previous], cx);
    }

    /// Enter opens the picked line; with "Open results in new tab" ticked it sends the
    /// whole result to a project search tab instead.
    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if self.splitter_focus.is_focused(window) {
            self.reset_splitter(cx);
            return;
        }
        if self.open_in_tab && self.can_hand_off() {
            self.open_in_find_window(window, cx);
            return;
        }
        let Some(hit) = self.hits.get(self.selected).cloned() else {
            return;
        };
        self.remember_mask(cx);
        self.closing = true;
        open_hit(self.workspace.clone(), hit, window, cx).detach_and_log_err(cx);
        cx.emit(DismissEvent);
    }

    fn toggle(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        flip: impl FnOnce(&mut Self),
    ) {
        flip(self);
        self.refresh(window, cx);
        cx.notify();
    }

    /// A search that used the mask was confirmed: keep the mask for the dropdown.
    fn remember_mask(&self, cx: &mut Context<Self>) {
        if self.mask_enabled {
            let mask = self.mask.read(cx).text(cx);
            mask_history::remember(&mask, cx);
        }
    }

    /// A search tab cannot hold a buffer set, and naming the files as globs risks escaping and
    /// same-named worktree roots widening what Replace All edits: the two file-list scopes
    /// do not hand off.
    fn can_hand_off(&self) -> bool {
        !matches!(self.scope, Scope::OpenFiles | Scope::Changed)
    }

    /// Hands the query to the project search tab, which also does replacing.
    fn open_in_find_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_hand_off() {
            return;
        }
        self.remember_mask(cx);
        let action = DeploySearch {
            replace_enabled: self.replace.is_some(),
            // Always sent, even empty: a reused tab must not keep the includes of the last time.
            included_files: Some(self.include_globs(cx).join(",")),
            include_ignored: Some(self.scope == Scope::ProjectAndLibraries),
            query: Some(self.query.read(cx).text(cx)),
            regex: Some(self.regex),
            case_sensitive: Some(self.case_sensitive),
            whole_word: Some(self.whole_word),
            ..Default::default()
        };
        let focus = self.previous_focus.clone();
        self.close(cx);
        window.focus(&focus, cx);
        window.dispatch_action(Box::new(action), cx);
    }

    /// What the list says while it has no rows.
    pub(crate) fn empty_text(&self, cx: &App) -> &'static str {
        if self.query.read(cx).text(cx).trim().is_empty() {
            "Type search query to find in files"
        } else if self.searching {
            SEARCHING
        } else {
            "No matches"
        }
    }

    /// "4 matches in 1 file"; empty until something is searched for.
    fn summary(&self, cx: &App) -> String {
        if self.query.read(cx).text(cx).trim().is_empty() {
            return String::new();
        }
        if self.searching {
            return "Searching…".to_string();
        }
        let (matches, files) = self.counts();
        summary(matches, files, self.capped || self.changed_capped())
    }

    /// The footer's left text: "Ready" before a query, "Pattern error" while the regex does not
    /// compile, else the summary ("4 matches in 1 file", "0 matches in 0 files").
    pub(crate) fn footer_text(&self, cx: &App) -> String {
        if self.pattern_error.is_some() {
            "Pattern error".to_string()
        } else if self.query.read(cx).text(cx).trim().is_empty() {
            "Ready".to_string()
        } else {
            self.summary(cx)
        }
    }

    /// What the list shows while it has no rows.
    fn list_state(&self, cx: &App) -> ListState {
        if self.query.read(cx).text(cx).trim().is_empty() {
            ListState::Ready
        } else if self.pattern_error.is_some() {
            ListState::PatternError
        } else if self.searching {
            ListState::Searching
        } else {
            ListState::NoMatches
        }
    }

    /// The mask that narrows the search right now, for the "no matches" card.
    fn active_mask(&self, cx: &App) -> Option<String> {
        let mask = self.mask.read(cx).text(cx).trim().to_string();
        (self.mask_enabled && !mask.is_empty()).then_some(mask)
    }

    /// "Clear mask" on the "no matches" card: the mask is switched off and the search runs again.
    /// The typed mask stays in its box (it may not be in the history yet): the icon turns it back on.
    fn clear_mask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(window, cx, |this| this.mask_enabled = false);
        window.focus(&self.query.read(cx).focus_handle(cx), cx);
    }

    /// Matching lines' matches, and the files they are in.
    fn counts(&self) -> (usize, usize) {
        let matches = self.hits.iter().map(|hit| hit.matches.len()).sum();
        let mut files: Vec<&ProjectPath> = self.hits.iter().map(|hit| &hit.project_path).collect();
        files.dedup();
        (matches, files.len())
    }

    /// "9 in 5 files" for the Find field: nothing until a search has finished.
    pub(crate) fn count_text(&self, cx: &App) -> Option<String> {
        if self.query.read(cx).text(cx).trim().is_empty()
            || self.searching
            || self.pattern_error.is_some()
        {
            return None;
        }
        let (matches, files) = self.counts();
        Some(count_text(
            matches,
            files,
            self.capped || self.changed_capped(),
        ))
    }

    /// The files the header's pill says are searched. Module and Directory count the
    /// whole project: narrowing them down is the search's job, not the pill's.
    pub(crate) fn files_in_scope(&self, cx: &App) -> usize {
        match self.scope {
            Scope::OpenFiles => self.open_buffers.len(),
            Scope::Changed => self.changed_count.min(MAX_CHANGED_FILES),
            Scope::Project | Scope::Module | Scope::Directory => self
                .project
                .read(cx)
                .visible_worktrees(cx)
                .map(|worktree| worktree.read(cx).snapshot().visible_file_count())
                .sum(),
            // ponytail: ignored folders are scanned lazily, so this undercounts libraries.
            Scope::ProjectAndLibraries => self
                .project
                .read(cx)
                .visible_worktrees(cx)
                .map(|worktree| worktree.read(cx).snapshot().file_count())
                .sum(),
        }
    }

    /// The numbers the scope menu shows next to its entries (none where counting is not cheap).
    pub(crate) fn scope_counts(&self, cx: &App) -> Vec<(Scope, String)> {
        let mut counts = vec![(Scope::OpenFiles, self.open_buffers.len().to_string())];
        let changed = self.changed_paths(cx).len();
        counts.push((
            Scope::Changed,
            if changed > MAX_CHANGED_FILES {
                format!("{MAX_CHANGED_FILES}+")
            } else {
                changed.to_string()
            },
        ));
        let project: usize = self
            .project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| worktree.read(cx).snapshot().visible_file_count())
            .sum();
        counts.push((Scope::Project, project.to_string()));
        counts
    }

    /// Replaces the search box's text (Search Everywhere's "Find in Files" hands its query over).
    pub(crate) fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.query
            .update(cx, |editor, cx| editor.set_text(query, window, cx));
    }

    #[cfg(test)]
    pub(crate) fn query_text(&self, cx: &App) -> String {
        self.query.read(cx).text(cx)
    }

    #[cfg(test)]
    pub(crate) fn set_mask(&mut self, mask: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.mask
            .update(cx, |editor, cx| editor.set_text(mask, window, cx));
    }

    /// Lets `hide_modal` dismiss the popup even when pinned.
    pub(crate) fn close_for_reopen(&mut self) {
        self.closing = true;
    }

    pub(crate) fn set_directory(
        &mut self,
        directory: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scope = Scope::Directory;
        self.drop_changed();
        self.directory
            .update(cx, |editor, cx| editor.set_text(directory, window, cx));
        // Unchanged text fires no edit event, but the scope did change.
        if !self.query.read(cx).text(cx).trim().is_empty() {
            self.refresh(window, cx);
        }
        cx.notify();
    }

    /// Puts the cursor in the search box (a rescope from outside the popup leaves focus elsewhere).
    pub(crate) fn focus_query(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.query.read(cx).focus_handle(cx), cx);
    }

    /// The splitter pressed at `y`. Nothing changes until the pointer moves: a
    /// bare click must not pin the popup or store a height for the session.
    fn start_splitter_drag(&mut self, y: Pixels, window: &Window, cx: &mut Context<Self>) {
        let height = preview_height(self.frame.extra_rows(), window, cx);
        self.split_drag = Some(SplitDrag {
            y,
            height,
            max: None,
        });
    }

    /// The button is up: the readout goes away.
    fn end_splitter_drag(&mut self, cx: &mut Context<Self>) {
        if self.split_drag.take().is_some() {
            cx.notify();
        }
    }

    /// Pins the popup at its painted height, so the preview takes its room from
    /// the list and the handle follows the pointer, and keeps `height`, the one
    /// painted now: pinning makes the popup "sized", which can allow a different
    /// one (a short window held it below the default). Returns the tallest the
    /// preview may grow, until the list has `MIN_LIST_ROWS` left.
    fn pin_for_resize(
        &mut self,
        height: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Pixels {
        self.frame.pin(PopupKind::Find, window, cx);
        set_preview_height(height, cx);
        // Before the first paint the list is unmeasured: the window is the limit,
        // and every read clamps to what it holds.
        self.list
            .get()
            .map_or(window.viewport_size().height, |list| {
                list.size.height + height - px(ROW_HEIGHT * MIN_LIST_ROWS)
            })
    }

    /// The pointer is at `y`: moving up grows the preview. Remembered for the session.
    fn drag_splitter(&mut self, y: Pixels, window: &Window, cx: &mut Context<Self>) {
        let Some(mut drag) = self.split_drag else {
            return;
        };
        let max = match drag.max {
            Some(max) => max,
            None => {
                let max = self.pin_for_resize(drag.height, window, cx);
                drag.max = Some(max);
                self.split_drag = Some(drag);
                max
            }
        };
        set_preview_height(clamp_preview(drag.height - (y - drag.y), max), cx);
        cx.notify();
    }

    /// The arrow keys on the focused splitter: `by` grows the preview.
    fn nudge_splitter(&mut self, by: Pixels, window: &Window, cx: &mut Context<Self>) {
        let height = preview_height(self.frame.extra_rows(), window, cx);
        let max = self.pin_for_resize(height, window, cx);
        set_preview_height(clamp_preview(height + by, max), cx);
        cx.notify();
    }

    fn reset_splitter(&mut self, cx: &mut Context<Self>) {
        set_preview_height(px(PREVIEW_HEIGHT), cx);
        cx.notify();
    }

    /// The splitter shows its focus (accent line and grip) only for keyboard focus, as its
    /// background does: a press never focuses it, but the pointer can take over after Tab.
    pub(crate) fn splitter_focus_visible(&self, window: &Window) -> bool {
        self.splitter_focus.is_focused(window) && window.last_input_was_keyboard()
    }

    #[cfg(test)]
    pub(crate) fn splitter_focused(&self, window: &Window) -> bool {
        self.splitter_focus.is_focused(window)
    }

    #[cfg(test)]
    pub(crate) fn focus_splitter(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.splitter_focus, cx);
    }

    /// A splitter drag from `from` to `to`, which may be outside the window.
    #[cfg(test)]
    pub(crate) fn split_between(
        &mut self,
        from: gpui::Point<Pixels>,
        to: gpui::Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.start_splitter_drag(from.y, window, cx);
        self.drag_splitter(to.y, window, cx);
    }

    /// A grip drag from `from` to `to`, which may be outside the window.
    #[cfg(test)]
    pub(crate) fn resize_between(
        &mut self,
        from: gpui::Point<Pixels>,
        to: gpui::Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.frame.resize_to(PopupKind::Find, from, window, cx);
        self.frame.resize_to(PopupKind::Find, to, window, cx);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn dragged(&self) -> bool {
        self.frame.moved()
    }

    #[cfg(test)]
    pub(crate) fn set_open_in_tab(&mut self, on: bool) {
        self.open_in_tab = on;
    }

    #[cfg(test)]
    pub(crate) fn pick_scope(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        self.set_scope(scope, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn pick_context(
        &mut self,
        context: SearchContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_context(context, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn mask_text(&self, cx: &App) -> String {
        self.mask.read(cx).text(cx)
    }

    #[cfg(test)]
    pub(crate) fn mask_enabled(&self) -> bool {
        self.mask_enabled
    }

    /// What picking the `ix`th entry of the mask dropdown does.
    #[cfg(test)]
    pub(crate) fn pick_history_entry(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mask = mask_history::entries(cx)[ix].clone();
        self.pick_mask(&mask, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn untick_mask(&mut self) {
        self.mask_enabled = false;
    }

    /// Match Case: the "Aa" chip and its action.
    fn toggle_case(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(window, cx, |this| {
            this.case_sensitive = !this.case_sensitive
        });
    }

    /// Words: the "W" chip and its action.
    fn toggle_word(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(window, cx, |this| this.whole_word = !this.whole_word);
    }

    /// Regex: the ".*" chip and its action.
    fn toggle_regex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(window, cx, |this| this.regex = !this.regex);
    }

    /// The "File mask:" checkbox and its action.
    fn toggle_mask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(window, cx, |this| this.mask_enabled = !this.mask_enabled);
    }

    #[cfg(test)]
    pub(crate) fn focus_mask(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.mask.read(cx).focus_handle(cx), cx);
    }

    #[cfg(test)]
    pub(crate) fn mask_menu_open(&self) -> bool {
        self.mask_menu.is_deployed()
    }

    pub(crate) fn is_replace(&self) -> bool {
        self.replace.is_some()
    }

    #[cfg(test)]
    pub(crate) fn changed_buffer_count(&self) -> usize {
        self.changed_buffers.len()
    }

    #[cfg(test)]
    pub(crate) fn scope(&self) -> Scope {
        self.scope
    }

    #[cfg(test)]
    pub(crate) fn context(&self) -> SearchContext {
        self.context
    }

    #[cfg(test)]
    pub(crate) fn is_pinned(&self) -> bool {
        self.pinned
    }

    #[cfg(test)]
    pub(crate) fn globs(&self, cx: &App) -> Vec<String> {
        self.include_globs(cx)
    }

    #[cfg(test)]
    pub(crate) fn match_count(&self) -> usize {
        self.hits.len()
    }

    /// The hit lines as "file:row", in list order.
    #[cfg(test)]
    pub(crate) fn hit_labels(&self) -> Vec<String> {
        self.hits
            .iter()
            .map(|hit| format!("{}:{}", hit.file_name, hit.point.row + 1))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn selected_index(&self) -> usize {
        self.selected
    }

    #[cfg(test)]
    pub(crate) fn summary_text(&self, cx: &App) -> String {
        self.summary(cx)
    }

    /// The file and row the preview was last pointed at.
    #[cfg(test)]
    pub(crate) fn previewed(&self) -> Option<(ProjectPath, u32)> {
        self.previewed.clone()
    }

    /// How many coloured runs each row is drawn with now.
    #[cfg(test)]
    pub(crate) fn syntax_runs(&self, cx: &App) -> Vec<usize> {
        self.hits.iter().map(|hit| hit.syntax(cx).len()).collect()
    }

    #[cfg(test)]
    pub(crate) fn preview_editor(&self) -> Option<Entity<Editor>> {
        self.preview.clone()
    }

    /// Which control has the keyboard, by the name [`Self::controls`] gives it.
    #[cfg(test)]
    pub(crate) fn focused_control(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.controls(cx)
            .into_iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(name, _)| name)
    }

    #[cfg(test)]
    pub(crate) fn focus_control(&self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, handle)) = self.controls(cx).into_iter().find(|(n, _)| *n == name) {
            window.focus(&handle, cx);
        }
    }

    #[cfg(test)]
    pub(crate) fn preview_edited(&self) -> bool {
        self.preview_edited
    }

    #[cfg(test)]
    pub(crate) fn pattern_error(&self) -> Option<&str> {
        self.pattern_error.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn searched_in(&self) -> Option<Duration> {
        self.searched_in
    }

    /// The family and size the Find and Include boxes type in.
    #[cfg(test)]
    pub(crate) fn field_fonts(&self, cx: &mut App) -> [(SharedString, gpui::AbsoluteLength); 2] {
        [&self.query, &self.mask].map(|editor| {
            editor.update(cx, |editor, cx| {
                let text = &editor.style(cx).text;
                (text.font_family.clone(), text.font_size)
            })
        })
    }

    #[cfg(test)]
    pub(crate) fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }

    #[cfg(test)]
    pub(crate) fn regex_on(&self) -> bool {
        self.regex
    }

    #[cfg(test)]
    pub(crate) fn scope_menu_open(&self) -> bool {
        self.scope_menu.is_deployed()
    }

    #[cfg(test)]
    pub(crate) fn query_focused(&self, window: &Window, cx: &App) -> bool {
        self.query.read(cx).focus_handle(cx).is_focused(window)
    }

    /// A rounded box round an editor whose border turns blue while it has focus.
    fn field(&self, editor: &Entity<Editor>, window: &Window, cx: &App) -> Div {
        self.field_with(editor, false, window, cx)
    }

    /// [`Self::field`], red when `error` says the text is not valid.
    fn field_with(&self, editor: &Entity<Editor>, error: bool, window: &Window, cx: &App) -> Div {
        let colors = cx.theme().colors();
        let focused = editor.read(cx).focus_handle(cx).is_focused(window);
        h_flex()
            .h(FIND_FIELD_HEIGHT)
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(8.))
            .rounded(T::R_CTL)
            .border_1()
            .border_color(if error {
                cx.theme().status().error_border
            } else if focused {
                colors.border_focused
            } else {
                colors.border_variant
            })
            .bg(T::bg_field(cx))
            .when(focused && !error, |field| {
                field.shadow(vec![
                    BoxShadow::new(px(0.), px(0.), T::rgba(T::FOCUS_HALO)).spread_radius(px(2.)),
                ])
            })
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = if self.replace.is_some() {
            "Replace in Files"
        } else {
            "Find in Files"
        };
        let pinned = self.pinned;
        let pin_label = if pinned {
            "Unpin (the popup closes when focus leaves it)"
        } else {
            "Pin (keep the popup open when focus leaves it)"
        };
        h_flex()
            .debug_selector(|| "zenith-popup-header".into())
            .h(HEADER_HEIGHT)
            .pl(PADDING)
            .pr(px(10.))
            .gap(px(8.))
            .bg(popup_band(cx))
            .child(
                div().flex_1().child(
                    Label::new(title)
                        .size(LabelSize::Custom(T::FS_HEAD))
                        .weight(gpui::FontWeight::SEMIBOLD),
                ),
            )
            .child(files_pill(self.files_in_scope(cx), self.changed_capped()))
            .child(self.render_scope_button(cx))
            .child(
                IconButton::new(
                    "zenith-find-pin",
                    if pinned {
                        IconName::Pin
                    } else {
                        IconName::Unpin
                    },
                )
                .icon_size(IconSize::Small)
                .toggle_state(pinned)
                .selected_style(ButtonStyle::Tinted(TintColor::Accent))
                .tooltip(Tooltip::text(pin_label))
                .aria_label(pin_label)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_pin(&TogglePinFindPopup, window, cx)
                })),
            )
            .child(
                div().debug_selector(|| "zenith-find-close".into()).child(
                    ZButton::icon_only(
                        "zenith-find-close-button",
                        IconName::Close,
                        "Close (Esc)",
                        ZButtonVariant::Ghost,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                ),
            )
    }

    /// "Project ⌄": the scope the search looks in, as a dropdown.
    fn render_scope_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modal = cx.entity().downgrade();
        let current = self.scope;
        let has_module = self.module_root.is_some();
        let handle = self.scope_menu.clone();
        let open_with_enter = handle.clone();
        div()
            .debug_selector(|| "zenith-find-scope".into())
            .rounded_sm()
            .bg(T::bg_field(cx))
            .key_context(CONTROL_CONTEXT)
            // Enter would otherwise open the picked result.
            .on_action(move |_: &menu::Confirm, window, cx| open_with_enter.toggle(window, cx))
            .child(
                PopoverMenu::new("zenith-find-scope-menu")
                    .with_handle(handle)
                    .anchor(gpui::Anchor::TopRight)
                    .trigger(
                        ButtonLike::new("zenith-find-scope-button")
                            .height(T::H_BTN.into())
                            .style(ButtonStyle::Outlined)
                            .selected_style(ButtonStyle::Tinted(TintColor::Accent))
                            .track_focus(&self.scope_focus)
                            .tab_index(0isize)
                            .aria_label(format!("Search in: {}", current.short_label()))
                            .child(
                                h_flex()
                                    .px(px(4.))
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .debug_selector(|| "zenith-find-scope-funnel".into())
                                            .child(
                                                Icon::new(IconName::Filter)
                                                    .size(IconSize::Small)
                                                    .color(Color::Muted),
                                            ),
                                    )
                                    .child(
                                        Label::new(current.short_label())
                                            .size(LabelSize::Custom(T::FS_SMALL)),
                                    )
                                    .child(
                                        Icon::new(IconName::ChevronDown)
                                            .size(IconSize::XSmall)
                                            .color(Color::Muted),
                                    ),
                            ),
                    )
                    .menu(move |window, cx| {
                        let modal = modal.clone();
                        // Counted when the menu opens, not on every render.
                        let counts = modal
                            .upgrade()
                            .map(|modal| modal.read(cx).scope_counts(cx))
                            .unwrap_or_default();
                        Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                            menu = menu.header("Search in");
                            for scope in Scope::ALL {
                                if scope == Scope::Module && !has_module {
                                    continue;
                                }
                                let modal = modal.clone();
                                let label = match counts.iter().find(|(s, _)| *s == scope) {
                                    Some((_, count)) => format!("{}  {count}", scope.label()),
                                    None => scope.label().to_string(),
                                };
                                let mut entry = ContextMenuEntry::new(label)
                                    .toggleable(IconPosition::Start, scope == current)
                                    .handler(move |window, cx| {
                                        modal
                                            .update(cx, |modal, cx| {
                                                modal.set_scope(scope, window, cx)
                                            })
                                            .ok();
                                    });
                                if scope == Scope::ProjectAndLibraries {
                                    entry = entry.documentation_aside(DocumentationSide::Left, |_| {
                                        Label::new(
                                            "Includes ignored folders such as vendor/ and node_modules/",
                                        )
                                        .into_any_element()
                                    });
                                }
                                menu = menu.item(entry);
                            }
                            menu
                        }))
                    }),
            )
    }

    /// The clock and chevron in the mask box: the masks used before, most recent first.
    fn render_mask_history(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modal = cx.entity().downgrade();
        let current = self.mask.read(cx).text(cx).trim().to_string();
        let label = "File mask history";
        let handle = self.mask_menu.clone();
        let open_with_enter = handle.clone();
        div()
            .debug_selector(|| "zenith-find-mask-history".into())
            .key_context(CONTROL_CONTEXT)
            // Enter would otherwise open the picked result.
            .on_action(move |_: &menu::Confirm, window, cx| open_with_enter.toggle(window, cx))
            .child(
                PopoverMenu::new("zenith-find-mask-menu")
                    .with_handle(handle)
                    .anchor(gpui::Anchor::TopRight)
                    .trigger(
                        ButtonLike::new("zenith-find-mask-history")
                            .height(T::H_BTN.into())
                            .style(ButtonStyle::Subtle)
                            .track_focus(&self.history_focus)
                            .tab_index(0isize)
                            .tooltip(Tooltip::text(label))
                            .aria_label(label)
                            .child(
                                h_flex()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .debug_selector(|| {
                                                "zenith-find-mask-history-icon".into()
                                            })
                                            .child(
                                                Icon::new(IconName::HistoryRerun)
                                                    .size(IconSize::Custom(rems_from_px(15_f32)))
                                                    .color(Color::Muted),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .debug_selector(|| {
                                                "zenith-find-mask-history-chevron".into()
                                            })
                                            .child(
                                                Icon::new(IconName::ChevronDown)
                                                    .size(IconSize::Custom(rems_from_px(11_f32)))
                                                    .color(Color::Muted),
                                            ),
                                    ),
                            ),
                    )
                    .menu(move |window, cx| {
                        let modal = modal.clone();
                        let current = current.clone();
                        // Persistent, so that removing a mask redraws the list in place.
                        Some(ContextMenu::build_persistent(window, cx, move |menu, _, cx| {
                            let menu_entity = cx.entity().downgrade();
                            let saved = !mask_history::is_default(cx);
                            let mut menu = menu.keep_open_on_confirm(false).header("Recent masks");
                            for mask in mask_history::entries(cx) {
                                let (modal, menu_entity) = (modal.clone(), menu_entity.clone());
                                let picked = mask.clone();
                                let is_current = mask == current;
                                menu = menu.custom_entry(
                                    move |_, cx| {
                                        let (mask, menu_entity) = (mask.clone(), menu_entity.clone());
                                        h_flex()
                                            .w_full()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .when(!is_current, |slot| slot.invisible())
                                                    .child(Icon::new(IconName::Check).size(IconSize::Small)),
                                            )
                                            .child(
                                                Icon::new(IconName::HistoryRerun)
                                                    .size(IconSize::Small)
                                                    .color(Color::Muted),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .debug_selector({
                                                        let mask = mask.clone();
                                                        move || format!("zenith-find-mask-row-{mask}")
                                                    })
                                                    .font(theme::theme_settings(cx).buffer_font(cx).clone())
                                                    .child(mask.clone()),
                                            )
                                            // Nothing saved yet: the defaults are not the user's to remove.
                                            .when(saved, |row| {
                                                row.child(
                                                    div()
                                                        .debug_selector({
                                                            let mask = mask.clone();
                                                            move || format!("zenith-find-mask-forget-{mask}")
                                                        })
                                                        .child(
                                                            IconButton::new(
                                                                SharedString::from(format!(
                                                                    "zenith-find-mask-forget-{mask}"
                                                                )),
                                                                IconName::Close,
                                                            )
                                                            .icon_size(IconSize::XSmall)
                                                            .tooltip(Tooltip::text(
                                                                "Remove from history",
                                                            ))
                                                            .on_click({
                                                                let mask = mask.clone();
                                                                move |_, window, cx| {
                                                                    mask_history::forget(&mask, cx);
                                                                    menu_entity
                                                                        .update(cx, |menu, cx| {
                                                                            menu.rebuild(window, cx)
                                                                        })
                                                                        .ok();
                                                                }
                                                            }),
                                                        ),
                                                )
                                            })
                                            .into_any_element()
                                    },
                                    move |window, cx| {
                                        modal
                                            .update(cx, |modal, cx| {
                                                modal.pick_mask(&picked, window, cx)
                                            })
                                            .ok();
                                    },
                                );
                            }
                            menu.separator().item(
                                ContextMenuEntry::new("Clear history")
                                    .disabled(!saved)
                                    .handler(|_, cx| mask_history::clear(cx)),
                            )
                        }))
                    }),
            )
    }

    /// Puts a mask from the dropdown in the box; editing the box ticks it and
    /// searches again.
    fn pick_mask(&mut self, mask: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.mask
            .update(cx, |editor, cx| editor.set_text(mask, window, cx));
        // The menu that picked it closes after this: typing goes on in the mask.
        window.focus(&self.mask.read(cx).focus_handle(cx), cx);
    }

    fn toggle_mask_history(
        &mut self,
        _: &ToggleFileMaskHistory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mask_menu.toggle(window, cx);
    }

    /// The funnel: which kinds of match to list, as PhpStorm's menu.
    fn render_context_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modal = cx.entity().downgrade();
        let current = self.context;
        let label = format!("Search context: {}", current.label());
        PopoverMenu::new("zenith-find-context-menu")
            .trigger(
                IconButton::new("zenith-find-context", IconName::Filter)
                    .icon_size(IconSize::Small)
                    .toggle_state(current != SearchContext::Anywhere)
                    .selected_style(ButtonStyle::Tinted(TintColor::Accent))
                    .tooltip(Tooltip::text(label.clone()))
                    .aria_label(label),
            )
            .menu(move |window, cx| {
                let modal = modal.clone();
                Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                    for context in SearchContext::ALL {
                        let modal = modal.clone();
                        menu = menu.toggleable_entry(
                            context.label(),
                            context == current,
                            IconPosition::Start,
                            None,
                            move |window, cx| {
                                modal
                                    .update(cx, |modal, cx| modal.set_context(context, window, cx))
                                    .ok();
                            },
                        );
                    }
                    menu
                }))
            })
    }

    /// The Find row, and under it the Replace row in Replace mode.
    fn render_search_box(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let query_focus = self.query.read(cx).focus_handle(cx);
        let modal = cx.entity().downgrade();
        let toggle = |flip: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let modal = modal.clone();
            move |window: &mut Window, cx: &mut App| {
                modal.update(cx, |this, cx| flip(this, window, cx)).ok();
            }
        };
        let chip = |chip: Chip<'_>, flip| toggle_chip(chip, toggle(flip), cx);
        let has_query = !self.query.read(cx).text(cx).is_empty();
        let count = self.count_text(cx);
        let summary = self.summary(cx);
        let row = |height: Pixels| h_flex().h(height).px(PADDING).gap(px(8.));
        v_flex()
            .child(
                row(FIND_QUERY_ROW_HEIGHT)
                    .child(row_label("Find", cx))
                    .child(
                        self.field_with(&self.query, self.pattern_error.is_some(), window, cx)
                            .h(FIND_QUERY_HEIGHT)
                            .debug_selector(|| "zenith-find-query".into())
                            .flex_1()
                            .min_w_0()
                            .child(
                                Icon::new(IconName::MagnifyingGlass)
                                    .size(IconSize::Small)
                                    .color(text_3(cx)),
                            )
                            .child(div().flex_1().min_w_0().child(self.query.clone()))
                            .when(has_query, |this| {
                                this.child(
                                    IconButton::new("zenith-find-clear", IconName::Close)
                                        .icon_size(IconSize::XSmall)
                                        .tooltip(Tooltip::text("Clear"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.query.update(cx, |editor, cx| {
                                                editor.set_text("", window, cx)
                                            });
                                            window.focus(&this.query.read(cx).focus_handle(cx), cx);
                                        })),
                                )
                            })
                            .when_some(count, |this, count| {
                                this.child(
                                    div()
                                        .id("zenith-find-count")
                                        .debug_selector(|| "zenith-find-count".into())
                                        .role(Role::Status)
                                        .aria_label(summary)
                                        .flex_none()
                                        .px(px(8.))
                                        .child(
                                            div()
                                                .debug_selector(|| "zenith-find-count-text".into())
                                                .child(
                                                    Label::new(count)
                                                        .size(LabelSize::Custom(T::FS_PILL))
                                                        .color(text_3(cx)),
                                                ),
                                        ),
                                )
                            })
                            .child(chip(
                                Chip {
                                    id: "zenith-find-case",
                                    face: ChipFace::Text("Aa"),
                                    tip: "Match Case",
                                    action: &ToggleFindCase,
                                    on: self.case_sensitive,
                                    focus: &self.case_focus,
                                    query_focus: &query_focus,
                                },
                                Self::toggle_case,
                            ))
                            .child(chip(
                                Chip {
                                    id: "zenith-find-word",
                                    face: ChipFace::Underlined("ab"),
                                    tip: "Words",
                                    action: &ToggleFindWord,
                                    on: self.whole_word,
                                    focus: &self.word_focus,
                                    query_focus: &query_focus,
                                },
                                Self::toggle_word,
                            ))
                            .child(chip(
                                Chip {
                                    id: "zenith-find-regex",
                                    face: ChipFace::Text(".*"),
                                    tip: "Regex",
                                    action: &ToggleFindRegex,
                                    on: self.regex,
                                    focus: &self.regex_focus,
                                    query_focus: &query_focus,
                                },
                                Self::toggle_regex,
                            ))
                            .child(self.render_context_menu(cx)),
                    ),
            )
            .children(self.replace.as_ref().map(|replace| {
                row(FIND_ROW_HEIGHT).child(row_label("Replace", cx)).child(
                    self.field(replace, window, cx)
                        .flex_1()
                        .min_w_0()
                        .child(div().flex_1().min_w_0().child(replace.clone())),
                )
            }))
    }

    /// The Include row: the mask's on/off icon, the mask, its history.
    fn render_include_row(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let query_focus = self.query.read(cx).focus_handle(cx);
        let modal = cx.entity().downgrade();
        let mask_on = self.mask_enabled;
        let toggle = toggle_chip(
            Chip {
                id: "zenith-find-mask-on",
                face: ChipFace::Icon(IconName::Menu),
                tip: "File mask on or off",
                action: &ToggleFindMask,
                on: mask_on,
                focus: &self.mask_toggle_focus,
                query_focus: &query_focus,
            },
            move |window, cx| {
                modal
                    .update(cx, |this, cx| this.toggle_mask(window, cx))
                    .ok();
            },
            cx,
        );
        h_flex()
            .h(FIND_ROW_HEIGHT)
            .px(PADDING)
            .gap(px(8.))
            .child(row_label("Include", cx))
            .child(
                self.field(&self.mask, window, cx)
                    .debug_selector(|| "zenith-find-mask-field".into())
                    .flex_1()
                    .min_w_0()
                    .child(toggle)
                    // Dimmed while the mask is off: it is kept, not applied.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(!mask_on, |mask| mask.opacity(0.5))
                            .child(self.mask.clone()),
                    )
                    .child(self.render_mask_history(cx)),
            )
    }

    /// The Directory row, under the Include row while that scope is picked.
    fn render_directory_row(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        h_flex()
            .h(FIND_ROW_HEIGHT)
            .px(PADDING)
            .gap(px(8.))
            .child(row_label("Directory", cx))
            .child(
                self.field(&self.directory, window, cx)
                    .debug_selector(|| "zenith-find-directory".into())
                    .flex_1()
                    .min_w_0()
                    .child(div().flex_1().min_w_0().child(self.directory.clone())),
            )
    }

    fn render_results(
        &self,
        sized: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // Until the popup is resized the list shows a fixed number of rows;
        // after, it takes whatever height the body has left.
        let list = div()
            .id("zenith-find-results")
            .debug_selector(|| "zenith-find-results".into())
            .relative()
            .child(
                canvas(
                    {
                        let measured = self.list.clone();
                        move |bounds, _, _| measured.set(Some(bounds))
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .when(sized, |list| list.flex_1().min_h_0())
            .when(!sized, |list| list.h(px(ROW_HEIGHT * VISIBLE_ROWS)));
        let frame = v_flex()
            .py(px(2.))
            .border_t_1()
            .border_color(cx.theme().colors().border_variant)
            .when(sized, |frame| frame.flex_1().min_h_0());
        if self.hits.is_empty() {
            return frame.child(list.child(self.render_empty(window, cx)));
        }
        let list = list
            .child(
                uniform_list(
                    "zenith-find-hits",
                    self.rows.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        range
                            .map(|row_ix| match this.rows[row_ix] {
                                Row::File { first_hit, count } => this
                                    .render_file_row(row_ix, first_hit, count, cx)
                                    .into_any_element(),
                                Row::Hit(ix) => this.render_hit(ix, cx).into_any_element(),
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            )
            .custom_scrollbars(
                Scrollbars::new(ScrollAxes::Vertical).tracked_scroll_handle(&self.scroll),
                window,
                cx,
            );
        frame.child(list)
    }

    /// The list while it has no rows, centred in it, like the preview's "No results to preview".
    fn render_empty(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = self.list_state(cx);
        let query = self.query.read(cx).text(cx).trim().to_string();
        let files = self.files_in_scope(cx);
        let query_focus = self.query.read(cx).focus_handle(cx);
        let shell = |label: SharedString| {
            v_flex()
                .id("zenith-find-empty-state")
                .debug_selector(|| "zenith-find-empty".into())
                .role(Role::Status)
                .aria_label(label)
                .size_full()
                .items_center()
                .justify_center()
                .overflow_hidden()
        };
        match state {
            ListState::Searching => {
                let text = self.empty_text(cx);
                shell(text.into())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div().debug_selector(|| "zenith-find-spinner".into()).child(
                                    Icon::new(IconName::LoadCircle)
                                        .size(IconSize::Small)
                                        .color(Color::Muted)
                                        .with_rotate_animation(2),
                                ),
                            )
                            .child(Label::new(text).color(Color::Muted)),
                    )
                    .into_any_element()
            }
            ListState::Ready => {
                let title = format!("Search {}", plural_files(files));
                let key = |action: &dyn gpui::Action| {
                    KeyCaps::for_action_in(action, &query_focus, window)
                };
                let legend = |id: &'static str,
                              face: &'static str,
                              name: &'static str,
                              keys: Option<KeyCaps>| {
                    h_flex()
                        .debug_selector(move || id.to_string())
                        .gap(px(6.))
                        .child(
                            Label::new(face)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .weight(gpui::FontWeight::SEMIBOLD)
                                .color(Color::Muted),
                        )
                        .child(
                            Label::new(name)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Muted),
                        )
                        .children(keys)
                };
                shell(format!("{title}. Results update as you type.").into())
                    .child(
                        state_card(
                            IconName::MagnifyingGlass,
                            title,
                            Some("Results update as you type.".into()),
                            cx,
                        )
                        .debug_selector(|| "zenith-find-state-card".into())
                        .child(
                            h_flex()
                                .debug_selector(|| "zenith-find-legend".into())
                                .pt(px(4.))
                                .gap(px(14.))
                                .child(legend(
                                    "zenith-find-legend-case",
                                    "Aa",
                                    "Match case",
                                    key(&ToggleFindCase),
                                ))
                                .child(legend(
                                    "zenith-find-legend-word",
                                    "ab",
                                    "Whole words",
                                    key(&ToggleFindWord),
                                ))
                                .child(legend(
                                    "zenith-find-legend-regex",
                                    ".*",
                                    "Regular expression",
                                    key(&ToggleFindRegex),
                                )),
                        ),
                    )
                    .into_any_element()
            }
            ListState::PatternError => {
                let reason = self.pattern_error.clone().unwrap_or_default();
                shell(format!("Invalid regular expression: {reason}").into())
                    .child(
                        v_flex()
                            .debug_selector(|| "zenith-find-state-card".into())
                            .items_center()
                            .gap(px(6.))
                            .px(px(24.))
                            .max_w_full()
                            .child(
                                div()
                                    .debug_selector(|| "zenith-find-pattern-error".into())
                                    .child(InlineMessage::new(
                                        Tone::Error,
                                        "Invalid regular expression",
                                    )),
                            )
                            .child(
                                div()
                                    .max_w(px(520.))
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .font(theme::theme_settings(cx).buffer_font(cx).clone())
                                    .text_size(T::FS_BASE)
                                    .child(query),
                            )
                            .child(
                                Label::new(reason)
                                    .size(LabelSize::Custom(T::FS_SMALL))
                                    .color(Color::Muted),
                            )
                            .child(
                                Label::new("Showing no results until the pattern is valid.")
                                    .size(LabelSize::Custom(T::FS_SMALL))
                                    .color(Color::Muted),
                            ),
                    )
                    .into_any_element()
            }
            ListState::NoMatches => {
                let mask = self.active_mask(cx);
                let description = match &mask {
                    Some(mask) => format!("Searched {} with mask {mask}.", plural_files(files)),
                    None => format!("Searched {}.", plural_files(files)),
                };
                let title = format!("No matches for \u{201c}{query}\u{201d}");
                let libraries = self.scope != Scope::ProjectAndLibraries;
                shell(format!("{title}. {description}").into())
                    .child(
                        state_card(
                            IconName::MagnifyingGlass,
                            title,
                            Some(description.into()),
                            cx,
                        )
                        .debug_selector(|| "zenith-find-state-card".into())
                        .when(libraries || mask.is_some(), |card| {
                            card.child(
                                h_flex()
                                    .pt(px(4.))
                                    .gap(px(8.))
                                    .when(libraries, |row| {
                                        row.child(
                                            div()
                                                .debug_selector(|| {
                                                    "zenith-find-include-libs".into()
                                                })
                                                .child(
                                                    ZButton::secondary(
                                                        "zenith-find-include-libs-button",
                                                        "Include External Libraries",
                                                    )
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.set_scope(
                                                            Scope::ProjectAndLibraries,
                                                            window,
                                                            cx,
                                                        )
                                                    })),
                                                ),
                                        )
                                    })
                                    .when(mask.is_some(), |row| {
                                        row.child(
                                            div()
                                                .debug_selector(|| "zenith-find-clear-mask".into())
                                                .child(
                                                    ZButton::secondary(
                                                        "zenith-find-clear-mask-button",
                                                        "Clear mask",
                                                    )
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.clear_mask(window, cx)
                                                    })),
                                                ),
                                        )
                                    }),
                            )
                        }),
                    )
                    .into_any_element()
            }
        }
    }

    /// A file's header: chevron, icon, name, folder and how many matches it holds.
    /// Not selectable; the arrows skip it. Same height as a hit (a uniform list).
    fn render_file_row(
        &self,
        row_ix: usize,
        first_hit: usize,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hit = &self.hits[first_hit];
        let icon = FileFinderSettings::get_global(cx)
            .file_icons
            .then(|| FileIcons::get_icon(Path::new(hit.file_name.as_ref()), cx))
            .flatten()
            .map(|icon| {
                div()
                    .debug_selector(move || format!("zenith-find-file-icon-{row_ix}"))
                    .flex_none()
                    .child(
                        Icon::from_path(icon)
                            .size(IconSize::Medium)
                            .color(Color::Muted),
                    )
            });
        h_flex()
            .id(("zenith-find-file", row_ix))
            .debug_selector(move || format!("zenith-find-file-{row_ix}"))
            .role(Role::Group)
            .aria_label(format!(
                "{}, {count} {}",
                hit.file_name,
                if count == 1 { "match" } else { "matches" }
            ))
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex_none()
            .pl(px(14.))
            .pr(PADDING)
            .gap(px(6.))
            .child(
                div()
                    .debug_selector(move || format!("zenith-find-file-chevron-{row_ix}"))
                    .flex_none()
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(IconSize::Custom(rems_from_px(11_f32)))
                            .color(text_3(cx)),
                    ),
            )
            .children(icon)
            // A long name shortens before it pushes the count out.
            .child(
                div()
                    .debug_selector(move || format!("zenith-find-file-name-{row_ix}"))
                    .min_w_0()
                    .child(
                        Label::new(hit.file_name.clone())
                            .size(LabelSize::Custom(T::FS_BASE))
                            .weight(gpui::FontWeight::MEDIUM)
                            .truncate(),
                    ),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(hit.directory.clone())
                        .size(LabelSize::Custom(T::FS_SMALL))
                        .color(text_3(cx))
                        .truncate(),
                ),
            )
            .child(
                div()
                    .debug_selector(move || format!("zenith-find-file-count-{row_ix}"))
                    .flex_none()
                    .child(match_count_pill(count, cx)),
            )
    }

    /// One matching line: its number, then the code with the match in a chip. The file
    /// is named by the group row above.
    fn render_hit(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hit = &self.hits[ix];
        let colors = cx.theme().colors();
        let chip = HighlightStyle {
            background_color: Some(colors.search_match_background),
            ..Default::default()
        };
        let syntax = hit.syntax(cx);
        let syntax = cx.theme().syntax().resolve_runs(&syntax);
        let highlights = row_highlights(&hit.line, syntax, &hit.matches, chip);
        let selected = ix == self.selected;
        let text_color = if selected {
            colors.text
        } else {
            colors.text_muted
        };
        let line_number = hit.point.row + 1;
        // The row element spans the card; the highlight inside it keeps a 6 px margin.
        div()
            .id(("zenith-find-hit", ix))
            .debug_selector(move || format!("zenith-find-hit-{ix}"))
            .role(Role::ListItem)
            .aria_label(format!(
                "{}, line {line_number}: {}",
                hit.file_name, hit.line
            ))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(6.))
            .flex_none()
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // Back from the preview, so the arrows walk the list again.
                window.focus(&this.query.read(cx).focus_handle(cx), cx);
                this.pick(ix, window, cx);
                if event.click_count() > 1 {
                    this.confirm(&menu::Confirm, window, cx);
                }
            }))
            .child(
                h_flex()
                    .size_full()
                    .pl(px(40.))
                    .pr(PADDING)
                    .gap(px(10.))
                    .rounded(T::R_CTL)
                    .when(selected, |row| row.bg(colors.element_selected))
                    .when(!selected, |row| {
                        row.hover(|row| row.bg(colors.ghost_element_hover))
                    })
                    .child(
                        div()
                            .debug_selector(move || format!("zenith-find-line-{ix}"))
                            .w(px(30.))
                            .flex_none()
                            .text_right()
                            .text_size(T::FS_SMALL)
                            .text_color(colors.text_placeholder)
                            .child(line_number.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font(theme::theme_settings(cx).buffer_font(cx).clone())
                            .text_size(T::FS_BASE)
                            .text_color(text_color)
                            .child(StyledText::new(hit.line.clone()).with_highlights(highlights)),
                    ),
            )
    }

    /// The line between the list and the preview: drag to resize the preview,
    /// double-click to reset it.
    fn render_splitter(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.theme().colors();
        let height = preview_height(self.frame.extra_rows(), window, cx);
        let focused = self.splitter_focus_visible(window);
        let max = self.list.get().map_or(height, |list| {
            list.size.height + height - px(ROW_HEIGHT * MIN_LIST_ROWS)
        });
        // The area that takes the pointer and the focus is taller than the bar, which alone
        // takes room in the layout.
        let overhang = px((SPLITTER_HIT_HEIGHT - SPLITTER_HEIGHT) / 2.);
        let bar = div()
            .debug_selector(|| "zenith-find-splitter".into())
            .absolute()
            .top(overhang)
            .left_0()
            .right_0()
            .h(px(SPLITTER_HEIGHT))
            .border_t_1()
            .border_color(colors.border_variant)
            .when(focused, |bar| bar.bg(colors.ghost_element_hover))
            .group_hover(SPLITTER_GROUP, |bar| bar.bg(colors.ghost_element_hover))
            // Hover and focus: a 2 px accent line over the border; the layout does not move.
            .child(
                div()
                    .absolute()
                    .top(px(-1.))
                    .left_0()
                    .right_0()
                    .h(px(2.))
                    .when(focused, |line| line.bg(colors.border_focused))
                    .group_hover(SPLITTER_GROUP, |line| line.bg(colors.border_focused)),
            )
            // The grip: 36 x 4, centred.
            .child(
                div()
                    .debug_selector(|| "zenith-find-splitter-grip".into())
                    .absolute()
                    // Centred in the 11 px under the 1 px line.
                    .top(px((SPLITTER_HEIGHT - 1. - 4.) / 2.))
                    .left_1_2()
                    .ml(px(-18.))
                    .w(px(36.))
                    .h(px(4.))
                    .rounded(T::R_HAIR)
                    .bg(if focused {
                        colors.text_accent
                    } else {
                        colors.text_disabled
                    })
                    .group_hover(SPLITTER_GROUP, |grip| grip.bg(colors.text_accent)),
            )
            // While dragging: the height, or the floor it stopped at.
            .when(self.split_drag.is_some(), |bar| {
                let status = cx.theme().status();
                let (selector, text, fill, line, color) = if height <= px(MIN_PREVIEW_HEIGHT) {
                    (
                        "zenith-find-split-min",
                        format!("min {MIN_PREVIEW_HEIGHT} px"),
                        status.warning_background,
                        status.warning,
                        Color::Warning,
                    )
                } else {
                    (
                        "zenith-find-split-readout",
                        format!("↕ {} px", f64::from(height).round()),
                        status.hint_background,
                        colors.border_variant,
                        Color::Default,
                    )
                };
                bar.child(
                    div()
                        .debug_selector(move || selector.into())
                        .absolute()
                        .top(px(-9.))
                        .right(px(14.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(T::R_KEY)
                        .border_1()
                        .border_color(line)
                        .bg(fill)
                        .child(
                            Label::new(text)
                                .size(LabelSize::Custom(T::FS_PILL))
                                .color(color),
                        ),
                )
            });
        div()
            .id("zenith-find-splitter")
            .debug_selector(|| "zenith-find-splitter-hit".into())
            .role(Role::Splitter)
            .aria_label(splitter_label(height))
            .aria_orientation(Orientation::Horizontal)
            .aria_numeric_value(f64::from(height))
            .aria_min_numeric_value(f64::from(MIN_PREVIEW_HEIGHT))
            .aria_max_numeric_value(f64::from(max.max(px(MIN_PREVIEW_HEIGHT))))
            .aria_numeric_value_step(f64::from(SPLITTER_STEP))
            .on_a11y_action(AccessibleAction::Increment, {
                let this = cx.entity();
                move |_, window, cx| {
                    this.update(cx, |this, cx| {
                        this.nudge_splitter(px(SPLITTER_STEP), window, cx)
                    })
                }
            })
            .on_a11y_action(AccessibleAction::Decrement, {
                let this = cx.entity();
                move |_, window, cx| {
                    this.update(cx, |this, cx| {
                        this.nudge_splitter(-px(SPLITTER_STEP), window, cx)
                    })
                }
            })
            // Tab and Shift-Tab leave it: see the keymap's FindInFilesSplitter block.
            .key_context("FindInFilesSplitter")
            .track_focus(&self.splitter_focus)
            .group(SPLITTER_GROUP)
            .relative()
            .h(px(SPLITTER_HIT_HEIGHT))
            .my(-overhang)
            .w_full()
            .flex_none()
            .occlude()
            .cursor_row_resize()
            .child(bar)
            .tooltip(Tooltip::text(
                "Drag or use Up/Down to resize the preview. Double-click or Enter to reset",
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    // Keeps the focus where it is: the arrow keys reach the
                    // splitter by Tab only.
                    window.prevent_default();
                    this.start_splitter_drag(event.position.y, window, cx)
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_splitter_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_splitter_drag(cx)),
            )
            .on_drag(ResizePreview, |_, _, _, cx| cx.new(|_| NoDragPreview))
            .on_drag_move::<ResizePreview>(cx.listener(
                |this, event: &DragMoveEvent<ResizePreview>, window, cx| {
                    this.drag_splitter(event.event.position.y, window, cx)
                },
            ))
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() > 1 {
                    this.reset_splitter(cx);
                }
            }))
    }

    fn render_preview(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hit = self.hits.get(self.selected);
        let icon = hit.and_then(|hit| {
            FileFinderSettings::get_global(cx)
                .file_icons
                .then(|| FileIcons::get_icon(Path::new(hit.file_name.as_ref()), cx))
                .flatten()
                .map(|icon| {
                    Icon::from_path(icon)
                        .size(IconSize::Small)
                        .color(Color::Muted)
                })
        });
        let title = self.preview_title();
        v_flex()
            .child(
                h_flex()
                    .debug_selector(|| "zenith-find-preview-header".into())
                    .h(px(28.))
                    .px(PADDING)
                    .gap_2()
                    .when_some(hit, |this, hit| {
                        this.children(icon)
                            .child(
                                div()
                                    .debug_selector(|| "zenith-find-preview-name".into())
                                    .min_w_0()
                                    .child(
                                        Label::new(hit.file_name.clone())
                                            .size(LabelSize::Custom(T::FS_SMALL))
                                            .weight(gpui::FontWeight::MEDIUM)
                                            .truncate(),
                                    ),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Label::new(title)
                                        .size(LabelSize::Custom(T::FS_SMALL))
                                        .color(text_3(cx))
                                        .truncate(),
                                ),
                            )
                            .child(
                                div()
                                    .id("zenith-find-editable-tip")
                                    .debug_selector(|| "zenith-find-editable".into())
                                    .flex_none()
                                    .tooltip(Tooltip::text("Edits are saved to the file"))
                                    .child(
                                        Pill::new("zenith-find-editable", "Editable")
                                            .icon(IconName::Pencil),
                                    ),
                            )
                    }),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-find-preview".into())
                    .h(preview_height(self.frame.extra_rows(), window, cx))
                    .overflow_hidden()
                    .map(|this| match &self.preview {
                        Some(editor) => this.child(editor.clone()),
                        None => this
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Label::new("No results to preview").color(Color::Muted)),
                    }),
            )
    }

    fn render_footer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let query_focus = self.query.read(cx).focus_handle(cx);
        let summary = self.footer_text(cx);
        let timing = self.searched_in;
        // Open and Close with the keys the keymap gives them in the query box.
        let open = KeyCaps::for_action_in(&menu::Confirm, &query_focus, window)
            .unwrap_or_else(|| KeyCaps::new(vec!["\u{21a9}".into()]));
        let close = KeyCaps::for_action_in(&menu::Cancel, &query_focus, window)
            .unwrap_or_else(|| KeyCaps::new(vec!["esc".into()]));
        h_flex()
            .debug_selector(|| "zenith-popup-footer".into())
            .h(FOOTER_HEIGHT)
            .px(PADDING)
            .gap(px(14.))
            .bg(popup_band(cx))
            .border_t_1()
            .border_color(cx.theme().colors().border_variant)
            .child(
                // The summary and then as many hints as fit: a hint that does not fit wraps to a
                // second line the fixed height cuts off, so none is ever half drawn.
                h_flex()
                    .debug_selector(|| "zenith-find-footer-left".into())
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .flex_wrap()
                    .gap_x(px(14.))
                    .gap_y(px(8.))
                    .overflow_hidden()
                    .child(
                        div()
                            .id("zenith-find-footer-summary")
                            .debug_selector(|| "zenith-find-footer-summary".into())
                            .role(Role::Status)
                            .aria_label(summary.clone())
                            .flex_none()
                            .child(
                                Label::new(summary)
                                    .size(LabelSize::Small)
                                    .weight(gpui::FontWeight::MEDIUM),
                            ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "zenith-find-footer-dot".into())
                            .flex_none()
                            .child(
                                Label::new("\u{b7}")
                                    .size(LabelSize::Small)
                                    .color(text_3(cx)),
                            ),
                    )
                    .child(footer_hint(
                        KeyCaps::new(vec!["\u{2191}".into(), "\u{2193}".into()]),
                        "navigate",
                        cx,
                    ))
                    .child(footer_hint(open, "open", cx))
                    .child(footer_hint(close, "close", cx)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .when_some(timing, |right, took| {
                        right.child(
                            div().debug_selector(|| "zenith-find-timing".into()).child(
                                Label::new(format!("{} ms", took.as_millis()))
                                    .size(LabelSize::Small)
                                    .color(text_3(cx)),
                            ),
                        )
                    })
                    .child(
                        Checkbox::new("zenith-find-new-tab", self.open_in_tab.into())
                            .label("Open results in new tab")
                            .label_size(LabelSize::Small)
                            .label_color(Color::Default)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_in_tab = !this.open_in_tab;
                                cx.notify();
                            })),
                    )
                    .child(
                        Label::new(if cfg!(target_os = "macos") {
                            "\u{2318}\u{21b5}"
                        } else {
                            "Ctrl+Enter"
                        })
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                    )
                    .child(
                        Button::new("zenith-find-window", "Open in Find Window")
                            .style(ButtonStyle::Outlined)
                            .disabled(!self.can_hand_off())
                            .label_size(LabelSize::Small)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_in_find_window(window, cx)
                            })),
                    ),
            )
    }
}

impl Render for FindInFilesModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame.directory_row = self.scope == Scope::Directory;
        let (_, height) = self.frame.size(PopupKind::Find, window, cx);
        let header = self.render_header(cx);
        let search = self.render_search_box(window, cx);
        let include = self.render_include_row(window, cx);
        let directory =
            (self.scope == Scope::Directory).then(|| self.render_directory_row(window, cx));
        let results = self.render_results(height.is_some(), window, cx);
        let splitter = self.render_splitter(window, cx);
        let preview = self.render_preview(window, cx);
        let footer = self.render_footer(window, cx);
        let body = v_flex()
            .size_full()
            .child(
                v_flex()
                    .flex_none()
                    // 84 px in all: the body's least height (`PopupKind::min_body_height`) fits it.
                    .child(search)
                    .child(include)
                    .children(directory),
            )
            .child(results)
            .child(splitter)
            .child(v_flex().flex_none().child(preview))
            .child(v_flex().flex_none().child(footer));
        let root = v_flex()
            // "Picker" makes the keymap's up, down, escape and tab work in the search box.
            .key_context("FindInFiles Picker")
            .on_action(cx.listener(Self::focus_previous_field))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::secondary_confirm))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::focus_next_field))
            .on_action(cx.listener(Self::toggle_pin))
            .on_action(cx.listener(Self::cycle_scope))
            .on_action(cx.listener(Self::cycle_context))
            .on_action(cx.listener(Self::toggle_mask_history))
            .on_action(
                cx.listener(|this, _: &ToggleFindCase, window, cx| this.toggle_case(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleFindWord, window, cx| this.toggle_word(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleFindRegex, window, cx| this.toggle_regex(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleFindMask, window, cx| this.toggle_mask(window, cx)),
            );
        self.frame.render(
            PopupKind::Find,
            root,
            header,
            body,
            |this: &mut Self| &mut this.frame,
            window,
            cx,
        )
    }
}

/// The match count of a file row (board `.cnt`): neutral, 16 px high, at least 20 px wide.
// `zenith_ui::Count` only has the error and primary colours.
fn match_count_pill(count: usize, cx: &App) -> Div {
    h_flex()
        .h(rems_from_px(16_f32))
        .min_w(rems_from_px(20_f32))
        .px(px(6.))
        .justify_center()
        .rounded(T::R_PILL)
        .bg(cx.theme().status().hint_background)
        .child(
            Label::new(count.to_string())
                .size(LabelSize::Custom(T::FS_PILL))
                .weight(gpui::FontWeight::SEMIBOLD)
                .color(Color::Muted),
        )
}

/// One matching line.
#[derive(Clone)]
pub struct Hit {
    pub(super) buffer: Entity<language::Buffer>,
    /// The first match, for the preview.
    pub(super) anchors: Range<text::Anchor>,
    pub(super) project_path: ProjectPath,
    pub(super) file_name: SharedString,
    pub(super) directory: SharedString,
    pub(super) point: Point,
    /// The line with leading space removed, and the byte ranges that matched in it.
    pub(super) line: String,
    pub(super) matches: Vec<Range<usize>>,
    /// The bytes of leading space cut off `line`.
    lead: usize,
}

impl Hit {
    /// The syntax colours of `line`, read when the row is drawn: a file the search
    /// opened is usually not parsed yet when its hit is made, so they come later.
    pub(super) fn syntax(&self, cx: &App) -> Vec<(Range<usize>, HighlightId)> {
        let snapshot = self.buffer.read(cx).snapshot();
        let row = self.anchors.start.to_point(&snapshot).row;
        line_syntax(&snapshot, row, snapshot.line_len(row), self.lead)
    }
}

/// Subscriptions that redraw the rows when one of their buffers gets a language or
/// finishes a parse, so rows drawn before that get their colours.
pub(super) fn watch_syntax<T: 'static>(hits: &[Hit], cx: &mut Context<T>) -> Vec<Subscription> {
    let mut buffers: Vec<&Entity<language::Buffer>> = hits.iter().map(|hit| &hit.buffer).collect();
    buffers.sort_by_key(|buffer| buffer.entity_id());
    buffers.dedup();
    buffers
        .into_iter()
        .map(|buffer| {
            cx.subscribe(buffer, |_, _, event: &BufferEvent, cx| {
                if matches!(
                    event,
                    BufferEvent::LanguageChanged(_) | BufferEvent::Reparsed
                ) {
                    cx.notify();
                }
            })
        })
        .collect()
}

/// What one buffer's hits are built from. Made on the main thread, which owns the
/// buffer; [`HitSource::hits`] then runs anywhere.
pub(super) struct HitSource {
    pub(super) buffer: Entity<language::Buffer>,
    pub(super) snapshot: BufferSnapshot,
    pub(super) project_path: ProjectPath,
    pub(super) file_name: SharedString,
    pub(super) directory: SharedString,
}

impl HitSource {
    /// `None` for a buffer without a file, which has no path to list.
    pub(super) fn new(buffer: &Entity<language::Buffer>, cx: &App) -> Option<Self> {
        let snapshot_source = buffer.read(cx);
        let file = snapshot_source.file()?;
        Some(Self {
            buffer: buffer.clone(),
            project_path: ProjectPath {
                worktree_id: file.worktree_id(cx),
                path: file.path().clone(),
            },
            file_name: file
                .path()
                .file_name()
                .unwrap_or_default()
                .to_string()
                .into(),
            directory: file
                .path()
                .parent()
                .map(|parent| parent.as_unix_str().to_string())
                .unwrap_or_default()
                .into(),
            snapshot: snapshot_source.snapshot(),
        })
    }

    pub(super) fn hits(&self, ranges: &[Range<text::Anchor>], context: SearchContext) -> Vec<Hit> {
        let snapshot = &self.snapshot;
        let mut hits: Vec<Hit> = Vec::new();
        for range in ranges {
            let start = range.start.to_point(snapshot);
            let end = range.end.to_point(snapshot);
            let line_len = snapshot.line_len(start.row);
            let text: String = snapshot
                .text_for_range(Point::new(start.row, 0)..Point::new(start.row, line_len))
                .collect();
            let lead = text.len() - text.trim_start().len();
            let column_end = if end.row == start.row {
                end.column
            } else {
                line_len
            };
            let matched = (start.column as usize).saturating_sub(lead)
                ..(column_end as usize).saturating_sub(lead).max(1);
            if context != SearchContext::Anywhere
                && !context.allows(span_at(&text[lead..], matched.start))
            {
                continue;
            }
            // Several matches on one line make one row.
            if let Some(last) = hits.last_mut()
                && last.point.row == start.row
            {
                last.matches.push(matched);
                continue;
            }
            hits.push(Hit {
                buffer: self.buffer.clone(),
                anchors: range.clone(),
                project_path: self.project_path.clone(),
                file_name: self.file_name.clone(),
                directory: self.directory.clone(),
                point: start,
                line: text[lead..].to_string(),
                matches: vec![matched],
                lead,
            });
        }
        hits
    }
}

/// Opens the hit's file and puts the cursor on its first match.
pub(super) fn open_hit<T: 'static>(
    workspace: WeakEntity<Workspace>,
    hit: Hit,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Task<anyhow::Result<()>> {
    cx.spawn_in(window, async move |_, cx| {
        let open = workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_path(hit.project_path.clone(), None, true, window, cx)
        })?;
        let item = open.await?;
        if let Some(editor) = item.downcast::<Editor>() {
            editor.update_in(cx, |editor, window, cx| {
                editor.change_selections(
                    SelectionEffects::scroll(Autoscroll::center()).unfold(),
                    window,
                    cx,
                    |selections| selections.select_ranges([hit.point..hit.point]),
                );
            })?;
        }
        anyhow::Ok(())
    })
}

/// The syntax colours along a line, past its `lead` bytes of leading space.
fn line_syntax(
    snapshot: &BufferSnapshot,
    row: u32,
    line_len: u32,
    lead: usize,
) -> Vec<(Range<usize>, HighlightId)> {
    let chunks = snapshot
        .chunks(
            Point::new(row, 0)..Point::new(row, line_len),
            LanguageAwareStyling {
                tree_sitter: true,
                diagnostics: false,
            },
        )
        .map(|chunk| (chunk.text.len(), chunk.syntax_highlight_id));
    runs_after_lead(chunks, lead)
}

/// The coloured runs of consecutive `(length, colour)` chunks, moved left by `lead`
/// bytes; what falls in the first `lead` bytes is dropped.
fn runs_after_lead<Id>(
    chunks: impl IntoIterator<Item = (usize, Option<Id>)>,
    lead: usize,
) -> Vec<(Range<usize>, Id)> {
    let mut runs = Vec::new();
    let mut at = 0;
    for (len, id) in chunks {
        let end = at + len;
        if let Some(id) = id
            && end > lead
        {
            runs.push((at.max(lead) - lead..end - lead, id));
        }
        at = end;
    }
    runs
}

/// What a row's text is drawn with: the syntax colours with the matches in a chip on
/// top, all cut back to character boundaries of `line`.
pub(super) fn row_highlights(
    line: &str,
    syntax: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    matches: &[Range<usize>],
    chip: HighlightStyle,
) -> Vec<(Range<usize>, HighlightStyle)> {
    gpui::combine_highlights(
        syntax
            .into_iter()
            .map(|(range, style)| (clamp_range(line, &range), style)),
        matches.iter().map(|range| (clamp_range(line, range), chip)),
    )
    .collect()
}

/// "4 matches in 1 file"; a capped search adds a plus, as there may be more.
fn summary(matches: usize, files: usize, capped: bool) -> String {
    let plus = if capped { "+" } else { "" };
    format!(
        "{matches}{plus} {} in {files}{plus} {}",
        if matches == 1 && !capped {
            "match"
        } else {
            "matches"
        },
        if files == 1 && !capped {
            "file"
        } else {
            "files"
        },
    )
}

/// The globs for the include side of the search: the mask's comma-separated globs,
/// inside `directory` when there is one.
fn include_globs(mask: &str, directory: &str) -> Vec<String> {
    let masks = mask
        .split(',')
        .map(str::trim)
        .filter(|glob| !glob.is_empty());
    if directory.is_empty() {
        return masks.map(str::to_string).collect();
    }
    // The directory is a literal path, not a glob: `app/[slug]` must not read as a class.
    let escaped = escape_glob(directory);
    let masks: Vec<&str> = masks.collect();
    if masks.is_empty() {
        // The matcher takes a plain source as a path prefix, but an escaped one only as a glob.
        vec![if escaped == directory {
            escaped
        } else {
            format!("{escaped}/**")
        }]
    } else {
        masks
            .into_iter()
            .map(|glob| format!("{escaped}/**/{glob}"))
            .collect()
    }
}

/// `text` with the glob metacharacters in brackets, so it matches itself.
fn escape_glob(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if "[]*?{}".contains(c) {
            out.push_str(&format!("[{c}]"));
        } else {
            out.push(c);
        }
        out
    })
}

/// The directory as the search wants it, and whether it starts with a worktree name.
/// An absolute path inside a root loses the root, or becomes `<worktree name>/<rest>` with
/// several roots, where a relative input that starts with a worktree name is taken the same
/// way. A root itself, or nothing, means everywhere.
fn directory_target(input: &str, roots: &[(PathBuf, String)]) -> (String, bool) {
    let input = input.trim();
    let several = roots.len() > 1;
    let inside = roots.iter().find_map(|(root, name)| {
        let rest = Path::new(input).strip_prefix(root).ok()?;
        Some((name, rest.to_str()?))
    });
    let tidy = |path: &str| path.trim_start_matches("./").trim_matches('/').to_string();
    match inside {
        Some((name, rest)) if several => (tidy(&format!("{name}/{rest}")), true),
        Some((_, rest)) => (tidy(rest), false),
        None => {
            let relative = tidy(input);
            let named = several
                && roots.iter().any(|(_, name)| {
                    relative == *name || relative.starts_with(&format!("{name}/"))
                });
            (relative, named)
        }
    }
}

/// The name of the worktree the Module tab searches: that of the active file, else
/// the first one.
fn module_root(workspace: &Workspace, cx: &App) -> Option<String> {
    let project = workspace.project().read(cx);
    let worktree = workspace
        .active_item(cx)
        .and_then(|item| item.project_path(cx))
        .and_then(|path| project.worktree_for_id(path.worktree_id, cx))
        .or_else(|| project.visible_worktrees(cx).next())?;
    Some(worktree.read(cx).root_name_str().to_string())
}

/// What the byte `at` of `line` sits in: a line comment, a block comment or a
/// quoted string, found by scanning the line from its start.
// ponytail: one line at a time, `//`, `/* */` and quotes only, so a string or block
// comment opened on an earlier line reads as code and a lone apostrophe opens a
// string. Real spans need the syntax tree.
fn span_at(line: &str, at: usize) -> Span {
    if is_comment_line(line) {
        return Span::Comment;
    }
    let mut quote: Option<char> = None;
    let mut skip_to = 0;
    let mut chars = line.char_indices().peekable();
    while let Some((ix, c)) = chars.next() {
        if ix > at {
            break;
        }
        if ix < skip_to {
            continue;
        }
        match quote {
            Some(_) if c == '\\' => {
                chars.next();
            }
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None => match (c, chars.peek().map(|&(_, next)| next)) {
                ('"' | '\'' | '`', _) => quote = Some(c),
                ('/', Some('/')) => return Span::Comment,
                ('/', Some('*')) => match line[ix + 2..].find("*/") {
                    Some(end) if ix + 2 + end + 2 <= at => skip_to = ix + 2 + end + 2,
                    _ => return Span::Comment,
                },
                _ => {}
            },
        }
    }
    if quote.is_some() {
        Span::String
    } else {
        Span::Code
    }
}

/// Whether the line looks like a comment, which the list dims.
// ponytail: language-agnostic prefixes only; real comment spans would need the syntax tree.
pub(super) fn is_comment_line(line: &str) -> bool {
    let line = line.trim_start();
    ["//", "/*", "*/", "* ", "<!--"]
        .iter()
        .any(|prefix| line.starts_with(prefix))
        || line == "*"
}

/// The range cut back to the line and to character boundaries.
fn clamp_range(line: &str, range: &Range<usize>) -> Range<usize> {
    let snap = |mut ix: usize| {
        ix = ix.min(line.len());
        while !line.is_char_boundary(ix) {
            ix -= 1;
        }
        ix
    };
    let start = snap(range.start);
    start..snap(range.end).max(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYWORD: u8 = 1;
    const STRING: u8 = 2;

    #[test]
    fn test_runs_after_lead_shift_left_and_drop_the_indent() {
        // "    echo 'x';": 4 blank, a keyword, a blank, a string, plain tail.
        let chunks = [
            (4, None),
            (4, Some(KEYWORD)),
            (1, None),
            (3, Some(STRING)),
            (1, None),
        ];
        assert_eq!(
            runs_after_lead(chunks, 4),
            [(0..4, KEYWORD), (5..8, STRING)]
        );
        // A run that starts inside the indent keeps only what is past it.
        assert_eq!(
            runs_after_lead([(6, Some(KEYWORD)), (2, None)], 4),
            [(0..2, KEYWORD)]
        );
        assert_eq!(runs_after_lead([(3, Some(KEYWORD))], 4), []);
        assert_eq!(runs_after_lead::<u8>([], 0), []);
    }

    #[test]
    fn test_row_highlights_lay_the_match_chip_over_the_syntax_colours() {
        let colour = |hsla| HighlightStyle {
            color: Some(hsla),
            ..Default::default()
        };
        let keyword = colour(gpui::red());
        let chip = HighlightStyle {
            background_color: Some(gpui::blue()),
            ..Default::default()
        };
        // "echo 'é';": the keyword is 0..4, the string 5..9 ('é' takes two bytes).
        let line = "echo 'é';";
        let string = colour(gpui::green());
        let runs = row_highlights(
            line,
            [(0..4, keyword), (5..9, string)],
            // The match covers `ho` of the keyword and runs into the string, ending
            // inside 'é' (bytes 6..8), which it must not split.
            &[2..7],
            chip,
        );
        let both = |style: HighlightStyle| style.highlight(chip);
        assert_eq!(
            runs,
            [
                (0..2, keyword),
                (2..4, both(keyword)),
                (4..5, chip),
                (5..6, both(string)),
                (6..9, string),
            ]
        );
    }

    #[test]
    fn test_row_highlights_cut_ranges_back_to_character_boundaries() {
        let chip = HighlightStyle {
            background_color: Some(gpui::blue()),
            ..Default::default()
        };
        // 'é' is bytes 1..3: a range ending or starting inside it must not split it,
        // and one past the end of the line is cut to the line.
        let line = "aéb";
        let runs = row_highlights(line, [], &[2..3, 3..40], chip);
        assert_eq!(runs, [(1..3, chip), (3..4, chip)]);
    }

    #[test]
    fn test_summary_is_singular_and_marks_a_capped_search() {
        assert_eq!(summary(4, 1, false), "4 matches in 1 file");
        assert_eq!(summary(1, 1, false), "1 match in 1 file");
        assert_eq!(summary(0, 0, false), "0 matches in 0 files");
        assert_eq!(summary(300, 12, true), "300+ matches in 12+ files");
    }

    #[test]
    fn test_include_globs_put_the_mask_inside_the_directory() {
        assert_eq!(include_globs("*.php, *.js", ""), ["*.php", "*.js"]);
        assert_eq!(include_globs("", "inc"), ["inc"]);
        assert_eq!(
            include_globs("*.php, ,*.js", "inc/App"),
            ["inc/App/**/*.php", "inc/App/**/*.js"]
        );
        assert!(include_globs(" , ", "").is_empty());
    }

    #[test]
    fn test_directory_target_accepts_absolute_paths_inside_a_worktree() {
        let one = [(PathBuf::from("/work/site"), "site".to_string())];
        assert_eq!(
            directory_target("/work/site/inc/", &one),
            ("inc".into(), false)
        );
        assert_eq!(directory_target(" ./inc ", &one), ("inc".into(), false));
        assert_eq!(directory_target("/work/site", &one), ("".into(), false));
        assert_eq!(directory_target("inc/App", &one), ("inc/App".into(), false));
        assert_eq!(
            directory_target("site/inc", &one),
            ("site/inc".into(), false)
        );
    }

    #[test]
    fn test_directory_target_names_the_worktree_when_there_are_several() {
        let two = [
            (PathBuf::from("/work/site"), "site".to_string()),
            (PathBuf::from("/work/api"), "api".to_string()),
        ];
        assert_eq!(
            directory_target("/work/api/inc", &two),
            ("api/inc".into(), true)
        );
        assert_eq!(directory_target("api/inc", &two), ("api/inc".into(), true));
        assert_eq!(directory_target("/work/api", &two), ("api".into(), true));
        // No worktree named: any worktree's `inc`.
        assert_eq!(directory_target("inc", &two), ("inc".into(), false));
    }

    #[test]
    fn test_directory_glob_characters_are_literal() {
        let globs = include_globs("*.php", "app/[slug]");
        assert_eq!(globs, ["app/[[]slug[]]/**/*.php"]);
        let matcher = PathMatcher::new(&globs, util::paths::PathStyle::Unix).unwrap();
        let rel = util::rel_path::RelPath::new_test;
        assert!(matcher.is_match(rel("app/[slug]/page.php")));
        assert!(!matcher.is_match(rel("app/s/page.php")));
        assert_eq!(include_globs("", "a{b}?*"), ["a[{]b[}][?][*]/**"]);
    }

    #[test]
    fn test_a_directory_with_glob_characters_and_no_mask_matches_its_files() {
        let rel = util::rel_path::RelPath::new_test;
        let matcher = |directory| {
            let globs = include_globs("", directory);
            PathMatcher::new(&globs, util::paths::PathStyle::Unix).unwrap()
        };
        assert!(matcher("app/[slug]").is_match(rel("app/[slug]/page.php")));
        assert!(!matcher("app/[slug]").is_match(rel("app/s/page.php")));
        assert!(matcher("src").is_match(rel("src/a.php")));
        assert!(!matcher("src").is_match(rel("lib/a.php")));
    }

    #[test]
    fn test_comment_lines_are_told_apart() {
        assert!(is_comment_line("// note"));
        assert!(is_comment_line("* @param array $services"));
        assert!(is_comment_line("/** Docs */"));
        assert!(!is_comment_line("public $services = [];"));
        assert!(!is_comment_line("*ptr = 1;"));
    }

    #[test]
    fn test_span_at_tells_code_comments_and_strings_apart() {
        let line = r#"echo "a // b"; $x = 'it\'s'; /* c */ run(); // tail"#;
        let at = |needle: &str| span_at(line, line.find(needle).unwrap());
        assert_eq!(at("echo"), Span::Code);
        // A `//` inside quotes is text, not a comment.
        assert_eq!(at("a //"), Span::String);
        assert_eq!(at("b\""), Span::String);
        assert_eq!(at("s'"), Span::String, "an escaped quote stays inside");
        assert_eq!(at(" c "), Span::Comment);
        assert_eq!(at("run"), Span::Code, "after a closed block comment");
        assert_eq!(at("tail"), Span::Comment);
        assert_eq!(span_at("* @param $services", 3), Span::Comment);
        assert_eq!(span_at("", 0), Span::Code);
    }

    #[test]
    fn test_search_context_admits_the_right_spans() {
        use Span::{Code, Comment, String};
        let admitted =
            |context: SearchContext| [Code, Comment, String].map(|span| context.allows(span));
        assert_eq!(admitted(SearchContext::Anywhere), [true, true, true]);
        assert_eq!(admitted(SearchContext::InComments), [false, true, false]);
        assert_eq!(
            admitted(SearchContext::InStringLiterals),
            [false, false, true]
        );
        assert_eq!(admitted(SearchContext::ExceptComments), [true, false, true]);
        assert_eq!(
            admitted(SearchContext::ExceptStringLiterals),
            [true, true, false]
        );
        assert_eq!(
            admitted(SearchContext::ExceptCommentsAndStringLiterals),
            [true, false, false]
        );
        // The cycle visits every context once and comes back.
        let mut context = SearchContext::Anywhere;
        for _ in SearchContext::ALL {
            context = context.next();
        }
        assert_eq!(context, SearchContext::Anywhere);
    }

    #[test]
    fn test_clamp_range_stays_on_character_boundaries() {
        assert_eq!(clamp_range("héllo", &(1..2)), 1..1);
        assert_eq!(clamp_range("héllo", &(1..3)), 1..3);
        assert_eq!(clamp_range("abc", &(1..99)), 1..3);
        assert_eq!(clamp_range("abc", &(9..99)), 3..3);
    }
}
