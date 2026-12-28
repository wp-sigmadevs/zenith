//! Search Everywhere (plan 34, step 4): one modal, a tab per source. All merges
//! Classes, Files, Symbols and Actions; Hooks lights up in 4e.

use command_palette::{
    action_last_invoked, humanize_action_name, normalize_action_query, record_command_invocation,
};
use command_palette_hooks::CommandPaletteFilter;
use editor::{Bias, Editor, SelectionEffects, display_map::HighlightKey, scroll::Autoscroll};
use file_icons::FileIcons;
use fuzzy_nucleo::{
    MaxResults, PathMatchOptions, StringMatch, StringMatchCandidate, StringMatchOptions,
};
use gpui::{
    Action, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, Hsla, Render,
    Role, SharedString, Subscription, Task, WeakEntity, Window, actions,
};
use language::SymbolKind;
use open_path_prompt::file_finder_settings::FileFinderSettings;
use picker::{Picker, PickerDelegate};
use project::{
    Candidates, Fs, PathMatchCandidateSet, Project, ProjectPath, Symbol, WorktreeId,
    lsp_store::SymbolLocation,
};
use settings::Settings as _;
use std::{
    cmp::Reverse,
    collections::HashSet,
    ops::Range,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
mod agent_files;
mod find_in_files;
mod find_view;
mod mask_history;
mod popup;
mod se_view;
mod style;
mod usages;
use popup::{Frame, PopupKind};
use style::popup_surface;
use text::Point;
use ui::prelude::*;
use util::{
    ResultExt as _,
    paths::{PathStyle, PathWithPosition},
    rel_path::RelPath,
};
use workspace::{
    ModalView, Workspace,
    notifications::{NotifyResultExt as _, NotifyTaskExt as _},
};
use zenith_ui::tokens::{MIN_ICON_CONTRAST, MIN_TEXT_CONTRAST, composite, readable_on_min, rgb};
use zenith_ui::{KeyCaps, ZButton, ZCheckbox};

pub use agent_files::{AgentBuffersSource, set_agent_buffers_source};
pub use zed_actions::zenith_search::{GoToFile, RecentFiles, Toggle};

actions!(
    zenith_search,
    [
        /// Opens Search Everywhere on the Actions tab (PhpStorm's Find Action).
        FindAction,
        /// Opens Search Everywhere on the Classes tab (PhpStorm's Go to Class).
        GoToClass,
        /// Opens Search Everywhere on the Symbols tab (PhpStorm's Go to Symbol).
        GoToSymbol,
        /// Opens the places recently visited, newest first (PhpStorm's Recent Locations).
        RecentLocations,
        /// PhpStorm's Switcher (⌃Tab): Recent Files with the previous file picked;
        /// Tab moves while ⌃ is held, releasing ⌃ opens the pick.
        Switcher,
        /// PhpStorm's Find in Files popup (⌘⇧F).
        FindInFiles,
        /// PhpStorm's Replace in Files popup (⌘⇧R).
        ReplaceInFiles,
        /// Pins the Find in Files popup: it stays open when focus leaves it.
        TogglePinFindPopup,
        /// Moves Find in Files to the next scope: Project, Libraries, Module, Directory, Changed Files,
        /// Open Files (the dropdown lists them in the board's order instead).
        CycleFindScope,
        /// Moves Find in Files to the next search context: Anywhere, In Comments,
        /// In String Literals and the "Except" ones.
        CycleFindContext,
        /// Turns Match Case on or off in Find in Files.
        ToggleFindCase,
        /// Turns Words (whole word) on or off in Find in Files.
        ToggleFindWord,
        /// Turns Regex on or off in Find in Files.
        ToggleFindRegex,
        /// Turns the file mask on or off in Find in Files.
        ToggleFindMask,
        /// Moves to the previous box of Find in Files (Shift-Tab from the preview splitter).
        FocusPreviousField,
        /// Lists the usages of the symbol at the cursor in a popup (PhpStorm's Show Usages).
        ShowUsages,
        /// Opens every usage the Usages popup lists in a new tab.
        OpenUsagesInTab,
        /// Opens the recently used file masks of Find in Files; Up or Down in the mask
        /// box does the same.
        ToggleFileMaskHistory,
        /// Moves to the next Search Everywhere tab.
        NextTab,
        /// Moves to the previous Search Everywhere tab.
        PreviousTab,
        /// Includes or leaves out ignored files and symbols outside the project in the
        /// open Search Everywhere popup.
        ToggleNonProjectItems,
        /// Recent Files: show only edited files, or all opened files again.
        ToggleEditedOnly,
        /// Removes the selected file from Recent Files.
        RemoveFromRecent
    ]
);

const RECENT_FILES_LIMIT: usize = 20;
const RECENT_LOCATIONS_LIMIT: usize = 50;
const SYMBOL_QUERY_DEBOUNCE: Duration = Duration::from_millis(100);
/// How long the Recent Files selection rests on a file before its preview opens the buffer,
/// so holding an arrow key does not open every file passed.
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(50);
/// The board's list column; the preview takes the rest of the popup.
const RECENT_LIST_WIDTH: Pixels = px(372.);
/// The Recent header's height: the preview starts below it.
const RECENT_HEADER_HEIGHT: Pixels = px(52.);
/// The longest Enter and clicks wait on the language server on All; after it the files and
/// actions already listed can be picked, and a late answer still joins the list.
const SYMBOL_WAIT_CAP: Duration = Duration::from_secs(2);
/// Results per group on the All tab, so one source can't push the others off.
const ALL_TAB_GROUP_LIMIT: usize = 8;

/// `zenith.search.enabled`: read once at init, so a change takes effect after a restart.
#[derive(Clone, Copy, settings::RegisterSetting)]
pub struct SearchSettings {
    pub enabled: bool,
}

impl settings::Settings for SearchSettings {
    fn from_settings(content: &settings::SettingsContent) -> Self {
        let search = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.search.as_ref());
        Self {
            enabled: search.and_then(|search| search.enabled).unwrap_or(true),
        }
    }
}

pub fn init(cx: &mut App) {
    if !SearchSettings::get_global(cx).enabled {
        return;
    }
    cx.set_global(zed_actions::zenith_search::Active);
    editor::set_code_lens_locations_handler(usages::UsagesModal::open_for_code_lens);
    cx.observe_new(|workspace: &mut Workspace, _, _| {
        workspace.register_action(|workspace, _: &Toggle, window, cx| {
            SearchEverywhere::open(workspace, Tab::All, window, cx)
        });
        workspace.register_action(|workspace, _: &FindAction, window, cx| {
            SearchEverywhere::open(workspace, Tab::Actions, window, cx)
        });
        workspace.register_action(|workspace, _: &FindInFiles, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        workspace.register_action(|workspace, _: &ReplaceInFiles, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, true, window, cx)
        });
        workspace.register_action(
            |workspace, action: &zed_actions::zenith_search::ReplaceInDirectory, window, cx| {
                // Already open in this mode (a pinned popup): rescope it. `open` would close it.
                if let Some(modal) = workspace.active_modal::<find_in_files::FindInFilesModal>(cx) {
                    if modal.read(cx).is_replace() == action.replace {
                        modal.update(cx, |modal, cx| {
                            modal.set_directory(&action.directory, window, cx);
                            modal.focus_query(window, cx);
                        });
                        return;
                    }
                    // The other mode: close it for good (even pinned), else `open` would
                    // only toggle it off.
                    modal.update(cx, |modal, _| modal.close_for_reopen());
                    workspace.hide_modal(window, cx);
                }
                find_in_files::FindInFilesModal::open(workspace, action.replace, window, cx);
                if let Some(modal) = workspace.active_modal::<find_in_files::FindInFilesModal>(cx) {
                    modal.update(cx, |modal, cx| {
                        modal.set_directory(&action.directory, window, cx)
                    });
                }
            },
        );
        workspace.register_action(|workspace, _: &ShowUsages, window, cx| {
            usages::UsagesModal::open(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &GoToClass, window, cx| {
            SearchEverywhere::open(workspace, Tab::Classes, window, cx)
        });
        workspace.register_action(|workspace, _: &GoToFile, window, cx| {
            SearchEverywhere::open(workspace, Tab::Files, window, cx)
        });
        workspace.register_action(|workspace, _: &GoToSymbol, window, cx| {
            SearchEverywhere::open(workspace, Tab::Symbols, window, cx)
        });
        workspace.register_action(|workspace, _: &RecentLocations, window, cx| {
            SearchEverywhere::open(workspace, Tab::Locations, window, cx)
        });
        workspace.register_action(|workspace, _: &RecentFiles, window, cx| {
            SearchEverywhere::open(workspace, Tab::Recent, window, cx)
        });
        workspace.register_action(|workspace, _: &Switcher, window, cx| {
            if let Some(modal) = workspace.active_modal::<SearchEverywhere>(cx) {
                modal.update(cx, |modal, cx| {
                    modal.picker.update(cx, |picker, cx| {
                        picker.select_next(&menu::SelectNext, window, cx)
                    })
                });
                return;
            }
            SearchEverywhere::open(workspace, Tab::Recent, window, cx);
            if let Some(modal) = workspace.active_modal::<SearchEverywhere>(cx) {
                let modifiers = window.modifiers();
                modal.update(cx, |modal, cx| {
                    modal.init_modifiers = modifiers.modified().then_some(modifiers);
                    modal
                        .picker
                        .update(cx, |picker, _| picker.delegate.select_previous_file = true);
                });
            }
        });
    })
    .detach();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    All,
    Classes,
    Files,
    Symbols,
    Hooks,
    Actions,
    /// Recent Locations: opened by its own key, not part of the tab strip.
    Locations,
    /// Recent Files (⌘E): PhpStorm's popup with tool windows beside the files.
    Recent,
}

impl Tab {
    const ORDER: [Tab; 6] = [
        Tab::All,
        Tab::Classes,
        Tab::Files,
        Tab::Symbols,
        Tab::Hooks,
        Tab::Actions,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::All => "All",
            Tab::Classes => "Classes",
            Tab::Files => "Files",
            Tab::Symbols => "Symbols",
            Tab::Hooks => "Hooks",
            Tab::Actions => "Actions",
            Tab::Locations => "Recent Locations",
            Tab::Recent => "Recent Files",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Tab::Classes => "Search classes…",
            Tab::Files => "Search files…",
            Tab::Symbols => "Search symbols…",
            Tab::Actions => "Search actions…",
            Tab::Locations => "Search recent locations…",
            Tab::Recent => "Filter files and tool windows",
            Tab::All | Tab::Hooks => "Classes, files, symbols, actions",
        }
    }

    /// Sources that exist so far; the rest render disabled.
    fn is_ready(self) -> bool {
        self != Tab::Hooks
    }

    /// The next ready tab `step` places along, wrapping around.
    fn cycle(self, step: isize) -> Tab {
        let count = Self::ORDER.len() as isize;
        let mut ix = Self::ORDER.iter().position(|tab| *tab == self).unwrap_or(0) as isize;
        loop {
            ix = (ix + step).rem_euclid(count);
            let tab = Self::ORDER[ix as usize];
            if tab.is_ready() {
                return tab;
            }
        }
    }
}

pub struct SearchEverywhere {
    picker: Entity<Picker<SearchDelegate>>,
    /// The whole popup: Tab and Shift-Tab wrap inside it.
    scope: FocusHandle,
    /// Switcher: the modifiers held when it opened; releasing them opens the pick.
    init_modifiers: Option<gpui::Modifiers>,
    /// The card: dragging the header moves it, the corner grip resizes it.
    frame: Frame,
    /// Clears `SearchDelegate::indexing` once every worktree on its first scan is done with it;
    /// dropping it (closing the popup) cancels the wait.
    _scan: Task<()>,
    project: Entity<Project>,
    /// Recent Files: the file the preview is for (it may still be loading).
    wanted: Option<PreviewTarget>,
    /// Recent Files: the read-only editor showing `wanted`, once its buffer is open.
    preview: Option<RecentPreview>,
    /// Opens `wanted`'s buffer after `PREVIEW_DEBOUNCE`; replacing it cancels the load before.
    _preview_load: Task<()>,
    /// Every file whose buffer a preview load asked for.
    #[cfg(test)]
    preview_loads: Vec<ProjectPath>,
}

/// Files taken off Recent Files with "remove from list", for this session. The workspace also
/// keeps a persisted history (a private field) that lists them again after a restart.
#[derive(Default)]
struct HiddenRecent(HashSet<ProjectPath>);

impl gpui::Global for HiddenRecent {}

/// What the Recent Files preview shows: a file, at the place it was last left.
#[derive(Clone, PartialEq, Eq, Debug)]
struct PreviewTarget {
    project_path: ProjectPath,
    /// The row of the newest recorded place in the file; `None` when none is known.
    row: Option<u32>,
    /// The row's label (`dir/name`), for the preview header.
    label: SharedString,
}

struct RecentPreview {
    editor: Entity<Editor>,
    /// Keeps the keyboard in the filter when the preview is clicked.
    _focus: Subscription,
}

struct ToolWindow {
    name: SharedString,
    icon: IconName,
    toggle: Box<dyn Action>,
}

impl Clone for ToolWindow {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            icon: self.icon,
            toggle: self.toggle.boxed_clone(),
        }
    }
}

/// The boards' `--text-3` (the theme's placeholder colour), darkened on a light theme so small
/// text still reads.
fn text_3(cx: &App) -> Color {
    Color::Custom(readable_in_popup(
        cx.theme().colors().text_placeholder,
        MIN_TEXT_CONTRAST,
        false,
        cx,
    ))
}

/// On a light theme, `color` darkened until it reads at `min`:1 on the popup, on a hovered row
/// and (when `picked`) on the picked row, as `ListItem` paints them. A dark theme keeps the hue.
fn readable_in_popup(color: Hsla, min: f32, picked: bool, cx: &App) -> Hsla {
    if !cx.theme().appearance().is_light() {
        return color;
    }
    let colors = cx.theme().colors();
    let popup = popup_surface(cx);
    let picked = picked.then(|| composite(colors.ghost_element_selected, popup));
    [
        Some(popup),
        Some(composite(colors.ghost_element_hover, popup)),
        picked,
    ]
    .into_iter()
    .flatten()
    .fold(color, |color, wash| readable_on_min(color, wash, min))
}

/// `tool_window_color_on` for a row at rest (the tests' reference).
#[cfg(test)]
fn tool_window_color(name: &str, cx: &App) -> Hsla {
    tool_window_color_on(name, false, cx)
}

/// PhpStorm tints each tool window's icon; the ones Zenith has get the same hue, adjusted on
/// a light theme so it reads.
fn tool_window_color_on(name: &str, picked: bool, cx: &App) -> Hsla {
    let hue = match name {
        "Commit" => rgb(0xe5a948),
        "Project" => rgb(0x4fb8c4),
        "Git" | "Pull Requests" => rgb(0x6c9cf0),
        "Structure" | "Outline" => rgb(0xe5c05a),
        "Problems" => rgb(0xe0705a),
        "Terminal" => rgb(0xb08ad8),
        "Services" | "Run" => cx.theme().status().success,
        "TODO" => rgb(0xc9a27a),
        "Agents" | "Agent" => rgb(zenith_ui::tokens::AGENT),
        _ => cx.theme().colors().text_muted,
    };
    readable_in_popup(hue, MIN_ICON_CONTRAST, picked, cx)
}

/// The split marker on the picked file row.
fn split_icon_color(cx: &App) -> Hsla {
    readable_in_popup(rgb(0x6c9cf0), MIN_ICON_CONTRAST, true, cx)
}

/// The muted icon beside a result (file type, command).
fn row_icon_color(cx: &App) -> Hsla {
    readable_in_popup(cx.theme().colors().text_muted, MIN_ICON_CONTRAST, true, cx)
}

/// How far the chip extends past the icon, on every side.
const CHIP_PAD: Pixels = px(2.);

/// Icon-theme file icons are images in their own colours (`Icon::from_path` for a path outside
/// `icons/` ignores `.color`), so no tint can make them read on the picked row. On a light theme
/// they sit on a chip of the popup's own colour, where they read as on any resting row.
fn file_icon_chip(icon_path: &str, cx: &App) -> Option<Hsla> {
    // Built-in `icons/…` SVGs honour the tint; only an icon theme's images need a chip.
    (cx.theme().appearance().is_light() && !icon_path.starts_with("icons/"))
        .then(|| popup_surface(cx))
}

/// The muted text of a result row (group label, path, snippet), resting, hovered or picked.
fn row_text_color(cx: &App) -> Hsla {
    readable_in_popup(cx.theme().colors().text_muted, MIN_TEXT_CONTRAST, true, cx)
}

fn tool_windows(workspace: &Workspace, window: &Window, cx: &App) -> Vec<ToolWindow> {
    [
        workspace.left_dock(),
        workspace.bottom_dock(),
        workspace.right_dock(),
    ]
    .into_iter()
    .flat_map(|dock| dock.read(cx).zenith_panels().cloned().collect::<Vec<_>>())
    .filter(|panel| panel.enabled(cx))
    .filter_map(|panel| {
        let toggle = panel.toggle_action(window, cx);
        Some(ToolWindow {
            name: panel
                .icon_tooltip(window, cx)?
                .trim_end_matches(" Panel")
                .to_string()
                .into(),
            icon: panel.icon(window, cx)?,
            toggle,
        })
    })
    .collect()
}

impl ModalView for SearchEverywhere {
    // The boards dim the window behind the popup (UI-14 §10 Q1, owner 2026-12-09).
    fn fade_out_background(&self) -> bool {
        true
    }
}
impl EventEmitter<DismissEvent> for SearchEverywhere {}

impl Focusable for SearchEverywhere {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.picker.focus_handle(cx)
    }
}

impl SearchEverywhere {
    /// Opens on `tab`; asking for the tab already shown closes the modal (on Recent Files it
    /// flips Opened | Edited instead), asking for another switches to it (⇧⇧ then ⌘⇧A goes
    /// All → Actions).
    fn open(workspace: &mut Workspace, tab: Tab, window: &mut Window, cx: &mut Context<Workspace>) {
        if let Some(modal) = workspace.active_modal::<Self>(cx) {
            if modal.read(cx).picker.read(cx).delegate.tab == tab {
                if tab == Tab::Recent {
                    // PhpStorm: ⌘E again flips Opened and Edited.
                    modal.update(cx, |modal, cx| modal.set_edited_only(None, window, cx));
                } else {
                    workspace.hide_modal(window, cx);
                }
            } else {
                modal.update(cx, |modal, cx| modal.switch_tab(tab, window, cx));
            }
            return;
        }
        // Nothing focused (e.g. opened from the title bar): return focus to the workspace.
        let previous_focus_handle = window
            .focused(cx)
            .unwrap_or_else(|| workspace.focus_handle(cx));
        let workspace_handle = cx.entity().downgrade();
        let project = workspace.project().clone();
        // Read now: the delegate first matches while this workspace is mid-update.
        let recent_locations = recent_locations(workspace, cx);
        let cursor_rows = open_cursor_rows(workspace, cx);
        // A file removed from the list stays out until it is used again.
        let live = live_paths(workspace, cx);
        cx.default_global::<HiddenRecent>()
            .0
            .retain(|project_path| !live.contains(project_path));
        let recent_files = workspace
            .recent_navigation_history(None, cx)
            .into_iter()
            .map(|(project_path, _)| project_path)
            .filter(|project_path| !cx.global::<HiddenRecent>().0.contains(project_path))
            .take(RECENT_FILES_LIMIT)
            .collect();
        // Worktrees still on their first scan: the popup warns that results may be incomplete.
        // Later rescans do not count. Not `scan_complete`: it waits for a moment with no scan
        // at all, and can miss every such moment while files keep changing.
        let scans = project
            .read(cx)
            .visible_worktrees(cx)
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|worktree| {
                worktree.update(cx, |worktree, _| {
                    let first_scan = worktree.is_local() && worktree.completed_scan_id() == 0;
                    first_scan.then(|| worktree.wait_for_snapshot(1))
                })
            })
            // An error means the worktree is gone: nothing left to wait for.
            .map(|scan| async move {
                scan.await.log_err();
            })
            .collect::<Vec<_>>();
        // Deferred: some panels' `icon` (e.g. the terminal's) read the workspace,
        // which is mid-update here and would panic.
        let workspace_for_tools = workspace_handle.clone();
        window.defer(cx, move |window, cx| {
            let Some(workspace) = workspace_for_tools.upgrade() else {
                return;
            };
            let tool_windows = tool_windows(workspace.read(cx), window, cx);
            if let Some(modal) = workspace.read(cx).active_modal::<Self>(cx) {
                modal.update(cx, |modal, cx| {
                    modal.picker.update(cx, |picker, cx| {
                        picker.delegate.tool_windows = tool_windows;
                        // The tool-window rows join the list.
                        picker.refresh(window, cx);
                    });
                    cx.notify();
                });
            }
        });
        workspace.toggle_modal(window, cx, move |window, cx| {
            let mut this = Self::new(
                tab,
                workspace_handle,
                project,
                recent_files,
                recent_locations,
                cursor_rows,
                previous_focus_handle,
                window,
                cx,
            );
            if tab == Tab::Locations {
                this.load_closed_file_snippets(cx);
            }
            this.watch_scans(scans, window, cx);
            this
        });
    }

    fn new(
        tab: Tab,
        workspace: WeakEntity<Workspace>,
        project: Entity<Project>,
        recent_files: Vec<ProjectPath>,
        recent_locations: Vec<Location>,
        cursor_rows: Vec<(ProjectPath, u32)>,
        previous_focus_handle: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = CommandPaletteFilter::try_global(cx);
        let commands = window
            .available_actions(cx)
            .into_iter()
            .filter(|action| !filter.is_some_and(|filter| filter.is_hidden(&**action)))
            .map(|action| Command {
                name: humanize_action_name(action.name()).into(),
                action,
            })
            .collect();
        let delegate = SearchDelegate {
            modal: cx.entity().downgrade(),
            workspace,
            project: project.clone(),
            recent_files,
            recent_locations,
            cursor_rows,
            previous_focus_handle,
            tab,
            commands,
            symbols: Vec::new(),
            tool_windows: Vec::new(),
            agent_buffers: agent_files::agent_buffers(project.entity_id(), cx),
            matches: Vec::new(),
            selected_ix: 0,
            latest_query: String::new(),
            file_target: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            edited_only: false,
            keep_selection_once: false,
            header_width: None,
            select_previous_file: false,
            all_filter: AllFilter::default(),
            focus: None,
            include_non_project: false,
            indexing: false,
            searching: false,
            symbol_cache: None,
            symbol_task: Task::ready(()),
            symbol_cap: Task::ready(()),
        };
        // A list, not a uniform list: the group headers are shorter than the rows.
        let picker = cx.new(|cx| Picker::list(delegate, window, cx).embedded());
        Self {
            picker,
            scope: cx.focus_handle(),
            init_modifiers: None,
            frame: Frame::default(),
            _scan: Task::ready(()),
            project,
            wanted: None,
            preview: None,
            _preview_load: Task::ready(()),
            #[cfg(test)]
            preview_loads: Vec::new(),
        }
    }

    /// Shows the indexing warning until every scan in `scans` is done, then searches again
    /// so the files read meanwhile count.
    fn watch_scans(
        &mut self,
        scans: Vec<impl Future<Output = ()> + 'static>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if scans.is_empty() {
            return;
        }
        self.picker
            .update(cx, |picker, _| picker.delegate.indexing = true);
        self._scan = cx.spawn_in(window, async move |this, cx| {
            for scan in scans {
                scan.await;
            }
            this.update_in(cx, |this, window, cx| {
                this.picker.update(cx, |picker, cx| {
                    picker.delegate.indexing = false;
                    // Symbols asked for while the files were read may have been left out.
                    picker.delegate.symbol_cache = None;
                    // The Recent popups list history: a new search would only reset the pick.
                    if picker.delegate.on_strip_tab() {
                        picker.refresh(window, cx);
                    }
                    cx.notify();
                });
                cx.notify();
            })
            .log_err();
        });
    }

    /// The popup's "Include non-project items": ignored files and symbols outside the project.
    fn toggle_non_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picker.update(cx, |picker, cx| {
            picker.delegate.include_non_project = !picker.delegate.include_non_project;
            picker.delegate.symbol_cache = None;
            picker.refresh(window, cx);
        });
        cx.notify();
    }

    /// Recent Files' Opened | Edited switch; `None` flips it.
    fn set_edited_only(
        &mut self,
        edited_only: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker.update(cx, |picker, cx| {
            let delegate = &mut picker.delegate;
            delegate.edited_only = edited_only.unwrap_or(!delegate.edited_only);
            picker.refresh(window, cx);
        });
        cx.notify();
    }

    /// Points the Recent Files preview at `target` (`None`: nothing to show, so no buffer is
    /// opened). The buffer opens after `PREVIEW_DEBOUNCE` of rest, and a newer target cancels
    /// the load still waiting.
    fn show_preview(
        &mut self,
        target: Option<PreviewTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.wanted == target {
            return;
        }
        self.wanted = target.clone();
        // At once: the header names `wanted`, so an old file's text must not sit under it.
        self.preview = None;
        cx.notify();
        let Some(target) = target else {
            self._preview_load = Task::ready(());
            return;
        };
        let project = self.project.clone();
        self._preview_load = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DEBOUNCE).await;
            #[cfg(test)]
            this.update(cx, |this, _| {
                this.preview_loads.push(target.project_path.clone())
            })
            .log_err();
            let open = project.update(cx, |project, cx| {
                project.open_buffer(target.project_path.clone(), cx)
            });
            let Some(buffer) = open.await.log_err() else {
                // The old editor is another file's: better none than a wrong one.
                this.update(cx, |this, cx| {
                    if this.wanted.as_ref() == Some(&target) {
                        this.preview = None;
                        cx.notify();
                    }
                })
                .log_err();
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.set_preview_editor(target, buffer, window, cx)
            })
            .log_err();
        });
    }

    /// Shows `buffer` read-only, scrolled to the target's row and the row tinted. Dropped when
    /// the selection moved on while the buffer was opening.
    fn set_preview_editor(
        &mut self,
        target: PreviewTarget,
        buffer: Entity<language::Buffer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.wanted.as_ref() != Some(&target) {
            return;
        }
        // No project: the preview is for looking, so no language server is told about the file
        // and a right-click has no menu to take the keyboard.
        let editor = cx.new(|cx| {
            let mut editor = Editor::for_buffer(buffer, None, window, cx);
            editor.set_read_only(true);
            editor
        });
        let row = target.row.unwrap_or(0);
        editor.update(cx, |editor, cx| {
            let snapshot = editor.buffer().read(cx).snapshot(cx);
            let start = snapshot.clip_point(Point::new(row, 0), Bias::Left);
            let end = snapshot.clip_point(Point::new(start.row, u32::MAX), Bias::Left);
            if target.row.is_some() {
                editor.highlight_background(
                    HighlightKey::PickerPreview,
                    &[snapshot.anchor_before(start)..snapshot.anchor_after(end)],
                    |_, theme| theme.colors().editor_active_line_background,
                    cx,
                );
            }
            editor.change_selections(
                SelectionEffects::scroll(Autoscroll::center()),
                window,
                cx,
                |selections| selections.select_ranges([start..start]),
            );
        });
        // The keyboard stays in the filter: a click on the preview must not strand it there.
        let focus = cx.on_focus(&editor.focus_handle(cx), window, |this, window, cx| {
            this.picker.focus_handle(cx).focus(window, cx)
        });
        self.preview = Some(RecentPreview {
            editor,
            _focus: focus,
        });
        cx.notify();
    }

    /// ⌘⌫ on Recent Files: the picked file leaves the list now, and stays out (and out of the
    /// panes' history) until it is opened again; a file still open in a tab is open, so it
    /// comes back.
    fn remove_from_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // With text in the filter ⌘⌫ keeps its macOS meaning: it clears the filter.
        if !self.picker.read(cx).query(cx).is_empty() {
            cx.propagate();
            return;
        }
        let removed = self.picker.update(cx, |picker, _| {
            let delegate = &mut picker.delegate;
            if delegate.tab != Tab::Recent {
                return None;
            }
            let Some(SearchMatch::File { project_path, .. }) =
                delegate.matches.get(delegate.selected_ix)
            else {
                return None;
            };
            let project_path = project_path.clone();
            delegate.recent_files.retain(|path| *path != project_path);
            delegate.keep_selection_once = true;
            // The row below slides up into this one; with no file below, the pick goes up.
            if !matches!(
                delegate.matches.get(delegate.selected_ix + 1),
                Some(SearchMatch::File { .. })
            ) {
                delegate.selected_ix = delegate.selected_ix.saturating_sub(1);
            }
            Some(project_path)
        });
        let Some(project_path) = removed else {
            // Not a file: ⌘⌫ keeps its meaning in the filter.
            cx.propagate();
            return;
        };
        cx.default_global::<HiddenRecent>()
            .0
            .insert(project_path.clone());
        if let Some(workspace) = self.picker.read(cx).delegate.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| {
                for pane in workspace.panes().to_vec() {
                    pane.update(cx, |pane, cx| {
                        pane.remove_navigation_history_paths(
                            &std::iter::once(project_path.clone()).collect(),
                            cx,
                        )
                    });
                }
            });
        }
        self.picker
            .update(cx, |picker, cx| picker.refresh(window, cx));
        cx.notify();
    }

    fn switch_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.picker.update(cx, |picker, cx| {
            picker.delegate.tab = tab;
            picker.delegate.symbol_cache = None;
            picker.refresh_placeholder(window, cx);
            picker.refresh(window, cx);
        });
        cx.notify();
    }

    fn cycle_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        // The Recent popups have no tab strip: Tab walks their controls (the filter, the
        // Opened | Edited switch) and must not leave them.
        match self.picker.read(cx).delegate.tab {
            Tab::Recent => {
                // Two stops, the filter and the switch: each step goes to the other.
                let filter = self.picker.focus_handle(cx);
                if filter.is_focused(window) {
                    zenith_ui::move_focus(&self.scope, true, window, cx);
                } else {
                    filter.focus(window, cx);
                }
                return;
            }
            Tab::Locations => return,
            _ => {}
        }
        let tab = self.picker.read(cx).delegate.tab.cycle(step);
        self.switch_tab(tab, window, cx);
    }
}

impl Render for SearchEverywhere {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current_tab = self.picker.read(cx).delegate.tab;
        let header = match current_tab {
            // Their whole header is the picker's editor row (`render_editor`).
            Tab::Recent | Tab::Locations => div().into_any_element(),
            _ => h_flex()
                .pt(px(10.))
                .px(px(12.))
                .pb(px(6.))
                .gap(px(2.))
                .child(
                    h_flex()
                        .id("zenith-se-tabs")
                        .role(Role::TabList)
                        .aria_label("Search categories")
                        .gap(px(2.))
                        .children(Tab::ORDER.into_iter().map(|tab| {
                            let enabled = tab.is_ready();
                            se_view::tab(tab.label(), tab == current_tab, enabled, cx).when(
                                enabled,
                                |this| {
                                    this.on_click(cx.listener(move |this, _, window, cx| {
                                        this.switch_tab(tab, window, cx)
                                    }))
                                },
                            )
                        })),
                )
                .child(div().flex_1())
                .when(
                    matches!(
                        current_tab,
                        Tab::All | Tab::Classes | Tab::Files | Tab::Symbols
                    ),
                    |this| {
                        let include = self.picker.read(cx).delegate.include_non_project;
                        this.child(
                            div()
                                .debug_selector(|| "zenith-se-non-project".into())
                                .mr(px(8.))
                                .child(
                                    ZCheckbox::new("zenith-se-non-project-box", include.into())
                                        .label("Include non-project items")
                                        .on_click(cx.listener(
                                            |this, _: &ui::ToggleState, window, cx| {
                                                this.toggle_non_project(window, cx)
                                            },
                                        )),
                                ),
                        )
                    },
                )
                .when(current_tab == Tab::All, |this| {
                    this.child(
                        div()
                            .debug_selector(|| "zenith-search-filter".into())
                            .child(self.render_filter_menu(cx)),
                    )
                })
                .into_any_element(),
        };
        let kind = if current_tab == Tab::Recent {
            PopupKind::Recent
        } else {
            PopupKind::Search
        };
        // The list and its footer fill the card.
        let (width, height) = self.frame.size(kind, window, cx);
        let inner = width - popup::BORDER;
        let body = if current_tab == Tab::Recent {
            self.render_recent_body(inner, height, window, cx)
        } else {
            self.picker.update(cx, |picker, cx| {
                picker.delegate.focus = Some(picker.focus_handle(cx));
                picker.set_embedded_size((inner, height), cx)
            });
            self.picker.clone().into_any_element()
        };
        let root = v_flex()
            .track_focus(&self.scope)
            // `scope` is only a container for `move_focus`: a click on the popup's own chrome
            // (header, title, footer, grip) must not move the keyboard to it. Runs before the
            // tracked element's own focus-on-click, which honours this.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .key_context("SearchEverywhere")
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousTab, window, cx| this.cycle_tab(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleNonProjectItems, window, cx| {
                this.toggle_non_project(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleEditedOnly, window, cx| {
                if this.picker.read(cx).delegate.tab == Tab::Recent {
                    this.set_edited_only(None, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RemoveFromRecent, window, cx| {
                this.remove_from_recent(window, cx)
            }));
        self.frame
            .render(
                kind,
                root,
                header,
                body,
                |this: &mut Self| &mut this.frame,
                window,
                cx,
            )
            .id("zenith-search-popup")
            .role(Role::Dialog)
            .aria_label(current_tab.label())
    }
}

impl SearchEverywhere {
    /// Recent Files' body: the list column (the header row overflows it to span the popup),
    /// the preview beside it below the header, and the footer under both.
    fn render_recent_body(
        &mut self,
        inner: Pixels,
        height: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list_width = RECENT_LIST_WIDTH.min(inner);
        let row_height = height.unwrap_or(px(600.)) - se_view::RECENT_FOOTER_HEIGHT;
        let hints = self.picker.update(cx, |picker, cx| {
            picker.delegate.focus = Some(picker.focus_handle(cx));
            picker.delegate.header_width = Some(inner);
            picker.set_embedded_size((list_width, Some(row_height)), cx);
            picker.delegate.recent_hints(window)
        });
        let preview = self.render_preview(cx);
        v_flex()
            .child(
                h_flex()
                    .flex_none()
                    .h(row_height)
                    .items_start()
                    .child(div().flex_none().w(list_width).child(self.picker.clone()))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(div().flex_none().h(RECENT_HEADER_HEIGHT))
                            .child(preview),
                    ),
            )
            .child(se_view::recent_footer(hints, cx))
            .into_any_element()
    }

    /// The preview beside the list: the picked file's header, then its text, read-only, at the
    /// place it was last left.
    fn render_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors();
        let delegate = &self.picker.read(cx).delegate;
        let muted = Color::Custom(row_text_color(cx));
        let picked_file = matches!(
            delegate.matches.get(delegate.selected_ix),
            Some(SearchMatch::File { .. })
        );
        let content = match (&self.wanted, &self.preview) {
            (Some(target), preview) => {
                let (name, folder, _) = split_path_label(&target.label, &[]);
                let pill = match target.row {
                    Some(row) => format!("line {} \u{b7} last position", row + 1),
                    None => "start of file".to_string(),
                };
                let icon = FileFinderSettings::get_global(cx)
                    .file_icons
                    .then(|| FileIcons::get_icon(Path::new(&name), cx))
                    .flatten()
                    .map(|icon| {
                        Icon::from_path(icon)
                            .color(Color::Custom(row_icon_color(cx)))
                            .into_any_element()
                    });
                v_flex()
                    .size_full()
                    .child(se_view::preview_header(
                        icon,
                        name.into(),
                        folder,
                        pill,
                        muted,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .children(preview.as_ref().map(|preview| preview.editor.clone())),
                    )
                    .into_any_element()
            }
            (None, _) if picked_file => div().into_any_element(),
            // A tool window is picked, or nothing is listed.
            (None, _) if delegate.matches.is_empty() => div().into_any_element(),
            (None, _) => se_view::no_preview(),
        };
        div()
            .id("zenith-recent-preview")
            .debug_selector(|| "zenith-recent-preview".into())
            .role(Role::Group)
            .aria_label("Preview")
            .flex_1()
            .min_h_0()
            .border_l_1()
            .border_color(c.border_variant)
            .bg(c.editor_background)
            .child(content)
            .into_any_element()
    }
}

/// Line `row` of a closed file, trimmed; `None` when it is empty or the file is
/// not a regular file (a project can plant a symlink to `/dev/zero`, whose length
/// reads as 0, or a pipe, which blocks the open) or is over `max_len`. The read
/// stops at `max_len` even if the file grows after the check.
async fn snippet_line(fs: &dyn Fs, path: &Path, row: u32, max_len: u64) -> Option<String> {
    use std::io::Read as _;
    let metadata = fs.metadata(path).await.ok().flatten()?;
    if metadata.is_dir || metadata.len > max_len || !fs.is_file(path).await {
        return None;
    }
    let mut reader = fs.open_sync(path).await.ok()?;
    let mut bytes = Vec::new();
    reader.by_ref().take(max_len).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let line = text.lines().nth(row as usize)?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

impl SearchEverywhere {
    /// Recent Locations in files no longer open: read their lines from disk in
    /// the background, then show them.
    fn load_closed_file_snippets(&self, cx: &mut Context<Self>) {
        const MAX_FILE_LEN: u64 = 1024 * 1024;
        let delegate = &self.picker.read(cx).delegate;
        let project = delegate.project.read(cx);
        let fs = project.fs().clone();
        let jobs = delegate
            .recent_locations
            .iter()
            .enumerate()
            .filter(|(_, location)| location.snippet.is_none())
            .filter_map(|(ix, location)| {
                Some((
                    ix,
                    project.absolute_path(&location.project_path, cx)?,
                    location.row,
                ))
            })
            .collect::<Vec<_>>();
        if jobs.is_empty() {
            return;
        }
        let picker = self.picker.downgrade();
        cx.spawn(async move |_, cx| {
            let mut found = Vec::new();
            for (ix, path, row) in jobs {
                if let Some(line) = snippet_line(fs.as_ref(), &path, row, MAX_FILE_LEN).await {
                    found.push((ix, SharedString::from(line)));
                }
            }
            picker
                .update(cx, |picker, cx| {
                    for (ix, snippet) in found {
                        if let Some(location) = picker.delegate.recent_locations.get_mut(ix) {
                            location.snippet = Some(snippet);
                        }
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    /// The All tab's filter: which groups to show, as PhpStorm's funnel menu.
    fn render_filter_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modal = cx.entity().downgrade();
        let filter = self.picker.read(cx).delegate.all_filter;
        ui::PopoverMenu::new("zenith-search-filter")
            .trigger(
                IconButton::new("zenith-search-filter-button", IconName::Filter)
                    .icon_size(IconSize::Small)
                    .toggle_state(filter != AllFilter::default())
                    .tooltip(ui::Tooltip::text("Filter")),
            )
            .menu(move |window, cx| {
                let modal = modal.clone();
                Some(ui::ContextMenu::build(window, cx, move |mut menu, _, _| {
                    let groups: [(&str, fn(&mut AllFilter) -> &mut bool); 4] = [
                        ("Classes", |filter| &mut filter.classes),
                        ("Files", |filter| &mut filter.files),
                        ("Symbols", |filter| &mut filter.symbols),
                        ("Actions", |filter| &mut filter.actions),
                    ];
                    for (label, field) in groups {
                        let mut current = filter;
                        let on = *field(&mut current);
                        let modal = modal.clone();
                        menu = menu.toggleable_entry(
                            label,
                            on,
                            ui::IconPosition::Start,
                            None,
                            move |window, cx| {
                                modal
                                    .update(cx, |modal, cx| {
                                        modal.picker.update(cx, |picker, cx| {
                                            let flag = field(&mut picker.delegate.all_filter);
                                            *flag = !*flag;
                                            picker.refresh(window, cx);
                                        });
                                        cx.notify();
                                    })
                                    .ok();
                            },
                        );
                    }
                    menu
                }))
            })
    }

    /// Switcher: letting go of ⌃ opens the picked file, as in PhpStorm.
    fn modifiers_changed(
        &mut self,
        event: &gpui::ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(init_modifiers) = self.init_modifiers else {
            return;
        };
        if !event.modified() || !init_modifiers.is_subset_of(event) {
            self.init_modifiers = None;
            // The Switcher opens a file: with none listed (tool windows only) letting go of
            // ⌃ just closes, and never toggles a panel.
            let has_file = self
                .picker
                .read(cx)
                .delegate
                .matches
                .iter()
                .any(|row| matches!(row, SearchMatch::File { .. }));
            if !has_file {
                cx.emit(DismissEvent);
            } else {
                // Enter goes to the query, not to a control the pointer focused meanwhile.
                self.picker.focus_handle(cx).focus(window, cx);
                window.dispatch_action(menu::Confirm.boxed_clone(), cx);
            }
        }
    }
}

struct Command {
    name: SharedString,
    action: Box<dyn Action>,
}

#[derive(Clone)]
enum SearchMatch {
    Action(StringMatch),
    /// Index into `SearchDelegate::symbols`; positions are in the label text.
    Symbol(StringMatch),
    File {
        project_path: ProjectPath,
        label: SharedString,
        positions: Vec<usize>,
    },
    /// Index into `SearchDelegate::recent_locations`.
    Location {
        ix: usize,
        label: SharedString,
        positions: Vec<usize>,
    },
    /// Index into `SearchDelegate::tool_windows` (Recent Files).
    ToolWindow(usize),
    /// A group's caps heading on the All tab ("3 of 8"). Not a result: it cannot be picked
    /// or opened.
    Header {
        kind: &'static str,
        shown: usize,
        total: usize,
    },
}

/// The tag at the right end of a Recent Files row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RecentTag {
    Edited,
    Agent,
}

impl RecentTag {
    /// What assistive technology announces after the file's name: the tag's meaning.
    fn description(self) -> &'static str {
        match self {
            RecentTag::Edited => "Edited",
            RecentTag::Agent => "Agent changed",
        }
    }
}

/// Whether the file has unsaved or undoable changes in this session (the "edited" tag).
fn is_edited(project: &Project, project_path: &ProjectPath, cx: &App) -> bool {
    project
        .get_open_buffer(project_path, cx)
        .is_some_and(|buffer| {
            let buffer = buffer.read(cx);
            buffer.is_dirty() || buffer.peek_undo_stack().is_some()
        })
}

/// Recent Files' list: the files, then the tool windows, each group under a heading (which
/// carries no count) and skipped when empty.
fn recent_sections(
    files_kind: &'static str,
    files: Vec<SearchMatch>,
    tools: Vec<SearchMatch>,
) -> Vec<SearchMatch> {
    let mut rows = Vec::with_capacity(files.len() + tools.len() + 2);
    for (kind, group) in [(files_kind, files), ("Tool windows", tools)] {
        if !group.is_empty() {
            rows.push(SearchMatch::Header {
                kind,
                shown: 0,
                total: 0,
            });
            rows.extend(group);
        }
    }
    rows
}

/// What the language server answered for `query` on the All tab, kept so the search that
/// follows its arrival (a `Picker::list` only recounts its rows on a new search) needs no
/// second request.
struct SymbolCache {
    query: String,
    symbols: Vec<Symbol>,
    matches: Vec<StringMatch>,
}

/// A place visited: file and 0-based row, newest first in `recent_locations`.
#[derive(Clone)]
struct Location {
    project_path: ProjectPath,
    row: u32,
    label: SharedString,
    /// The code on that line, shown under it as PhpStorm does (open files only).
    snippet: Option<SharedString>,
}

/// Every place the panes' navigation histories recorded, newest first, one per
/// file and row.
fn recent_locations(workspace: &Workspace, cx: &App) -> Vec<Location> {
    let path_style = workspace.project().read(cx).path_style(cx);
    let mut visited = Vec::new();
    for pane in workspace.panes() {
        pane.read(cx)
            .nav_history()
            .for_each_entry(cx, &mut |entry, (project_path, _)| {
                if let Some(row) = entry.row {
                    visited.push((entry.timestamp, project_path, row));
                }
            });
    }
    visited.sort_by_key(|(timestamp, ..)| Reverse(*timestamp));
    // Where you are now is the newest place; the history only holds places left.
    if let Some(editor) = workspace.active_item_as::<Editor>(cx)
        && let Some(project_path) = workspace::item::ItemHandle::project_path(&editor, cx)
    {
        let editor = editor.read(cx);
        let snapshot = editor.buffer().read(cx).snapshot(cx);
        let row = snapshot
            .summary_for_anchor::<Point>(&editor.selections.newest_anchor().head())
            .row;
        visited.insert(0, (usize::MAX, project_path, row));
    }
    let mut seen = HashSet::<(ProjectPath, u32)>::default();
    visited
        .into_iter()
        .filter(|(_, project_path, row)| seen.insert((project_path.clone(), *row)))
        .take(RECENT_LOCATIONS_LIMIT)
        .map(|(_, project_path, row)| Location {
            label: format!(
                "{}:{}",
                file_label(RelPath::empty(), &project_path.path, path_style),
                row + 1
            )
            .into(),
            snippet: workspace
                .project()
                .read(cx)
                .get_open_buffer(&project_path, cx)
                .and_then(|buffer| line_snippet(&buffer.read(cx).snapshot(), row)),
            project_path,
            row,
        })
        .collect()
}

/// The files the panes use now: open in a tab, or with an entry in a navigation history. The
/// workspace's persisted history (private) is not counted: it is what "remove from list" hides.
fn live_paths(workspace: &Workspace, cx: &App) -> HashSet<ProjectPath> {
    let mut live = HashSet::default();
    for pane in workspace.panes() {
        let pane = pane.read(cx);
        live.extend(pane.items().filter_map(|item| item.project_path(cx)));
        pane.nav_history()
            .for_each_entry(cx, &mut |_, (project_path, _)| {
                live.insert(project_path);
            });
    }
    live
}

/// The cursor's row in every file open in an editor of any pane (the active pane's first).
fn open_cursor_rows(workspace: &Workspace, cx: &App) -> Vec<(ProjectPath, u32)> {
    let mut rows = Vec::new();
    let active = workspace.active_pane();
    let panes =
        std::iter::once(active).chain(workspace.panes().iter().filter(|pane| *pane != active));
    for pane in panes {
        for item in pane.read(cx).items() {
            let (Some(editor), Some(project_path)) =
                (item.act_as::<Editor>(cx), item.project_path(cx))
            else {
                continue;
            };
            let editor = editor.read(cx);
            let snapshot = editor.buffer().read(cx).snapshot(cx);
            let row = snapshot
                .summary_for_anchor::<Point>(&editor.selections.newest_anchor().head())
                .row;
            rows.push((project_path, row));
        }
    }
    rows
}

/// Line `row` without its indent, or `None` when it is blank or past the end.
fn line_snippet(snapshot: &text::BufferSnapshot, row: u32) -> Option<SharedString> {
    if row > snapshot.max_point().row {
        return None;
    }
    let line = snapshot
        .text_for_range(Point::new(row, 0)..Point::new(row, snapshot.line_len(row)))
        .collect::<String>();
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_string().into())
}

pub struct SearchDelegate {
    modal: WeakEntity<SearchEverywhere>,
    workspace: WeakEntity<Workspace>,
    project: Entity<Project>,
    recent_files: Vec<ProjectPath>,
    recent_locations: Vec<Location>,
    /// Where the cursor of each file open in an editor is (0-based row): the preview's place
    /// for it, which the navigation history only knows after a jump.
    cursor_rows: Vec<(ProjectPath, u32)>,
    previous_focus_handle: FocusHandle,
    tab: Tab,
    commands: Vec<Command>,
    symbols: Vec<Symbol>,
    matches: Vec<SearchMatch>,
    selected_ix: usize,
    latest_query: String,
    /// Where to land from a `file:row:column` or `file:start-end` query.
    file_target: Option<FileTarget>,
    cancel_flag: Arc<AtomicBool>,
    /// Recent Files' Opened | Edited switch: on = the files changed this session.
    edited_only: bool,
    /// The next search keeps the pick where it is (a file was removed from the list).
    keep_selection_once: bool,
    /// Recent Files: the popup's whole inner width, which the header row spans although the
    /// picker holding it is only the list column wide.
    header_width: Option<Pixels>,
    /// Recent Files' tool-window rows (the panels; set once the workspace can be read).
    tool_windows: Vec<ToolWindow>,
    /// Buffers an agent changed and nobody reviewed yet; the "agent" tag. Read once when the
    /// popup opens, from the source the umbrella installs (`agent_files`).
    agent_buffers: HashSet<text::BufferId>,

    /// Switcher: start on the second recent file (the one before the current).
    select_previous_file: bool,
    /// Groups the All tab shows.
    all_filter: AllFilter,
    /// The query field's focus handle (set while the modal renders; the footer reads the
    /// keys bound in its context from it).
    focus: Option<FocusHandle>,
    /// "Include non-project items": ignored files, and symbols outside the project.
    include_non_project: bool,
    /// A worktree was still scanning when the popup opened: results may be incomplete.
    indexing: bool,
    /// The latest query has not been answered yet, so an empty list is not "nothing found".
    searching: bool,
    symbol_cache: Option<SymbolCache>,
    /// The All tab's language-server request; replacing it cancels the one before.
    symbol_task: Task<()>,
    /// Ends the wait on `symbol_task` after `SYMBOL_WAIT_CAP`; replacing it cancels the
    /// timer of an older search.
    symbol_cap: Task<()>,
}

/// The text of the key binding that runs `action` in `window`, if there is one.
fn text_for_action(action: &dyn Action, window: &Window, cx: &App) -> Option<String> {
    let key_binding = window.highest_precedence_binding_for_action(action)?;
    Some(ui::text_for_keybinding_keystrokes(
        key_binding.keystrokes(),
        cx,
    ))
}

impl SearchDelegate {
    fn search_actions(
        &self,
        query: &str,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<Vec<SearchMatch>> {
        let last_invoked = action_last_invoked(cx);
        let candidates = self
            .commands
            .iter()
            .enumerate()
            .map(|(ix, command)| StringMatchCandidate::from_shared(ix, command.name.clone()))
            .collect::<Vec<_>>();
        let candidates = Arc::new(candidates);
        let last_invoked = self
            .commands
            .iter()
            .map(|command| last_invoked.get(&command.name).copied())
            .collect::<Vec<_>>();
        let normalized_query = normalize_action_query(query);
        let is_empty_query = query.is_empty();
        let executor = cx.background_executor().clone();
        cx.background_spawn(async move {
            let mut matches = fuzzy_nucleo::match_strings_async(
                candidates,
                &normalized_query,
                StringMatchOptions::default(),
                executor,
            )
            .await;
            // Recently used first, as in the command palette; the rest keep fuzzy
            // order, or name order when nothing is typed.
            matches.sort_by_cached_key(|string_match| {
                (
                    Reverse(
                        last_invoked
                            .get(string_match.candidate_id)
                            .copied()
                            .flatten(),
                    ),
                    is_empty_query.then(|| string_match.string.clone()),
                )
            });
            matches.into_iter().map(SearchMatch::Action).collect()
        })
    }

    /// Language-server workspace symbols, as project symbols: the server filters
    /// by `query`, then a fuzzy pass ranks; symbols in the project lead.
    fn search_symbols(
        &self,
        query: String,
        classes_only: bool,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<(Vec<Symbol>, Vec<StringMatch>)> {
        if query.is_empty() {
            return Task::ready(Default::default());
        }
        let include_non_project = self.include_non_project;
        // rust-analyzer takes `path::Name` queries; rank on the last segment only.
        let filter_query = query
            .rsplit_once("::")
            .map_or(&*query, |(_, suffix)| suffix)
            .to_owned();
        cx.spawn_in(window, async move |picker, cx| {
            // Each keystroke replaces this task, so the server only sees the query
            // once typing pauses.
            cx.background_executor().timer(SYMBOL_QUERY_DEBOUNCE).await;
            let Ok(symbols) = picker.update(cx, |picker, cx| {
                picker
                    .delegate
                    .project
                    .update(cx, |project, cx| project.symbols(&query, cx))
            }) else {
                return Default::default();
            };
            let Some(symbols) = symbols.await.log_err() else {
                return Default::default();
            };
            let symbols = symbols
                .into_iter()
                .filter(|symbol| !classes_only || is_class_like(symbol))
                .collect::<Vec<_>>();
            let Ok(in_project) = picker.update(cx, |picker, cx| {
                let project = picker.delegate.project.read(cx);
                symbols
                    .iter()
                    .map(|symbol| match &symbol.path {
                        SymbolLocation::InProject(path) => {
                            // A project inside a folder a parent repository ignores is still
                            // the project (as `search_files` takes it).
                            let ignored_root = project
                                .worktree_for_id(path.worktree_id, cx)
                                .and_then(|worktree| {
                                    worktree.read(cx).root_entry().map(|e| e.is_ignored)
                                })
                                .unwrap_or(false);
                            project
                                .entry_for_path(path, cx)
                                .is_some_and(|entry| ignored_root || !entry.is_ignored)
                        }
                        SymbolLocation::OutsideProject { .. } => false,
                    })
                    .collect::<Vec<_>>()
            }) else {
                return Default::default();
            };
            let candidates = symbols
                .iter()
                .enumerate()
                .map(|(ix, symbol)| StringMatchCandidate::new(ix, symbol.label.filter_text()))
                .collect::<Vec<_>>();
            let mut matches = fuzzy_nucleo::match_strings_async(
                Arc::new(candidates),
                &filter_query,
                StringMatchOptions {
                    max_results: MaxResults::limit::<100>(),
                    ..Default::default()
                },
                cx.background_executor().clone(),
            )
            .await;
            // Out-of-project symbols only when asked for; they come last either way.
            if !include_non_project {
                matches.retain(|string_match| in_project[string_match.candidate_id]);
            }
            // Stable: keeps fuzzy order within each group.
            matches.sort_by_key(|string_match| !in_project[string_match.candidate_id]);
            for string_match in &mut matches {
                let filter_start = symbols[string_match.candidate_id].label.filter_range.start;
                for position in &mut string_match.positions {
                    *position += filter_start;
                }
            }
            (symbols, matches)
        })
    }

    /// Recent locations by fuzzy label; all of them, newest first, when nothing is typed.
    fn search_locations(
        &self,
        query: String,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<Vec<SearchMatch>> {
        let locations = self
            .recent_locations
            .iter()
            .enumerate()
            .map(|(ix, location)| (ix, location.label.clone()))
            .collect::<Vec<_>>();
        if query.is_empty() {
            return Task::ready(
                locations
                    .into_iter()
                    .map(|(ix, label)| SearchMatch::Location {
                        ix,
                        label,
                        positions: Vec::new(),
                    })
                    .collect(),
            );
        }
        let candidates = locations
            .iter()
            .map(|(ix, label)| StringMatchCandidate::new(*ix, label))
            .collect::<Vec<_>>();
        let executor = cx.background_executor().clone();
        cx.background_spawn(async move {
            fuzzy_nucleo::match_strings_async(
                Arc::new(candidates),
                &query,
                StringMatchOptions::default(),
                executor,
            )
            .await
            .into_iter()
            .map(|string_match| SearchMatch::Location {
                ix: string_match.candidate_id,
                label: string_match.string,
                positions: string_match.positions,
            })
            .collect()
        })
    }

    /// Recent Files: the recently opened files, then the tool windows, both fuzzy-filtered by
    /// the query, each group under its heading; the Edited list has just the files changed
    /// this session.
    fn search_recent(
        &self,
        query: String,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<Vec<SearchMatch>> {
        let project = self.project.read(cx);
        let path_style = project.path_style(cx);
        let include_root_name = project.visible_worktrees(cx).count() > 1;
        let recent = self
            .recent_files
            .iter()
            .filter(|project_path| !self.edited_only || is_edited(project, project_path, cx))
            .filter_map(|project_path| {
                let worktree = project.worktree_for_id(project_path.worktree_id, cx)?;
                let worktree = worktree.read(cx);
                let prefix: &RelPath = if include_root_name || worktree.is_single_file() {
                    worktree.root_name()
                } else {
                    RelPath::empty()
                };
                Some((
                    project_path.clone(),
                    SharedString::from(file_label(prefix, &project_path.path, path_style)),
                ))
            })
            .collect::<Vec<_>>();
        let files_kind = if self.edited_only {
            "Recently edited files"
        } else {
            "Recent files"
        };
        let tool_names = self
            .tool_windows
            .iter()
            .map(|tool_window| tool_window.name.clone())
            .collect::<Vec<_>>();
        if query.is_empty() {
            let files = recent
                .into_iter()
                .map(|(project_path, label)| SearchMatch::File {
                    project_path,
                    label,
                    positions: Vec::new(),
                })
                .collect();
            let tools = (0..tool_names.len()).map(SearchMatch::ToolWindow).collect();
            return Task::ready(recent_sections(files_kind, files, tools));
        }
        let candidates = recent
            .iter()
            .enumerate()
            .map(|(ix, (_, label))| StringMatchCandidate::new(ix, label))
            .collect::<Vec<_>>();
        let tool_candidates = tool_names
            .iter()
            .enumerate()
            .map(|(ix, name)| StringMatchCandidate::new(ix, name))
            .collect::<Vec<_>>();
        let executor = cx.background_executor().clone();
        cx.background_spawn(async move {
            let files = fuzzy_nucleo::match_strings_async(
                Arc::new(candidates),
                &query,
                StringMatchOptions::default(),
                executor.clone(),
            )
            .await
            .into_iter()
            .map(|string_match| SearchMatch::File {
                project_path: recent[string_match.candidate_id].0.clone(),
                label: string_match.string,
                positions: string_match.positions,
            })
            .collect();
            let tools = fuzzy_nucleo::match_strings_async(
                Arc::new(tool_candidates),
                &query,
                StringMatchOptions::default(),
                executor,
            )
            .await
            .into_iter()
            .map(|string_match| SearchMatch::ToolWindow(string_match.candidate_id))
            .collect();
            recent_sections(files_kind, files, tools)
        })
    }

    /// Project files by fuzzy path, as the file finder; recently opened files
    /// when nothing is typed.
    fn search_files(
        &mut self,
        query: String,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<Vec<SearchMatch>> {
        let project = self.project.read(cx);
        let path_style = project.path_style(cx);
        let worktrees = project.visible_worktrees(cx).collect::<Vec<_>>();
        let include_root_name = worktrees.len() > 1;
        let include_ignored = FileFinderSettings::get_global(cx).include_ignored;
        let include_non_project = self.include_non_project;

        if query.is_empty() {
            let recent = self
                .recent_files
                .iter()
                .filter_map(|project_path| {
                    let worktree = project.worktree_for_id(project_path.worktree_id, cx)?;
                    let worktree = worktree.read(cx);
                    let prefix: &RelPath = if include_root_name || worktree.is_single_file() {
                        worktree.root_name()
                    } else {
                        RelPath::empty()
                    };
                    Some(SearchMatch::File {
                        label: file_label(prefix, &project_path.path, path_style).into(),
                        project_path: project_path.clone(),
                        positions: Vec::new(),
                    })
                })
                .collect();
            return Task::ready(recent);
        }

        // Single-file worktrees: the matcher reports the root name as the path,
        // but the file's project path is empty.
        let single_file_worktrees = worktrees
            .iter()
            .filter(|worktree| worktree.read(cx).is_single_file())
            .map(|worktree| worktree.read(cx).id())
            .collect::<HashSet<_>>();
        let candidate_sets = worktrees
            .iter()
            .map(|worktree| {
                let worktree = worktree.read(cx);
                PathMatchCandidateSet {
                    snapshot: worktree.snapshot(),
                    include_ignored: include_non_project
                        || include_ignored.unwrap_or_else(|| {
                            worktree.root_entry().is_some_and(|entry| entry.is_ignored)
                        }),
                    include_root_name,
                    candidates: Candidates::Files,
                }
            })
            .collect::<Vec<_>>();
        self.cancel_flag.store(true, Ordering::Release);
        self.cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_flag = self.cancel_flag.clone();
        let executor = cx.background_executor().clone();
        cx.background_spawn(async move {
            let matches = fuzzy_nucleo::match_path_sets(
                candidate_sets,
                &query,
                &None,
                PathMatchOptions {
                    max_results: MaxResults::limit::<100>(),
                    cancel_flag: Some(cancel_flag),
                    ..Default::default()
                },
                executor,
            )
            .await;
            matches
                .into_iter()
                .map(|path_match| {
                    let worktree_id = WorktreeId::from_usize(path_match.worktree_id);
                    let path = if single_file_worktrees.contains(&worktree_id) {
                        RelPath::empty_arc()
                    } else {
                        path_match.path.clone()
                    };
                    SearchMatch::File {
                        label: file_label(&path_match.path_prefix, &path_match.path, path_style)
                            .into(),
                        project_path: ProjectPath { worktree_id, path },
                        positions: path_match.positions,
                    }
                })
                .collect()
        })
    }

    fn set_matches(
        &mut self,
        symbols: Vec<Symbol>,
        matches: Vec<SearchMatch>,
        reset_selection: bool,
        cx: &mut Context<Picker<Self>>,
    ) {
        self.symbols = symbols;
        self.matches = matches;
        self.selected_ix = if std::mem::take(&mut self.select_previous_file) {
            // The file before the current one, else the only file; a heading or a tool window
            // is never it.
            let mut files = self
                .matches
                .iter()
                .enumerate()
                .filter(|(_, row)| matches!(row, SearchMatch::File { .. }))
                .map(|(ix, _)| ix);
            let first = files.next();
            files.next().or(first).unwrap_or(0)
        } else if reset_selection {
            0
        } else {
            self.selected_ix.min(self.matches.len().saturating_sub(1))
        };
        // Never rest on a heading.
        self.selected_ix = self.nearest_selectable(self.selected_ix);
        self.searching = false;
        cx.notify();
    }

    /// `ix`, or the next row that is a result (the one before when none follows).
    fn nearest_selectable(&self, ix: usize) -> usize {
        let selectable =
            |ix: &usize| !matches!(self.matches.get(*ix), Some(SearchMatch::Header { .. }));
        (ix..self.matches.len())
            .find(selectable)
            .or_else(|| (0..ix.min(self.matches.len())).rev().find(selectable))
            .unwrap_or(0)
    }

    /// The strip tabs (not Recent Files or Recent Locations) draw their own empty state.
    fn on_strip_tab(&self) -> bool {
        !matches!(self.tab, Tab::Recent | Tab::Locations)
    }

    /// The query was answered and nothing matched.
    fn shows_empty_state(&self) -> bool {
        self.on_strip_tab()
            && !self.searching
            && self.matches.is_empty()
            && !self.latest_query.is_empty()
    }

    /// Recent Files' filter was answered and nothing matched.
    fn shows_recent_empty(&self) -> bool {
        self.tab == Tab::Recent
            && !self.searching
            && self.matches.is_empty()
            && !self.latest_query.is_empty()
    }

    /// "Nothing matches" and the button that empties the filter.
    fn render_recent_empty(&self, cx: &mut Context<Picker<Self>>) -> AnyElement {
        let picker = cx.entity().downgrade();
        let clear = ZButton::secondary("zenith-recent-clear", "Clear filter").on_click(
            move |_, window, cx| {
                picker
                    .update(cx, |picker, cx| {
                        picker.set_query("", window, cx);
                        picker.focus_handle(cx).focus(window, cx);
                    })
                    .ok();
            },
        );
        se_view::recent_empty_state(&self.latest_query, clear)
    }

    /// What the preview shows for row `ix`: a file, at the newest place recorded in it.
    fn preview_target(&self, ix: usize) -> Option<PreviewTarget> {
        if self.tab != Tab::Recent {
            return None;
        }
        let SearchMatch::File {
            project_path,
            label,
            ..
        } = self.matches.get(ix)?
        else {
            return None;
        };
        // An open file's own cursor, else the newest place recorded in a file that was closed.
        let row = self
            .cursor_rows
            .iter()
            .find(|(path, _)| path == project_path)
            .map(|(_, row)| *row)
            .or_else(|| {
                self.recent_locations
                    .iter()
                    .find(|location| location.project_path == *project_path)
                    .map(|location| location.row)
            });
        Some(PreviewTarget {
            project_path: project_path.clone(),
            row,
            label: label.clone(),
        })
    }

    /// Recent Files' and Recent Locations' footer hints, each with the key bound in the filter's context; one with no
    /// key is left out.
    fn recent_hints(&self, window: &Window) -> Vec<se_view::Hint> {
        let keys = |action: &dyn Action| {
            self.focus
                .as_ref()
                .and_then(|focus| KeyCaps::for_action_in(action, focus, window))
        };
        [
            Some((
                "navigate",
                KeyCaps::new(vec!["↑".into(), "↓".into()]),
                "navigate",
            )),
            keys(&menu::Confirm).map(|keys| ("open", keys, "open")),
            keys(&menu::SecondaryConfirm).map(|keys| ("split", keys, "open in split")),
            // ⌘⌫ clears a filter that has text: only an empty one lets it remove.
            keys(&RemoveFromRecent)
                .filter(|_| self.tab == Tab::Recent && self.latest_query.is_empty())
                .map(|keys| ("remove", keys, "remove from list")),
            Some((
                "close",
                keys(&menu::Cancel).unwrap_or_else(|| KeyCaps::new(vec!["esc".into()])),
                "close",
            )),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// "Find in Files" from the empty state: closes this popup, then opens that one holding
    /// the query. It stays open when the workspace is gone, and seeds only a popup it opened.
    fn open_find_in_files(&mut self, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let query = self.latest_query.clone();
        self.dismissed(window, cx);
        // After the dismissal is handled, so the new popup remembers the editor's focus and
        // not this popup's search box.
        window.defer(cx, move |window, cx| {
            workspace.update(cx, |workspace, cx| {
                find_in_files::FindInFilesModal::open(workspace, false, window, cx);
                if let Some(modal) = workspace.active_modal::<find_in_files::FindInFilesModal>(cx) {
                    modal.update(cx, |modal, cx| modal.set_query(&query, window, cx));
                }
            });
        });
    }

    /// The warning that the files are still being read, inset like a row.
    fn render_indexing(&self) -> AnyElement {
        div()
            .px(px(6.))
            .pb(px(6.))
            .child(se_view::indexing_banner())
            .into_any_element()
    }

    /// "Nothing found for …", with the buttons that go on: Include non-project items (where
    /// that widens the search) and Find in Files (the same as Enter).
    fn render_empty_state(
        &self,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> AnyElement {
        let picker = cx.entity().downgrade();
        let modal = self.modal.clone();
        let widens = matches!(
            self.tab,
            Tab::All | Tab::Classes | Tab::Files | Tab::Symbols
        );
        let include = (widens && !self.include_non_project).then(|| {
            ZButton::secondary("zenith-se-include-button", "Include non-project items").on_click(
                move |_, window, cx| {
                    modal
                        .update(cx, |modal, cx| modal.toggle_non_project(window, cx))
                        .ok();
                },
            )
        });
        let mut find = ZButton::primary("zenith-se-find-button", "Find in Files")
            .aria_description("Search the contents of every file for this text")
            .on_click(move |_, window, cx| {
                picker
                    .update(cx, |picker, cx| {
                        picker.delegate.open_find_in_files(window, cx)
                    })
                    .ok();
            });
        if let Some(keys) = text_for_action(&FindInFiles, window, cx) {
            find = find.key_hint(keys);
        }
        se_view::empty_state(&self.latest_query, include, find)
    }

    /// Short kind shown on each All-tab row.
    /// Opens `project_path` (split when `secondary`) and lands on `file_target`.
    fn open_file(
        &mut self,
        project_path: ProjectPath,
        file_target: Option<FileTarget>,
        secondary: bool,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let open = workspace.update(cx, |workspace, cx| {
            if secondary {
                workspace.split_path_preview(project_path, false, None, window, cx)
            } else {
                workspace.open_path(project_path, None, true, window, cx)
            }
        });
        let workspace = self.workspace.clone();
        cx.spawn_in(window, async move |_, cx| {
            let item = open.await.notify_workspace_async_err(workspace, cx)?;
            let file_target = file_target?;
            let editor = item.downcast::<Editor>()?;
            editor
                .update_in(cx, |editor, window, cx| {
                    let buffer = editor.buffer().read(cx).as_singleton()?;
                    let range = file_target.range(&buffer.read(cx).snapshot());
                    editor.go_to_singleton_buffer_range(range, window, cx);
                    Some(())
                })
                .ok()
                .flatten()
        })
        .detach();
        self.dismissed(window, cx);
    }

    /// Recent Files: what a file row says about itself at its right end.
    fn recent_tag(&self, search_match: &SearchMatch, cx: &App) -> Option<RecentTag> {
        let SearchMatch::File { project_path, .. } = search_match else {
            return None;
        };
        if self.tab != Tab::Recent {
            return None;
        }
        let project = self.project.read(cx);
        let agent = project
            .get_open_buffer(project_path, cx)
            .is_some_and(|buffer| self.agent_buffers.contains(&buffer.read(cx).remote_id()));
        if agent {
            Some(RecentTag::Agent)
        } else {
            is_edited(project, project_path, cx).then_some(RecentTag::Edited)
        }
    }

    /// A tool-window row's accessible description: the key that toggles it, when it has one.
    fn tool_window_description(
        &self,
        ix: usize,
        window: &Window,
        cx: &App,
    ) -> Option<SharedString> {
        let keys = text_for_action(&*self.tool_windows.get(ix)?.toggle, window, cx)?;
        Some(format!("Toggle shortcut {keys}").into())
    }

    /// The group a row belongs to. Only the tests ask since the group headings (14.3).
    #[cfg(test)]
    fn kind_label(&self, search_match: &SearchMatch) -> &'static str {
        match search_match {
            SearchMatch::Action(_) => "Action",
            SearchMatch::File { .. } => "File",
            SearchMatch::Location { .. } => "Location",
            SearchMatch::Header { .. } => "Header",
            SearchMatch::ToolWindow(_) => "Tool window",
            SearchMatch::Symbol(string_match) => {
                match self.symbols.get(string_match.candidate_id) {
                    Some(symbol) if is_class_like(symbol) => "Class",
                    _ => "Symbol",
                }
            }
        }
    }
}

/// The All tab: classes, files, other symbols, actions, as PhpStorm groups them, each under
/// a header counting its rows. `files_kind` names the files group ("Recent files" while
/// nothing is typed).
fn merge_all_tab(
    symbols: &[Symbol],
    symbol_matches: Vec<StringMatch>,
    files: Vec<SearchMatch>,
    actions: Vec<SearchMatch>,
    filter: AllFilter,
    files_kind: &'static str,
) -> Vec<SearchMatch> {
    let (classes, other_symbols): (Vec<_>, Vec<_>) = symbol_matches
        .into_iter()
        .partition(|string_match| is_class_like(&symbols[string_match.candidate_id]));
    let mut merged = Vec::new();
    let mut push_group = |on: bool, kind: &'static str, group: Vec<SearchMatch>| {
        if on && !group.is_empty() {
            merged.push(SearchMatch::Header {
                kind,
                shown: group.len().min(ALL_TAB_GROUP_LIMIT),
                total: group.len(),
            });
            merged.extend(group.into_iter().take(ALL_TAB_GROUP_LIMIT));
        }
    };
    push_group(
        filter.classes,
        "Classes",
        classes.into_iter().map(SearchMatch::Symbol).collect(),
    );
    push_group(filter.files, files_kind, files);
    push_group(
        filter.symbols,
        "Symbols",
        other_symbols.into_iter().map(SearchMatch::Symbol).collect(),
    );
    push_group(filter.actions, "Actions", actions);
    merged
}

/// Which groups the All tab shows (its filter menu, as in PhpStorm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AllFilter {
    classes: bool,
    files: bool,
    symbols: bool,
    actions: bool,
}

impl Default for AllFilter {
    fn default() -> Self {
        Self {
            classes: true,
            files: true,
            symbols: true,
            actions: true,
        }
    }
}

/// What the Classes tab keeps. LSP has no trait kind: PHPantom reports PHP
/// traits as Class, Intelephense as Module, so Module counts only in PHP files
/// (elsewhere it means Rust modules, TypeScript namespaces and the like).
fn is_class_like(symbol: &Symbol) -> bool {
    match symbol.kind {
        SymbolKind::Class | SymbolKind::Interface | SymbolKind::Enum | SymbolKind::Struct => true,
        SymbolKind::Module => {
            let extension = match &symbol.path {
                SymbolLocation::InProject(project_path) => project_path.path.extension(),
                SymbolLocation::OutsideProject { abs_path, .. } => abs_path
                    .extension()
                    .and_then(|extension| extension.to_str()),
            };
            extension == Some("php")
        }
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileTarget {
    /// `file:row` or `file:row:column`, 1-based as typed.
    Point { row: u32, column: Option<u32> },
    /// `file:start-end`: whole lines, 1-based and inclusive.
    Lines { start: u32, end: u32 },
}

impl FileTarget {
    fn range(self, buffer: &text::BufferSnapshot) -> Range<Point> {
        match self {
            FileTarget::Point { row, column } => {
                let point = buffer.point_from_external_input(
                    row.saturating_sub(1),
                    column.unwrap_or(1).saturating_sub(1),
                );
                point..point
            }
            FileTarget::Lines { start, end } => {
                let max_point = buffer.max_point();
                let line_start = |row: u32| {
                    if row > max_point.row {
                        max_point
                    } else {
                        Point::new(row, 0)
                    }
                };
                line_start(start - 1)..line_start(end)
            }
        }
    }
}

/// Splits a Files query into the path to match and where to land, as the file
/// finder reads `path:row:column` and `path:start-end`.
fn parse_file_query(query: &str) -> (String, Option<FileTarget>) {
    let query = query.trim().trim_end_matches(':');
    if let Some((path, lines)) = query.rsplit_once(':')
        && !path.is_empty()
        && let Some((start, end)) = lines.split_once('-')
        && let Ok(start) = start.parse::<u32>()
        && start > 0
    {
        let target = match end.parse::<u32>() {
            Ok(end) if end >= start => FileTarget::Lines { start, end },
            _ => FileTarget::Point {
                row: start,
                column: None,
            },
        };
        return (path.to_owned(), Some(target));
    }
    let path_position = PathWithPosition::parse_str(query);
    let target = path_position.row.map(|row| FileTarget::Point {
        row,
        column: path_position.column,
    });
    (path_position.path.to_string_lossy().into_owned(), target)
}

/// The string the path matcher scores against, so match positions line up.
fn file_label(prefix: &RelPath, path: &RelPath, path_style: PathStyle) -> String {
    if prefix.is_empty() {
        path.display(path_style).into_owned()
    } else if path.is_empty() {
        prefix.display(path_style).into_owned()
    } else {
        format!(
            "{}{}{}",
            prefix.display(path_style),
            path_style.primary_separator(),
            path.display(path_style)
        )
    }
}

impl PickerDelegate for SearchDelegate {
    type ListItem = AnyElement;

    fn name() -> &'static str {
        "search everywhere"
    }

    fn placeholder_text(&self, _window: &mut Window, _cx: &mut App) -> Arc<str> {
        self.tab.placeholder().into()
    }

    fn render_editor(
        &self,
        editor: &Arc<dyn picker::ErasedEditor>,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Div> {
        Some(match self.tab {
            Tab::Recent => {
                let modal = self.modal.clone();
                let switch = zenith_ui::Segmented::new(
                    "zenith-recent-mode",
                    "Show",
                    ["Opened", "Edited"],
                    self.edited_only as usize,
                )
                .on_select(move |ix, window, cx| {
                    modal
                        .update(cx, |modal, cx| {
                            modal.set_edited_only(Some(ix == 1), window, cx)
                        })
                        .ok();
                });
                se_view::recent_header(
                    "Recent Files",
                    "Filter files and tool windows",
                    editor,
                    Some(switch),
                    KeyCaps::for_action(&RecentFiles, window),
                    self.header_width,
                    window,
                    cx,
                )
            }
            Tab::Locations => se_view::recent_header(
                "Recent Locations",
                "Filter recent locations",
                editor,
                None,
                KeyCaps::for_action(&RecentLocations, window),
                None,
                window,
                cx,
            ),
            _ => se_view::search_row(editor, window, cx),
        })
    }

    fn match_count(&self) -> usize {
        self.matches.len()
    }

    fn selected_index(&self) -> usize {
        self.selected_ix
    }

    fn set_selected_index(&mut self, ix: usize, _: &mut Window, _: &mut Context<Picker<Self>>) {
        self.selected_ix = ix;
    }

    /// Recent Files: the preview follows the pick. Deferred, because the picker is being
    /// updated now and the modal may be too.
    fn selected_index_changed(
        &self,
        ix: usize,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Option<Box<dyn Fn(&mut Window, &mut App) + 'static>> {
        if self.tab != Tab::Recent {
            return None;
        }
        let target = self.preview_target(ix);
        let modal = self.modal.clone();
        Some(Box::new(move |window, cx| {
            let (modal, target) = (modal.clone(), target.clone());
            window.defer(cx, move |window, cx| {
                modal
                    .update(cx, |modal, cx| modal.show_preview(target, window, cx))
                    .ok();
            });
        }))
    }

    /// The picked row keeps its highlight while another row is hovered (the row's own hover
    /// wash shows the pointer); a click or the keyboard moves the pick.
    fn select_on_hover(&self) -> bool {
        false
    }

    /// Group headings are not results: arrows skip them and a click on one does nothing.
    fn can_select(&self, ix: usize, _: &mut Window, _: &mut Context<Picker<Self>>) -> bool {
        !matches!(self.matches.get(ix), Some(SearchMatch::Header { .. }))
    }

    /// The strip tabs say it themselves once a query found nothing (the empty state in the
    /// footer, or the hint under an empty All tab); the picker's plain line is for the rest.
    fn no_matches_text(&self, _: &mut Window, _: &mut App) -> Option<SharedString> {
        let own = (self.on_strip_tab() && (!self.latest_query.is_empty() || self.tab == Tab::All))
            || (self.tab == Tab::Recent && !self.latest_query.is_empty());
        (!own).then(|| "No matches".into())
    }

    fn update_matches(
        &mut self,
        query: String,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        self.latest_query = query.clone();
        // Until `set_matches` answers it, an empty list is not "nothing found".
        self.searching = true;
        // Reset before the early returns, or a `file:12` typed on All sticks to other tabs.
        self.file_target = None;
        let tab = self.tab;
        if tab == Tab::Hooks {
            self.set_matches(Vec::new(), Vec::new(), true, cx);
            return Task::ready(());
        }
        if tab == Tab::Recent {
            let recent = self.search_recent(query, cx);
            let reset_selection = !std::mem::take(&mut self.keep_selection_once);
            return cx.spawn_in(window, async move |picker, cx| {
                let matches = recent.await;
                picker
                    .update_in(cx, |picker, window, cx| {
                        let delegate = &mut picker.delegate;
                        delegate.set_matches(Vec::new(), matches, reset_selection, cx);
                        // `set_selected_index` is not called for a new list: point the
                        // preview at the new pick here.
                        let target = delegate.preview_target(delegate.selected_ix);
                        let modal = delegate.modal.clone();
                        window.defer(cx, move |window, cx| {
                            modal
                                .update(cx, |modal, cx| modal.show_preview(target, window, cx))
                                .ok();
                        });
                    })
                    .log_err();
            });
        }
        if tab == Tab::Locations {
            let locations = self.search_locations(query, cx);
            return cx.spawn_in(window, async move |picker, cx| {
                let matches = locations.await;
                picker
                    .update(cx, |picker, cx| {
                        picker.delegate.set_matches(Vec::new(), matches, true, cx)
                    })
                    .log_err();
            });
        }
        let is_empty_query = query.is_empty();
        let (file_query, file_target) = parse_file_query(&query);
        self.file_target = file_target;
        let files = if matches!(tab, Tab::All | Tab::Files) {
            self.search_files(file_query, cx)
        } else {
            Task::ready(Vec::new())
        };
        // Every action matches an empty query; on All that would bury the recent files.
        let actions = if tab == Tab::Actions || (tab == Tab::All && !is_empty_query) {
            self.search_actions(&query, cx)
        } else {
            Task::ready(Vec::new())
        };
        let all_filter = self.all_filter;
        let files_kind = if is_empty_query {
            "Recent files"
        } else {
            "Files"
        };
        let cached = (tab == Tab::All && !is_empty_query)
            .then(|| {
                self.symbol_cache
                    .as_ref()
                    .filter(|cache| cache.query == query)
                    .map(|cache| (cache.symbols.clone(), cache.matches.clone()))
            })
            .flatten();
        // With neither Classes nor Symbols shown, All has no use for the language server.
        let shows_symbols = tab != Tab::All || all_filter.classes || all_filter.symbols;
        let language_server_pending =
            tab == Tab::All && !is_empty_query && cached.is_none() && shows_symbols;
        let symbols = if let Some(cached) = cached {
            Task::ready(cached)
        } else if shows_symbols && matches!(tab, Tab::All | Tab::Classes | Tab::Symbols) {
            self.search_symbols(query.clone(), tab == Tab::Classes, window, cx)
        } else {
            Task::ready(Default::default())
        };
        if language_server_pending {
            // Files and actions are local: list them now, then search again once the
            // language server has answered (the answer is kept, so that search is quick).
            // A server that is slow holds Enter for `SYMBOL_WAIT_CAP` only; its late answer
            // still joins the list.
            let cap_query = query.clone();
            self.symbol_cap = cx.spawn_in(window, async move |picker, cx| {
                cx.background_executor().timer(SYMBOL_WAIT_CAP).await;
                picker
                    .update(cx, |picker, cx| {
                        let delegate = &mut picker.delegate;
                        if delegate.tab == Tab::All
                            && delegate.latest_query == cap_query
                            && delegate.searching
                        {
                            delegate.searching = false;
                            cx.notify();
                        }
                    })
                    .log_err();
            });
            self.symbol_task = cx.spawn_in(window, async move |picker, cx| {
                let (symbols, matches) = symbols.await;
                picker
                    .update_in(cx, |picker, window, cx| {
                        if picker.delegate.latest_query == query {
                            picker.delegate.symbol_cache = Some(SymbolCache {
                                query,
                                symbols,
                                matches,
                            });
                            picker.refresh(window, cx);
                        }
                    })
                    .log_err();
            });
            return cx.spawn_in(window, async move |picker, cx| {
                let files = files.await;
                let actions = actions.await;
                let matches =
                    merge_all_tab(&[], Vec::new(), files, actions, all_filter, files_kind);
                picker
                    .update(cx, |picker, cx| {
                        picker.delegate.set_matches(Vec::new(), matches, true, cx);
                        // The language server has not answered yet.
                        picker.delegate.searching = true;
                    })
                    .log_err();
            });
        }
        self.symbol_task = Task::ready(());
        self.symbol_cap = Task::ready(());
        cx.spawn_in(window, async move |picker, cx| {
            let files = files.await;
            let actions = actions.await;
            let (symbols, symbol_matches) = symbols.await;
            let matches = if tab == Tab::All {
                merge_all_tab(
                    &symbols,
                    symbol_matches,
                    files,
                    actions,
                    all_filter,
                    files_kind,
                )
            } else {
                let mut matches: Vec<_> = files
                    .into_iter()
                    .chain(symbol_matches.into_iter().map(SearchMatch::Symbol))
                    .chain(actions)
                    .collect();
                if tab == Tab::Files && is_empty_query && !matches.is_empty() {
                    matches.insert(
                        0,
                        SearchMatch::Header {
                            kind: "Recent files",
                            shown: matches.len(),
                            total: matches.len(),
                        },
                    );
                }
                matches
            };
            let reset_selection = tab != Tab::All || is_empty_query;
            picker
                .update(cx, |picker, cx| {
                    picker
                        .delegate
                        .set_matches(symbols, matches, reset_selection, cx)
                })
                .log_err();
        })
    }

    fn confirm(&mut self, secondary: bool, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        // The list is still growing (symbols come last): a pick now could be another row
        // by the time it is whole. Enter and clicks work again once it is.
        if self.searching && self.tab == Tab::All {
            return;
        }
        match self.matches.get(self.selected_ix) {
            // Nothing found: Enter takes the empty state's main way on, as its button does.
            None if self.shows_empty_state() => self.open_find_in_files(window, cx),
            None => self.dismissed(window, cx),
            // Not reachable (`can_select`), and never opened if it were.
            Some(SearchMatch::Header { .. }) => {}
            Some(SearchMatch::ToolWindow(ix)) => {
                let Some(tool_window) = self.tool_windows.get(*ix) else {
                    return;
                };
                let toggle = tool_window.toggle.boxed_clone();
                // As the Action arm: the toggle runs where the popup was opened from.
                window.focus(&self.previous_focus_handle, cx);
                self.dismissed(window, cx);
                window.dispatch_action(toggle, cx);
            }
            Some(SearchMatch::Action(string_match)) => {
                let Some(command) = self.commands.get(string_match.candidate_id) else {
                    return;
                };
                record_command_invocation(command.name.clone(), self.latest_query.clone(), cx);
                let action = command.action.boxed_clone();
                window.focus(&self.previous_focus_handle, cx);
                self.dismissed(window, cx);
                window.dispatch_action(action, cx);
            }
            Some(SearchMatch::Symbol(string_match)) => {
                let Some(symbol) = self.symbols.get(string_match.candidate_id).cloned() else {
                    return;
                };
                let buffer = self.project.update(cx, |project, cx| {
                    project.open_buffer_for_symbol(&symbol, cx)
                });
                let workspace = self.workspace.clone();
                cx.spawn_in(window, async move |_, cx| {
                    let buffer = buffer.await?;
                    workspace.update_in(cx, |workspace, window, cx| {
                        let position = buffer
                            .read(cx)
                            .clip_point_utf16(symbol.range.start, Bias::Left);
                        let pane = secondary.then(|| workspace.adjacent_pane(window, cx));
                        let editor = workspace.open_project_item::<Editor>(
                            pane, buffer, true, true, true, true, window, cx,
                        );
                        editor.update(cx, |editor, cx| {
                            let multibuffer_snapshot = editor.buffer().read(cx).snapshot(cx);
                            let Some(buffer_snapshot) = multibuffer_snapshot.as_singleton() else {
                                return;
                            };
                            let text_anchor = buffer_snapshot.anchor_before(position);
                            let Some(anchor) = multibuffer_snapshot.anchor_in_buffer(text_anchor)
                            else {
                                return;
                            };
                            editor.change_selections(
                                SelectionEffects::scroll(Autoscroll::center()).unfold(),
                                window,
                                cx,
                                |selections| selections.select_ranges([anchor..anchor]),
                            );
                        });
                    })
                })
                .detach_and_notify_err(self.workspace.clone(), window, cx);
                self.dismissed(window, cx);
            }
            Some(SearchMatch::File { project_path, .. }) => {
                let (project_path, file_target) = (project_path.clone(), self.file_target);
                self.open_file(project_path, file_target, secondary, window, cx);
            }
            Some(SearchMatch::Location { ix, .. }) => {
                let Some(location) = self.recent_locations.get(*ix).cloned() else {
                    return;
                };
                let target = FileTarget::Point {
                    row: location.row + 1,
                    column: None,
                };
                self.open_file(location.project_path, Some(target), secondary, window, cx);
            }
        }
    }

    fn dismissed(&mut self, _: &mut Window, cx: &mut Context<Picker<Self>>) {
        self.modal.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
    }

    /// The footer is always there (owner 2026-12-09): the picked file's full path when there
    /// is one, then the keys that work in this tab, as bound in the focused context.
    fn render_footer(
        &self,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<AnyElement> {
        if self.tab == Tab::Recent {
            // The popup draws Recent Files' footer under the list and the preview; the list
            // column only holds the empty state.
            return self
                .shows_recent_empty()
                .then(|| self.render_recent_empty(cx));
        }
        if self.tab == Tab::Locations {
            // Recent Files' band: hints only, no path line.
            return Some(se_view::recent_footer(self.recent_hints(window), cx));
        }
        let path = match self.matches.get(self.selected_ix) {
            Some(SearchMatch::File { project_path, .. }) => self
                .project
                .read(cx)
                .absolute_path(project_path, cx)
                .map(|path| {
                    util::paths::PathExt::compact(&path)
                        .to_string_lossy()
                        .into_owned()
                }),
            _ => None,
        };
        // `for_action_in`: Tab and Open are bound under `SearchEverywhere > Editor`, which
        // `for_action` (context-free bindings only) never sees.
        let keys = |action: &dyn Action| {
            self.focus
                .as_ref()
                .and_then(|focus| KeyCaps::for_action_in(action, focus, window))
        };
        let strip_tab = !matches!(self.tab, Tab::Recent | Tab::Locations);
        let hints = [
            strip_tab
                .then(|| keys(&NextTab))
                .flatten()
                .map(|keys| ("next-tab", keys, "Next tab")),
            Some((
                "navigate",
                KeyCaps::new(vec!["↑".into(), "↓".into()]),
                "Navigate",
            )),
            keys(&menu::Confirm).map(|keys| ("open", keys, "Open")),
            keys(&menu::SecondaryConfirm).map(|keys| ("split", keys, "Open in split")),
        ]
        .into_iter()
        .flatten()
        .collect();
        let footer = se_view::footer(path, hints, cx);
        let muted = Color::Custom(row_text_color(cx));
        if !self.matches.is_empty() {
            // Under the list: the hint while nothing is typed on All.
            let hint = (self.tab == Tab::All && self.latest_query.is_empty())
                .then(|| se_view::type_hint(muted));
            return Some(if hint.is_some() {
                v_flex().children(hint).child(footer).into_any_element()
            } else {
                footer
            });
        }
        // No rows: the middle of the card is the warning, then the empty state or the hint.
        let middle = if self.shows_empty_state() {
            Some(self.render_empty_state(window, cx))
        } else if self.on_strip_tab() && self.tab == Tab::All && self.latest_query.is_empty() {
            Some(se_view::type_hint(muted))
        } else {
            None
        };
        if middle.is_none() && !self.indexing {
            return Some(footer);
        }
        Some(
            v_flex()
                .flex_1()
                .min_h_0()
                .children(self.indexing.then(|| self.render_indexing()))
                .child(div().flex_1().min_h_0().children(middle))
                .child(footer)
                .into_any_element(),
        )
    }

    /// The warning under the search row while the files are still being read.
    fn render_header(&self, _: &mut Window, _: &mut Context<Picker<Self>>) -> Option<AnyElement> {
        self.indexing.then(|| self.render_indexing())
    }

    fn render_match(
        &self,
        ix: usize,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Self::ListItem> {
        let search_match = self.matches.get(ix)?;
        let muted = Color::Custom(row_text_color(cx));
        // PhpStorm labels each group once: the heading above its rows says which it is.
        if let SearchMatch::Header { kind, shown, total } = search_match {
            return Some(se_view::header(ix, kind, *shown, *total, muted));
        }
        // Recent Files: an edited or agent-changed file says so at its right end.
        let recent_tag = self.recent_tag(search_match, cx);
        let tag = recent_tag.map(|tag| se_view::tag(tag == RecentTag::Agent, cx));
        if let SearchMatch::ToolWindow(tool_ix) = search_match {
            let tool_window = self.tool_windows.get(*tool_ix)?;
            let spec = se_view::RowSpec {
                ix,
                selected,
                icon: Some(
                    Icon::new(tool_window.icon)
                        .size(IconSize::Small)
                        .color(Color::Custom(tool_window_color_on(
                            &tool_window.name,
                            selected,
                            cx,
                        )))
                        .into_any_element(),
                ),
                name: tool_window.name.clone(),
                positions: Vec::new(),
                detail: None,
                // A tool window without a key has no keycap.
                end: KeyCaps::for_action(&*tool_window.toggle, window)
                    .map(|keys| keys.into_any_element()),
                description: self.tool_window_description(*tool_ix, window, cx),
                muted,
                detail_middle: false,
            };
            return Some(se_view::row(se_view::ROW_HEIGHT_RECENT, spec, cx));
        }
        let end = if tag.is_some() {
            tag
        } else if selected && matches!(search_match, SearchMatch::File { .. }) {
            // PhpStorm marks the picked file with the split it would open in.
            Some(
                Icon::new(IconName::ZenithColumns)
                    .size(IconSize::Small)
                    .color(Color::Custom(split_icon_color(cx)))
                    .into_any_element(),
            )
        } else {
            None
        };
        let file_icon = |path: &str, cx: &App| {
            FileFinderSettings::get_global(cx)
                .file_icons
                .then(|| FileIcons::get_icon(Path::new(path), cx))
                .flatten()
                .map(|icon| {
                    let chip = file_icon_chip(&icon, cx);
                    let icon = Icon::from_path(icon).color(Color::Custom(row_icon_color(cx)));
                    match chip {
                        None => icon.into_any_element(),
                        // The padding is cancelled by an equal negative margin: same layout.
                        Some(bg) => h_flex()
                            .debug_selector(|| "zenith-file-icon-chip".into())
                            .flex_none()
                            .m(-CHIP_PAD)
                            .p(CHIP_PAD)
                            .rounded_sm()
                            .bg(bg)
                            .child(icon)
                            .into_any_element(),
                    }
                })
        };
        let (icon, name, positions, detail) = match search_match {
            SearchMatch::Action(string_match) => {
                let command = self.commands.get(string_match.candidate_id)?;
                let keys = text_for_action(&*command.action, window, cx);
                (
                    Some(
                        Icon::new(IconName::Command)
                            .size(IconSize::Small)
                            .color(Color::Custom(row_icon_color(cx)))
                            .into_any_element(),
                    ),
                    command.name.clone(),
                    string_match.positions.clone(),
                    keys,
                )
            }
            SearchMatch::Symbol(string_match) => {
                let symbol = self.symbols.get(string_match.candidate_id)?;
                let project = self.project.read(cx);
                let location = match &symbol.path {
                    SymbolLocation::InProject(project_path) => {
                        let worktree = project.worktree_for_id(project_path.worktree_id, cx);
                        let prefix = match worktree {
                            Some(worktree) if project.visible_worktrees(cx).count() > 1 => {
                                worktree.read(cx).root_name()
                            }
                            _ => RelPath::empty(),
                        };
                        file_label(prefix, &project_path.path, project.path_style(cx))
                    }
                    SymbolLocation::OutsideProject { abs_path, .. } => {
                        abs_path.to_string_lossy().into_owned()
                    }
                };
                let file_name = location.rsplit(['/', '\\']).next().unwrap_or(&location);
                (
                    Some(symbol_badge(symbol.kind, cx).into_any_element()),
                    symbol.label.text.clone().into(),
                    string_match.positions.clone(),
                    Some(format!("{file_name}:{}", symbol.range.start.0.row + 1)),
                )
            }
            SearchMatch::Header { .. } | SearchMatch::ToolWindow(_) => return None,
            SearchMatch::Location {
                label, positions, ..
            }
            | SearchMatch::File {
                label, positions, ..
            } => {
                let (name, dir, name_positions) = split_path_label(label, positions);
                let file = name
                    .rsplit_once(':')
                    .map_or(name.as_str(), |(file, _)| file);
                (
                    file_icon(file, cx),
                    name.clone().into(),
                    name_positions,
                    Some(dir.unwrap_or_else(|| "project root".to_string())),
                )
            }
        };
        let spec = se_view::RowSpec {
            ix,
            selected,
            icon,
            name,
            positions,
            detail: detail.map(Into::into),
            end,
            description: recent_tag.map(|tag| tag.description().into()),
            muted,
            detail_middle: self.tab == Tab::Recent,
        };
        // Recent Locations: the code line under each place. Every row gets the
        // second line, so the list keeps one row height.
        Some(match search_match {
            SearchMatch::Location { ix, .. } => {
                let snippet = self
                    .recent_locations
                    .get(*ix)
                    .and_then(|location| location.snippet.clone())
                    .unwrap_or_default();
                let snippet = div()
                    .debug_selector(|| "zenith-location-snippet".into())
                    .child(
                        Label::new(snippet)
                            .size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL))
                            .color(muted)
                            .buffer_font(cx)
                            .truncate(),
                    )
                    .into_any_element();
                se_view::row_two_line(spec, snippet, cx)
            }
            _ if self.tab == Tab::Recent => se_view::row(se_view::ROW_HEIGHT_RECENT, spec, cx),
            _ => se_view::row(se_view::ROW_HEIGHT, spec, cx),
        })
    }
}

/// A row opens a group when the row before it is of another kind (or there is none).
/// Since the group headings (UI-14 14.3) only the tests ask: no row carries a caps kind.
#[cfg(test)]
fn starts_group(previous_kind: Option<&str>, kind: &str) -> bool {
    previous_kind != Some(kind)
}

/// "dir/sub/file.php" → ("file.php", Some("dir/sub"), positions inside the name).
fn split_path_label(label: &str, positions: &[usize]) -> (String, Option<String>, Vec<usize>) {
    match label.rfind(['/', '\\']) {
        Some(separator) => {
            let start = separator + 1;
            (
                label[start..].to_string(),
                Some(label[..separator].to_string()),
                positions
                    .iter()
                    .filter(|&&position| position >= start)
                    .map(|position| position - start)
                    .collect(),
            )
        }
        None => (label.to_string(), None, positions.to_vec()),
    }
}

/// PhpStorm's round kind badge: C class, I interface, E enum, T trait, m method, f function…
fn symbol_badge(kind: SymbolKind, cx: &App) -> impl IntoElement + use<> {
    let (letter, color) = symbol_badge_letter(kind);
    let color = match color {
        BadgeColor::Type => cx.theme().colors().text_accent,
        BadgeColor::Member => cx.theme().status().success,
        BadgeColor::Value => cx.theme().status().warning,
    };
    div()
        .size(rems(1.))
        .flex_none()
        .rounded_full()
        .bg(color.opacity(0.25))
        .flex()
        .items_center()
        .justify_center()
        .child(
            Label::new(letter)
                .size(LabelSize::XSmall)
                .weight(gpui::FontWeight::BOLD)
                .color(Color::Custom(color)),
        )
}

#[derive(Debug, PartialEq, Eq)]
enum BadgeColor {
    Type,
    Member,
    Value,
}

fn symbol_badge_letter(kind: SymbolKind) -> (&'static str, BadgeColor) {
    match kind {
        SymbolKind::Class | SymbolKind::Struct | SymbolKind::Object => ("C", BadgeColor::Type),
        SymbolKind::Interface => ("I", BadgeColor::Type),
        SymbolKind::Enum => ("E", BadgeColor::Type),
        // PHP traits arrive as Module (Intelephense).
        SymbolKind::Module | SymbolKind::Namespace | SymbolKind::Package => ("T", BadgeColor::Type),
        SymbolKind::Method | SymbolKind::Constructor => ("m", BadgeColor::Member),
        SymbolKind::Function | SymbolKind::Operator => ("f", BadgeColor::Member),
        SymbolKind::Property | SymbolKind::Field | SymbolKind::EnumMember => {
            ("p", BadgeColor::Value)
        }
        SymbolKind::Constant => ("c", BadgeColor::Value),
        _ => ("v", BadgeColor::Value),
    }
}
#[cfg(test)]
mod tests {

    use super::*;
    use crate::style::popup_band;
    use futures::StreamExt as _;
    use gpui::{TestAppContext, VisualTestContext};
    use project::ProjectItem as _;
    use serde_json::json;
    use settings::KeymapFile;
    use std::{cell::RefCell, rc::Rc};
    use util::path;
    use workspace::{AppState, MultiWorkspace};

    /// Zenith's keymap read from this checkout's `assets/`. `load_asset` reads the assets of
    /// the checkout holding the test binary's target dir, which is another worktree's when
    /// several share one `CARGO_TARGET_DIR`, and would not see this branch's bindings.
    pub(crate) fn zenith_keymap(cx: &App) -> Vec<gpui::KeyBinding> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/keymaps/zenith.json"
        );
        let content = std::fs::read_to_string(path).expect("Zenith keymap file");
        match KeymapFile::load(&content, cx) {
            settings::KeymapFileLoadResult::Success { key_bindings }
            | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => key_bindings,
            settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                panic!("Zenith keymap does not parse: {error}")
            }
        }
    }

    /// A folder removed on drop (the crate has no `tempfile` dependency).
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |time| time.as_nanos());
            let path =
                std::env::temp_dir().join(format!("zenith-search-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    #[gpui::test]
    async fn test_snippets_come_only_from_small_regular_files(cx: &mut TestAppContext) {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new();
        std::fs::write(dir.0.join("a.php"), "<?php\n  echo 1;\n").unwrap();
        std::fs::write(dir.0.join("big.php"), "<?php\n  echo 1;\n").unwrap();
        // Reads as length 0 and not a folder, so only the file type gives it away.
        symlink("/dev/zero", dir.0.join("endless.php")).unwrap();
        #[allow(clippy::disallowed_methods, reason = "mkfifo has no std API")]
        let made = std::process::Command::new("mkfifo")
            .arg(dir.0.join("pipe.php"))
            .status()
            .unwrap()
            .success();
        assert!(made);
        let real = project::RealFs::new(None, cx.executor());
        cx.executor().allow_parking();
        let snippet = |name: &str, row: u32, max: u64| {
            let path = dir.0.join(name);
            let real = real.clone();
            async move { snippet_line(real.as_ref(), &path, row, max).await }
        };
        assert_eq!(snippet("a.php", 1, 1024).await, Some("echo 1;".to_string()));
        assert_eq!(snippet("a.php", 9, 1024).await, None);
        // Its first line fits the limit, but the file does not.
        assert_eq!(snippet("big.php", 0, 8).await, None, "over the limit");
        assert_eq!(snippet("endless.php", 0, 1024).await, None);
        assert_eq!(snippet("pipe.php", 0, 1024).await, None);
        assert_eq!(snippet("missing.php", 0, 1024).await, None);
    }

    const TOOL_WINDOW_NAMES: [&str; 14] = [
        "Commit",
        "Project",
        "Git",
        "Pull Requests",
        "Structure",
        "Outline",
        "Problems",
        "Terminal",
        "Services",
        "Run",
        "TODO",
        "Agents",
        "Agent",
        "Anything else",
    ];

    fn load_themes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = settings::SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        });
    }

    fn use_theme(name: &str, cx: &mut App) {
        let theme = theme::ThemeRegistry::global(cx).get(name).unwrap();
        theme::GlobalTheme::update_theme(cx, theme);
    }

    /// B4: in a light theme every icon tint drawn in the popup (tool-window hues, the split
    /// marker, the muted icons beside results) reads at 3:1 (WCAG 1.4.11) as `ListItem` paints
    /// the popup, a hovered row and the picked row, and the muted row text (group label,
    /// detail, snippet) at 4.5:1. The search box's and title band's muted colour is the theme's.
    #[gpui::test]
    fn test_popup_icons_and_text_are_readable_in_a_light_theme(cx: &mut TestAppContext) {
        use zenith_ui::tokens::contrast;
        load_themes(cx);
        let mut failures = Vec::new();
        cx.update(|cx| {
            use_theme("One Light", cx);
            let colors = cx.theme().colors();
            let popup = popup_surface(cx);
            let hovered = composite(colors.ghost_element_hover, popup);
            let selected = composite(colors.ghost_element_selected, popup);
            let mut icons: Vec<(String, Hsla, Vec<Hsla>)> = TOOL_WINDOW_NAMES
                .iter()
                .map(|name| {
                    (
                        format!("{name} tool window"),
                        tool_window_color(name, cx),
                        vec![popup, hovered],
                    )
                })
                .collect();
            let rows = [popup, hovered, selected];
            icons.push(("split marker".into(), split_icon_color(cx), rows.to_vec()));
            icons.push(("row icon".into(), row_icon_color(cx), rows.to_vec()));
            for (icon, color, washes) in icons {
                for wash in washes {
                    let ratio = contrast(color, wash);
                    if ratio < 3. {
                        failures.push(format!("{icon} on {wash:?} is {ratio:.2}:1"));
                    }
                }
            }
            for wash in rows {
                let ratio = contrast(row_text_color(cx), wash);
                if ratio < 4.5 {
                    failures.push(format!("row text on {wash:?} is {ratio:.2}:1"));
                }
            }
            for (surface, background) in [
                ("band", popup_band(cx)),
                ("search box", zenith_ui::tokens::bg_field(cx)),
            ] {
                let ratio = contrast(Color::Muted.color(cx), background);
                if ratio < 4.5 {
                    failures.push(format!("muted icon on {surface} is {ratio:.2}:1"));
                }
            }
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The file icon's image keeps its own colours, so on a light theme it is drawn on a chip of
    /// the popup's colour (readable on the picked and hovered rows); a dark theme gets none.
    #[gpui::test]
    fn test_file_icon_chip_only_on_light_themes(cx: &mut TestAppContext) {
        load_themes(cx);
        cx.update(|cx| {
            use_theme("One Light", cx);
            let image = path!("/icon_theme/css.svg");
            assert_eq!(file_icon_chip(image, cx), Some(popup_surface(cx)));
            // A built-in SVG honours the tint, so it needs none.
            assert_eq!(file_icon_chip("icons/file_icons/css.svg", cx), None);
            use_theme("Zenith Dark", cx);
            assert_eq!(file_icon_chip(image, cx), None);
        });
    }

    /// `ListItem` paints `ghost_element_hover` and `ghost_element_selected`, so the helper
    /// reads those, not `element_hover` and `element_selected`.
    #[gpui::test]
    fn test_popup_icons_follow_the_wash_list_items_paint(cx: &mut TestAppContext) {
        use zenith_ui::tokens::contrast;
        load_themes(cx);
        cx.update(|cx| {
            let mut theme = (*theme::ThemeRegistry::global(cx).get("One Light").unwrap()).clone();
            theme.styles.colors.ghost_element_hover = gpui::hsla(0., 0., 0., 0.7);
            theme.styles.colors.ghost_element_selected = gpui::hsla(0., 0., 0., 0.7);
            theme::GlobalTheme::update_theme(cx, std::sync::Arc::new(theme));
            let colors = cx.theme().colors();
            let wash = composite(colors.ghost_element_hover, popup_surface(cx));
            assert!(contrast(tool_window_color("Commit", cx), wash) >= 3.);
            assert!(
                contrast(
                    split_icon_color(cx),
                    composite(colors.ghost_element_selected, popup_surface(cx))
                ) >= 3.
            );
            assert!(contrast(row_text_color(cx), wash) >= 4.5);
        });
    }

    /// A dark theme keeps PhpStorm's tool-window hues and the theme's muted colour untouched.
    #[gpui::test]
    fn test_dark_popup_icons_keep_their_hues(cx: &mut TestAppContext) {
        use zenith_ui::tokens::{AGENT, rgb};
        load_themes(cx);
        cx.update(|cx| {
            use_theme("Zenith Dark", cx);
            let muted = cx.theme().colors().text_muted;
            for (name, hue) in [
                ("Commit", rgb(0xe5a948)),
                ("Project", rgb(0x4fb8c4)),
                ("Git", rgb(0x6c9cf0)),
                ("Pull Requests", rgb(0x6c9cf0)),
                ("Structure", rgb(0xe5c05a)),
                ("Outline", rgb(0xe5c05a)),
                ("Problems", rgb(0xe0705a)),
                ("Terminal", rgb(0xb08ad8)),
                ("Services", cx.theme().status().success),
                ("Run", cx.theme().status().success),
                ("TODO", rgb(0xc9a27a)),
                ("Agents", rgb(AGENT)),
                ("Agent", rgb(AGENT)),
                ("Anything else", muted),
            ] {
                assert_eq!(tool_window_color(name, cx), hue, "{name}");
            }
            assert_eq!(split_icon_color(cx), rgb(0x6c9cf0));
            assert_eq!(row_icon_color(cx), muted);
            assert_eq!(row_text_color(cx), muted);
        });
    }

    fn init_test(cx: &mut TestAppContext) -> Arc<AppState> {
        cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            menu::init();
            workspace::init(app_state.clone(), cx);
            command_palette::init(cx);
            init(cx);
            // Zenith's chrome is on in the app (zenith_rails sets it).
            cx.set_global(workspace::IslandsActive);
            cx.bind_keys(KeymapFile::load_panic_on_failure(
                r#"[{ "bindings": { "enter": "menu::Confirm" } }]"#,
                cx,
            ));
            app_state
        })
    }

    fn open_on(tab: Tab, workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        workspace.update_in(cx, |workspace, window, cx| {
            SearchEverywhere::open(workspace, tab, window, cx)
        });
        cx.run_until_parked();
    }

    fn open_on_without_parking(
        tab: Tab,
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) {
        workspace.update_in(cx, |workspace, window, cx| {
            SearchEverywhere::open(workspace, tab, window, cx)
        });
    }

    fn open_picker(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<Picker<SearchDelegate>> {
        workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("Search Everywhere is open")
                .read(cx)
                .picker
                .clone()
        })
    }

    #[gpui::test]
    async fn test_setting_off_registers_no_actions(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut store = settings::SettingsStore::test(cx);
            store.update_user_settings(cx, |content| {
                content.zenith = Some(settings::ZenithSettingsContent {
                    search: Some(settings::ZenithSearchSettingsContent {
                        enabled: Some(false),
                    }),
                    ..Default::default()
                });
            });
            cx.set_global(store);
        });
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let editor = cx.new_window_entity(|window, cx| Editor::single_line(window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
            editor.update(cx, |editor, cx| window.focus(&editor.focus_handle(cx), cx))
        });

        cx.dispatch_action(Toggle);
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none())
        });
        cx.update(|_, cx| assert!(!cx.has_global::<zed_actions::zenith_search::Active>()));
    }

    #[gpui::test]
    async fn test_setting_on_marks_search_active(cx: &mut TestAppContext) {
        init_test(cx);
        cx.update(|cx| assert!(cx.has_global::<zed_actions::zenith_search::Active>()));
    }

    #[gpui::test]
    async fn test_actions_tab_runs_the_picked_action(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let editor = cx.new_window_entity(|window, cx| {
            let mut editor = Editor::single_line(window, cx);
            editor.set_text("abc", window, cx);
            editor
        });
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
            editor.update(cx, |editor, cx| window.focus(&editor.focus_handle(cx), cx))
        });

        cx.dispatch_action(FindAction);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| assert!(picker.delegate.matches.len() > 5));

        cx.simulate_input("bcksp");
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            let Some(SearchMatch::Action(first)) = picker.delegate.matches.first() else {
                panic!("expected an action match");
            };
            assert_eq!(
                picker.delegate.commands[first.candidate_id].name,
                "editor: backspace"
            );
        });

        cx.dispatch_action(menu::Confirm);
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            assert_eq!(editor.read(cx).text(cx), "ab");
        });

        // The pick is remembered and leads the list next time.
        cx.run_until_parked();
        cx.dispatch_action(FindAction);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            let Some(SearchMatch::Action(first)) = picker.delegate.matches.first() else {
                panic!("expected an action match");
            };
            assert_eq!(first.string, "editor: backspace");
        });
    }

    /// A theme-icon file row is drawn (the chip wraps it) in a light theme.
    #[gpui::test]
    async fn test_file_row_icon_sits_on_a_chip_in_a_light_theme(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "tokens.css": "" }))
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        // An icon theme's own image: an absolute path, not a built-in `icons/` SVG.
        cx.update(|_, cx| {
            let none = || theme::DirectoryIcons {
                collapsed: None,
                expanded: None,
            };
            let icons = theme::IconTheme {
                id: "test".into(),
                name: "Test".into(),
                appearance: theme::Appearance::Light,
                directory_icons: none(),
                named_directory_icons: Default::default(),
                chevron_icons: theme::ChevronIcons {
                    collapsed: None,
                    expanded: None,
                },
                file_stems: Default::default(),
                file_suffixes: [("css".to_string(), "css".to_string())]
                    .into_iter()
                    .collect(),
                file_icons: [(
                    "css".to_string(),
                    theme::IconDefinition {
                        path: path!("/icon_theme/css.svg").into(),
                    },
                )]
                .into_iter()
                .collect(),
            };
            theme::GlobalTheme::update_icon_theme(cx, Arc::new(icons));
        });
        cx.update(|_, cx| {
            let mut light = (*cx.theme().clone()).clone();
            light.appearance = theme::Appearance::Light;
            theme::GlobalTheme::update_theme(cx, Arc::new(light));
        });
        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input("tokens");
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-file-icon-chip").is_some());
        let light_title = cx.debug_bounds("zenith-row-title").expect("row title");
        // A dark theme draws the icon bare, and the row text does not move.
        cx.update(|window, cx| {
            let mut dark = (*cx.theme().clone()).clone();
            dark.appearance = theme::Appearance::Dark;
            theme::GlobalTheme::update_theme(cx, Arc::new(dark));
            window.refresh();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-file-icon-chip").is_none());
        let dark_title = cx.debug_bounds("zenith-row-title").expect("row title");
        assert_eq!(light_title.origin, dark_title.origin);
    }

    /// A click on a row picks and opens it (the pick no longer follows the pointer).
    #[gpui::test]
    async fn test_clicking_a_row_opens_it(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "tokens.css": "" }))
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input("tokens");
        cx.run_until_parked();
        let row = cx.debug_bounds("zenith-row-title").expect("row title");
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let opened = workspace
                .active_item(cx)
                .and_then(|item| item.project_path(cx))
                .expect("the clicked file is open");
            assert_eq!(opened.path.as_unix_str(), "tokens.css");
        });
    }

    /// Hovering a result row never moves the pick: the picked row keeps its highlight and the
    /// hovered one gets its own (lighter) wash. A click still picks.
    #[gpui::test]
    async fn test_hovering_a_row_does_not_move_the_pick(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({ "a.rs": "", "b.rs": "", "c.rs": "", "d.rs": "" }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input(".rs");
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(picker.delegate.matches.len() >= 4);
            assert_eq!(picker.delegate.selected_ix, 0);
        });
        let header = cx
            .debug_bounds("zenith-search-field")
            .expect("search field");
        let footer = cx.debug_bounds("zenith-popup-footer").expect("footer");
        let x = header.center().x;
        let mut y = header.bottom();
        while y < footer.top() {
            cx.simulate_mouse_move(gpui::point(x, y), None, gpui::Modifiers::none());
            cx.run_until_parked();
            picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.selected_ix, 0));
            y += px(4.);
        }
    }

    #[gpui::test]
    async fn test_files_tab_opens_the_picked_file(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({
                    "src": { "main.rs": "fn main() {}", "lib.rs": "" },
                    "README.md": "",
                }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();

        open_on(Tab::Files, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.tab, Tab::Files));
        // The board's search field: magnifier, query, `esc` hint.
        assert!(cx.debug_bounds("zenith-search-field").is_some());

        cx.simulate_input("mainrs");
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            let Some(SearchMatch::File {
                label, positions, ..
            }) = picker.delegate.matches.first()
            else {
                panic!("expected a file match");
            };
            assert_eq!(label.as_ref(), path!("src/main.rs"));
            assert!(!positions.is_empty());
        });

        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let opened = workspace
                .active_item(cx)
                .and_then(|item| item.project_path(cx))
                .expect("a file is open");
            assert_eq!(opened.path.as_unix_str(), "src/main.rs");
        });

        // With nothing typed, Files lists what was opened recently.
        open_on(Tab::Files, &workspace, cx);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            let labels = picker
                .delegate
                .matches
                .iter()
                .filter_map(|search_match| match search_match {
                    SearchMatch::File { label, .. } => Some(label.to_string()),
                    SearchMatch::Action(_)
                    | SearchMatch::Symbol(_)
                    | SearchMatch::Header { .. }
                    | SearchMatch::ToolWindow(_)
                    | SearchMatch::Location { .. } => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(labels, [path!("src/main.rs")]);
        });
    }

    #[gpui::test]
    async fn test_recent_files_popup(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({ "src": { "main.rs": "", "lib.rs": "" }, "README.md": "" }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        for file in ["src/main.rs", "src/lib.rs"] {
            workspace
                .update_in(cx, |workspace, window, cx| {
                    let path = ProjectPath {
                        worktree_id,
                        path: RelPath::from_unix_str(file).unwrap().into(),
                    };
                    workspace.open_path(path, None, true, window, cx)
                })
                .await
                .unwrap();
        }
        // Edit lib.rs, the active file.
        let editor = workspace.read_with(cx, |workspace, cx| {
            workspace.active_item_as::<Editor>(cx).unwrap()
        });
        editor.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));
        cx.run_until_parked();

        let file_labels = |picker: &Entity<Picker<SearchDelegate>>, cx: &mut VisualTestContext| {
            picker.read_with(cx, |picker, _| {
                picker
                    .delegate
                    .matches
                    .iter()
                    .filter_map(|search_match| match search_match {
                        SearchMatch::File { label, .. } => Some(label.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };

        workspace.update_in(cx, |workspace, window, cx| {
            let weak_workspace = cx.entity().downgrade();
            let panel = cx.new(|cx| WorkspaceReadingPanel {
                workspace: weak_workspace,
                focus_handle: cx.focus_handle(),
            });
            workspace.add_panel(panel, window, cx);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(
            cx.debug_bounds("zenith-popup-header").is_some(),
            "title row"
        );
        // UI-16 D1: the tool windows are rows of the list, under their heading.
        assert_eq!(
            recent_rows(&picker, cx),
            [
                "# Recent files".to_string(),
                format!("file {}", path!("src/lib.rs")),
                format!("file {}", path!("src/main.rs")),
                "# Tool windows".to_string(),
                "tool Reader".to_string(),
            ]
        );
        // Only what was opened, newest first; README was never opened.
        assert_eq!(
            file_labels(&picker, cx),
            [path!("src/lib.rs"), path!("src/main.rs")]
        );

        cx.simulate_input("main");
        cx.run_until_parked();
        assert_eq!(file_labels(&picker, cx), [path!("src/main.rs")]);
        // Typing filters the recent files only, never the whole project.
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("readme", window, cx)
        });
        cx.run_until_parked();
        assert!(file_labels(&picker, cx).is_empty());

        // "Show edited only".
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("", window, cx);
            picker.delegate.edited_only = true;
            picker.refresh(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(file_labels(&picker, cx), [path!("src/lib.rs")]);

        // Tab stays inside the popup; it has no tabs to switch to.
        cx.dispatch_action(NextTab);
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.tab, Tab::Recent));
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();

        // Recent Locations, which the old tool-window column linked to, is still reachable.
        cx.dispatch_action(RecentLocations);
        cx.run_until_parked();
        let locations = open_picker(&workspace, cx);
        locations.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.tab, Tab::Locations)
        });
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();

        // Switcher: ⌃ held, ⌃Tab picks the previous file; letting go opens it.
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.tab, Tab::Recent);
            // Row 0 is the "Recent files" heading: the previous file is the third row.
            assert_eq!(picker.delegate.selected_ix, 2);
        });
        cx.simulate_modifiers_change(gpui::Modifiers::default());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let opened = workspace
                .active_item(cx)
                .and_then(|item| item.project_path(cx))
                .expect("a file is open");
            assert_eq!(opened.path.as_unix_str(), "src/main.rs");
        });
    }

    async fn open_empty(
        cx: &mut TestAppContext,
        tab: Tab,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        open_on(tab, &workspace, cx);
        (workspace, cx)
    }

    /// UI-14 14.2a: the strip shows all six tabs; Hooks is there but disabled, and the
    /// tab key cycle skips it.
    #[gpui::test]
    async fn test_six_tabs_hooks_disabled(cx: &mut TestAppContext) {
        let (workspace, cx) = open_empty(cx, Tab::All).await;
        for selector in [
            "zenith-se-tab-all",
            "zenith-se-tab-classes",
            "zenith-se-tab-files",
            "zenith-se-tab-symbols",
            "zenith-se-tab-hooks",
            "zenith-se-tab-actions",
        ] {
            assert!(cx.debug_bounds(selector).is_some(), "{selector} is drawn");
        }
        let picker = open_picker(&workspace, cx);
        let mut seen = Vec::new();
        for _ in 0..5 {
            cx.dispatch_action(NextTab);
            cx.run_until_parked();
            seen.push(picker.read_with(cx, |picker, _| picker.delegate.tab));
        }
        assert_eq!(
            seen,
            [
                Tab::Classes,
                Tab::Files,
                Tab::Symbols,
                Tab::Actions,
                Tab::All
            ]
        );
    }

    /// A click on an enabled tab switches to it; the disabled Hooks tab ignores clicks.
    #[gpui::test]
    async fn test_clicking_a_tab_switches_it_and_hooks_ignores_clicks(cx: &mut TestAppContext) {
        let (workspace, cx) = open_empty(cx, Tab::All).await;
        let picker = open_picker(&workspace, cx);
        let files = cx.debug_bounds("zenith-se-tab-files").expect("files tab");
        cx.simulate_click(files.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.tab, Tab::Files));
        let hooks = cx.debug_bounds("zenith-se-tab-hooks").expect("hooks tab");
        cx.simulate_click(hooks.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.tab, Tab::Files));
    }

    /// The board's search row is 44 px high.
    #[gpui::test]
    async fn test_search_row_is_44_px(cx: &mut TestAppContext) {
        let (_workspace, cx) = open_empty(cx, Tab::All).await;
        let row = cx.debug_bounds("zenith-search-field").expect("search row");
        assert_eq!(row.size.height, px(44.));
    }

    /// Like `open_empty`, with Tab bound as the keymap binds it (under the modal's context).
    async fn open_with_tab_bound(
        cx: &mut TestAppContext,
        tab: Tab,
        files: serde_json::Value,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let app_state = init_test(cx);
        cx.update(|cx| {
            cx.bind_keys([gpui::KeyBinding::new(
                "tab",
                NextTab,
                Some("SearchEverywhere > Editor"),
            )])
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), files)
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        open_on(tab, &workspace, cx);
        (workspace, cx)
    }

    /// UI-14 14.2b: a result row is 30 px high on the board.
    #[gpui::test]
    async fn test_row_is_30_px(cx: &mut TestAppContext) {
        let (_workspace, cx) =
            open_with_tab_bound(cx, Tab::Files, json!({ "a.rs": "", "b.rs": "" })).await;
        cx.simulate_input(".rs");
        cx.run_until_parked();
        let row = cx.debug_bounds("zenith-se-row-0").expect("first row");
        assert_eq!(row.size.height, px(30.));
    }

    /// The footer's "Next tab" hint shows the key bound under the modal's context. It needs
    /// `for_action_in`: `for_action` only sees context-free bindings and finds none here.
    /// Recent Files has no tab strip, so no hint there.
    #[gpui::test]
    async fn test_footer_hint_next_tab_shown(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(cx, Tab::All, json!({ "a.rs": "" })).await;
        assert!(cx.debug_bounds("zenith-se-hint-next-tab").is_some());
        assert!(cx.debug_bounds("zenith-se-hint-navigate").is_some());
        assert!(cx.debug_bounds("zenith-se-hint-open").is_some());
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        open_on(Tab::Recent, &workspace, cx);
        assert!(cx.debug_bounds("zenith-popup-footer").is_some());
        assert!(cx.debug_bounds("zenith-se-hint-next-tab").is_none());
    }

    /// The footer is there with no picked file (no path line, hints only).
    #[gpui::test]
    async fn test_footer_always_present(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(cx, Tab::Actions, json!({})).await;
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(!matches!(
                picker.delegate.matches.get(picker.delegate.selected_ix),
                Some(SearchMatch::File { .. })
            ));
        });
        let footer = cx.debug_bounds("zenith-popup-footer").expect("footer");
        assert_eq!(footer.size.height, px(30.) + px(1.));
        assert!(cx.debug_bounds("zenith-se-hint-navigate").is_some());
    }

    /// On the All tab the kind caps sit on each group's header (14.3: the headers replaced the
    /// caps on a group's first row), and no result row carries any.
    #[gpui::test]
    async fn test_kind_cap_only_on_first_row_of_group(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(
            cx,
            Tab::All,
            json!({ "readme.md": "", "render.rs": "", "reset.rs": "" }),
        )
        .await;
        cx.simulate_input("re");
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        let (kinds, rows) = picker.read_with(cx, |picker, _| {
            let delegate = &picker.delegate;
            let kinds: Vec<_> = delegate
                .matches
                .iter()
                .map(|m| delegate.kind_label(m))
                .collect();
            (kinds, delegate.matches.len().min(8))
        });
        let headers = (0..rows).filter(|&ix| kinds[ix] == "Header").count();
        // Non-vacuous: two groups, and a group with more than one row.
        assert!(headers >= 2 && headers < rows, "{kinds:?}");
        // `debug_bounds` wants a `'static` selector; a test may leak a few.
        let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        for ix in 0..rows {
            let header = kinds[ix] == "Header";
            let drawn = if header { "header" } else { "row" };
            assert!(
                cx.debug_bounds(leak(format!("zenith-se-{drawn}-{ix}")))
                    .is_some(),
                "{drawn} {ix} of {kinds:?}"
            );
            assert_eq!(
                cx.debug_bounds(leak(format!("zenith-se-kind-{ix}")))
                    .is_some(),
                header,
                "row {ix} of {kinds:?}"
            );
        }
    }

    /// Selected row of the open popup, and what kind each row is.
    fn selection(
        picker: &Entity<Picker<SearchDelegate>>,
        cx: &mut VisualTestContext,
    ) -> (usize, Vec<&'static str>) {
        picker.read_with(cx, |picker, _| {
            let delegate = &picker.delegate;
            (
                delegate.selected_ix,
                delegate
                    .matches
                    .iter()
                    .map(|m| delegate.kind_label(m))
                    .collect(),
            )
        })
    }

    /// UI-14 14.3: each All-tab group sits under a header; the picker never rests on one,
    /// skips it on the arrows, and a click on it does nothing.
    #[gpui::test]
    async fn test_all_tab_groups_have_headers(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(
            cx,
            Tab::All,
            json!({ "a": { "CartService.php": "", "cart.js": "" } }),
        )
        .await;
        cx.simulate_input("cart");
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(matches!(
                picker.delegate.matches.first(),
                Some(SearchMatch::Header {
                    kind: "Files",
                    shown: 2,
                    total: 2
                })
            ));
        });
        // The pick starts on the first result, not on the header.
        let (selected, kinds) = selection(&picker, cx);
        assert_eq!(
            (selected, kinds[..3].to_vec()),
            (1, vec!["Header", "File", "File"])
        );
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(selection(&picker, cx).0, 2);
        cx.dispatch_action(menu::SelectPrevious);
        assert_eq!(selection(&picker, cx).0, 1);
        // Up from the first result goes past the header: to the last result.
        cx.dispatch_action(menu::SelectPrevious);
        let (selected, kinds) = selection(&picker, cx);
        assert_eq!(selected, kinds.len() - 1, "{kinds:?}");
        assert_ne!(kinds[selected], "Header");

        // A click on the header neither moves the pick nor opens anything.
        cx.dispatch_action(menu::SelectFirst);
        let before = selection(&picker, cx).0;
        let header = cx.debug_bounds("zenith-se-header-0").expect("header drawn");
        cx.simulate_click(header.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(selection(&picker, cx).0, before);
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
        });
        // Enter on a header (forced) opens nothing either.
        picker.update(cx, |picker, _| picker.delegate.selected_ix = 0);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
            assert!(workspace.active_item(cx).is_none());
        });
    }

    /// UI-14 14.3: with nothing typed, the recent files sit under a "Recent files" header.
    #[gpui::test]
    async fn test_empty_query_shows_recent_header(cx: &mut TestAppContext) {
        let (workspace, cx) =
            open_with_tab_bound(cx, Tab::Files, json!({ "main.rs": "fn main() {}" })).await;
        cx.simulate_input("main");
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        for tab in [Tab::All, Tab::Files] {
            open_on(tab, &workspace, cx);
            let picker = open_picker(&workspace, cx);
            picker.read_with(cx, |picker, _| {
                assert!(
                    matches!(
                        picker.delegate.matches.first(),
                        Some(SearchMatch::Header {
                            kind: "Recent files",
                            shown: 1,
                            total: 1
                        })
                    ),
                    "{tab:?}"
                );
            });
            assert_eq!(selection(&picker, cx).0, 1, "{tab:?}");
            assert!(cx.debug_bounds("zenith-se-header-0").is_some());
            cx.dispatch_action(menu::Cancel);
            cx.run_until_parked();
        }
        // The hint line under the list, on All only.
        open_on(Tab::All, &workspace, cx);
        assert!(cx.debug_bounds("zenith-se-type-hint").is_some());
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        open_on(Tab::Files, &workspace, cx);
        assert!(cx.debug_bounds("zenith-se-type-hint").is_none());
    }

    /// UI-14 14.3: an ignored file is found only once "Include non-project items" is on
    /// (the checkbox and the action both flip it). The worktree does not read inside an
    /// ignored folder, so `vendor/lib/Foo.php` stays unfound either way: the plan's example
    /// could not be tested as written.
    #[gpui::test]
    async fn test_include_non_project_finds_ignored_files(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(
            cx,
            Tab::Files,
            json!({
                ".git": {},
                ".gitignore": "vendor/\n*.log\n",
                "vendor": { "lib": { "Foo.php": "" } },
                "Foo.log": "",
                "app.php": "",
            }),
        )
        .await;
        cx.simulate_input("Foo");
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        assert_eq!(selection(&picker, cx).1, Vec::<&str>::new());

        let checkbox = cx
            .debug_bounds("zenith-se-non-project")
            .expect("checkbox on the Files tab");
        cx.simulate_click(checkbox.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(selection(&picker, cx).1, vec!["File"]);
        picker.read_with(cx, |picker, _| assert!(picker.delegate.include_non_project));

        cx.dispatch_action(ToggleNonProjectItems);
        cx.run_until_parked();
        assert_eq!(selection(&picker, cx).1, Vec::<&str>::new());
        picker.read_with(cx, |picker, _| {
            assert!(!picker.delegate.include_non_project)
        });
    }

    /// UI-14 14.3: a query nothing matches shows the empty state, and "Find in Files" (the
    /// button, and Enter) opens that popup holding the same query.
    #[gpui::test]
    async fn test_no_results_offers_find_in_files(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(cx, Tab::Files, json!({ "a.rs": "" })).await;
        cx.simulate_input("zzzz");
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        assert!(cx.debug_bounds("zenith-se-empty").is_some());
        assert!(cx.debug_bounds("zenith-se-include").is_some());
        // The picker's own "No matches" line would say it twice.
        assert_eq!(
            picker.update_in(cx, |picker, window, cx| picker
                .delegate
                .no_matches_text(window, cx)),
            None
        );
        let find = cx
            .debug_bounds("zenith-se-find")
            .expect("Find in Files button");
        cx.simulate_click(find.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let modal = workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("Find in Files is open");
            assert_eq!(modal.read(cx).query_text(cx), "zzzz");
        });
        drop(picker);

        // Enter does the same from the keyboard.
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input("yyyy");
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let modal = workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("Find in Files is open");
            assert_eq!(modal.read(cx).query_text(cx), "yyyy");
        });
    }

    /// The empty state waits for the answer: while the language server is still asked, an
    /// empty list is not "nothing found". With "Include non-project items" already on, the
    /// button that turns it on is gone.
    #[gpui::test]
    async fn test_empty_state_waits_for_the_search_to_finish(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(cx, Tab::Symbols, json!({ "a.rs": "" })).await;
        cx.simulate_input("qq");
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-se-empty").is_none());
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-se-empty").is_some());
        assert!(cx.debug_bounds("zenith-se-include").is_some());
        cx.dispatch_action(ToggleNonProjectItems);
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-se-empty").is_some());
        assert!(cx.debug_bounds("zenith-se-include").is_none());
        drop(workspace);
    }

    /// UI-14 14.3: a worktree still scanning when the popup opens shows the indexing
    /// warning, which goes away when the scan is done.
    #[gpui::test]
    async fn test_indexing_banner_while_a_worktree_scans(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "a.rs": "" }))
            .await;
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        // The worktree exists, but its first scan has not run.
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(path!("/root"), true, cx)
            })
            .await
            .expect("worktree");
        open_on_without_parking(Tab::All, &workspace, cx);
        assert!(
            open_picker(&workspace, cx).read_with(cx, |picker, _| picker.delegate.indexing),
            "scanning when opened"
        );
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-se-indexing").is_none());
        assert!(!open_picker(&workspace, cx).read_with(cx, |picker, _| picker.delegate.indexing));
    }

    /// A workspace whose one worktree exists but has not run its first scan.
    async fn open_unscanned(
        cx: &mut TestAppContext,
    ) -> (Arc<AppState>, Entity<Workspace>, &mut VisualTestContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "sub": { "a.rs": "" } }))
            .await;
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(path!("/root"), true, cx)
            })
            .await
            .expect("worktree");
        (app_state, workspace, cx)
    }

    /// Files under `sub` change for as long as the returned task is held.
    fn keep_changing_files(app_state: &AppState, cx: &mut VisualTestContext) -> Task<()> {
        let fs = app_state.fs.as_fake();
        let executor = cx.executor();
        cx.executor().spawn(async move {
            for i in (0..4).cycle() {
                let file = std::path::Path::new(path!("/root")).join(format!("sub/{}.rs", i));
                fs.insert_file(file, Vec::new()).await;
                executor.simulate_random_delay().await;
            }
        })
    }

    /// The first scan is what the warning waits for. Files that keep changing are rescanned
    /// over and over, and a wait for "no scan at all" can miss every gap between two rescans.
    #[gpui::test]
    async fn test_indexing_banner_goes_away_while_files_keep_changing(cx: &mut TestAppContext) {
        use futures::FutureExt as _;
        let (app_state, workspace, cx) = open_unscanned(cx).await;
        // Each rescan waits for this many scan workers, as on a machine with no time for them.
        cx.dispatcher.set_num_cpus(64);
        open_on_without_parking(Tab::All, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(picker.read_with(cx, |picker, _| picker.delegate.indexing));
        let worktree = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            project.visible_worktrees(cx).next().expect("a worktree")
        });
        let churn = keep_changing_files(&app_state, cx);
        // The main thread is busy elsewhere: the scanner finishes the first scan and goes on
        // rescanning before anything here hears of either.
        for _ in 0..10_000 {
            cx.dispatcher.tick(true);
        }
        while worktree.read_with(cx, |worktree, _| worktree.completed_scan_id()) == 0 {
            assert!(
                cx.dispatcher.tick(false),
                "the first scan is never heard of"
            );
        }
        let rescanning = |cx: &mut VisualTestContext| {
            worktree
                .read_with(cx, |worktree, _| {
                    worktree.as_local().expect("local").scan_complete()
                })
                .now_or_never()
                .is_none()
        };
        assert!(
            rescanning(cx),
            "a rescan runs when the first scan is heard of"
        );
        for _ in 0..5_000 {
            if !rescanning(cx) {
                break;
            }
            cx.dispatcher.tick(false);
        }
        assert!(
            !picker.read_with(cx, |picker, _| picker.delegate.indexing),
            "the first scan is done"
        );
        drop(churn);
    }

    /// A rescan long after the first scan brings no warning.
    #[gpui::test]
    async fn test_indexing_banner_stays_off_for_a_later_rescan(cx: &mut TestAppContext) {
        let (app_state, workspace, cx) = open_unscanned(cx).await;
        cx.run_until_parked();
        cx.dispatcher.set_num_cpus(64);
        let worktree = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            project.visible_worktrees(cx).next().expect("a worktree")
        });
        let churn = keep_changing_files(&app_state, cx);
        let mut half_done = false;
        for i in 0..200_000 {
            // As opening a file does: the scanner is asked for a path in mid-rescan.
            if i % 50 == 0 {
                worktree.update(cx, |worktree, _| {
                    let path = util::rel_path::rel_path("sub/0.rs").into();
                    drop(
                        worktree
                            .as_local()
                            .expect("local")
                            .refresh_entries_for_paths(vec![path]),
                    );
                });
            }
            cx.dispatcher.tick(false);
            half_done = worktree.read_with(cx, |worktree, _| {
                worktree.scan_id() > worktree.completed_scan_id()
            });
            if half_done {
                break;
            }
        }
        assert!(half_done, "no rescan seen half done");
        open_on_without_parking(Tab::All, &workspace, cx);
        assert!(
            !open_picker(&workspace, cx).read_with(cx, |picker, _| picker.delegate.indexing),
            "the first scan was long ago"
        );
        drop(churn);
    }

    /// The warning's icon, text and spinner share one centre line, at the default UI font size.
    #[gpui::test]
    async fn test_indexing_banner_parts_share_a_centre_line(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(cx, Tab::All, json!({ "a.rs": "" })).await;
        cx.update(|_, cx| {
            cx.update_global(|store: &mut settings::SettingsStore, cx| {
                let _ = store.set_user_settings(r#"{ "ui_font_size": 16 }"#, cx);
            });
        });
        open_picker(&workspace, cx).update(cx, |picker, cx| {
            picker.delegate.indexing = true;
            cx.notify();
        });
        cx.run_until_parked();
        let rem = cx.update(|window, _| {
            window.refresh();
            window.rem_size()
        });
        assert_eq!(rem, px(16.));
        let banner = cx.debug_bounds("zenith-se-indexing").expect("banner");
        let spinner = cx
            .debug_bounds("zenith-se-indexing-spinner")
            .expect("spinner");
        // One line of text in a banner of its least height, so the text is at the centre.
        assert_eq!(banner.size.height, px(36.));
        assert!(
            (spinner.center().y - banner.center().y).abs() <= px(1.),
            "spinner {spinner:?} in {banner:?}"
        );
        // ZBanner's own icon cannot be selected: it is drawn under the 1 px border, the 8 px
        // padding and 2 px more.
        let icon_centre = banner.top() + px(11.) + IconSize::Small.rems().to_pixels(rem) / 2.;
        assert!(
            (icon_centre - banner.center().y).abs() <= px(1.),
            "icon centre {icon_centre:?} in {banner:?}"
        );
    }

    /// A project with a fake language server that answers every workspace-symbol request with
    /// `symbols`. `project_root` is the folder opened (a folder inside `tree`, which is
    /// inserted at `tree_root`); `file` is opened so the server starts.
    async fn open_with_language_server<'a>(
        cx: &'a mut TestAppContext,
        tree_root: &str,
        tree: serde_json::Value,
        project_root: &str,
        file: &str,
        symbols: Vec<lsp::SymbolInformation>,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        &'a mut VisualTestContext,
    ) {
        open_with_slow_language_server(
            cx,
            tree_root,
            tree,
            project_root,
            file,
            symbols,
            Duration::ZERO,
        )
        .await
    }

    /// As `open_with_language_server`, but each answer comes `delay` after the request.
    async fn open_with_slow_language_server<'a>(
        cx: &'a mut TestAppContext,
        tree_root: &str,
        tree: serde_json::Value,
        project_root: &str,
        file: &str,
        symbols: Vec<lsp::SymbolInformation>,
        delay: Duration,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        &'a mut VisualTestContext,
    ) {
        let app_state = init_test(cx);
        app_state.fs.as_fake().insert_tree(tree_root, tree).await;
        let project = Project::test(app_state.fs.clone(), [project_root.as_ref()], cx).await;
        let language_registry = project.read_with(cx, |project, _| project.languages().clone());
        language_registry.add(Arc::new(language::Language::new(
            language::LanguageConfig {
                name: "Rust".into(),
                matcher: language::LanguageMatcher {
                    path_suffixes: vec!["rs".into()],
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            },
            None,
        )));
        let mut fake_servers = language_registry.register_fake_lsp(
            "Rust",
            language::FakeLspAdapter {
                capabilities: lsp::ServerCapabilities {
                    workspace_symbol_provider: Some(lsp::OneOf::Left(true)),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let _buffer = project
            .update(cx, |project, cx| {
                project.open_local_buffer_with_lsp(file, cx)
            })
            .await
            .expect("buffer opens");
        let fake_server = fake_servers.next().await.expect("language server starts");
        fake_server.set_request_handler::<lsp::WorkspaceSymbolRequest, _, _>(move |_, cx| {
            let symbols = symbols.clone();
            let executor = cx.background_executor().clone();
            async move {
                if !delay.is_zero() {
                    executor.timer(delay).await;
                }
                Ok(Some(lsp::WorkspaceSymbolResponse::Flat(symbols)))
            }
        });
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        (project, workspace, cx)
    }

    fn match_count(picker: &Entity<Picker<SearchDelegate>>, cx: &mut VisualTestContext) -> usize {
        picker.read_with(cx, |picker, _| picker.delegate.matches.len())
    }

    /// Review fix: a project opened inside a folder that a parent repository ignores
    /// (`site/.gitignore` has `plugins/`) is still the project: its symbols are kept.
    #[gpui::test]
    async fn test_symbols_are_kept_when_the_project_root_is_ignored(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open_with_language_server(
            cx,
            path!("/site"),
            json!({
                ".git": {},
                ".gitignore": "plugins/\n",
                "plugins": { "p": { "a.rs": "struct Widget;\n" } },
            }),
            path!("/site/plugins/p"),
            path!("/site/plugins/p/a.rs"),
            vec![symbol(
                "Widget",
                lsp::SymbolKind::STRUCT,
                path!("/site/plugins/p/a.rs"),
                0,
            )],
        )
        .await;
        // Non-vacuous: the root really is ignored, as the file finder's fallback assumes.
        project.read_with(cx, |project, cx| {
            let worktree = project.visible_worktrees(cx).next().expect("a worktree");
            assert!(
                worktree
                    .read(cx)
                    .root_entry()
                    .is_some_and(|entry| entry.is_ignored)
            );
        });
        open_on(Tab::Symbols, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        cx.simulate_input("Widget");
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert_eq!(match_count(&picker, cx), 1);
    }

    /// Review fix: while the language server has not answered, Enter on All does nothing
    /// (the list is not whole); once the final list is in, it opens the top row.
    #[gpui::test]
    async fn test_enter_on_all_while_searching_does_nothing(cx: &mut TestAppContext) {
        let (_project, workspace, cx) = open_with_language_server(
            cx,
            path!("/root"),
            json!({ "widget.rs": "fn helper() {}\nstruct Widget;\n" }),
            path!("/root"),
            path!("/root/widget.rs"),
            vec![symbol(
                "Widget",
                lsp::SymbolKind::STRUCT,
                path!("/root/widget.rs"),
                1,
            )],
        )
        .await;
        open_on(Tab::All, &workspace, cx);
        cx.simulate_input("widget");
        cx.run_until_parked();
        // The file is listed, the symbol is not: the server is still being waited for.
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(
                workspace.active_modal::<SearchEverywhere>(cx).is_some(),
                "Enter does nothing yet, the popup stays"
            );
            assert!(workspace.active_item(cx).is_none(), "nothing opened");
        });
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        // Nothing was stored: the answer arriving opens nothing by itself.
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
            assert!(workspace.active_item(cx).is_none());
        });
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        let editor = workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            workspace
                .active_item_as::<Editor>(cx)
                .expect("the top row opens in an editor")
        });
        editor.update(cx, |editor, cx| {
            let caret = editor
                .selections
                .all_adjusted(&editor.display_snapshot(cx))
                .into_iter()
                .next()
                .expect("one caret");
            assert_eq!(caret.start, Point::new(1, 0), "the symbol's line");
        });
    }

    /// Review fix: an Enter given while searching is dropped, not kept: switching tab and
    /// letting the search finish opens nothing.
    #[gpui::test]
    async fn test_enter_while_searching_is_dropped_on_tab_switch(cx: &mut TestAppContext) {
        let (_project, workspace, cx) = open_with_language_server(
            cx,
            path!("/root"),
            json!({ "widget.rs": "struct Widget;\n" }),
            path!("/root"),
            path!("/root/widget.rs"),
            vec![symbol(
                "Widget",
                lsp::SymbolKind::STRUCT,
                path!("/root/widget.rs"),
                0,
            )],
        )
        .await;
        open_on(Tab::All, &workspace, cx);
        cx.simulate_input("widget");
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.dispatch_action(NextTab);
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
            assert!(workspace.active_item(cx).is_none());
        });
    }

    /// A project whose language server answers "widget" after `delay`, opened on All.
    async fn open_all_with_slow_server(
        cx: &mut TestAppContext,
        delay: Duration,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (_project, workspace, cx) = open_with_slow_language_server(
            cx,
            path!("/root"),
            json!({ "widget.rs": "fn helper() {}\nstruct Widget;\n" }),
            path!("/root"),
            path!("/root/widget.rs"),
            vec![symbol(
                "Widget",
                lsp::SymbolKind::STRUCT,
                path!("/root/widget.rs"),
                1,
            )],
            delay,
        )
        .await;
        open_on(Tab::All, &workspace, cx);
        (workspace, cx)
    }

    fn searching(picker: &Entity<Picker<SearchDelegate>>, cx: &mut VisualTestContext) -> bool {
        picker.read_with(cx, |picker, _| picker.delegate.searching)
    }

    /// Review fix (timeout): a language server that is slow to answer holds Enter for at most
    /// `SYMBOL_WAIT_CAP`; then Enter opens the top row of what is listed.
    #[gpui::test]
    async fn test_enter_opens_the_top_row_after_the_symbol_wait_cap(cx: &mut TestAppContext) {
        let (workspace, cx) = open_all_with_slow_server(cx, Duration::from_secs(10)).await;
        cx.simulate_input("widget");
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
            assert!(workspace.active_item(cx).is_none(), "still within the cap");
        });
        cx.executor().advance_clock(SYMBOL_WAIT_CAP);
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        let editor = workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            workspace
                .active_item_as::<Editor>(cx)
                .expect("the top file row opens")
        });
        // The late answer finds the popup closed: nothing more opens or moves.
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            let caret = editor
                .selections
                .all_adjusted(&editor.display_snapshot(cx))
                .into_iter()
                .next()
                .expect("one caret");
            assert_eq!(caret.start.row, 0, "the file, not the symbol's line");
        });
    }

    /// Review fix (timeout): past the cap the answer still fills the list when it comes, and
    /// opens nothing by itself.
    #[gpui::test]
    async fn test_late_symbol_answer_after_the_cap_fills_the_list(cx: &mut TestAppContext) {
        let (workspace, cx) = open_all_with_slow_server(cx, Duration::from_secs(10)).await;
        let picker = open_picker(&workspace, cx);
        cx.simulate_input("widget");
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert!(searching(&picker, cx));
        cx.executor().advance_clock(SYMBOL_WAIT_CAP);
        cx.run_until_parked();
        assert!(!searching(&picker, cx), "the cap ended the wait");
        assert!(!selection(&picker, cx).1.contains(&"Class"));
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        assert!(
            selection(&picker, cx).1.contains(&"Class"),
            "the late answer"
        );
        picker.read_with(cx, |picker, _| {
            assert!(picker.delegate.symbol_cache.is_some())
        });
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
            assert!(workspace.active_item(cx).is_none());
        });
    }

    /// Review fix (timeout): the cap of an old query never ends the wait of the new one.
    #[gpui::test]
    async fn test_symbol_wait_cap_of_an_old_query_leaves_a_new_search_waiting(
        cx: &mut TestAppContext,
    ) {
        let (workspace, cx) = open_all_with_slow_server(cx, Duration::from_secs(60)).await;
        let picker = open_picker(&workspace, cx);
        cx.simulate_input("widget");
        cx.run_until_parked();
        cx.executor()
            .advance_clock(SYMBOL_WAIT_CAP - Duration::from_millis(500));
        cx.run_until_parked();
        cx.simulate_input("x");
        cx.run_until_parked();
        // Past the first query's cap, before the second's.
        cx.executor().advance_clock(Duration::from_millis(1000));
        cx.run_until_parked();
        assert!(
            searching(&picker, cx),
            "the new query is still being waited for"
        );
        cx.executor().advance_clock(SYMBOL_WAIT_CAP);
        cx.run_until_parked();
        assert!(!searching(&picker, cx), "its own cap ends it");
    }

    /// Review fix (filter): with Classes and Symbols unticked the language server is not asked
    /// and Enter does not wait for it.
    #[gpui::test]
    async fn test_enter_does_not_wait_when_no_symbol_group_is_shown(cx: &mut TestAppContext) {
        let (workspace, cx) = open_all_with_slow_server(cx, Duration::from_secs(60)).await;
        let picker = open_picker(&workspace, cx);
        picker.update(cx, |picker, _| {
            picker.delegate.all_filter.classes = false;
            picker.delegate.all_filter.symbols = false;
        });
        cx.simulate_input("widget");
        cx.run_until_parked();
        assert!(!searching(&picker, cx));
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            assert!(workspace.active_item_as::<Editor>(cx).is_some());
        });
    }

    /// Review fix: symbols dropped while the files were still being read (cached as absent)
    /// come back when the scan finishes, because the scan's search asks the server again.
    #[gpui::test]
    async fn test_scan_finish_asks_the_language_server_again(cx: &mut TestAppContext) {
        let (_project, workspace, cx) = open_with_language_server(
            cx,
            path!("/root"),
            json!({ "widget.rs": "struct Widget;\n" }),
            path!("/root"),
            path!("/root/widget.rs"),
            vec![symbol(
                "Widget",
                lsp::SymbolKind::STRUCT,
                path!("/root/widget.rs"),
                0,
            )],
        )
        .await;
        open_on(Tab::All, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        cx.simulate_input("widget");
        cx.run_until_parked();
        let has_symbol = |cx: &mut VisualTestContext| selection(&picker, cx).1.contains(&"Class");
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert!(has_symbol(cx), "the server answers");
        // An answer given while the scan was still running: nothing known yet.
        picker.update_in(cx, |picker, window, cx| {
            picker.delegate.symbol_cache = Some(SymbolCache {
                query: "widget".into(),
                symbols: Vec::new(),
                matches: Vec::new(),
            });
            picker.refresh(window, cx);
        });
        cx.run_until_parked();
        assert!(!has_symbol(cx), "the stale answer is used");
        workspace.update_in(cx, |workspace, window, cx| {
            let modal = workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open");
            modal.update(cx, |modal, cx| {
                modal.watch_scans(vec![std::future::ready(())], window, cx)
            });
        });
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert!(has_symbol(cx), "the scan's search asked again");
    }

    /// Review fix: the scan finishing does not search again on the Recent popups (the pick
    /// would jump back to the top).
    #[gpui::test]
    async fn test_scan_finish_leaves_the_recent_popup_alone(cx: &mut TestAppContext) {
        let (workspace, cx) = open_with_tab_bound(cx, Tab::Recent, json!({ "a.rs": "" })).await;
        let picker = open_picker(&workspace, cx);
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            project
                .visible_worktrees(cx)
                .next()
                .expect("a worktree")
                .read(cx)
                .id()
        });
        // A recent file appears after the popup was opened: only a new search would list it.
        picker.update(cx, |picker, _| {
            picker.delegate.recent_files = vec![ProjectPath {
                worktree_id,
                path: util::rel_path::rel_path("a.rs").into(),
            }];
        });
        workspace.update_in(cx, |workspace, window, cx| {
            let modal = workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open");
            modal.update(cx, |modal, cx| {
                modal.watch_scans(vec![std::future::ready(())], window, cx)
            });
        });
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            assert!(!picker.delegate.indexing, "the warning is gone");
        });
        assert_eq!(match_count(&picker, cx), 0, "no new search on Recent Files");
    }

    /// `esc` shows while the query is empty; once there is text an x clears it.
    #[gpui::test]
    async fn test_clear_button_empties_the_query(cx: &mut TestAppContext) {
        let (workspace, cx) = open_empty(cx, Tab::All).await;
        let picker = open_picker(&workspace, cx);
        assert!(
            cx.debug_bounds("zenith-se-esc").is_some(),
            "esc while empty"
        );
        assert!(cx.debug_bounds("zenith-se-clear").is_none());

        cx.simulate_input("abc");
        cx.run_until_parked();
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), "abc"));
        assert!(
            cx.debug_bounds("zenith-se-esc").is_none(),
            "no esc with text"
        );
        let clear = cx.debug_bounds("zenith-se-clear").expect("clear button");

        cx.simulate_click(clear.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), ""));
        assert!(cx.debug_bounds("zenith-se-esc").is_some(), "esc is back");
        assert!(cx.debug_bounds("zenith-se-clear").is_none());
    }

    /// The window behind the popup is dimmed while it is open (the modal layer paints the
    /// scrim from `fade_out_background`; it has no element id of its own).
    #[gpui::test]
    async fn test_dim_present(cx: &mut TestAppContext) {
        let (workspace, cx) = open_empty(cx, Tab::All).await;
        workspace.update(cx, |workspace, cx| {
            let modal = workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open");
            assert!(modal.read(cx).fade_out_background());
        });
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
        });
    }

    #[gpui::test]
    async fn test_recent_locations_lists_places_visited_newest_first(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        let text = (0..30)
            .map(|row| format!("line {row}\n"))
            .collect::<String>();
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "main.rs": text }))
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let editor = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    std::path::PathBuf::from(path!("/root/main.rs")),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        // Each jump records the place it leaves: row 0, then row 10; row 20 is where it ends.
        for row in [10, 20] {
            editor.update_in(cx, |editor, window, cx| {
                editor.go_to_singleton_buffer_range(
                    Point::new(row, 0)..Point::new(row, 0),
                    window,
                    cx,
                )
            });
        }

        open_on(Tab::Locations, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            let labels = picker
                .delegate
                .matches
                .iter()
                .filter_map(|search_match| match search_match {
                    SearchMatch::Location { label, .. } => Some(label.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(labels, ["main.rs:21", "main.rs:11", "main.rs:1"]);
            // Each place shows its line of code, as in PhpStorm.
            let snippets = picker
                .delegate
                .recent_locations
                .iter()
                .map(|location| location.snippet.as_deref().map(str::to_string))
                .collect::<Vec<_>>();
            assert_eq!(
                snippets,
                [
                    Some("line 20".into()),
                    Some("line 10".into()),
                    Some("line 0".into())
                ]
            );
        });
        assert!(cx.debug_bounds("zenith-location-snippet").is_some());

        // Picking the older place jumps back to it.
        cx.dispatch_action(menu::SelectNext);
        cx.dispatch_action(menu::SelectNext);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            let head = editor
                .selections
                .newest::<Point>(&editor.display_snapshot(cx))
                .head();
            assert_eq!(head.row, 0);
        });
    }

    #[gpui::test]
    async fn test_recent_locations_after_only_opening_files(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "a.rs": "a\n", "b.rs": "b\n" }))
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        for name in ["a.rs", "b.rs"] {
            workspace
                .update_in(cx, |workspace, window, cx| {
                    workspace.open_abs_path(
                        std::path::PathBuf::from(path!("/root")).join(name),
                        workspace::OpenOptions::default(),
                        window,
                        cx,
                    )
                })
                .await
                .expect("file opens");
        }
        open_on(Tab::Locations, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            let labels = picker
                .delegate
                .matches
                .iter()
                .filter_map(|m| match m {
                    SearchMatch::Location { label, .. } => Some(label.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(labels, ["b.rs:1", "a.rs:1"]);
        });

        // A place in a file no longer open reads its line from disk.
        picker.update(cx, |picker, _| {
            for location in &mut picker.delegate.recent_locations {
                location.snippet = None;
            }
        });
        let modal = workspace.read_with(cx, |workspace, cx| {
            workspace.active_modal::<SearchEverywhere>(cx).unwrap()
        });
        modal.update(cx, |modal, cx| modal.load_closed_file_snippets(cx));
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            let snippets = picker
                .delegate
                .recent_locations
                .iter()
                .map(|location| location.snippet.as_deref().map(str::to_string))
                .collect::<Vec<_>>();
            assert_eq!(snippets, [Some("b".into()), Some("a".into())]);
        });
    }

    actions!(zenith_search_test, [ToggleReader]);

    /// Reads its workspace in `icon`, like the terminal panel does.
    struct WorkspaceReadingPanel {
        workspace: WeakEntity<Workspace>,
        focus_handle: FocusHandle,
    }

    impl EventEmitter<workspace::dock::PanelEvent> for WorkspaceReadingPanel {}

    impl Focusable for WorkspaceReadingPanel {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus_handle.clone()
        }
    }

    impl Render for WorkspaceReadingPanel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl workspace::dock::Panel for WorkspaceReadingPanel {
        fn persistent_name() -> &'static str {
            "WorkspaceReadingPanel"
        }
        fn panel_key() -> &'static str {
            "WorkspaceReadingPanel"
        }
        fn position(&self, _: &Window, _: &App) -> workspace::dock::DockPosition {
            workspace::dock::DockPosition::Bottom
        }
        fn position_is_valid(&self, _: workspace::dock::DockPosition) -> bool {
            true
        }
        fn set_position(
            &mut self,
            _: workspace::dock::DockPosition,
            _: &mut Window,
            _: &mut Context<Self>,
        ) {
        }
        fn default_size(&self, _: &Window, _: &App) -> Pixels {
            px(300.)
        }
        fn icon(&self, _: &Window, cx: &App) -> Option<IconName> {
            let workspace = self.workspace.upgrade()?;
            workspace.read(cx);
            Some(IconName::Terminal)
        }
        fn icon_tooltip(&self, _: &Window, _: &App) -> Option<&'static str> {
            Some("Reader")
        }
        fn toggle_action(&self) -> Box<dyn Action> {
            ToggleReader.boxed_clone()
        }
        fn activation_priority(&self) -> u32 {
            99
        }
    }

    #[gpui::test]
    async fn test_opens_with_a_panel_that_reads_the_workspace(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        workspace.update_in(cx, |workspace, window, cx| {
            let weak_workspace = cx.entity().downgrade();
            let panel = cx.new(|cx| WorkspaceReadingPanel {
                workspace: weak_workspace,
                focus_handle: cx.focus_handle(),
            });
            workspace.add_panel(panel, window, cx);
        });

        open_on(Tab::Locations, &workspace, cx);
        workspace.update(cx, |workspace, cx| {
            let modal = workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("Search Everywhere is open");
            assert!(
                modal
                    .read(cx)
                    .picker
                    .read(cx)
                    .delegate
                    .tool_windows
                    .iter()
                    .any(|tool_window| tool_window.name.as_ref() == "Reader")
            );
        });
    }

    /// Opens `workspace_with_recent_files` with the test panel as a tool window.
    async fn recent_with_a_panel(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        workspace.update_in(cx, |workspace, window, cx| {
            let weak_workspace = cx.entity().downgrade();
            let panel = cx.new(|cx| WorkspaceReadingPanel {
                workspace: weak_workspace,
                focus_handle: cx.focus_handle(),
            });
            workspace.add_panel(panel, window, cx);
        });
        (workspace, cx)
    }

    /// What the Recent list shows, row by row.
    fn recent_rows(
        picker: &Entity<Picker<SearchDelegate>>,
        cx: &mut VisualTestContext,
    ) -> Vec<String> {
        picker.read_with(cx, |picker, _| {
            picker
                .delegate
                .matches
                .iter()
                .map(|row| match row {
                    SearchMatch::Header { kind, .. } => format!("# {kind}"),
                    SearchMatch::File { label, .. } => format!("file {label}"),
                    SearchMatch::ToolWindow(ix) => {
                        format!("tool {}", picker.delegate.tool_windows[*ix].name)
                    }
                    SearchMatch::Action(_)
                    | SearchMatch::Symbol(_)
                    | SearchMatch::Location { .. } => "other".to_string(),
                })
                .collect()
        })
    }

    #[gpui::test]
    async fn test_recent_lists_tool_windows_below_files(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert_eq!(
            recent_rows(&picker, cx),
            [
                "# Recent files".to_string(),
                format!("file {}", path!("src/lib.rs")),
                format!("file {}", path!("src/main.rs")),
                "# Tool windows".to_string(),
                "tool Reader".to_string(),
            ]
        );
        // The pick never rests on a heading.
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.selected_ix, 1));
        // A query that matches no tool window hides the section and its heading.
        cx.simulate_input("main");
        cx.run_until_parked();
        assert_eq!(
            recent_rows(&picker, cx),
            [
                "# Recent files".to_string(),
                format!("file {}", path!("src/main.rs")),
            ]
        );
        // And one that matches only a tool window hides the files'.
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("reader", window, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            recent_rows(&picker, cx),
            ["# Tool windows".to_string(), "tool Reader".to_string()]
        );
    }

    /// A workspace with `main.rs` and `lib.rs` on disk, `opened` of them opened, and the test
    /// panel as a tool window. Counts the times the panel's toggle arrives.
    async fn switcher_workspace<'a>(
        cx: &'a mut TestAppContext,
        opened: &[&str],
    ) -> (
        Entity<Workspace>,
        Rc<RefCell<usize>>,
        &'a mut VisualTestContext,
    ) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({ "src": { "main.rs": "", "lib.rs": "" } }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        for file in opened {
            workspace
                .update_in(cx, |workspace, window, cx| {
                    let path = ProjectPath {
                        worktree_id,
                        path: RelPath::from_unix_str(file).unwrap().into(),
                    };
                    workspace.open_path(path, None, true, window, cx)
                })
                .await
                .unwrap();
        }
        let toggled = Rc::new(RefCell::new(0));
        workspace.update_in(cx, |workspace, window, cx| {
            let weak_workspace = cx.entity().downgrade();
            let panel = cx.new(|cx| WorkspaceReadingPanel {
                workspace: weak_workspace,
                focus_handle: cx.focus_handle(),
            });
            workspace.add_panel(panel, window, cx);
            let toggled = toggled.clone();
            workspace.register_action(move |_, _: &ToggleReader, _, _| {
                *toggled.borrow_mut() += 1;
            });
        });
        (workspace, toggled, cx)
    }

    /// ⌃Tab then letting go of ⌃ never toggles a panel: with no second file the pick is the
    /// first file, and with no file at all the popup just closes.
    #[gpui::test]
    async fn test_switcher_with_no_files_closes_without_toggling_a_panel(cx: &mut TestAppContext) {
        let (workspace, toggled, cx) = switcher_workspace(cx, &[]).await;
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        assert_eq!(
            recent_rows(&picker, cx),
            ["# Tool windows".to_string(), "tool Reader".to_string()]
        );
        cx.simulate_modifiers_change(gpui::Modifiers::default());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
        });
        assert_eq!(*toggled.borrow(), 0, "no panel toggled");
    }

    #[gpui::test]
    async fn test_switcher_with_one_file_picks_that_file(cx: &mut TestAppContext) {
        let (workspace, toggled, cx) = switcher_workspace(cx, &["src/main.rs"]).await;
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(matches!(
                picker.delegate.matches.get(picker.delegate.selected_ix),
                Some(SearchMatch::File { .. })
            ));
        });
        cx.simulate_modifiers_change(gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*toggled.borrow(), 0, "no panel toggled");
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let opened = workspace
                .active_item(cx)
                .and_then(|item| item.project_path(cx));
            assert_eq!(
                opened.map(|path| path.path.as_unix_str().to_string()),
                Some("src/main.rs".to_string())
            );
        });
    }

    #[gpui::test]
    async fn test_switcher_with_two_files_picks_the_previous_one(cx: &mut TestAppContext) {
        let (workspace, toggled, cx) = switcher_workspace(cx, &["src/main.rs", "src/lib.rs"]).await;
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(matches!(
                picker.delegate.matches.get(picker.delegate.selected_ix),
                Some(SearchMatch::File { label, .. }) if label.as_ref() == path!("src/main.rs")
            ));
        });
        cx.simulate_modifiers_change(gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*toggled.borrow(), 0, "no panel toggled");
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let opened = workspace
                .active_item(cx)
                .and_then(|item| item.project_path(cx));
            assert_eq!(
                opened.map(|path| path.path.as_unix_str().to_string()),
                Some("src/main.rs".to_string())
            );
        });
    }

    /// ⌃Tab picks the file before the current one: never a heading or a tool window, and the
    /// pick survives the tool windows joining the list a moment later.
    #[gpui::test]
    async fn test_switcher_picks_the_previous_file_not_a_heading(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        assert_eq!(recent_rows(&picker, cx).len(), 5, "tool windows joined");
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.selected_ix, 2);
            assert!(matches!(
                picker.delegate.matches.get(2),
                Some(SearchMatch::File { label, .. }) if label.as_ref() == path!("src/main.rs")
            ));
        });
    }

    #[gpui::test]
    async fn test_recent_tool_window_row_confirms_its_toggle(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        // Count the times the test panel's toggle arrives.
        let toggled = Rc::new(RefCell::new(0));
        cx.update(|_, cx| {
            let toggled = toggled.clone();
            cx.on_action(move |_: &ToggleReader, _| *toggled.borrow_mut() += 1);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("reader", window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
        });
        assert_eq!(*toggled.borrow(), 1);
    }

    /// The toggle reaches the workspace's own action handler, not just a global one: the popup
    /// gives focus back to where it came from before dispatching.
    #[gpui::test]
    async fn test_recent_tool_window_toggle_reaches_the_workspace(cx: &mut TestAppContext) {
        let (workspace, toggled, cx) = switcher_workspace(cx, &["src/main.rs"]).await;
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("reader", window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        assert_eq!(*toggled.borrow(), 1, "the workspace handled the toggle");
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
        });
    }

    /// An edited file's row says "Edited" to assistive technology, an agent's "Agent changed";
    /// a tool window with a key names it, and one without says nothing.
    #[gpui::test]
    async fn test_recent_rows_describe_their_tags_and_keys(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        let editor = workspace.read_with(cx, |workspace, cx| {
            workspace.active_item_as::<Editor>(cx).unwrap()
        });
        editor.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));
        cx.run_until_parked();
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        let describe = |cx: &mut VisualTestContext| {
            picker.update_in(cx, |picker, window, cx| {
                let delegate = &picker.delegate;
                delegate
                    .matches
                    .iter()
                    .map(|row| match row {
                        SearchMatch::File { .. } => delegate
                            .recent_tag(row, cx)
                            .map(|tag| tag.description().to_string()),
                        SearchMatch::ToolWindow(ix) => delegate
                            .tool_window_description(*ix, window, cx)
                            .map(|text| text.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        // Rows: heading, lib.rs (edited), main.rs, heading, Reader (no key yet).
        assert_eq!(
            describe(cx),
            [None, Some("Edited".to_string()), None, None, None]
        );
        cx.update(|_, cx| cx.bind_keys([gpui::KeyBinding::new("cmd-9", ToggleReader, None)]));
        let described = describe(cx);
        assert!(
            described[4]
                .as_deref()
                .is_some_and(|text| text.starts_with("Toggle shortcut ") && text.len() > 16),
            "{described:?}"
        );
        // The agent's tag wins.
        let buffer_id = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
            let main = ProjectPath {
                worktree_id,
                path: RelPath::from_unix_str("src/lib.rs").unwrap().into(),
            };
            project
                .get_open_buffer(&main, cx)
                .unwrap()
                .read(cx)
                .remote_id()
        });
        picker.update(cx, |picker, _| {
            picker.delegate.agent_buffers.insert(buffer_id)
        });
        assert_eq!(describe(cx)[1], Some("Agent changed".to_string()));
    }

    /// The Edited list has an action, so the switch is reachable without a pointer.
    #[gpui::test]
    async fn test_toggle_edited_only_action_flips_the_mode(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| assert!(!picker.delegate.edited_only));
        cx.dispatch_action(ToggleEditedOnly);
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| assert!(picker.delegate.edited_only));
        assert_eq!(
            recent_rows(&picker, cx).first().map(String::as_str),
            None,
            "nothing was edited"
        );
        cx.dispatch_action(ToggleEditedOnly);
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| assert!(!picker.delegate.edited_only));
    }

    /// A click on any part of the popup that is not a control (the drag header, the title)
    /// leaves the keyboard with the query: typing still lands in it and no popup-wide handle
    /// takes the focus.
    #[gpui::test]
    async fn test_click_on_popup_chrome_keeps_the_query_focused(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        for (tab, targets) in [
            (Tab::All, &["zenith-popup-drag", "zenith-popup-footer"][..]),
            (
                Tab::Recent,
                &["zenith-recent-title", "zenith-popup-footer"][..],
            ),
        ] {
            open_on(tab, &workspace, cx);
            let picker = open_picker(&workspace, cx);
            let modal =
                workspace.update(cx, |w, cx| w.active_modal::<SearchEverywhere>(cx).unwrap());
            let scope = modal.read_with(cx, |modal, _| modal.scope.clone());
            let filter = picker.read_with(cx, |picker, cx| picker.focus_handle(cx));
            for (target, button) in targets.iter().flat_map(|target| {
                [
                    gpui::MouseButton::Left,
                    gpui::MouseButton::Right,
                    gpui::MouseButton::Middle,
                ]
                .map(|button| (target, button))
            }) {
                let bounds = cx.debug_bounds(target).expect("painted");
                cx.simulate_mouse_down(bounds.center(), button, gpui::Modifiers::none());
                cx.run_until_parked();
                let focused = cx.update(|window, cx| window.focused(cx));
                assert_ne!(
                    focused,
                    Some(scope.clone()),
                    "{tab:?} {target} {button:?}: scope took focus"
                );
                cx.simulate_input("x");
                let query = picker.read_with(cx, |picker, cx| picker.query(cx));
                assert!(
                    query.ends_with('x'),
                    "{tab:?} {target} {button:?}: typed into {query:?}"
                );
                assert_eq!(
                    cx.update(|window, cx| window.focused(cx)),
                    Some(filter.clone())
                );
            }
            workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        }
    }

    /// ⌃Tab, a click on the switch, then letting go of ⌃ opens the pick: the Enter goes to
    /// the query, not to the focused segment (which would flip the mode).
    #[gpui::test]
    async fn test_switcher_release_after_focusing_the_switch_opens_the_pick(
        cx: &mut TestAppContext,
    ) {
        let (workspace, _toggled, cx) =
            switcher_workspace(cx, &["src/main.rs", "src/lib.rs"]).await;
        cx.update(|_, cx| {
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        // Focus the switch (a click on a segment does the same).
        cx.simulate_keystrokes("tab");
        let picker = open_picker(&workspace, cx);
        let filter = picker.read_with(cx, |picker, cx| picker.focus_handle(cx));
        cx.update(|window, _| assert!(!filter.is_focused(window), "the switch has focus"));
        // It is a segment: only one answers the arrows by switching the mode.
        cx.simulate_keystrokes("right");
        picker.read_with(cx, |picker, _| assert!(picker.delegate.edited_only));
        cx.simulate_keystrokes("left");
        // Each switch searched again, so the pick is whatever the list picked last.
        let picked = picker.read_with(cx, |picker, _| {
            assert!(!picker.delegate.edited_only);
            match picker.delegate.matches.get(picker.delegate.selected_ix) {
                Some(SearchMatch::File { label, .. }) => label.to_string(),
                _ => panic!("a file is picked"),
            }
        });
        cx.simulate_modifiers_change(gpui::Modifiers::default());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            let opened = workspace
                .active_item(cx)
                .and_then(|item| item.project_path(cx));
            assert_eq!(
                opened.map(|path| path.path.as_unix_str().to_string()),
                Some(picked.replace('\\', "/"))
            );
        });
        picker.read_with(cx, |picker, _| assert!(!picker.delegate.edited_only));
    }

    /// A tool window without a key has no keycap; one with a key shows it. Never an action id.
    #[gpui::test]
    async fn test_recent_tool_window_keycap_only_when_bound(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        // Rows: header, lib.rs, main.rs, header, Reader.
        assert!(cx.debug_bounds("zenith-se-row-4").is_some(), "tool row");
        assert!(
            cx.debug_bounds("zenith-se-end-4").is_none(),
            "unbound: no keycap"
        );
        cx.update(|_, cx| cx.bind_keys([gpui::KeyBinding::new("cmd-9", ToggleReader, None)]));
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        open_on(Tab::Recent, &workspace, cx);
        assert!(
            cx.debug_bounds("zenith-se-end-4").is_some(),
            "bound: keycap"
        );
    }

    #[gpui::test]
    async fn test_recent_rows_are_32px(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        for row in ["zenith-se-row-1", "zenith-se-row-4"] {
            let bounds = cx.debug_bounds(row).expect("row painted");
            assert_eq!(bounds.size.height, px(32.), "{row}");
        }
    }

    #[gpui::test]
    async fn test_cmd_e_again_switches_to_edited(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        let editor = workspace.read_with(cx, |workspace, cx| {
            workspace.active_item_as::<Editor>(cx).unwrap()
        });
        editor.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| assert!(!picker.delegate.edited_only));
        open_on(Tab::Recent, &workspace, cx);
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
        });
        picker.read_with(cx, |picker, _| assert!(picker.delegate.edited_only));
        assert_eq!(
            recent_rows(&picker, cx),
            [
                "# Recently edited files".to_string(),
                format!("file {}", path!("src/lib.rs")),
            ]
        );
        open_on(Tab::Recent, &workspace, cx);
        picker.read_with(cx, |picker, _| assert!(!picker.delegate.edited_only));
    }

    /// Tab walks filter -> Opened | Edited switch -> filter, Shift-Tab the other way, with the
    /// base keymap's context-less `tab: menu::SelectNext` loaded: it must not step the list.
    #[gpui::test]
    async fn test_recent_tab_walks_filter_and_switch_with_the_real_keymap(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        cx.update(|_, cx| {
            cx.bind_keys([
                gpui::KeyBinding::new("tab", menu::SelectNext, None),
                gpui::KeyBinding::new("shift-tab", menu::SelectPrevious, None),
            ]);
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        let filter = picker.read_with(cx, |picker, cx| picker.focus_handle(cx));
        // The filter is not a tab stop: the switch is the only one, so the walk is explicit.
        assert!(!filter.tab_stop);
        let modal = workspace.update(cx, |w, cx| w.active_modal::<SearchEverywhere>(cx).unwrap());
        let scope = modal.read_with(cx, |modal, _| modal.scope.clone());
        let focused = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
        let selected = |cx: &mut VisualTestContext| {
            picker.read_with(cx, |picker, _| picker.delegate.selected_ix)
        };
        assert_eq!(focused(cx), Some(filter.clone()), "filter first");
        let row = selected(cx);
        cx.simulate_keystrokes("tab");
        let switch = focused(cx).expect("something is focused");
        assert_ne!(
            Some(switch.clone()),
            Some(filter.clone()),
            "Tab leaves the filter"
        );
        assert_ne!(switch, scope, "on a control, not the popup");
        cx.update(|window, cx| assert!(scope.contains_focused(window, cx), "still inside"));
        assert_eq!(selected(cx), row, "Tab did not step the list");
        cx.simulate_keystrokes("tab");
        assert_eq!(focused(cx), Some(filter.clone()), "back to the filter");
        assert_eq!(selected(cx), row);
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focused(cx), Some(switch), "Shift-Tab goes to the switch");
        assert_eq!(selected(cx), row);
        // The arrows switch the mode from the switch.
        cx.simulate_keystrokes("right");
        picker.read_with(cx, |picker, _| assert!(picker.delegate.edited_only));
        cx.simulate_keystrokes("left");
        picker.read_with(cx, |picker, _| assert!(!picker.delegate.edited_only));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focused(cx), Some(filter), "Shift-Tab back to the filter");
        assert_eq!(selected(cx), row);
    }

    #[gpui::test]
    async fn test_edited_tag_on_changed_buffer(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        let editor = workspace.read_with(cx, |workspace, cx| {
            workspace.active_item_as::<Editor>(cx).unwrap()
        });
        let (lib, main) = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
            let path = |file: &str| ProjectPath {
                worktree_id,
                path: RelPath::from_unix_str(file).unwrap().into(),
            };
            (path("src/lib.rs"), path("src/main.rs"))
        });
        workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            assert!(!is_edited(project, &lib, cx), "untouched");
        });
        editor.update_in(cx, |editor, window, cx| editor.insert("x", window, cx));
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            assert!(is_edited(project, &lib, cx));
            assert!(!is_edited(project, &main, cx));
        });
        // Row 1 is lib.rs (edited), row 2 main.rs (not): the tag is painted on the first only.
        open_on(Tab::Recent, &workspace, cx);
        assert!(cx.debug_bounds("zenith-se-tag-edited").is_some());
        assert!(cx.debug_bounds("zenith-se-end-1").is_some());
        assert!(cx.debug_bounds("zenith-se-end-2").is_none());
        // The agent's tag wins over "edited" on a file in the review set.
        let picker = open_picker(&workspace, cx);
        let buffer_id = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project().read(cx);
            project
                .get_open_buffer(&main, cx)
                .unwrap()
                .read(cx)
                .remote_id()
        });
        picker.update_in(cx, |picker, window, cx| {
            picker.delegate.agent_buffers.insert(buffer_id);
            picker.refresh(window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-se-tag-agent").is_some());
    }

    /// The source `set_agent_buffers_source` is given in the test below: one project, one buffer.
    static AGENT_PENDING: std::sync::OnceLock<(gpui::EntityId, text::BufferId)> =
        std::sync::OnceLock::new();

    fn test_agent_source(project_id: gpui::EntityId, _: &App) -> HashSet<text::BufferId> {
        AGENT_PENDING
            .get()
            .filter(|(project, _)| *project == project_id)
            .map(|(_, buffer)| *buffer)
            .into_iter()
            .collect()
    }

    /// The tag's source is installed from outside: the popup reads it for its project when it
    /// opens, and tags that file "agent".
    #[gpui::test]
    async fn test_agent_tag_from_source(cx: &mut TestAppContext) {
        let (workspace, _, _, cx) = workspace_with_files(
            cx,
            json!({ "a.php": "<?php echo 1;\n", "b.php": "<?php echo 2;\n" }),
            &["a.php", "b.php"],
        )
        .await;
        // Nothing installed: nothing is tagged.
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(picker.delegate.agent_buffers.is_empty())
        });
        assert!(cx.debug_bounds("zenith-se-tag-agent").is_none());
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));

        let (project_id, buffer_id) = workspace.read_with(cx, |workspace, cx| {
            let project = workspace.project();
            let path = workspace
                .recent_navigation_history(None, cx)
                .into_iter()
                .map(|(path, _)| path)
                .find(|path| path.path.as_unix_str() == "a.php")
                .expect("a.php");
            let buffer = project.read(cx).get_open_buffer(&path, cx).expect("open");
            (project.entity_id(), buffer.read(cx).remote_id())
        });
        AGENT_PENDING.set((project_id, buffer_id)).unwrap();
        cx.update(|_, cx| set_agent_buffers_source(test_agent_source, cx));
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.agent_buffers, HashSet::from([buffer_id]));
        });
        assert!(cx.debug_bounds("zenith-se-tag-agent").is_some());
    }

    /// Recent Locations wears Recent Files' footer: the board's 34 px band of hints with no
    /// path line, and only the keys that apply (no "remove from list").
    #[gpui::test]
    async fn test_recent_locations_footer_is_the_hint_strip(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        cx.update(|_, cx| {
            cx.bind_keys(KeymapFile::load_panic_on_failure(
                r#"[{ "context": "Picker > Editor", "bindings": { "alt-enter": "menu::SecondaryConfirm", "escape": "menu::Cancel" } }]"#,
                cx,
            ));
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Locations, &workspace, cx);
        let card = cx.debug_bounds("zenith-popup-drag").expect("card");
        let footer = cx.debug_bounds("zenith-popup-footer").expect("footer");
        assert_eq!(footer.size.height, se_view::RECENT_FOOTER_HEIGHT);
        assert_eq!(footer.size.width, card.size.width);
        for hint in [
            "zenith-se-hint-navigate",
            "zenith-se-hint-open",
            "zenith-se-hint-split",
            "zenith-se-hint-close",
        ] {
            assert!(cx.debug_bounds(hint).is_some(), "{hint}");
        }
        assert!(cx.debug_bounds("zenith-se-hint-remove").is_none());
    }

    /// A workspace over `tree` with `files` opened in order (each stays open).
    async fn workspace_with_files<'a>(
        cx: &'a mut TestAppContext,
        tree: serde_json::Value,
        files: &[&str],
    ) -> (
        Entity<Workspace>,
        WorktreeId,
        Vec<Box<dyn workspace::item::ItemHandle>>,
        &'a mut VisualTestContext,
    ) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), tree)
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        let mut items = Vec::new();
        for file in files {
            items.push(open_file(&workspace, worktree_id, file, cx).await);
        }
        (workspace, worktree_id, items, cx)
    }

    async fn open_file(
        workspace: &Entity<Workspace>,
        worktree_id: WorktreeId,
        file: &str,
        cx: &mut VisualTestContext,
    ) -> Box<dyn workspace::item::ItemHandle> {
        workspace
            .update_in(cx, |workspace, window, cx| {
                let path = ProjectPath {
                    worktree_id,
                    path: RelPath::from_unix_str(file).unwrap().into(),
                };
                workspace.open_path(path, None, true, window, cx)
            })
            .await
            .unwrap()
    }

    fn close_file(
        workspace: &Entity<Workspace>,
        item: &dyn workspace::item::ItemHandle,
        cx: &mut VisualTestContext,
    ) {
        let pane = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
        let id = item.item_id();
        pane.update_in(cx, |pane, window, cx| {
            pane.close_item_by_id(id, workspace::SaveIntent::Skip, window, cx)
        })
        .detach();
        cx.run_until_parked();
    }

    /// Picks the row listing `file` (as its label ends).
    fn pick_file(picker: &Entity<Picker<SearchDelegate>>, file: &str, cx: &mut VisualTestContext) {
        let ix = picker.read_with(cx, |picker, _| {
            picker
                .delegate
                .matches
                .iter()
                .position(
                    |row| matches!(row, SearchMatch::File { label, .. } if label.ends_with(file)),
                )
                .unwrap_or_else(|| panic!("{file} is not listed"))
        });
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(ix, None, true, window, cx)
        });
        cx.run_until_parked();
    }

    /// Lets the preview's debounce pass and the load finish.
    fn rest(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(PREVIEW_DEBOUNCE * 2);
        cx.run_until_parked();
    }

    fn modal_of(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<SearchEverywhere> {
        workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open")
        })
    }

    #[gpui::test]
    async fn test_remove_from_recent_drops_the_file(cx: &mut TestAppContext) {
        let (workspace, _, items, cx) = workspace_with_files(
            cx,
            json!({ "a.php": "<?php\n", "b.php": "<?php\n" }),
            &["a.php", "b.php"],
        )
        .await;
        cx.update(|_, cx| {
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        // a.php is closed: only the navigation history still lists it.
        close_file(&workspace, items[0].as_ref(), cx);
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        let listed = |picker: &Entity<Picker<SearchDelegate>>, cx: &mut VisualTestContext| {
            recent_rows(picker, cx)
                .iter()
                .any(|row| row.ends_with("a.php"))
        };
        assert!(listed(&picker, cx), "a.php is a recent file");
        pick_file(&picker, "a.php", cx);
        cx.simulate_keystrokes("secondary-backspace");
        cx.run_until_parked();
        assert!(!listed(&picker, cx), "removed from the open list");

        // The pick stays where it was, on a row.
        picker.read_with(cx, |picker, _| {
            assert!(matches!(
                picker.delegate.matches.get(picker.delegate.selected_ix),
                Some(SearchMatch::File { .. })
            ));
        });
        // Closed and reopened, it is still gone.
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(!listed(&picker, cx), "gone for good");
        // Used again, it is a recent file again.
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        let worktree_id = workspace.read_with(cx, |w, cx| {
            w.project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        let again = open_file(&workspace, worktree_id, "a.php", cx).await;
        close_file(&workspace, again.as_ref(), cx);
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(listed(&picker, cx), "opened again, listed again");
    }

    /// With a tool window picked, ⌘⌫ removes nothing and keeps its meaning in the filter
    /// (the editor's delete to line start).
    #[gpui::test]
    async fn test_remove_from_recent_leaves_cmd_backspace_to_the_filter(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        cx.update(|_, cx| {
            cx.bind_keys(KeymapFile::load_panic_on_failure(
                r#"[{ "context": "Editor", "bindings": { "secondary-backspace": "editor::DeleteToBeginningOfLine" } }]"#,
                cx,
            ));
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        // Only the tool window matches, and it is the pick.
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("reader", window, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            recent_rows(&picker, cx),
            ["# Tool windows".to_string(), "tool Reader".to_string()]
        );
        cx.simulate_keystrokes("secondary-backspace");
        cx.run_until_parked();
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), ""));
    }

    /// R1: with text in the filter, ⌘⌫ keeps its macOS meaning (it clears the filter); the
    /// file is removed only from an empty filter, and the footer offers "remove" only then.
    #[gpui::test]
    async fn test_remove_from_recent_with_a_filter_clears_the_filter_instead(
        cx: &mut TestAppContext,
    ) {
        let (workspace, _, _, cx) = workspace_with_files(
            cx,
            json!({ "a.php": "<?php\n", "b.php": "<?php\n" }),
            &["a.php", "b.php"],
        )
        .await;
        cx.update(|_, cx| {
            cx.bind_keys(KeymapFile::load_panic_on_failure(
                r#"[{ "context": "Editor", "bindings": { "secondary-backspace": "editor::DeleteToBeginningOfLine" } }]"#,
                cx,
            ));
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(
            cx.debug_bounds("zenith-se-hint-remove").is_some(),
            "an empty filter offers remove"
        );
        picker.update_in(cx, |picker, window, cx| picker.set_query("a", window, cx));
        cx.run_until_parked();
        pick_file(&picker, "a.php", cx);
        assert!(
            cx.debug_bounds("zenith-se-hint-remove").is_none(),
            "a filter in the way: no remove hint"
        );
        cx.simulate_keystrokes("secondary-backspace");
        cx.run_until_parked();
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), ""));
        assert!(
            recent_rows(&picker, cx)
                .iter()
                .any(|row| row.ends_with("a.php")),
            "the file is still listed"
        );
    }

    /// Three files and a tool window: rows are heading, c, b, a, heading, tool.
    async fn three_files_with_a_panel(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, _, _, cx) = workspace_with_files(
            cx,
            json!({ "a.php": "<?php\n", "b.php": "<?php\n", "c.php": "<?php\n" }),
            &["a.php", "b.php", "c.php"],
        )
        .await;
        workspace.update_in(cx, |workspace, window, cx| {
            let weak_workspace = cx.entity().downgrade();
            let panel = cx.new(|cx| WorkspaceReadingPanel {
                workspace: weak_workspace,
                focus_handle: cx.focus_handle(),
            });
            workspace.add_panel(panel, window, cx);
        });
        (workspace, cx)
    }

    /// R1: removing the last file picks the file above it, not the first tool window.
    #[gpui::test]
    async fn test_remove_from_recent_last_file_picks_the_file_above(cx: &mut TestAppContext) {
        let (workspace, cx) = three_files_with_a_panel(cx).await;
        cx.update(|_, cx| {
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        pick_file(&picker, "a.php", cx);
        cx.simulate_keystrokes("secondary-backspace");
        cx.run_until_parked();
        let picked = picker.read_with(cx, |picker, _| {
            match picker.delegate.matches.get(picker.delegate.selected_ix) {
                Some(SearchMatch::File { label, .. }) => label.to_string(),
                _ => "not a file".to_string(),
            }
        });
        assert!(picked.ends_with("b.php"), "{picked}");
        // A removal that leaves a file below keeps the row.
        pick_file(&picker, "c.php", cx);
        cx.simulate_keystrokes("secondary-backspace");
        cx.run_until_parked();
        let picked = picker.read_with(cx, |picker, _| {
            match picker.delegate.matches.get(picker.delegate.selected_ix) {
                Some(SearchMatch::File { label, .. }) => label.to_string(),
                _ => "not a file".to_string(),
            }
        });
        assert!(picked.ends_with("b.php"), "{picked}");
    }

    /// R2: a new pick clears the preview at once, and a header never sits over another
    /// file's text.
    #[gpui::test]
    async fn test_recent_preview_clears_at_once_and_never_shows_another_file(
        cx: &mut TestAppContext,
    ) {
        let (workspace, cx) = three_files_with_a_panel(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        rest(cx);
        let picker = open_picker(&workspace, cx);
        let modal = modal_of(&workspace, cx);
        // The editor shown, and whether its file is the one the header names.
        let shown = |cx: &mut VisualTestContext| {
            modal.read_with(cx, |modal, cx| {
                let editor = modal.preview.as_ref()?.editor.clone();
                let path = editor
                    .read(cx)
                    .buffer()
                    .read(cx)
                    .as_singleton()
                    .and_then(|buffer| buffer.read(cx).project_path(cx));
                Some(
                    path == modal
                        .wanted
                        .as_ref()
                        .map(|target| target.project_path.clone()),
                )
            })
        };
        assert_eq!(shown(cx), Some(true), "the first file is previewed");
        pick_file(&picker, "a.php", cx);
        assert_eq!(
            shown(cx),
            None,
            "cleared at once, not left under the new header"
        );
        rest(cx);
        assert_eq!(shown(cx), Some(true), "the new file is previewed");
        // A tool window has no file to show.
        let tool = picker.read_with(cx, |picker, _| {
            picker
                .delegate
                .matches
                .iter()
                .position(|row| matches!(row, SearchMatch::ToolWindow(_)))
                .expect("a tool window")
        });
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(tool, None, true, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(shown(cx), None, "nothing to show");
    }

    /// R2: removing the only file leaves the pick on a row that can be picked.
    #[gpui::test]
    async fn test_remove_from_recent_only_file_leaves_a_selectable_pick(cx: &mut TestAppContext) {
        let (workspace, _, _, cx) =
            workspace_with_files(cx, json!({ "a.php": "<?php\n" }), &["a.php"]).await;
        workspace.update_in(cx, |workspace, window, cx| {
            let weak_workspace = cx.entity().downgrade();
            let panel = cx.new(|cx| WorkspaceReadingPanel {
                workspace: weak_workspace,
                focus_handle: cx.focus_handle(),
            });
            workspace.add_panel(panel, window, cx);
        });
        cx.update(|_, cx| {
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        pick_file(&picker, "a.php", cx);
        cx.simulate_keystrokes("secondary-backspace");
        cx.run_until_parked();
        rest(cx);
        picker.read_with(cx, |picker, _| {
            let delegate = &picker.delegate;
            assert!(
                !delegate
                    .matches
                    .iter()
                    .any(|row| matches!(row, SearchMatch::File { .. })),
                "the file is gone"
            );
            assert!(matches!(
                delegate.matches.get(delegate.selected_ix),
                Some(SearchMatch::ToolWindow(_))
            ));
        });
    }

    /// R1: a file open in several panes previews at the active pane's cursor.
    #[gpui::test]
    async fn test_open_cursor_rows_lists_the_active_pane_first(cx: &mut TestAppContext) {
        let text = (0..20)
            .map(|row| format!("line {row}\n"))
            .collect::<String>();
        let (workspace, _, items, cx) =
            workspace_with_files(cx, json!({ "a.php": text }), &["a.php"]).await;
        let first = items[0].clone().downcast::<Editor>().expect("an editor");
        first.update_in(cx, |editor, window, cx| {
            editor.go_to_singleton_buffer_range(Point::new(5, 0)..Point::new(5, 0), window, cx)
        });
        let pane = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
        let split = workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.split_and_clone(pane, workspace::SplitDirection::Right, window, cx)
            })
            .await
            .expect("the file splits");
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_pane_in_direction(workspace::SplitDirection::Right, window, cx);
        });
        cx.run_until_parked();
        let active_is_split =
            workspace.read_with(cx, |workspace, _| workspace.active_pane() == &split);
        assert!(active_is_split, "the new pane is the active one");
        split.update_in(cx, |pane, window, cx| {
            let editor = pane
                .active_item()
                .and_then(|item| item.act_as::<Editor>(cx))
                .expect("an editor");
            editor.update(cx, |editor, cx| {
                editor.go_to_singleton_buffer_range(Point::new(2, 0)..Point::new(2, 0), window, cx)
            });
        });
        let rows = workspace.read_with(cx, |workspace, cx| open_cursor_rows(workspace, cx));
        assert_eq!(
            rows.iter().map(|(_, row)| *row).collect::<Vec<_>>(),
            [2, 5],
            "the active pane's cursor first"
        );
    }

    /// R1: the preview is for looking: a right-click neither opens a menu nor moves the
    /// keyboard out of the filter, and its editor has no project (no language server sees it).
    #[gpui::test]
    async fn test_right_clicking_the_preview_keeps_the_filter_focused(cx: &mut TestAppContext) {
        let (workspace, _, _, cx) =
            workspace_with_files(cx, json!({ "a.php": "<?php echo 1;\n" }), &["a.php"]).await;
        open_on(Tab::Recent, &workspace, cx);
        rest(cx);
        let picker = open_picker(&workspace, cx);
        let filter = picker.read_with(cx, |picker, cx| picker.focus_handle(cx));
        let modal = modal_of(&workspace, cx);
        let editor = modal.read_with(cx, |modal, _| {
            modal
                .preview
                .as_ref()
                .expect("the preview is open")
                .editor
                .clone()
        });
        editor.read_with(cx, |editor, _| {
            assert!(editor.project().is_none(), "no project: no language server")
        });
        let preview = cx.debug_bounds("zenith-recent-preview").expect("preview");
        let at = preview.center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Right, gpui::Modifiers::none());
        cx.simulate_mouse_up(at, gpui::MouseButton::Right, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.update(|window, cx| window.focused(cx)), Some(filter));
        editor.read_with(cx, |editor, _| assert!(!editor.has_mouse_context_menu()));
    }

    #[gpui::test]
    async fn test_recent_preview_shows_last_position(cx: &mut TestAppContext) {
        let text = (0..20)
            .map(|row| format!("line {row}\n"))
            .collect::<String>();
        let (workspace, _, items, cx) = workspace_with_files(
            cx,
            json!({ "a.php": text, "b.php": "<?php\n" }),
            &["a.php", "b.php"],
        )
        .await;
        // The cursor leaves a.php on row 5.
        let first = items[0].clone().downcast::<Editor>().expect("an editor");
        first.update_in(cx, |editor, window, cx| {
            editor.go_to_singleton_buffer_range(Point::new(5, 0)..Point::new(5, 0), window, cx)
        });
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        pick_file(&picker, "a.php", cx);
        rest(cx);
        let modal = modal_of(&workspace, cx);
        let editor = modal.read_with(cx, |modal, _| {
            modal
                .preview
                .as_ref()
                .expect("the preview is open")
                .editor
                .clone()
        });
        editor.update(cx, |editor, cx| {
            assert!(editor.read_only(cx), "the preview is read-only");
            let head = editor
                .selections
                .newest::<Point>(&editor.display_snapshot(cx))
                .head();
            assert_eq!(head.row, 5);
        });
        assert!(cx.debug_bounds("zenith-recent-preview-pill").is_some());
        modal.read_with(cx, |modal, _| {
            assert_eq!(modal.wanted.as_ref().and_then(|target| target.row), Some(5));
        });
    }

    #[gpui::test]
    async fn test_recent_no_match_clear_filter(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(cx.debug_bounds("zenith-recent-clear").is_none());
        cx.simulate_input("zzz");
        cx.run_until_parked();
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), "zzz"));
        assert!(cx.debug_bounds("zenith-recent-empty").is_some());
        let clear = cx
            .debug_bounds("zenith-recent-clear")
            .expect("the Clear filter button");
        cx.simulate_click(clear.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), ""));
        assert!(cx.debug_bounds("zenith-recent-empty").is_none());
        // The keyboard is back in the filter.
        cx.simulate_input("m");
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), "m"));
    }

    /// A tool window or a heading has no file to show: no buffer is asked for.
    #[gpui::test]
    async fn test_recent_preview_never_loads_for_a_heading_or_tool_window(cx: &mut TestAppContext) {
        let (workspace, cx) = recent_with_a_panel(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert!(picker.delegate.preview_target(0).is_none(), "a heading");
            assert!(picker.delegate.preview_target(4).is_none(), "a tool window");
            assert!(picker.delegate.preview_target(1).is_some(), "a file");
        });
        // The pick moves from a file to the tool window before the file's load runs.
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(4, None, true, window, cx)
        });
        cx.run_until_parked();
        rest(cx);
        let modal = modal_of(&workspace, cx);
        modal.read_with(cx, |modal, _| {
            assert!(modal.preview_loads.is_empty(), "{:?}", modal.preview_loads);
            assert!(modal.wanted.is_none() && modal.preview.is_none());
        });
        // "No preview" says so.
        assert!(cx.debug_bounds("zenith-recent-no-preview").is_some());
    }

    /// Moving through the files quickly loads only the one the pick rests on.
    #[gpui::test]
    async fn test_recent_preview_rapid_selection_cancels_earlier_loads(cx: &mut TestAppContext) {
        let (workspace, _, _, cx) = workspace_with_files(
            cx,
            json!({ "a.php": "", "b.php": "", "c.php": "" }),
            &["a.php", "b.php", "c.php"],
        )
        .await;
        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        for file in ["a.php", "b.php", "a.php", "b.php"] {
            pick_file(&picker, file, cx);
        }
        rest(cx);
        let modal = modal_of(&workspace, cx);
        modal.read_with(cx, |modal, _| {
            let loads = modal
                .preview_loads
                .iter()
                .map(|path| path.path.as_unix_str().to_string())
                .collect::<Vec<_>>();
            assert_eq!(loads, ["b.php"], "only the rested-on file loads");
            assert!(modal.preview.is_some());
        });
    }

    /// The popup is the list column and the preview side by side under a header and over a
    /// footer, each spanning what the board gives it.
    #[gpui::test]
    async fn test_recent_popup_has_list_column_preview_and_full_width_footer(
        cx: &mut TestAppContext,
    ) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        let card = cx.debug_bounds("zenith-popup-drag").expect("card");
        let header = cx.debug_bounds("zenith-popup-header").expect("header");
        let footer = cx.debug_bounds("zenith-popup-footer").expect("footer");
        let preview = cx.debug_bounds("zenith-recent-preview").expect("preview");
        let row = cx.debug_bounds("zenith-se-row-1").expect("a row");
        assert_eq!(header.size.width, card.size.width);
        assert_eq!(footer.size.width, card.size.width);
        assert_eq!(footer.size.height, px(34.));
        assert_eq!(preview.left() - card.left(), RECENT_LIST_WIDTH);
        assert!(
            row.right() <= preview.left(),
            "rows stay in the list column"
        );
        assert_eq!(preview.top(), header.bottom());
        assert!(preview.bottom() <= footer.top() + px(0.5));
        // The default card is 70 rem wide.
        let rem = cx.update(|window, _| window.rem_size());
        assert_eq!(card.size.width + popup::BORDER, rems(70.).to_pixels(rem));
        for hint in [
            "zenith-se-hint-navigate",
            "zenith-se-hint-open",
            "zenith-se-hint-close",
        ] {
            assert!(cx.debug_bounds(hint).is_some(), "{hint}");
        }
    }

    /// The footer names the keys that work here, including remove from list.
    #[gpui::test]
    async fn test_recent_footer_hints_follow_the_keymap(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        assert!(
            cx.debug_bounds("zenith-se-hint-remove").is_none(),
            "no key, no hint"
        );
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        cx.update(|_, cx| {
            cx.bind_keys(KeymapFile::load_panic_on_failure(
                r#"[{ "context": "Picker > Editor", "bindings": { "alt-enter": "menu::SecondaryConfirm", "escape": "menu::Cancel" } }]"#,
                cx,
            ));
            let zenith = zenith_keymap(cx);
            cx.bind_keys(zenith);
        });
        open_on(Tab::Recent, &workspace, cx);
        for hint in [
            "zenith-se-hint-navigate",
            "zenith-se-hint-open",
            "zenith-se-hint-split",
            "zenith-se-hint-remove",
            "zenith-se-hint-close",
        ] {
            assert!(cx.debug_bounds(hint).is_some(), "{hint}");
        }
    }

    /// Clicking the preview must not take the keyboard from the filter.
    #[gpui::test]
    async fn test_clicking_the_preview_keeps_the_filter_focused(cx: &mut TestAppContext) {
        let (workspace, _, _, cx) =
            workspace_with_files(cx, json!({ "a.php": "<?php echo 1;\n" }), &["a.php"]).await;
        open_on(Tab::Recent, &workspace, cx);
        rest(cx);
        let picker = open_picker(&workspace, cx);
        let filter = picker.read_with(cx, |picker, cx| picker.focus_handle(cx));
        // Opening the popup showed the picked file.
        let modal = modal_of(&workspace, cx);
        modal.read_with(cx, |modal, _| assert!(modal.preview.is_some()));
        let preview = cx.debug_bounds("zenith-recent-preview").expect("preview");
        cx.simulate_click(preview.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.update(|window, cx| window.focused(cx)), Some(filter));
        cx.simulate_input("a");
        picker.read_with(cx, |picker, cx| assert_eq!(picker.query(cx), "a"));
    }

    /// The header row holds the title, the 32 px field, the switch and the ⌘E keycap.
    #[gpui::test]
    async fn test_recent_header_is_one_52px_row(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Recent, &workspace, cx);
        let header = cx.debug_bounds("zenith-popup-header").expect("header");
        assert_eq!(header.size.height, px(52.));
        let field = cx.debug_bounds("zenith-search-field").expect("field");
        assert_eq!(field.size.height, px(32.));
        // Inside the header, on one line.
        assert!(header.contains(&field.origin));
        // Locations has the same row, with no switch.
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        open_on(Tab::Locations, &workspace, cx);
        assert!(cx.debug_bounds("zenith-popup-header").is_some());
    }

    #[gpui::test]
    async fn test_shortcuts_switch_tabs_then_close(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let editor = cx.new_window_entity(|window, cx| Editor::single_line(window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
            editor.update(cx, |editor, cx| window.focus(&editor.focus_handle(cx), cx))
        });

        cx.dispatch_action(Toggle);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.tab, Tab::All));
        cx.dispatch_action(FindAction);
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.tab, Tab::Actions);
            assert!(matches!(
                picker.delegate.matches.first(),
                Some(SearchMatch::Action(_))
            ));
        });

        cx.dispatch_action(FindAction);
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
        });
    }

    #[gpui::test]
    async fn test_line_target_does_not_leak_to_recent_tab(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), json!({ "a.rs": "one\ntwo\nthree\nfour\n" }))
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        // Opened once, so it is listed in Recent; the caret stays on row 0.
        workspace
            .update_in(cx, |workspace, window, cx| {
                let path = ProjectPath {
                    worktree_id,
                    path: RelPath::from_unix_str("a.rs").unwrap().into(),
                };
                workspace.open_path(path, None, true, window, cx)
            })
            .await
            .unwrap();

        open_on(Tab::All, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        picker.update_in(cx, |picker, window, cx| {
            picker.set_query("a.rs:3", window, cx)
        });
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            assert!(picker.delegate.file_target.is_some())
        });

        // Switch to Recent (as `switch_tab` does) and filter to the same file.
        picker.update_in(cx, |picker, window, cx| {
            picker.delegate.tab = Tab::Recent;
            picker.set_query("a.rs", window, cx);
        });
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.file_target, None);
            // Without a file row, Confirm would do nothing and the caret check would pass anyway.
            // (Row 0 is the "Recent files" heading.)
            assert!(matches!(
                picker.delegate.matches.get(picker.delegate.selected_ix),
                Some(SearchMatch::File { .. })
            ));
        });
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        let editor = workspace.update(cx, |workspace, cx| {
            workspace.active_item_as::<Editor>(cx).expect("a.rs editor")
        });
        editor.update(cx, |editor, cx| {
            let caret = editor
                .selections
                .all_adjusted(&editor.display_snapshot(cx))
                .into_iter()
                .next()
                .expect("one caret");
            assert_eq!(caret.start.row, 0);
        });
    }

    #[gpui::test]
    async fn test_files_tab_jumps_to_line_and_splits(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({ "main.rs": "fn main() {\n    let answer = 42;\n}\n" }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();

        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input("main.rs:2:9");
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        let editor = workspace.update(cx, |workspace, cx| {
            workspace
                .active_item_as::<Editor>(cx)
                .expect("main.rs opens in an editor")
        });
        editor.update(cx, |editor, cx| {
            let caret = editor
                .selections
                .all_adjusted(&editor.display_snapshot(cx))
                .into_iter()
                .next()
                .expect("one caret");
            assert_eq!((caret.start.row, caret.start.column), (1, 8));
        });

        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input("main.rs:1-2");
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            let selection = editor
                .selections
                .all_adjusted(&editor.display_snapshot(cx))
                .into_iter()
                .next()
                .expect("one selection");
            assert_eq!(selection.start, Point::new(0, 0));
            assert_eq!(selection.end, Point::new(2, 0));
        });

        open_on(Tab::Files, &workspace, cx);
        cx.simulate_input("main");
        cx.run_until_parked();
        cx.dispatch_action(menu::SecondaryConfirm);
        cx.run_until_parked();
        workspace.update(cx, |workspace, _| assert_eq!(workspace.panes().len(), 2));
    }

    #[gpui::test]
    async fn test_symbols_and_classes_tabs(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({
                    "widget.rs": "fn helper() {}\nstruct Widget;\nenum WidgetKind {}\nfn widget_new() {}\nmod widget_mod {}\n",
                    "widget_trait.php": "<?php\ntrait WidgetTrait {}\n",
                }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let language_registry = project.read_with(cx, |project, _| project.languages().clone());
        language_registry.add(Arc::new(language::Language::new(
            language::LanguageConfig {
                name: "Rust".into(),
                matcher: language::LanguageMatcher {
                    path_suffixes: vec!["rs".into()],
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            },
            None,
        )));
        let mut fake_servers = language_registry.register_fake_lsp(
            "Rust",
            language::FakeLspAdapter {
                capabilities: lsp::ServerCapabilities {
                    workspace_symbol_provider: Some(lsp::OneOf::Left(true)),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let _buffer = project
            .update(cx, |project, cx| {
                project.open_local_buffer_with_lsp(path!("/root/widget.rs"), cx)
            })
            .await
            .expect("buffer opens");
        let fake_server = fake_servers.next().await.expect("language server starts");
        let requests = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        fake_server.set_request_handler::<lsp::WorkspaceSymbolRequest, _, _>({
            let requests = requests.clone();
            move |_, _| {
                requests.fetch_add(1, Ordering::SeqCst);
                async {
                    let rust = path!("/root/widget.rs");
                    Ok(Some(lsp::WorkspaceSymbolResponse::Flat(vec![
                        symbol("Widget", lsp::SymbolKind::STRUCT, rust, 1),
                        symbol("WidgetKind", lsp::SymbolKind::ENUM, rust, 2),
                        symbol("widget_new", lsp::SymbolKind::FUNCTION, rust, 3),
                        // A Rust module is not a class; an Intelephense PHP trait is.
                        symbol("widget_mod", lsp::SymbolKind::MODULE, rust, 4),
                        symbol(
                            "WidgetTrait",
                            lsp::SymbolKind::MODULE,
                            path!("/root/widget_trait.php"),
                            1,
                        ),
                        // Outside the project: left out until "Include non-project items".
                        symbol(
                            "WidgetElsewhere",
                            lsp::SymbolKind::CLASS,
                            path!("/elsewhere/widget.rs"),
                            0,
                        ),
                    ])))
                }
            }
        });
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();

        let names = |picker: &Entity<Picker<SearchDelegate>>, cx: &mut VisualTestContext| {
            picker.read_with(cx, |picker, _| {
                picker
                    .delegate
                    .matches
                    .iter()
                    .filter_map(|search_match| match search_match {
                        SearchMatch::Symbol(string_match) => Some(
                            picker.delegate.symbols[string_match.candidate_id]
                                .name
                                .clone(),
                        ),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        let switch_tab = |tab: Tab, cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| {
                let modal = workspace
                    .active_modal::<SearchEverywhere>(cx)
                    .expect("Search Everywhere is open");
                modal.update(cx, |modal, cx| modal.switch_tab(tab, window, cx));
            });
        };

        cx.dispatch_action(Toggle);
        let picker = open_picker(&workspace, cx);
        switch_tab(Tab::Symbols, cx);
        // Typed one key at a time with the app idle in between, as a person types.
        for character in ["w", "i", "d", "g", "e", "t"] {
            cx.simulate_input(character);
            cx.run_until_parked();
        }
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert_eq!(
            requests.load(Ordering::SeqCst),
            1,
            "typing one word sends one query"
        );
        let mut symbols = names(&picker, cx);
        symbols.sort();
        assert_eq!(
            symbols,
            [
                "Widget",
                "WidgetKind",
                "WidgetTrait",
                "widget_mod",
                "widget_new"
            ]
        );

        switch_tab(Tab::Classes, cx);
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        let mut classes = names(&picker, cx);
        classes.sort();
        assert_eq!(classes, ["Widget", "WidgetKind", "WidgetTrait"]);

        cx.simulate_input("kind");
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        assert_eq!(names(&picker, cx), ["WidgetKind"]);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        let editor = workspace.update(cx, |workspace, cx| {
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_none());
            workspace
                .active_item_as::<Editor>(cx)
                .expect("the symbol opens in an editor")
        });
        editor.update(cx, |editor, cx| {
            let caret = editor
                .selections
                .all_adjusted(&editor.display_snapshot(cx))
                .into_iter()
                .next()
                .expect("one caret");
            assert_eq!(caret.start, Point::new(2, 0));
        });

        // All: classes, files, other symbols, then actions, each row labelled.
        cx.dispatch_action(Toggle);
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| assert_eq!(picker.delegate.tab, Tab::All));
        let kinds = |picker: &Entity<Picker<SearchDelegate>>, cx: &mut VisualTestContext| {
            picker.read_with(cx, |picker, _| {
                picker
                    .delegate
                    .matches
                    .iter()
                    .map(|search_match| picker.delegate.kind_label(search_match))
                    .collect::<Vec<_>>()
            })
        };
        let asked = requests.load(Ordering::SeqCst);
        cx.simulate_input("widget");
        cx.run_until_parked();
        // Files show before the language server answers.
        let early = kinds(&picker, cx);
        assert_eq!(early[..3], ["Header", "File", "File"]);
        assert!(!early.contains(&"Class") && !early.contains(&"Symbol"));

        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        let all = kinds(&picker, cx);
        assert_eq!(
            all[..10],
            [
                "Header", "Class", "Class", "Class", "Header", "File", "File", "Header", "Symbol",
                "Symbol"
            ]
        );
        // Whatever follows is the actions group, under its header.
        if let Some((header, actions)) = all[10..].split_first() {
            assert_eq!(*header, "Header");
            assert!(actions.iter().all(|kind| *kind == "Action"));
        }
        // Showing the answer after the files did not ask the language server again.
        assert_eq!(requests.load(Ordering::SeqCst), asked + 1);

        // A symbol outside the project joins, after the others, once asked for.
        cx.dispatch_action(ToggleNonProjectItems);
        cx.run_until_parked();
        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        let with_outside = kinds(&picker, cx);
        assert_eq!(
            with_outside.iter().filter(|kind| **kind == "Class").count(),
            4
        );
        assert_eq!(
            with_outside[..5],
            ["Header", "Class", "Class", "Class", "Class"]
        );
    }

    #[gpui::test]
    async fn test_tab_keys_cycle_ready_tabs(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        cx.update(|cx| {
            let bindings = zenith_keymap(cx);
            cx.bind_keys(bindings);
        });
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

        cx.dispatch_action(Toggle);
        let picker = open_picker(&workspace, cx);
        let mut seen = Vec::new();
        for _ in 0..5 {
            cx.simulate_keystrokes("tab");
            seen.push(picker.read_with(cx, |picker, _| picker.delegate.tab));
        }
        // Hooks has no source yet, so Tab skips it.
        assert_eq!(
            seen,
            [
                Tab::Classes,
                Tab::Files,
                Tab::Symbols,
                Tab::Actions,
                Tab::All
            ]
        );
        cx.simulate_keystrokes("shift-tab");
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.tab, Tab::Actions)
        });
    }

    fn symbol(name: &str, kind: lsp::SymbolKind, path: &str, row: u32) -> lsp::SymbolInformation {
        #[allow(deprecated)]
        lsp::SymbolInformation {
            name: name.to_string(),
            kind,
            tags: None,
            deprecated: None,
            container_name: None,
            location: lsp::Location::new(
                lsp::Uri::from_file_path(path).expect("absolute path"),
                lsp::Range::new(lsp::Position::new(row, 0), lsp::Position::new(row, 0)),
            ),
        }
    }

    #[test]
    fn test_parse_file_query() {
        assert_eq!(parse_file_query("main"), ("main".into(), None));
        assert_eq!(
            parse_file_query(" main.rs:2:9 "),
            (
                "main.rs".into(),
                Some(FileTarget::Point {
                    row: 2,
                    column: Some(9)
                })
            )
        );
        assert_eq!(
            parse_file_query("main.rs:2-3"),
            (
                "main.rs".into(),
                Some(FileTarget::Lines { start: 2, end: 3 })
            )
        );
        assert_eq!(
            parse_file_query("main.rs:3-"),
            (
                "main.rs".into(),
                Some(FileTarget::Point {
                    row: 3,
                    column: None
                })
            )
        );
    }

    #[gpui::test]
    async fn test_find_in_files_seeds_query_from_editor(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/root",
                serde_json::json!({ "a.php": "<?php\nadd_action('init', 'x');\n" }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), ["/root".as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        workspace
            .update_in(cx, |workspace, window, cx| {
                let path = ProjectPath {
                    worktree_id,
                    path: RelPath::from_unix_str("a.php").unwrap().into(),
                };
                workspace.open_path(path, None, true, window, cx)
            })
            .await
            .unwrap();
        let editor = workspace.read_with(cx, |workspace, cx| {
            workspace.active_item_as::<Editor>(cx).unwrap()
        });
        let open_query = |cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| {
                find_in_files::FindInFilesModal::open(workspace, false, window, cx)
            });
            cx.run_until_parked();
            let modal = workspace.update(cx, |workspace, cx| {
                workspace
                    .active_modal::<find_in_files::FindInFilesModal>(cx)
                    .expect("open")
            });
            let query = modal.read_with(cx, |modal, cx| modal.query_text(cx));
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.hide_modal(window, cx);
            });
            query
        };
        // A selection is searched as is.
        editor.update_in(cx, |editor, window, cx| {
            editor.change_selections(SelectionEffects::default(), window, cx, |selections| {
                selections.select_ranges([Point::new(1, 0)..Point::new(1, 10)])
            });
        });
        assert_eq!(open_query(cx), "add_action");
        // With only a caret, the word under it.
        editor.update_in(cx, |editor, window, cx| {
            editor.change_selections(SelectionEffects::default(), window, cx, |selections| {
                selections.select_ranges([Point::new(1, 3)..Point::new(1, 3)])
            });
        });
        assert_eq!(open_query(cx), "add_action");
    }

    /// Opens Find in Files over a project of `files` and returns the modal.
    async fn open_find_in_files(
        files: serde_json::Value,
        cx: &mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<find_in_files::FindInFilesModal>,
        &mut VisualTestContext,
    ) {
        let app_state = init_test(cx);
        app_state.fs.as_fake().insert_tree("/root", files).await;
        let project = Project::test(app_state.fs.clone(), ["/root".as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        (workspace, modal, cx)
    }

    #[gpui::test]
    async fn test_find_in_files_lists_matching_lines(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "<?php\nadd_action('init', 'x');\n",
                "b.js": "add_action('nope');\n",
                "c.php": "nothing here\n",
            }),
            cx,
        )
        .await;
        // Nothing typed: nothing listed, nothing counted.
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 0);
        assert_eq!(modal.read_with(cx, |m, cx| m.summary_text(cx)), "");
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 2);
        // Listed by path.
        assert_eq!(
            modal.read_with(cx, |m, _| m.hit_labels()),
            ["a.php:2", "b.js:1"]
        );
        // The mask narrows it to PHP.
        modal.update_in(cx, |modal, window, cx| modal.set_mask("*.php", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 1);
    }

    #[gpui::test]
    async fn test_find_in_files_counts_matches_and_files_live(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "$services = [];\nfn($services);\n$services;\n",
                "b.php": "echo $services;\n",
                "c.php": "nothing\n",
            }),
            cx,
        )
        .await;
        let summary = |cx: &mut VisualTestContext| modal.read_with(cx, |m, cx| m.summary_text(cx));
        modal.update_in(cx, |m, window, cx| m.set_query("$services", window, cx));
        cx.run_until_parked();
        assert_eq!(summary(cx), "4 matches in 2 files");
        // Narrowing the query updates the header without any other action.
        modal.update_in(cx, |m, window, cx| {
            m.set_query("echo $services", window, cx)
        });
        cx.run_until_parked();
        assert_eq!(summary(cx), "1 match in 1 file");
        modal.update_in(cx, |m, window, cx| m.set_query("zzz", window, cx));
        cx.run_until_parked();
        assert_eq!(summary(cx), "0 matches in 0 files");
    }

    #[gpui::test]
    async fn test_find_in_files_popup_is_click_through_only_while_open(cx: &mut TestAppContext) {
        let (workspace, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        let id = modal.entity_id();
        let is_open = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.active_modal::<find_in_files::FindInFilesModal>(cx)
                    .is_some()
            })
        };
        let none = gpui::Modifiers::none();
        let outside = gpui::point(px(4.), px(4.));
        assert!(cx.update(|_, cx| workspace::zenith_click_through(id, cx)));
        // Pinned, a right-click outside leaves it open.
        cx.dispatch_action(TogglePinFindPopup);
        cx.simulate_mouse_down(outside, gpui::MouseButton::Right, none);
        assert!(is_open(cx));
        // Unpinned, it closes, as on a left-click.
        cx.dispatch_action(TogglePinFindPopup);
        cx.simulate_mouse_down(outside, gpui::MouseButton::Right, none);
        assert!(!is_open(cx));
        // Gone: the mark goes with the popup.
        drop(modal);
        // The last painted frame still holds the view; painting again lets it go.
        cx.simulate_resize(gpui::size(px(900.), px(700.)));
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| workspace::zenith_click_through(id, cx)));
    }

    #[gpui::test]
    async fn test_find_in_files_says_searching_until_results_arrive(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "needle\n", "b.php": "hay\n" }),
            cx,
        )
        .await;
        let state = |cx: &mut VisualTestContext| {
            modal.read_with(cx, |m, cx| (m.summary_text(cx), m.empty_text(cx)))
        };
        modal.update_in(cx, |m, window, cx| m.set_query("zzz", window, cx));
        // Not yet parked: the search is still running.
        assert_eq!(state(cx), ("Searching…".to_string(), "Searching…"));
        cx.run_until_parked();
        assert_eq!(
            state(cx),
            ("0 matches in 0 files".to_string(), "No matches")
        );
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        assert_eq!(
            modal.read_with(cx, |m, cx| m.summary_text(cx)),
            "Searching…"
        );
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, cx| m.summary_text(cx)),
            "1 match in 1 file"
        );
    }

    #[gpui::test]
    async fn test_find_in_files_empty_list_is_centred_with_a_spinner_while_searching(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "needle\n" }), cx).await;
        let centred = |cx: &mut VisualTestContext| {
            let list = cx.debug_bounds("zenith-find-results").expect("list");
            let empty = cx.debug_bounds("zenith-find-empty").expect("empty state");
            assert_eq!(empty.center(), list.center(), "empty state is centred");
        };
        modal.update_in(cx, |m, window, cx| m.set_query("zzz", window, cx));
        // The search is still running: spinner beside "Searching…".
        cx.simulate_resize(gpui::size(px(900.), px(700.)));
        centred(cx);
        assert!(cx.debug_bounds("zenith-find-spinner").is_some());
        cx.run_until_parked();
        cx.simulate_resize(gpui::size(px(901.), px(700.)));
        centred(cx);
        assert!(cx.debug_bounds("zenith-find-spinner").is_none());
    }

    #[gpui::test]
    async fn test_find_in_files_preview_follows_selection(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "<?php\nadd_action('a');\n\nadd_action('b');\n",
                "b.php": "add_action('c');\n",
            }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        let previewed = |cx: &mut VisualTestContext| {
            modal.read_with(cx, |m, _| {
                m.previewed()
                    .map(|(path, row)| (path.path.as_unix_str().to_string(), row))
            })
        };
        // The first hit is previewed as soon as the results arrive.
        assert_eq!(previewed(cx), Some(("a.php".to_string(), 1)));
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(previewed(cx), Some(("a.php".to_string(), 3)));
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(previewed(cx), Some(("b.php".to_string(), 0)));
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 2);
        // Past the end wraps; up goes back.
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(previewed(cx), Some(("a.php".to_string(), 1)));
        cx.dispatch_action(menu::SelectPrevious);
        assert_eq!(previewed(cx), Some(("b.php".to_string(), 0)));
        // No results, no preview.
        modal.update_in(cx, |m, window, cx| m.set_query("zzz", window, cx));
        cx.run_until_parked();
        assert_eq!(previewed(cx), None);
        // The rows and the preview are on screen.
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-find-hit-0").is_some());
        assert!(cx.debug_bounds("zenith-find-preview").is_some());
    }

    #[gpui::test]
    async fn test_find_in_files_colours_rows_of_files_parsed_after_the_search(
        cx: &mut TestAppContext,
    ) {
        let (workspace, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.rs": "fn alpha() {}\n",
                "b.rs": "fn beta() {}\n",
                "c.rs": "fn gamma() {}\n",
            }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("fn", window, cx));
        cx.run_until_parked();
        let syntax_runs =
            |cx: &mut VisualTestContext| modal.read_with(cx, |m, cx| m.syntax_runs(cx));
        // The search opened these files; none has a language or a parse yet.
        assert_eq!(syntax_runs(cx), [0, 0, 0]);
        let rust = language::rust_lang();
        rust.set_theme(&theme::SyntaxTheme::new([(
            "keyword".to_string(),
            gpui::HighlightStyle::default(),
        )]));
        let languages = workspace.read_with(cx, |workspace, cx| {
            workspace.project().read(cx).languages().clone()
        });
        languages.add(rust);
        cx.run_until_parked();
        // Every row is coloured once its file is parsed, without searching again.
        let runs = syntax_runs(cx);
        assert_eq!(runs.len(), 3);
        assert!(
            runs.iter().all(|runs| *runs > 0),
            "uncoloured rows: {runs:?}"
        );
    }

    #[gpui::test]
    async fn test_find_in_files_preview_edits_reach_the_file_and_are_saved(
        cx: &mut TestAppContext,
    ) {
        let (workspace, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "<?php\nadd_action('a');\n",
                "b.php": "add_action('b');\n",
            }),
            cx,
        )
        .await;
        let project = workspace.read_with(cx, |workspace, _| workspace.project().clone());
        let fs = project.read_with(cx, |project, _| project.fs().clone());
        let disk = |name: &'static str| {
            let fs = fs.clone();
            async move {
                let path = std::path::Path::new("/root").join(name);
                fs.load(&path).await.expect("file loads")
            }
        };
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        let type_in_preview = |text: &'static str, cx: &mut VisualTestContext| {
            let editor = modal
                .read_with(cx, |m, _| m.preview_editor())
                .expect("preview");
            editor.update_in(cx, |editor, window, cx| {
                window.focus(&editor.focus_handle(cx), cx);
                editor.insert(text, window, cx);
            });
            cx.run_until_parked();
        };

        // Typing in the preview edits the project's buffer, at the match.
        type_in_preview("x", cx);
        let buffer = modal
            .read_with(cx, |m, cx| {
                m.preview_editor()?
                    .read(cx)
                    .buffer()
                    .read(cx)
                    .as_singleton()
            })
            .expect("one file");
        let project_buffer = project
            .update(cx, |project, cx| {
                project.open_local_buffer("/root/a.php", cx)
            })
            .await
            .expect("buffer opens");
        assert_eq!(project_buffer, buffer);
        assert_eq!(
            buffer.read_with(cx, |buffer, _| buffer.text()),
            "<?php\nxadd_action('a');\n"
        );
        // The arrows move the caret there, not the list; Esc goes back to the query.
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 0);
        cx.dispatch_action(menu::Cancel);
        assert!(modal.update_in(cx, |m, window, cx| m.query_focused(window, cx)));
        // Moving to another hit saves the edited file.
        cx.dispatch_action(menu::SelectNext);
        cx.run_until_parked();
        assert_eq!(disk("a.php").await, "<?php\nxadd_action('a');\n");

        // ⌘S in the preview saves at once.
        type_in_preview("y", cx);
        cx.dispatch_action(workspace::Save { save_intent: None });
        cx.run_until_parked();
        assert_eq!(disk("b.php").await, "yadd_action('b');\n");

        // Closing the popup saves what was typed last.
        type_in_preview("z", cx);
        cx.dispatch_action(menu::Cancel);
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_none()
        }));
        assert_eq!(disk("b.php").await, "yzadd_action('b');\n");
    }

    #[gpui::test]
    async fn test_open_results_in_new_tab_decides_what_enter_does(cx: &mut TestAppContext) {
        let (workspace, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "<?php\n\nadd_action('init');\n" }),
            cx,
        )
        .await;
        let deployed = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let deployed = deployed.clone();
            cx.on_action(move |action: &workspace::DeploySearch, _| {
                deployed.borrow_mut().push(action.clone())
            });
        });
        let reopen = |cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| {
                find_in_files::FindInFilesModal::open(workspace, false, window, cx)
            });
            cx.run_until_parked();
            let modal = workspace.update(cx, |workspace, cx| {
                workspace
                    .active_modal::<find_in_files::FindInFilesModal>(cx)
                    .expect("open")
            });
            modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
            cx.run_until_parked();
            modal
        };
        // Unticked: Enter goes to the line, in the editor.
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        assert!(deployed.borrow().is_empty());
        let (path, row) = workspace.update(cx, |workspace, cx| {
            let editor = workspace.active_item_as::<Editor>(cx).expect("opened");
            let row = editor.update(cx, |editor, cx| {
                editor
                    .selections
                    .newest::<Point>(&editor.display_snapshot(cx))
                    .head()
                    .row
            });
            (
                workspace.active_item(cx).unwrap().project_path(cx).unwrap(),
                row,
            )
        });
        assert_eq!((path.path.as_unix_str(), row), ("a.php", 2));
        assert!(workspace.read_with(cx, |w, cx| {
            w.active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_none()
        }));
        // Ticked: Enter sends the results to a search tab, with the query.
        let modal = reopen(cx);
        modal.update(cx, |m, _| m.set_open_in_tab(true));
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        let deployed = deployed.borrow();
        assert_eq!(deployed.len(), 1);
        assert_eq!(deployed[0].query.as_deref(), Some("add_action"));
    }

    #[gpui::test]
    async fn test_find_in_files_directory_scope_narrows_results(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "inc": { "a.php": "add_action();\n", "c.js": "add_action();\n" },
                "src": { "b.php": "add_action();\n" },
            }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 3);
        // Only the directory.
        modal.update_in(cx, |m, window, cx| m.set_directory("inc", window, cx));
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.hit_labels()),
            ["a.php:1", "c.js:1"]
        );
        // PhpStorm's absolute path means the same.
        modal.update_in(cx, |m, window, cx| {
            m.set_directory(path!("/root/src"), window, cx)
        });
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["b.php:1"]);
        // The mask applies inside the directory.
        modal.update_in(cx, |m, window, cx| m.set_directory("inc", window, cx));
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
    }

    #[gpui::test]
    async fn test_replace_in_directory_opens_replace_scoped_to_the_directory(
        cx: &mut TestAppContext,
    ) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/root",
                serde_json::json!({
                    "inc": { "a.php": "add_action();\n" },
                    "src": { "b.php": "add_action();\n" },
                }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), ["/root".as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.dispatch_action(zed_actions::zenith_search::ReplaceInDirectory {
            directory: "inc".into(),
            replace: true,
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.is_replace()));
        assert!(modal.read_with(cx, |m, _| m.scope() == find_in_files::Scope::Directory));
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
    }

    #[gpui::test]
    async fn test_find_in_directory_opens_find_scoped_to_the_directory(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/root",
                serde_json::json!({
                    "inc": { "a.php": "add_action();\n" },
                    "src": { "b.php": "add_action();\n" },
                }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), ["/root".as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.dispatch_action(zed_actions::zenith_search::ReplaceInDirectory {
            directory: "inc".into(),
            replace: false,
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert!(!modal.read_with(cx, |m, _| m.is_replace()));
        assert!(modal.read_with(cx, |m, _| m.scope() == find_in_files::Scope::Directory));
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
    }

    #[gpui::test]
    async fn test_rescoping_a_pinned_popup_focuses_its_search_box_and_follows_the_new_directory(
        cx: &mut TestAppContext,
    ) {
        let (workspace, modal, cx) = open_find_in_files(
            serde_json::json!({
                "inc": { "a.php": "add_action();\n" },
                "src": { "b.php": "add_action();\n" },
            }),
            cx,
        )
        .await;
        cx.dispatch_action(TogglePinFindPopup);
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        for (directory, hit) in [("inc", "a.php:1"), ("src", "b.php:1")] {
            // Focus sits outside the search box, as after a right-click in the Project panel.
            modal.update_in(cx, |m, window, cx| m.focus_mask(window, cx));
            assert!(!modal.update_in(cx, |m, window, cx| m.query_focused(window, cx)));
            cx.dispatch_action(zed_actions::zenith_search::ReplaceInDirectory {
                directory: directory.into(),
                replace: false,
            });
            cx.run_until_parked();
            assert!(workspace.read_with(cx, |w, cx| {
                w.active_modal::<find_in_files::FindInFilesModal>(cx)
                    .is_some()
            }));
            assert!(modal.update_in(cx, |m, window, cx| m.query_focused(window, cx)));
            assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), [hit]);
        }
    }

    #[gpui::test]
    async fn test_a_new_search_repaints_the_popup_so_it_shows_searching(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "add_action();\n" }), cx).await;
        let repaints = std::rc::Rc::new(std::cell::Cell::new(0));
        cx.update(|_, cx| {
            let repaints = repaints.clone();
            cx.observe(&modal, move |_, _| repaints.set(repaints.get() + 1))
                .detach();
        });
        // Typing starts the search; the results have not arrived yet.
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        assert!(repaints.get() > 0);
    }

    #[gpui::test]
    async fn test_find_in_directory_rescopes_an_open_pinned_popup(cx: &mut TestAppContext) {
        let (workspace, modal, cx) = open_find_in_files(
            serde_json::json!({ "inc": { "a.php": "add_action();\n" }, "b.php": "add_action();\n" }),
            cx,
        )
        .await;
        cx.dispatch_action(TogglePinFindPopup);
        cx.dispatch_action(zed_actions::zenith_search::ReplaceInDirectory {
            directory: "inc".into(),
            replace: false,
        });
        cx.run_until_parked();
        let still_open = workspace.read_with(cx, |w, cx| {
            w.active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_some()
        });
        assert!(still_open);
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.scope() == find_in_files::Scope::Directory));
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
    }

    /// The popup open in the other mode goes away and one in the requested mode opens.
    async fn reopen_in_other_mode(open_replace: bool, cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/root",
                serde_json::json!({ "inc": { "a.php": "add_action();\n" }, "b.php": "add_action();\n" }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), ["/root".as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, open_replace, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(TogglePinFindPopup);
        cx.dispatch_action(zed_actions::zenith_search::ReplaceInDirectory {
            directory: "inc".into(),
            replace: !open_replace,
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("a popup is open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.is_replace()), !open_replace);
        assert!(modal.read_with(cx, |m, _| m.scope() == find_in_files::Scope::Directory));
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
    }

    #[gpui::test]
    async fn test_replace_in_directory_replaces_an_open_find_popup(cx: &mut TestAppContext) {
        reopen_in_other_mode(false, cx).await;
    }

    #[gpui::test]
    async fn test_find_in_directory_replaces_an_open_replace_popup(cx: &mut TestAppContext) {
        reopen_in_other_mode(true, cx).await;
    }

    #[gpui::test]
    async fn test_set_directory_refreshes_when_the_text_is_unchanged(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "inc": { "a.php": "add_action();\n" }, "b.php": "add_action();\n" }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        // Open Files finds nothing: no tab is open.
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(find_in_files::Scope::OpenFiles, window, cx)
        });
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.hit_labels()).is_empty());
        // The directory text stays "": no edit event, yet the scope is the root folder.
        modal.update_in(cx, |m, window, cx| m.set_directory("", window, cx));
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.scope()),
            find_in_files::Scope::Directory
        );
        assert_eq!(
            modal.read_with(cx, |m, _| m.hit_labels()),
            ["b.php:1", "a.php:1"]
        );
    }

    #[gpui::test]
    async fn test_directory_named_like_the_root_ignores_a_hidden_worktree(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/app",
                serde_json::json!({
                    "app": { "a.php": "add_action();\n" },
                    "b.php": "add_action();\n",
                }),
            )
            .await;
        app_state
            .fs
            .as_fake()
            .insert_tree("/outside", serde_json::json!({ "c.php": "" }))
            .await;
        let project = Project::test(app_state.fs.clone(), ["/app".as_ref()], cx).await;
        // A file opened from outside the project adds a hidden worktree.
        // Hidden worktrees are held weakly: keep this one alive for the whole test.
        let _hidden = project
            .update(cx, |project, cx| {
                project.find_or_create_worktree("/outside", false, cx)
            })
            .await
            .unwrap();
        project.read_with(cx, |project, cx| {
            assert_eq!(project.worktrees(cx).count(), 2);
            assert_eq!(project.visible_worktrees(cx).count(), 1);
        });
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.dispatch_action(zed_actions::zenith_search::ReplaceInDirectory {
            directory: "app".into(),
            replace: false,
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
    }

    #[gpui::test]
    async fn test_find_in_files_funnel_filters_hits_by_context(cx: &mut TestAppContext) {
        use find_in_files::SearchContext::*;
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "$code = needle();\n// needle in a comment\necho \"needle in a string\";\nneedle(); // needle\n",
            }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        let summary = |cx: &mut VisualTestContext| modal.read_with(cx, |m, cx| m.summary_text(cx));
        assert_eq!(rows(cx), ["a.php:1", "a.php:2", "a.php:3", "a.php:4"]);
        for (context, expected, matches) in [
            (
                InComments,
                vec!["a.php:2", "a.php:4"],
                "2 matches in 1 file",
            ),
            (InStringLiterals, vec!["a.php:3"], "1 match in 1 file"),
            (
                ExceptComments,
                vec!["a.php:1", "a.php:3", "a.php:4"],
                "3 matches in 1 file",
            ),
            (
                ExceptStringLiterals,
                vec!["a.php:1", "a.php:2", "a.php:4"],
                "4 matches in 1 file",
            ),
            (
                ExceptCommentsAndStringLiterals,
                vec!["a.php:1", "a.php:4"],
                "2 matches in 1 file",
            ),
            (
                Anywhere,
                vec!["a.php:1", "a.php:2", "a.php:3", "a.php:4"],
                "5 matches in 1 file",
            ),
        ] {
            modal.update_in(cx, |m, window, cx| m.pick_context(context, window, cx));
            cx.run_until_parked();
            assert_eq!(rows(cx), expected, "{context:?}");
            assert_eq!(summary(cx), matches, "{context:?}");
        }
        // The keyboard path walks the same menu: Anywhere, then In Comments.
        cx.dispatch_action(CycleFindContext);
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.context()), InComments);
        assert_eq!(rows(cx), ["a.php:2", "a.php:4"]);
        // The funnel and the pin are on screen.
        assert!(cx.debug_bounds("zenith-popup-header").is_some());
    }

    #[gpui::test]
    async fn test_find_in_files_mask_history_pick_sets_the_mask_and_ticks_it(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "needle\n", "b.js": "needle\n" }),
            cx,
        )
        .await;
        cx.update(|_, cx| mask_history::remember("*.php", cx));
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        // No mask yet: both files match.
        assert!(!modal.read_with(cx, |m, _| m.mask_enabled()));
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 2);
        // The action opens the dropdown and closes it again.
        cx.dispatch_action(ToggleFileMaskHistory);
        assert!(modal.read_with(cx, |m, _| m.mask_menu_open()));
        cx.dispatch_action(ToggleFileMaskHistory);
        assert!(!modal.read_with(cx, |m, _| m.mask_menu_open()));
        // In the mask box the arrow keys open it too, as in a combo box; in the
        // query box they still move the selection.
        cx.dispatch_action(menu::SelectNext);
        assert!(!modal.read_with(cx, |m, _| m.mask_menu_open()));
        modal.update_in(cx, |m, window, cx| m.focus_mask(window, cx));
        cx.dispatch_action(menu::SelectNext);
        assert!(modal.read_with(cx, |m, _| m.mask_menu_open()));
        cx.dispatch_action(menu::SelectPrevious);
        assert!(!modal.read_with(cx, |m, _| m.mask_menu_open()));
        // Picking the most recent mask sets the box, ticks it and narrows the list.
        modal.update_in(cx, |m, window, cx| m.pick_history_entry(0, window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, cx| m.mask_text(cx)), "*.php");
        assert!(modal.read_with(cx, |m, _| m.mask_enabled()));
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["a.php:1"]);
        // Picking the mask already in an unticked box still ticks it.
        modal.update(cx, |m, _| m.untick_mask());
        modal.update_in(cx, |m, window, cx| m.pick_history_entry(0, window, cx));
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.mask_enabled()));
        // Confirming a search that used a mask puts that mask first.
        modal.update_in(cx, |m, window, cx| m.set_mask("*.js", window, cx));
        cx.run_until_parked();
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| mask_history::entries(cx))[0], "*.js");
    }

    #[gpui::test]
    async fn test_find_in_files_pin_keeps_the_popup_open_when_focus_leaves(
        cx: &mut TestAppContext,
    ) {
        let (workspace, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "needle\n" }), cx).await;
        let is_open = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.active_modal::<find_in_files::FindInFilesModal>(cx)
                    .is_some()
            })
        };
        let none = gpui::Modifiers::none();
        let outside = gpui::point(px(4.), px(4.));
        assert!(!modal.read_with(cx, |m, _| m.is_pinned()));
        // Pinned: a click outside and moving focus away leave it open.
        cx.dispatch_action(TogglePinFindPopup);
        assert!(modal.read_with(cx, |m, _| m.is_pinned()));
        cx.simulate_mouse_down(outside, gpui::MouseButton::Left, none);
        cx.simulate_mouse_up(outside, gpui::MouseButton::Left, none);
        cx.run_until_parked();
        assert!(is_open(cx));
        let editor_focus = workspace.read_with(cx, |w, cx| gpui::Focusable::focus_handle(w, cx));
        cx.update(|window, cx| window.focus(&editor_focus, cx));
        cx.run_until_parked();
        assert!(is_open(cx));
        // Esc still closes it.
        cx.update(|window, cx| {
            window.focus(&gpui::Focusable::focus_handle(modal.read(cx), cx), cx)
        });
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        assert!(!is_open(cx));
        // Not pinned: a click outside dismisses.
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        assert!(is_open(cx));
        cx.simulate_mouse_down(outside, gpui::MouseButton::Left, none);
        cx.simulate_mouse_up(outside, gpui::MouseButton::Left, none);
        cx.run_until_parked();
        assert!(!is_open(cx));
    }

    #[gpui::test]
    async fn test_find_in_files_scope_tabs_set_the_include_globs(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let app_state = init_test(cx);
        for root in ["a", "b"] {
            app_state
                .fs
                .as_fake()
                .insert_tree(
                    format!("/root/{root}"),
                    serde_json::json!({ "x.php": "needle\n", "y.js": "needle\n" }),
                )
                .await;
        }
        let project = Project::test(
            app_state.fs.clone(),
            [path!("/root/a").as_ref(), path!("/root/b").as_ref()],
            cx,
        )
        .await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        // The active file lives in the second worktree, and is the only open one.
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    path!("/root/b/x.php").into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .unwrap();
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        let globs = |cx: &mut VisualTestContext| modal.read_with(cx, |m, cx| m.globs(cx));
        assert_eq!(rows(cx).len(), 4, "In Project: every file");
        assert!(globs(cx).is_empty());
        // Module: the active file's worktree, its name in the globs.
        modal.update_in(cx, |m, window, cx| m.pick_scope(Scope::Module, window, cx));
        cx.run_until_parked();
        assert_eq!(globs(cx), ["b"]);
        assert_eq!(rows(cx), ["x.php:1", "y.js:1"]);
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php", window, cx));
        cx.run_until_parked();
        assert_eq!(globs(cx), ["b/**/*.php"]);
        assert_eq!(rows(cx), ["x.php:1"]);
        modal.update_in(cx, |m, window, cx| m.set_mask("", window, cx));
        // Directory: the existing field.
        modal.update_in(cx, |m, window, cx| m.set_directory("a", window, cx));
        cx.run_until_parked();
        assert_eq!(globs(cx), ["a"]);
        // Scope (Open Files): only the tabs that were open.
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(Scope::OpenFiles, window, cx)
        });
        cx.run_until_parked();
        assert!(globs(cx).is_empty());
        assert_eq!(rows(cx), ["x.php:1"]);
        // The keyboard path cycles Scope back to In Project.
        cx.dispatch_action(CycleFindScope);
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.scope()), Scope::Project);
        assert_eq!(rows(cx).len(), 4);
    }

    #[gpui::test]
    async fn test_find_in_files_match_case_chip_keeps_only_the_exact_case(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "Foo\nfoo\nFOO\n" }), cx).await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        modal.update_in(cx, |m, window, cx| m.set_query("foo", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "a.php:2", "a.php:3"]);
        cx.dispatch_action(ToggleFindCase);
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:2"]);
        modal.update_in(cx, |m, window, cx| m.set_query("Foo", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1"]);
        // Off again: every case is back.
        cx.dispatch_action(ToggleFindCase);
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "a.php:2", "a.php:3"]);
    }

    #[gpui::test]
    async fn test_find_in_files_words_chip_drops_longer_words(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "foo\nfoobar\nbar foo baz\nbarfoo\n" }),
            cx,
        )
        .await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        modal.update_in(cx, |m, window, cx| m.set_query("foo", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "a.php:2", "a.php:3", "a.php:4"]);
        cx.dispatch_action(ToggleFindWord);
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "a.php:3"]);
        cx.dispatch_action(ToggleFindWord);
        cx.run_until_parked();
        assert_eq!(rows(cx).len(), 4);
    }

    #[gpui::test]
    async fn test_find_in_files_regex_chip_switches_between_pattern_and_literal(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "foo bar\nfooo\nfox\n",
                "b.php": "x fo+\\b y\n",
            }),
            cx,
        )
        .await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        let summary = |cx: &mut VisualTestContext| modal.read_with(cx, |m, cx| m.summary_text(cx));
        modal.update_in(cx, |m, window, cx| m.set_query(r"fo+\b", window, cx));
        cx.run_until_parked();
        // Off: the query is literal text, found only where it is written out.
        assert_eq!(rows(cx), ["b.php:1"]);
        cx.dispatch_action(ToggleFindRegex);
        cx.run_until_parked();
        // On: "fo" then more o's then a word edge; "fox" has none.
        assert_eq!(rows(cx), ["a.php:1", "a.php:2", "b.php:1"]);
        // An unfinished pattern is no error: nothing listed, nothing thrown.
        modal.update_in(cx, |m, window, cx| m.set_query("fo(", window, cx));
        cx.run_until_parked();
        assert!(rows(cx).is_empty());
        assert_eq!(summary(cx), "0 matches in 0 files");
        // Finishing it brings the hits back.
        modal.update_in(cx, |m, window, cx| m.set_query("fo(o)+$", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:2"]);
        // Off again, the same text is literal: "fo(" is not special and not found.
        cx.dispatch_action(ToggleFindRegex);
        modal.update_in(cx, |m, window, cx| m.set_query("fo(", window, cx));
        cx.run_until_parked();
        assert!(rows(cx).is_empty());
    }

    #[gpui::test]
    async fn test_find_in_files_mask_ticks_itself_and_narrows_until_unticked(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "needle\n",
                "b.js": "needle\n",
                "c.css": "needle\n",
            }),
            cx,
        )
        .await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        let enabled = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.mask_enabled());
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert!(!enabled(cx));
        assert_eq!(rows(cx).len(), 3);
        // A blank mask does not tick the box.
        modal.update_in(cx, |m, window, cx| m.set_mask("  ", window, cx));
        cx.run_until_parked();
        assert!(!enabled(cx));
        // Typing a mask ticks it and narrows the list.
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php", window, cx));
        cx.run_until_parked();
        assert!(enabled(cx));
        assert_eq!(rows(cx), ["a.php:1"]);
        // Unticking widens the list and keeps the text.
        cx.dispatch_action(ToggleFindMask);
        cx.run_until_parked();
        assert!(!enabled(cx));
        assert_eq!(modal.read_with(cx, |m, cx| m.mask_text(cx)), "*.php");
        assert_eq!(rows(cx), ["a.php:1", "b.js:1", "c.css:1"]);
        // Ticking again brings the same mask back.
        cx.dispatch_action(ToggleFindMask);
        cx.run_until_parked();
        assert!(enabled(cx));
        assert_eq!(rows(cx), ["a.php:1"]);
        // Several masks, comma-separated.
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php, *.js", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "b.js:1"]);
        assert_eq!(modal.read_with(cx, |m, cx| m.globs(cx)), ["*.php", "*.js"]);
    }

    #[gpui::test]
    async fn test_find_in_files_mask_applies_inside_the_directory_when_ticked(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "inc": { "a.php": "needle\n", "c.js": "needle\n", "d.css": "needle\n" },
                "src": { "b.php": "needle\n" },
            }),
            cx,
        )
        .await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        let globs = |cx: &mut VisualTestContext| modal.read_with(cx, |m, cx| m.globs(cx));
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        modal.update_in(cx, |m, window, cx| m.set_directory("inc", window, cx));
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php, *.js", window, cx));
        cx.run_until_parked();
        assert_eq!(globs(cx), ["inc/**/*.php", "inc/**/*.js"]);
        assert_eq!(rows(cx), ["a.php:1", "c.js:1"]);
        // Unticked, the whole directory is searched again, and nothing outside it.
        cx.dispatch_action(ToggleFindMask);
        cx.run_until_parked();
        assert_eq!(globs(cx), ["inc"]);
        assert_eq!(rows(cx), ["a.php:1", "c.js:1", "d.css:1"]);
    }

    #[gpui::test]
    async fn test_find_in_files_popup_moves_when_its_header_is_dragged(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({}), cx).await;
        let start = cx
            .debug_bounds("zenith-popup-drag")
            .expect("the header is a drag handle")
            .center();
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, none);
        for step in 1..=4 {
            let delta = gpui::point(px(30. * step as f32), px(20. * step as f32));
            cx.simulate_mouse_move(start + delta, gpui::MouseButton::Left, none);
        }
        cx.simulate_mouse_up(start, gpui::MouseButton::Left, none);
        assert!(modal.read_with(cx, |m, _| m.dragged()));
    }

    #[gpui::test]
    async fn test_popup_moves_when_its_header_is_dragged(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        open_on(Tab::Files, &workspace, cx);
        let start = cx
            .debug_bounds("zenith-popup-drag")
            .expect("the header is a drag handle")
            .center();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open")
        });
        assert_eq!(
            modal.read_with(cx, |modal, _| modal.frame.offset),
            gpui::Point::default()
        );
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, none);
        for step in 1..=4 {
            let delta = gpui::point(px(30. * step as f32), px(20. * step as f32));
            cx.simulate_mouse_move(start + delta, gpui::MouseButton::Left, none);
        }
        cx.simulate_mouse_up(start, gpui::MouseButton::Left, none);
        let offset = modal.read_with(cx, |modal, _| modal.frame.offset);
        assert!(offset.x > px(0.) && offset.y > px(0.), "{offset:?}");
    }

    #[gpui::test]
    async fn test_opens_with_nothing_focused(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        workspace.update_in(cx, |workspace, window, cx| {
            window.blur(cx);
            SearchEverywhere::open(workspace, Tab::Files, window, cx);
            assert!(workspace.active_modal::<SearchEverywhere>(cx).is_some());
        });
        cx.run_until_parked();
        // The funnel shows on All only.
        assert!(cx.debug_bounds("zenith-search-filter").is_none());
        open_on(Tab::All, &workspace, cx);
        assert!(cx.debug_bounds("zenith-search-filter").is_some());
    }

    /// A workspace with `src/main.rs` and `src/lib.rs` already opened.
    async fn workspace_with_recent_files(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                json!({ "src": { "main.rs": "", "lib.rs": "" } }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let worktree_id = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .unwrap()
                .read(cx)
                .id()
        });
        for file in ["src/main.rs", "src/lib.rs"] {
            workspace
                .update_in(cx, |workspace, window, cx| {
                    let path = ProjectPath {
                        worktree_id,
                        path: RelPath::from_unix_str(file).unwrap().into(),
                    };
                    workspace.open_path(path, None, true, window, cx)
                })
                .await
                .unwrap();
        }
        (workspace, cx)
    }

    fn width_of(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} was not painted"))
            .size
            .width
    }

    #[gpui::test]
    async fn test_list_and_footer_span_the_whole_popup(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        for tab in [Tab::All, Tab::Files, Tab::Recent] {
            open_on(tab, &workspace, cx);
            if tab != Tab::Recent {
                cx.simulate_input("main");
                cx.run_until_parked();
            }
            let card = width_of(cx, "zenith-popup-drag");
            let footer = cx.debug_bounds("zenith-popup-footer").expect("footer");
            let left = cx
                .debug_bounds("zenith-tool-windows")
                .map_or(Pixels::ZERO, |tools| tools.size.width);
            assert_eq!(
                footer.size.width + left,
                card,
                "{tab:?}: dead strip at the right"
            );
            workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        }
        // Find in Files owns its list, so check its rows and footer too.
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("fn", window, cx));
        cx.run_until_parked();
        let card = width_of(cx, "zenith-popup-drag");
        assert_eq!(width_of(cx, "zenith-popup-footer"), card);
        assert_eq!(width_of(cx, "zenith-find-preview"), card);
    }

    /// Drags the bottom-right grip by `by`.
    fn drag_grip(cx: &mut VisualTestContext, by: gpui::Point<Pixels>) {
        let start = cx
            .debug_bounds("zenith-popup-resize")
            .expect("the corner is a resize grip")
            .center();
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, none);
        for step in 1..=4 {
            cx.simulate_mouse_move(
                start + by * (step as f32 / 4.),
                gpui::MouseButton::Left,
                none,
            );
        }
        cx.simulate_mouse_up(start + by, gpui::MouseButton::Left, none);
        cx.run_until_parked();
    }

    /// Resizes the open Search Everywhere by a pointer move that may leave the window.
    fn resize_by(
        workspace: &Entity<Workspace>,
        by: gpui::Point<Pixels>,
        cx: &mut VisualTestContext,
    ) {
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open")
        });
        let grip = cx.debug_bounds("zenith-popup-resize").unwrap().center();
        modal.update_in(cx, |modal, window, cx| {
            modal.frame.resize_to(PopupKind::Search, grip, window, cx);
            modal
                .frame
                .resize_to(PopupKind::Search, grip + by, window, cx);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn card_size(cx: &mut VisualTestContext) -> gpui::Size<Pixels> {
        let bounds = cx.debug_bounds("zenith-popup-drag").expect("header");
        let resize = cx.debug_bounds("zenith-popup-resize").expect("grip");
        // The grip sits in the card's bottom-right corner.
        gpui::size(bounds.size.width, resize.bottom() - bounds.top())
    }

    #[gpui::test]
    async fn test_corner_grip_resizes_within_limits_and_is_remembered(cx: &mut TestAppContext) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Files, &workspace, cx);
        let before = card_size(cx);
        drag_grip(cx, gpui::point(px(120.), px(80.)));
        let after = card_size(cx);
        assert_eq!(after.width - before.width, px(120.));
        assert_eq!(after.height - before.height, px(80.));
        // Too far: held inside the window.
        resize_by(&workspace, gpui::point(px(5000.), px(5000.)), cx);
        let window = cx.update(|window, _| window.viewport_size());
        let huge = card_size(cx);
        assert!(
            huge.width <= window.width * 0.95 + px(0.5),
            "{huge:?} in {window:?}"
        );
        assert!(huge.height < window.height, "{huge:?} in {window:?}");
        // Too small: held above the minimum, still usable.
        resize_by(&workspace, gpui::point(px(-9000.), px(-9000.)), cx);
        let tiny = card_size(cx);
        let rem = cx.update(|window, _| window.rem_size());
        assert!(
            tiny.width >= rem * 28. - popup::BORDER - px(0.5),
            "{tiny:?}"
        );
        assert!(tiny.height >= px(120.), "{tiny:?}");
        // The list and its footer still fill the resized card.
        cx.simulate_input("main");
        cx.run_until_parked();
        let card = width_of(cx, "zenith-popup-drag");
        assert_eq!(width_of(cx, "zenith-popup-footer"), card);
        // The size outlives the popup, for the session.
        drag_grip(cx, gpui::point(px(60.), px(0.)));
        let sized = card_size(cx);
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        open_on(Tab::Files, &workspace, cx);
        assert_eq!(card_size(cx), sized);
        // Recent Files keeps a size of its own.
        open_on(Tab::Recent, &workspace, cx);
        assert_ne!(card_size(cx).width, sized.width);
    }

    #[gpui::test]
    async fn test_widening_a_card_dragged_to_the_left_edge_does_not_move_its_corner(
        cx: &mut TestAppContext,
    ) {
        let (workspace, cx) = workspace_with_recent_files(cx).await;
        open_on(Tab::Files, &workspace, cx);
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<SearchEverywhere>(cx)
                .expect("open")
        });
        let from = gpui::point(px(900.), px(100.));
        modal.update_in(cx, |modal, window, cx| {
            modal.frame.drag_to(from, window);
            modal
                .frame
                .drag_to(from - gpui::point(px(660.), px(0.)), window);
            cx.notify();
        });
        cx.run_until_parked();
        let left = cx.debug_bounds("zenith-popup-drag").unwrap().origin.x;
        assert!(left < px(60.), "{left:?}");
        // Wider than the window allows: the cap in `resize_to` and in `size` agree.
        resize_by(&workspace, gpui::point(px(5000.), px(0.)), cx);
        let bounds = cx.debug_bounds("zenith-popup-drag").unwrap();
        assert_eq!(bounds.origin.x, left);
        let window = cx.update(|window, _| window.viewport_size());
        assert!(bounds.size.width <= window.width * 0.95, "{bounds:?}");
    }

    #[gpui::test]
    async fn test_find_in_files_resizes_and_keeps_list_and_footer_full_width(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "add_action();\n" }), cx).await;
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        let before = card_size(cx);
        drag_grip(cx, gpui::point(px(100.), px(60.)));
        let after = card_size(cx);
        assert_eq!(after.width - before.width, px(100.));
        assert_eq!(after.height - before.height, px(60.));
        assert_eq!(width_of(cx, "zenith-popup-footer"), after.width);
        assert_eq!(width_of(cx, "zenith-find-hit-0"), after.width);
        // The extra height goes to the result list.
        let footer = cx.debug_bounds("zenith-popup-footer").unwrap();
        assert_eq!(
            footer.bottom(),
            cx.debug_bounds("zenith-popup-resize").unwrap().bottom()
        );
        // Shrinking stops where the query fields, the preview and the footer still fit.
        let grip = cx.debug_bounds("zenith-popup-resize").unwrap().center();
        modal.update_in(cx, |m, window, cx| {
            m.resize_between(grip, grip - gpui::point(px(9000.), px(9000.)), window, cx)
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-find-preview").is_some());
        assert!(card_size(cx).height >= px(449.));
    }

    fn preview_height_of(cx: &mut VisualTestContext) -> Pixels {
        cx.debug_bounds("zenith-find-preview")
            .expect("preview painted")
            .size
            .height
    }

    /// Drags the splitter between the list and the preview by `by`, like a user.
    fn drag_splitter(cx: &mut VisualTestContext, by: Pixels) {
        let start = cx
            .debug_bounds("zenith-find-splitter")
            .expect("a splitter between list and preview")
            .center();
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, none);
        for step in 1..=4 {
            cx.simulate_mouse_move(
                start + gpui::point(px(0.), by * (step as f32 / 4.)),
                gpui::MouseButton::Left,
                none,
            );
        }
        cx.simulate_mouse_up(
            start + gpui::point(px(0.), by),
            gpui::MouseButton::Left,
            none,
        );
        cx.run_until_parked();
    }

    async fn open_with_hit(
        cx: &mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<find_in_files::FindInFilesModal>,
        &mut VisualTestContext,
    ) {
        let (workspace, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "add_action();\n" }), cx).await;
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        (workspace, modal, cx)
    }

    #[gpui::test]
    async fn test_splitter_drag_resizes_the_preview_within_limits(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        let default = preview_height_of(cx);
        assert_eq!(default, px(214.));
        // Up grows the preview, down shrinks it.
        drag_splitter(cx, px(-40.));
        assert_eq!(preview_height_of(cx), default + px(40.));
        drag_splitter(cx, px(30.));
        assert_eq!(preview_height_of(cx), default + px(10.));
        // Down as far as the window allows: held at the least.
        drag_splitter(cx, px(400.));
        assert_eq!(preview_height_of(cx), px(80.));
        // Up past the window: the list keeps three rows, and the preview the rest.
        let splitter = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        let room =
            cx.debug_bounds("zenith-find-results").unwrap().size.height + preview_height_of(cx);
        modal.update_in(cx, |m, window, cx| {
            m.split_between(
                splitter,
                splitter - gpui::point(px(0.), px(9000.)),
                window,
                cx,
            )
        });
        cx.run_until_parked();
        assert_eq!(preview_height_of(cx), room - px(3. * 24.));
        let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
        assert!(list >= px(3. * 24.) - px(0.5), "{list:?}");
        // Shrinking the popup afterwards still leaves the list its rows.
        let grip = cx.debug_bounds("zenith-popup-resize").unwrap().center();
        modal.update_in(cx, |m, window, cx| {
            m.resize_between(grip, grip - gpui::point(px(0.), px(9000.)), window, cx)
        });
        cx.run_until_parked();
        let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
        assert!(list >= px(3. * 24.) - px(0.5), "{list:?}");
    }

    #[gpui::test]
    async fn test_splitter_follows_the_pointer_in_a_popup_nobody_resized(cx: &mut TestAppContext) {
        let (_, _, cx) = open_with_hit(cx).await;
        let before = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        drag_splitter(cx, px(-40.));
        let after = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        // The preview took its room from the list, not from the window below.
        assert_eq!(after.y, before.y - px(40.));
        assert_eq!(preview_height_of(cx), px(254.));
        drag_splitter(cx, px(25.));
        let again = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        assert_eq!(again.y, after.y + px(25.));
    }

    #[gpui::test]
    async fn test_pressing_the_splitter_in_a_short_window_moves_nothing(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        // Short enough that the unsized popup holds the preview below its default.
        cx.simulate_resize(gpui::size(px(1400.), px(700.)));
        modal.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let handle = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        let preview = preview_height_of(cx);
        assert!(preview < px(214.), "{preview:?}");
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(handle, gpui::MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(preview_height_of(cx), preview);
        assert_eq!(
            cx.debug_bounds("zenith-find-splitter").unwrap().center(),
            handle
        );
        for step in 1..=4 {
            cx.simulate_mouse_move(
                handle - gpui::point(px(0.), px(10. * step as f32)),
                gpui::MouseButton::Left,
                none,
            );
        }
        cx.simulate_mouse_up(
            handle - gpui::point(px(0.), px(40.)),
            gpui::MouseButton::Left,
            none,
        );
        cx.run_until_parked();
        assert_eq!(preview_height_of(cx), preview + px(40.));
        assert_eq!(
            cx.debug_bounds("zenith-find-splitter").unwrap().center().y,
            handle.y - px(40.)
        );
    }

    #[gpui::test]
    async fn test_pressing_the_splitter_without_dragging_stores_and_pins_nothing(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) = open_with_hit(cx).await;
        cx.simulate_resize(gpui::size(px(1400.), px(700.)));
        modal.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let handle = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(handle, gpui::MouseButton::Left, none);
        cx.simulate_mouse_up(handle, gpui::MouseButton::Left, none);
        cx.run_until_parked();
        // The press leaves the query focused, for typing.
        assert!(modal.update_in(cx, |m, window, cx| m.query_focused(window, cx)));
        // A click is no resize: a bigger window shows the default preview again,
        // and an unpinned popup that grows with it.
        cx.simulate_resize(gpui::size(px(1400.), px(1200.)));
        modal.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(preview_height_of(cx), px(214.));
    }

    #[gpui::test]
    async fn test_results_are_grouped_by_file(cx: &mut TestAppContext) {
        use find_in_files::Row;
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                "a.php": "needle\nx\nneedle\n",
                "b.php": "needle\n",
            }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.rows().to_vec()),
            [
                Row::File {
                    first_hit: 0,
                    count: 2
                },
                Row::Hit(0),
                Row::Hit(1),
                Row::File {
                    first_hit: 2,
                    count: 1
                },
                Row::Hit(2),
            ]
        );
        // The group rows are drawn, above their hits; the arrows skip them.
        let file = cx.debug_bounds("zenith-find-file-0").expect("group row");
        let hit = cx.debug_bounds("zenith-find-hit-0").expect("first hit");
        assert!(file.bottom() <= hit.top(), "{file:?} {hit:?}");
        assert!(cx.debug_bounds("zenith-find-file-3").is_some());
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 1);
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 2);
    }

    #[gpui::test]
    async fn test_selection_scrolls_to_its_row_not_its_hit_index(cx: &mut TestAppContext) {
        let files: serde_json::Map<String, serde_json::Value> = (0..40)
            .map(|ix| (format!("f{ix:02}.php"), "needle\n".into()))
            .collect();
        let (_, modal, cx) = open_find_in_files(files.into(), cx).await;
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        cx.dispatch_action(menu::SelectLast);
        cx.run_until_parked();
        // 40 files make 80 rows: hit 39 is row 79, far below the first screen.
        let list = cx.debug_bounds("zenith-find-results").expect("list");
        let last = cx
            .debug_bounds("zenith-find-hit-39")
            .expect("the last hit is scrolled into view");
        assert!(last.bottom() <= list.bottom() + px(1.), "{last:?} {list:?}");
        // Back at the top its group row is in view too, not just the first hit.
        cx.dispatch_action(menu::SelectFirst);
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-find-file-0").is_some());
    }

    #[gpui::test]
    async fn test_clicking_a_first_hit_does_not_scroll_the_list(cx: &mut TestAppContext) {
        let files: serde_json::Map<String, serde_json::Value> = (0..40)
            .map(|ix| (format!("f{ix:02}.php"), "needle\n".into()))
            .collect();
        let (workspace, modal, cx) = open_find_in_files(files.into(), cx).await;
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        // The selection is below the row that gets clicked.
        cx.dispatch_action(menu::SelectLast);
        cx.run_until_parked();
        // Hit 10 (row 21) at the top edge, its file's header just above the viewport.
        modal.update(cx, |m, cx| {
            m.set_list_offset(px(-21. * 24.));
            cx.notify();
        });
        cx.run_until_parked();
        let before = modal.read_with(cx, |m, _| m.list_offset());
        let at = cx
            .debug_bounds("zenith-find-hit-10")
            .expect("hit 10 at the top edge")
            .center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 10);
        // The row stays under the pointer, so the second click of a double-click lands on it.
        assert_eq!(modal.read_with(cx, |m, _| m.list_offset()), before);
        let double = |cx: &mut VisualTestContext| {
            cx.simulate_event(gpui::MouseDownEvent {
                position: at,
                modifiers: gpui::Modifiers::none(),
                button: gpui::MouseButton::Left,
                click_count: 2,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                position: at,
                modifiers: gpui::Modifiers::none(),
                button: gpui::MouseButton::Left,
                click_count: 2,
            });
        };
        double(cx);
        cx.run_until_parked();
        assert!(workspace.update(cx, |w, cx| {
            w.active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_none()
        }));
    }

    #[gpui::test]
    async fn test_a_long_file_name_keeps_the_count_and_editable_pills_inside(
        cx: &mut TestAppContext,
    ) {
        let name = format!("{}.php", "long_".repeat(400));
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ name: "needle\n" }), cx).await;
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        let row = cx.debug_bounds("zenith-find-file-0").expect("group row");
        let count = cx.debug_bounds("zenith-find-file-count-0").expect("count");
        assert!(count.right() <= row.right(), "{count:?} {row:?}");
        assert!(count.size.width > px(0.), "{count:?}");
        // The name shortens on one line instead of wrapping or pushing the pill out.
        let name = cx.debug_bounds("zenith-find-file-name-0").expect("name");
        assert!(name.size.height < px(24.), "{name:?}");
        assert!(name.right() <= count.left(), "{name:?} {count:?}");
        let preview_name = cx.debug_bounds("zenith-find-preview-name").expect("name");
        assert!(preview_name.size.height < px(24.), "{preview_name:?}");
        let header = cx
            .debug_bounds("zenith-find-preview-header")
            .expect("header");
        let editable = cx.debug_bounds("zenith-find-editable").expect("pill");
        assert!(
            editable.right() <= header.right(),
            "{editable:?} {header:?}"
        );
        assert!(editable.size.width > px(0.), "{editable:?}");
    }

    #[gpui::test]
    async fn test_splitter_shows_focus_only_for_keyboard_focus(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        modal.update_in(cx, |m, window, cx| m.focus_splitter(window, cx));
        cx.simulate_keystrokes("left");
        assert!(modal.update_in(cx, |m, window, _| m.splitter_focus_visible(window)));
        // The pointer takes over: focus stays, the accent does not.
        let at = cx.debug_bounds("zenith-find-results").unwrap().center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        assert!(modal.update_in(cx, |m, window, _| m.splitter_focused(window)));
        assert!(!modal.update_in(cx, |m, window, _| m.splitter_focus_visible(window)));
    }

    #[gpui::test]
    async fn test_preview_header_names_the_line(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "src": { "a.php": "needle\nx\nx\nx\nx\nneedle\n" } }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.preview_title()),
            "src · line 1"
        );
        cx.dispatch_action(menu::SelectNext);
        cx.run_until_parked();
        let title = modal.read_with(cx, |m, _| m.preview_title());
        assert_eq!(title, "src · line 6");
        // The header is on screen with the Editable pill, 28 px tall.
        let header = cx
            .debug_bounds("zenith-find-preview-header")
            .expect("header");
        assert_eq!(header.size.height, px(28.));
        assert!(cx.debug_bounds("zenith-find-editable").is_some());
        // No hit, no header text.
        modal.update_in(cx, |m, window, cx| m.set_query("zzz", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.preview_title()), "");
        assert!(cx.debug_bounds("zenith-find-editable").is_none());
    }

    /// The board sizes are at a 16 px rem; the test font is 14.
    fn ui_font_16(cx: &mut VisualTestContext) {
        use gpui::BorrowAppContext as _;
        cx.update(|window, cx| {
            cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(16.0.into())
                })
            });
            window.refresh();
        });
        cx.run_until_parked();
    }

    /// Where `selector` was painted; all zero when it was not.
    fn painted(cx: &mut VisualTestContext, selector: &'static str) -> gpui::Bounds<Pixels> {
        cx.debug_bounds(selector).unwrap_or_default()
    }

    /// Board 17 (Find in Files).
    #[gpui::test]
    async fn test_find_in_files_matches_board_17_sizes(cx: &mut TestAppContext) {
        let (_, _, cx) = open_with_hit(cx).await;
        ui_font_16(cx);
        let header = painted(cx, "zenith-popup-header");
        let footer = painted(cx, "zenith-popup-footer");
        let query = painted(cx, "zenith-find-query");
        let mask = painted(cx, "zenith-find-mask-field");
        let file = painted(cx, "zenith-find-file-0");
        let hit = painted(cx, "zenith-find-hit-0");
        let line = painted(cx, "zenith-find-line-0");
        let bar = painted(cx, "zenith-find-splitter");
        let area = painted(cx, "zenith-find-splitter-hit");
        let grip = painted(cx, "zenith-find-splitter-grip");
        let chevron = painted(cx, "zenith-find-file-chevron-0");
        let icon = painted(cx, "zenith-find-file-icon-0");
        let count = painted(cx, "zenith-find-file-count-0");
        let funnel = painted(cx, "zenith-find-scope-funnel");
        let history = painted(cx, "zenith-find-mask-history-icon");
        let history_chevron = painted(cx, "zenith-find-mask-history-chevron");
        let found = painted(cx, "zenith-find-count");
        let found_text = painted(cx, "zenith-find-count-text");
        let dot = painted(cx, "zenith-find-footer-dot");
        let measured = [
            ("header height", header.size.height),
            ("footer height", footer.size.height),
            ("file row height", file.size.height),
            ("hit row height", hit.size.height),
            ("find field height", query.size.height),
            ("include field height", mask.size.height),
            ("header to find field", query.top() - header.bottom()),
            ("find to include field", mask.top() - query.bottom()),
            ("include field to first row", file.top() - mask.bottom()),
            ("splitter height", bar.size.height),
            ("splitter hit height", area.size.height),
            ("grip below splitter top", grip.top() - bar.top()),
            ("line number inset", line.left() - hit.left()),
            ("file chevron", chevron.size.width),
            ("file icon", icon.size.width),
            ("count pill height", count.size.height),
            ("count pill width", count.size.width),
            ("scope funnel", funnel.size.width),
            ("mask history icon", history.size.width),
            ("mask history chevron", history_chevron.size.width),
            ("count right padding", found.right() - found_text.right()),
            ("footer has a dot", dot.size.width.min(px(1.))),
        ];
        assert_eq!(
            measured,
            [
                ("header height", px(44.)),
                ("footer height", px(34.)),
                ("file row height", px(24.)),
                ("hit row height", px(24.)),
                ("find field height", px(34.)),
                ("include field height", px(32.)),
                ("header to find field", px(5.)),
                ("find to include field", px(9.)),
                ("include field to first row", px(7.)),
                ("splitter height", px(12.)),
                ("splitter hit height", px(24.)),
                ("grip below splitter top", px(4.5)),
                ("line number inset", px(46.)),
                ("file chevron", px(11.)),
                ("file icon", px(16.)),
                ("count pill height", px(16.)),
                ("count pill width", px(20.)),
                ("scope funnel", px(14.)),
                ("mask history icon", px(15.)),
                ("mask history chevron", px(11.)),
                ("count right padding", px(8.)),
                ("footer has a dot", px(1.)),
            ]
        );
    }

    /// Board 17: the query is typed in the code font at 13.5 px, the mask at 13 px.
    #[gpui::test]
    async fn test_find_in_files_types_in_the_code_font(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        let (fonts, code) = modal.update_in(cx, |m, _, cx| {
            let code = theme::theme_settings(cx).buffer_font(cx).family.clone();
            (m.field_fonts(cx), code)
        });
        let size = |px_at_16: f32| gpui::AbsoluteLength::Rems(gpui::rems(px_at_16 / 16.));
        assert_eq!(fonts, [(code.clone(), size(13.5)), (code, size(13.))]);
    }

    #[test]
    fn test_splitter_label_names_the_height() {
        assert_eq!(
            find_view::splitter_label(px(213.6)),
            "Resize preview, 214 pixels"
        );
    }

    #[gpui::test]
    async fn test_splitter_has_a_grip_and_a_readout_only_while_dragging(cx: &mut TestAppContext) {
        let (_, _modal, cx) = open_with_hit(cx).await;
        let grip = cx.debug_bounds("zenith-find-splitter-grip").expect("grip");
        assert_eq!((grip.size.width, grip.size.height), (px(36.), px(4.)));
        assert!(cx.debug_bounds("zenith-find-split-readout").is_none());
        let start = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, none);
        for step in 1..=4 {
            cx.simulate_mouse_move(
                start - gpui::point(px(0.), px(5. * step as f32)),
                gpui::MouseButton::Left,
                none,
            );
        }
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-find-split-readout").is_some());
        assert!(cx.debug_bounds("zenith-find-split-min").is_none());
        cx.simulate_mouse_up(
            start - gpui::point(px(0.), px(20.)),
            gpui::MouseButton::Left,
            none,
        );
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-find-split-readout").is_none());
    }

    #[gpui::test]
    async fn test_splitter_at_the_floor_shows_the_min_tag(cx: &mut TestAppContext) {
        let (_, _modal, cx) = open_with_hit(cx).await;
        let start = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, none);
        for step in 1..=4 {
            cx.simulate_mouse_move(
                start + gpui::point(px(0.), px(100. * step as f32)),
                gpui::MouseButton::Left,
                none,
            );
        }
        cx.run_until_parked();
        assert_eq!(preview_height_of(cx), px(80.));
        assert!(cx.debug_bounds("zenith-find-split-min").is_some());
        assert!(cx.debug_bounds("zenith-find-split-readout").is_none());
        cx.simulate_mouse_up(
            start + gpui::point(px(0.), px(400.)),
            gpui::MouseButton::Left,
            none,
        );
        cx.run_until_parked();
        assert!(cx.debug_bounds("zenith-find-split-min").is_none());
    }

    /// The keymaps are not loaded in tests: binds the keys the splitter meets in the app,
    /// the base keymap's context-less ones and the `zenith.json` block for the splitter.
    fn bind_splitter_keys(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            cx.bind_keys([
                gpui::KeyBinding::new("up", menu::SelectPrevious, None),
                gpui::KeyBinding::new("down", menu::SelectNext, None),
                gpui::KeyBinding::new("home", menu::SelectFirst, None),
                gpui::KeyBinding::new("end", menu::SelectLast, None),
                gpui::KeyBinding::new("enter", menu::Confirm, None),
                gpui::KeyBinding::new("tab", menu::SelectNext, None),
                gpui::KeyBinding::new("shift-tab", menu::SelectPrevious, None),
                gpui::KeyBinding::new("tab", picker::ConfirmCompletion, Some("Picker > Editor")),
                gpui::KeyBinding::new(
                    "tab",
                    picker::ConfirmCompletion,
                    Some("FindInFilesSplitter"),
                ),
                gpui::KeyBinding::new("shift-tab", FocusPreviousField, Some("FindInFilesSplitter")),
            ])
        });
    }

    #[gpui::test]
    async fn test_arrow_keys_on_the_focused_splitter_resize_the_preview(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        bind_splitter_keys(cx);
        let default = preview_height_of(cx);
        modal.update_in(cx, |m, window, cx| m.focus_splitter(window, cx));
        cx.simulate_keystrokes("up");
        assert_eq!(preview_height_of(cx), default + px(10.));
        cx.simulate_keystrokes("down down");
        assert_eq!(preview_height_of(cx), default - px(10.));
        // The least the preview keeps.
        for _ in 0..30 {
            cx.simulate_keystrokes("down");
        }
        assert_eq!(preview_height_of(cx), px(80.));
        // The keys moved no result: the selection is where it was.
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 0);
    }

    #[gpui::test]
    async fn test_tab_leaves_the_splitter_and_moves_no_height(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        bind_splitter_keys(cx);
        // Plan UI-15 D6: the chips, scope, mask toggle and history are Tab stops before the splitter.
        cx.update(|_, cx| {
            cx.bind_keys([
                gpui::KeyBinding::new(
                    "tab",
                    picker::ConfirmCompletion,
                    Some(find_view::CONTROL_CONTEXT),
                ),
                gpui::KeyBinding::new(
                    "shift-tab",
                    FocusPreviousField,
                    Some(find_view::CONTROL_CONTEXT),
                ),
            ])
        });
        let focus = |cx: &mut VisualTestContext| {
            modal.update_in(cx, |m, window, cx| {
                (m.query_focused(window, cx), m.splitter_focused(window))
            })
        };
        let at = |cx: &mut VisualTestContext| {
            modal.update_in(cx, |m, window, cx| m.focused_control(window, cx))
        };
        // Tab from the query box reaches the splitter: seven stops (three chips, scope, mask
        // toggle, mask, history) are between, so eight Tabs.
        assert_eq!(focus(cx), (true, false));
        cx.simulate_keystrokes("tab tab tab tab tab tab tab tab");
        assert_eq!(focus(cx), (false, true));
        cx.simulate_keystrokes("up");
        let grown = preview_height_of(cx);
        // Tab goes on to the query box and does not resize the preview.
        cx.simulate_keystrokes("tab");
        assert_eq!(focus(cx), (true, false));
        assert_eq!(preview_height_of(cx), grown);
        // Shift-Tab goes back, to the control before the splitter.
        cx.simulate_keystrokes("tab tab tab tab tab tab tab tab");
        assert_eq!(focus(cx), (false, true));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(at(cx), Some("history"));
        assert_eq!(preview_height_of(cx), grown);
    }

    #[gpui::test]
    async fn test_enter_home_and_end_on_the_focused_splitter(cx: &mut TestAppContext) {
        let (workspace, modal, cx) = open_with_hit(cx).await;
        bind_splitter_keys(cx);
        let default = preview_height_of(cx);
        modal.update_in(cx, |m, window, cx| m.focus_splitter(window, cx));
        cx.simulate_keystrokes("up up");
        assert_eq!(preview_height_of(cx), default + px(20.));
        // Enter resets it and does not open the hit.
        cx.simulate_keystrokes("enter");
        assert_eq!(preview_height_of(cx), default);
        assert!(
            workspace.read_with(cx, |w, cx| w
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_some()),
            "Enter opened the hit instead"
        );
        // End: the least the preview keeps. Home: the most the list leaves, more than it has.
        cx.simulate_keystrokes("end");
        assert_eq!(preview_height_of(cx), px(80.));
        cx.simulate_keystrokes("home");
        let tallest = preview_height_of(cx);
        assert!(tallest > default, "{tallest:?}");
        let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
        assert!(list >= px(3. * 24.) - px(0.5), "{list:?}");
        assert_eq!(modal.read_with(cx, |m, _| m.selected_index()), 0);
    }

    #[gpui::test]
    async fn test_replace_row_fits_in_a_short_window(cx: &mut TestAppContext) {
        let (workspace, _, cx) = open_with_hit(cx).await;
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, true, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.simulate_resize(gpui::size(px(1400.), px(700.)));
        modal.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        // The body (under the header) stays within the popup's cap: the window
        // less 180 px.
        let header = cx.debug_bounds("zenith-popup-drag").unwrap();
        let footer = cx.debug_bounds("zenith-popup-footer").unwrap();
        let body = footer.bottom() - header.bottom();
        assert!(body <= px(700. - 180.), "{body:?}");
    }

    #[gpui::test]
    async fn test_a_stored_preview_height_is_held_to_a_smaller_window(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        // Set in a roomier window, or by a bigger drag: far more than any window holds.
        cx.update(|_, cx| popup::set_preview_height(px(5000.), cx));
        modal.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let check = |cx: &mut VisualTestContext| {
            let window = cx.update(|window, _| window.viewport_size());
            let footer = cx.debug_bounds("zenith-popup-footer").expect("footer");
            let grip = cx.debug_bounds("zenith-popup-resize").expect("grip");
            assert!(footer.bottom() <= window.height, "{footer:?} in {window:?}");
            assert!(grip.bottom() <= window.height, "{grip:?} in {window:?}");
            let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
            assert!(list >= px(3. * 24.) - px(0.5), "{list:?} in {window:?}");
        };
        check(cx);
        cx.simulate_resize(gpui::size(px(1400.), px(800.)));
        modal.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        check(cx);
    }

    #[gpui::test]
    async fn test_splitter_height_outlives_the_popup_and_double_click_resets_it(
        cx: &mut TestAppContext,
    ) {
        let (workspace, _, cx) = open_with_hit(cx).await;
        drag_splitter(cx, px(-50.));
        assert_eq!(preview_height_of(cx), px(264.));
        // The height is the session's: a reopened popup keeps it.
        workspace.update_in(cx, |w, window, cx| w.hide_modal(window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| m.set_query("add_action", window, cx));
        cx.run_until_parked();
        assert_eq!(preview_height_of(cx), px(264.));
        // A double-click on the handle puts the default back.
        let handle = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        for _ in 0..2 {
            cx.simulate_event(gpui::MouseDownEvent {
                position: handle,
                modifiers: gpui::Modifiers::none(),
                button: gpui::MouseButton::Left,
                click_count: 2,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                position: handle,
                modifiers: gpui::Modifiers::none(),
                button: gpui::MouseButton::Left,
                click_count: 2,
            });
        }
        assert_eq!(preview_height_of(cx), px(214.));
    }

    // zenith.json binds actions from sibling crates this test binary doesn't link.
    mod zenith_todo {
        gpui::actions!(zenith_todo, [ToggleFocus]);
    }
    mod zenith_problems {
        gpui::actions!(zenith_problems, [ToggleFocus]);
    }
    mod zenith_scratches {
        gpui::actions!(zenith_scratches, [NewScratchFile]);
    }
    mod zenith_local_history {
        gpui::actions!(
            zenith_local_history,
            [
                RevertToRevision,
                CopyRevisionText,
                FocusNextControl,
                FocusPreviousControl
            ]
        );
    }
    #[gpui::test]
    fn test_keymap_opens_search_like_phpstorm(cx: &mut TestAppContext) {
        cx.update(|cx| {
            settings::init(cx);
            workspace::init(AppState::test(cx), cx);
            init(cx);
            let bindings = zenith_keymap(cx);
            let bound_to = |action: &dyn Action, keys: &[&str]| {
                bindings.iter().any(|binding| {
                    binding.action().partial_eq(action)
                        && binding
                            .keystrokes()
                            .iter()
                            .map(|keystroke| keystroke.inner().key.as_str())
                            .eq(keys.iter().copied())
                })
            };
            assert!(bound_to(&Toggle, &["shift", "shift"]));
            assert!(bound_to(&FindAction, &["a"]));
            assert!(bound_to(&NextTab, &["tab"]));
            assert!(bound_to(&PreviousTab, &["tab"]));
            // PhpStorm's Go to Class / File / Symbol and Recent Files.
            assert!(bound_to(&GoToClass, &["o"]));
            assert!(bound_to(&GoToFile, &["o"]));
            assert!(bound_to(&GoToSymbol, &["o"]));
            assert!(bound_to(&RecentFiles, &["e"]));
            assert!(bound_to(&RecentLocations, &["e"]));
        });
    }

    /// The real key presses, resolved across the keymap files in load order and the
    /// contexts they are pressed in: Editor, terminal and project panel.
    #[gpui::test]
    fn test_jetbrains_keys_win_in_every_context(cx: &mut TestAppContext) {
        cx.update(|cx| {
            settings::init(cx);
            workspace::init(AppState::test(cx), cx);
            init(cx);
            // Partial load: the default keymap names actions from crates this test
            // doesn't link, which are skipped. The ones competing for these keys are
            // linked (dev-dependencies); the first assertions below prove it.
            let load = |bindings: &mut Vec<_>, path: &str| {
                bindings.extend(
                    KeymapFile::load_asset_allow_partial_failure(path, cx).expect("keymap loads"),
                );
            };
            let jetbrains = settings::BaseKeymap::JetBrains
                .asset_path()
                .expect("JetBrains keymap path");
            let mut base = Vec::new();
            load(&mut base, settings::DEFAULT_KEYMAP_PATH);
            load(&mut base, jetbrains);
            let mut all = base.clone();
            // Same order as `load_default_keymap`.
            all.extend(zenith_keymap(cx));
            load(&mut all, settings::SPECIFIC_OVERRIDES_KEYMAP_PATH);
            let (base, all) = (gpui::Keymap::new(base), gpui::Keymap::new(all));

            let os = if cfg!(target_os = "macos") {
                gpui::OperatingSystem::Mac
            } else {
                gpui::OperatingSystem::Linux
            };
            let resolve = |keymap: &gpui::Keymap, keys: &str, contexts: &[&str]| {
                let stack: Vec<_> = contexts
                    .iter()
                    .map(|context| gpui::KeyContext::parse(context).expect("context"))
                    .collect();
                let text = format!("secondary-{keys}");
                let keystroke = gpui::Keystroke::parse_with_os(&text, os).expect("keystroke");
                let (found, _) = keymap.bindings_for_input(&[keystroke], &stack);
                // Highest precedence first.
                found
                    .first()
                    .map(|binding| binding.action().name().to_string())
            };
            let editor = ["Workspace", "Pane", "Editor mode=full"];
            let terminal = ["Workspace", "Pane", "Terminal"];
            let project_panel = ["Workspace", "ProjectPanel"];

            // Not vacuous: without Zenith's file the competing bindings are in force.
            assert_eq!(
                resolve(&base, "e", &editor).as_deref(),
                Some("file_finder::Toggle")
            );
            assert_eq!(
                resolve(&base, "shift-o", &editor).as_deref(),
                Some("file_finder::Toggle")
            );
            assert_eq!(
                resolve(&base, "o", &editor).as_deref(),
                Some("project_symbols::Toggle")
            );

            assert_eq!(
                resolve(&base, "shift-e", &editor).as_deref(),
                Some("pane::RevealInProjectPanel")
            );

            // ⌘⌥F7 is Show Usages here; the JetBrains keymap binds it to the references tab.
            assert_eq!(
                resolve(&base, "alt-f7", &editor).as_deref(),
                Some("editor::FindAllReferences")
            );
            assert_eq!(
                resolve(&all, "alt-f7", &editor).as_deref(),
                Some("zenith_search::ShowUsages")
            );

            // ⌘⇧F / ⌘⇧R open PhpStorm's popups, not the project search tab.
            assert_eq!(
                resolve(&base, "shift-r", &editor).as_deref(),
                Some("pane::DeploySearch")
            );
            for contexts in [&editor[..], &terminal] {
                for (keys, action) in [
                    ("shift-f", "zenith_search::FindInFiles"),
                    ("shift-r", "zenith_search::ReplaceInFiles"),
                ] {
                    assert_eq!(
                        resolve(&all, keys, contexts).as_deref(),
                        Some(action),
                        "secondary-{keys} in {contexts:?}"
                    );
                }
            }
            // PhpStorm's Find in Files toggles, pressed in the query box (alt-c, alt-w, alt-x,
            // alt-m) over the JetBrains keymap; none is taken by an Editor binding.
            let find_box = ["Workspace", "FindInFiles Picker", "Editor mode=single_line"];
            let stack: Vec<_> = find_box
                .iter()
                .map(|context| gpui::KeyContext::parse(context).expect("context"))
                .collect();
            for (keys, action) in [
                ("alt-c", "zenith_search::ToggleFindCase"),
                ("alt-w", "zenith_search::ToggleFindWord"),
                ("alt-x", "zenith_search::ToggleFindRegex"),
                ("alt-m", "zenith_search::ToggleFindMask"),
            ] {
                let keystroke = gpui::Keystroke::parse_with_os(keys, os).expect("keystroke");
                let (found, _) = all.bindings_for_input(&[keystroke], &stack);
                assert_eq!(
                    found
                        .first()
                        .map(|binding| binding.action().name().to_string())
                        .as_deref(),
                    Some(action),
                    "{keys} in the Find in Files box"
                );
            }
            // ⌥⌘← / ⌥⌘→ are previous/next tab in Zed's own keymap; Zenith's file turns them
            // into Back / Forward, whatever the base keymap is.
            let mut zed_only = Vec::new();
            load(&mut zed_only, settings::DEFAULT_KEYMAP_PATH);
            let mut zed_with_zenith = zed_only.clone();
            zed_with_zenith.extend(zenith_keymap(cx));
            load(
                &mut zed_with_zenith,
                settings::SPECIFIC_OVERRIDES_KEYMAP_PATH,
            );
            let (zed_only, zed_with_zenith) = (
                gpui::Keymap::new(zed_only),
                gpui::Keymap::new(zed_with_zenith),
            );
            assert_eq!(
                resolve(&zed_only, "alt-left", &editor).as_deref(),
                Some("pane::ActivatePreviousItem")
            );
            for keymap in [&zed_with_zenith, &all] {
                for contexts in [&editor[..], &terminal] {
                    for (keys, action) in [
                        ("alt-left", "pane::GoBack"),
                        ("alt-right", "pane::GoForward"),
                    ] {
                        assert_eq!(
                            resolve(keymap, keys, contexts).as_deref(),
                            Some(action),
                            "secondary-{keys} in {contexts:?}"
                        );
                    }
                }
            }

            for contexts in [&editor[..], &terminal, &project_panel] {
                for (keys, action) in [
                    ("o", "zenith_search::GoToClass"),
                    ("shift-o", "zenith_search::GoToFile"),
                    ("alt-o", "zenith_search::GoToSymbol"),
                    ("e", "zenith_search::RecentFiles"),
                    ("shift-e", "zenith_search::RecentLocations"),
                    ("shift-n", "zenith_scratches::NewScratchFile"),
                ] {
                    assert_eq!(
                        resolve(&all, keys, contexts).as_deref(),
                        Some(action),
                        "secondary-{keys} in {contexts:?}"
                    );
                }
            }
        });
    }

    // ---- UI-15 15.1: header, Find row, Include row ----

    #[test]
    fn test_format_count_adds_thousands_separators() {
        assert_eq!(find_view::format_count(9602), "9,602");
        assert_eq!(find_view::format_count(12), "12");
        assert_eq!(find_view::format_count(0), "0");
        assert_eq!(find_view::format_count(1_234_567), "1,234,567");
    }

    /// The base keymap's context-less keys the popup meets, then Zenith's own file: the
    /// Tab blocks live in `assets/keymaps/zenith.json`.
    fn bind_find_keys(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            cx.bind_keys([
                gpui::KeyBinding::new("tab", menu::SelectNext, None),
                gpui::KeyBinding::new("shift-tab", menu::SelectPrevious, None),
                gpui::KeyBinding::new("tab", picker::ConfirmCompletion, Some("Picker > Editor")),
            ]);
            let bindings = zenith_keymap(cx);
            cx.bind_keys(bindings);
        });
    }

    fn focused_control(
        modal: &Entity<find_in_files::FindInFilesModal>,
        cx: &mut VisualTestContext,
    ) -> Option<&'static str> {
        modal.update_in(cx, |m, window, cx| m.focused_control(window, cx))
    }

    #[gpui::test]
    async fn test_find_header_shows_files_pill_and_close(cx: &mut TestAppContext) {
        let (workspace, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "x\n", "b.php": "y\n", "c.php": "z\n" }),
            cx,
        )
        .await;
        assert!(cx.debug_bounds("zenith-find-files").is_some());
        assert_eq!(modal.read_with(cx, |m, cx| m.files_in_scope(cx)), 3);
        let close = cx
            .debug_bounds("zenith-find-close")
            .expect("close")
            .center();
        cx.simulate_click(close, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, cx| {
            w.active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_none()
        }));
    }

    // ---- UI-15 15.4: footer, empty and error states, mask history edit ----

    /// Draws the popup again (a state change alone does not repaint a test window).
    fn redraw(cx: &mut VisualTestContext, step: u8) {
        cx.simulate_resize(gpui::size(px(900. + f32::from(step)), px(700.)));
    }

    /// The state card sits wholly inside the result list (a card taller than the list is cut).
    fn assert_card_fits_the_list(cx: &mut VisualTestContext) {
        let list = cx.debug_bounds("zenith-find-results").expect("list");
        let card = cx.debug_bounds("zenith-find-state-card").expect("card");
        assert!(
            card.top() >= list.top() && card.bottom() <= list.bottom(),
            "{card:?} in {list:?}"
        );
    }

    #[gpui::test]
    async fn test_invalid_regex_shows_pattern_error(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "add_action('x');\n" }), cx).await;
        cx.dispatch_action(ToggleFindRegex);
        modal.update_in(cx, |m, window, cx| {
            m.set_query("add_(action|filter(", window, cx)
        });
        cx.run_until_parked();
        let error = modal.read_with(cx, |m, _| m.pattern_error().map(str::to_string));
        assert!(
            error
                .as_deref()
                .is_some_and(|text| text.contains("without closing parenthesis")),
            "{error:?}"
        );
        assert_eq!(
            modal.read_with(cx, |m, cx| m.footer_text(cx)),
            "Pattern error"
        );
        // The count belongs to a search that ran: none while the pattern is bad.
        assert_eq!(modal.read_with(cx, |m, cx| m.count_text(cx)), None);
        redraw(cx, 0);
        assert!(cx.debug_bounds("zenith-find-pattern-error").is_some());
        assert_card_fits_the_list(cx);
        // A pattern that compiles clears it and searches.
        modal.update_in(cx, |m, window, cx| m.set_query("add_(action)", window, cx));
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.pattern_error().is_none()),
            true
        );
        assert_eq!(
            modal.read_with(cx, |m, cx| m.footer_text(cx)),
            "1 match in 1 file"
        );
        // The same text with the regex off is only text: no error.
        modal.update_in(cx, |m, window, cx| m.set_query("add_(", window, cx));
        cx.dispatch_action(ToggleFindRegex);
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.pattern_error().is_none()));
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 0);
    }

    #[gpui::test]
    async fn test_no_results_offers_libraries_and_clear_mask(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "needle\n", "b.js": "needle\n" }),
            cx,
        )
        .await;
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php", window, cx));
        modal.update_in(cx, |m, window, cx| m.set_query("zzzz", window, cx));
        cx.run_until_parked();
        redraw(cx, 0);
        assert!(modal.read_with(cx, |m, _| m.mask_enabled()));
        assert!(cx.debug_bounds("zenith-find-include-libs").is_some());
        assert!(cx.debug_bounds("zenith-find-clear-mask").is_some());
        assert_card_fits_the_list(cx);
        // Clear mask: the mask goes, the search runs again without it.
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.match_count()), 1);
        modal.update_in(cx, |m, window, cx| m.set_query("zzzz", window, cx));
        cx.run_until_parked();
        redraw(cx, 1);
        let clear = cx.debug_bounds("zenith-find-clear-mask").expect("clear");
        cx.simulate_click(clear.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!modal.read_with(cx, |m, _| m.mask_enabled()));
        // Only switched off: the typed mask stays, for the icon to turn back on.
        assert_eq!(modal.read_with(cx, |m, cx| m.mask_text(cx)), "*.php");
        redraw(cx, 2);
        // No mask left to clear; Libraries is still on offer.
        assert!(cx.debug_bounds("zenith-find-clear-mask").is_none());
        let libraries = cx.debug_bounds("zenith-find-include-libs").expect("libs");
        cx.simulate_click(libraries.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.scope()),
            find_in_files::Scope::ProjectAndLibraries
        );
        redraw(cx, 3);
        assert!(cx.debug_bounds("zenith-find-include-libs").is_none());
    }

    #[gpui::test]
    async fn test_ready_state_names_the_files_and_the_toggle_keys(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "x\n", "b.php": "y\n" }), cx).await;
        redraw(cx, 0);
        assert_eq!(modal.read_with(cx, |m, cx| m.footer_text(cx)), "Ready");
        for id in [
            "zenith-find-legend-case",
            "zenith-find-legend-word",
            "zenith-find-legend-regex",
        ] {
            assert!(cx.debug_bounds(id).is_some(), "{id}");
        }
        assert_card_fits_the_list(cx);
    }

    #[gpui::test]
    async fn test_footer_reports_search_time(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "needle\n" }), cx).await;
        redraw(cx, 0);
        assert!(modal.read_with(cx, |m, _| m.searched_in().is_none()));
        assert!(cx.debug_bounds("zenith-find-timing").is_none());
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        // Still running: no time yet.
        assert_eq!(modal.read_with(cx, |m, cx| m.footer_text(cx)), "Searching…");
        assert!(modal.read_with(cx, |m, _| m.searched_in().is_none()));
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.searched_in().is_some()));
        assert_eq!(
            modal.read_with(cx, |m, cx| m.footer_text(cx)),
            "1 match in 1 file"
        );
        redraw(cx, 1);
        assert!(cx.debug_bounds("zenith-find-timing").is_some());
        // Back to nothing typed: "Ready" again, and no stale time.
        modal.update_in(cx, |m, window, cx| m.set_query("", window, cx));
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.searched_in().is_none()));
        assert_eq!(modal.read_with(cx, |m, cx| m.footer_text(cx)), "Ready");
    }

    #[gpui::test]
    async fn test_mask_history_rows_can_be_removed_and_cleared(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "needle\n" }), cx).await;
        cx.update(|_, cx| {
            mask_history::clear(cx);
            mask_history::remember("*.php", cx);
            mask_history::remember("*.js", cx);
        });
        assert_eq!(
            cx.update(|_, cx| mask_history::entries(cx)),
            ["*.js", "*.php"]
        );
        cx.dispatch_action(ToggleFileMaskHistory);
        redraw(cx, 0);
        assert!(modal.read_with(cx, |m, _| m.mask_menu_open()));
        let forget = cx
            .debug_bounds("zenith-find-mask-forget-*.js")
            .expect("remove button");
        cx.simulate_click(forget.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| mask_history::entries(cx)), ["*.php"]);
        // The menu stays open and lists what is left.
        assert!(modal.read_with(cx, |m, _| m.mask_menu_open()));
        redraw(cx, 1);
        assert!(cx.debug_bounds("zenith-find-mask-row-*.js").is_none());
        assert!(cx.debug_bounds("zenith-find-mask-row-*.php").is_some());
        // Clear history: back to the defaults, menu closed.
        let clear = cx
            .debug_bounds("MENU_ITEM-Clear history")
            .expect("clear history");
        cx.simulate_click(clear.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.update(|_, cx| mask_history::is_default(cx)));
        assert!(!modal.read_with(cx, |m, _| m.mask_menu_open()));
    }

    #[gpui::test]
    async fn test_find_rows_have_the_board_sizes_and_the_include_row_follows(
        cx: &mut TestAppContext,
    ) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        let query = cx.debug_bounds("zenith-find-query").expect("query");
        assert_eq!(query.size.height, px(34.));
        let mask = cx.debug_bounds("zenith-find-mask-field").expect("mask");
        assert_eq!(mask.size.height, px(32.));
        assert!(mask.top() >= query.bottom(), "{mask:?} under {query:?}");
        // The mask left the header: no Directory row until that scope is picked.
        assert!(cx.debug_bounds("zenith-find-directory").is_none());
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(find_in_files::Scope::Directory, window, cx)
        });
        cx.run_until_parked();
        let directory = cx.debug_bounds("zenith-find-directory").expect("directory");
        assert_eq!(directory.size.height, px(32.));
        assert!(
            directory.top() >= mask.bottom(),
            "{directory:?} under {mask:?}"
        );
    }

    #[gpui::test]
    async fn test_find_field_counts_matches_and_files(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({ "a.php": "needle\nneedle\n", "b.php": "needle\n" }),
            cx,
        )
        .await;
        assert_eq!(modal.read_with(cx, |m, cx| m.count_text(cx)), None);
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, cx| m.count_text(cx)).as_deref(),
            Some("3 in 2 files")
        );
        assert!(cx.debug_bounds("zenith-find-count").is_some());
    }

    #[gpui::test]
    async fn test_tab_walks_query_toggles_scope_mask(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        bind_find_keys(cx);
        assert_eq!(focused_control(&modal, cx), Some("query"));
        for expected in [
            "case",
            "word",
            "regex",
            "scope",
            "mask-toggle",
            "mask",
            "history",
            "splitter",
            "query",
        ] {
            cx.simulate_keystrokes("tab");
            assert_eq!(focused_control(&modal, cx), Some(expected));
        }
        // Shift-Tab walks back, also from a chip.
        cx.simulate_keystrokes("tab tab");
        assert_eq!(focused_control(&modal, cx), Some("word"));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focused_control(&modal, cx), Some("case"));
        // The chips moved nothing else.
        assert!(!modal.read_with(cx, |m, _| m.case_sensitive()));
    }

    #[gpui::test]
    async fn test_space_on_case_chip_toggles_case(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        modal.update_in(cx, |m, window, cx| m.focus_control("case", window, cx));
        assert!(!modal.read_with(cx, |m, _| m.case_sensitive()));
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        assert!(modal.read_with(cx, |m, _| m.case_sensitive()));
        // The chip keeps the focus: a typed key did not reach the query.
        assert_eq!(focused_control(&modal, cx), Some("case"));
    }

    #[gpui::test]
    async fn test_enter_on_a_chip_toggles_it_and_opens_no_hit(cx: &mut TestAppContext) {
        let (workspace, modal, cx) = open_with_hit(cx).await;
        modal.update_in(cx, |m, window, cx| m.focus_control("case", window, cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.case_sensitive()));
        assert!(
            workspace.read_with(cx, |w, cx| w
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .is_some()),
            "Enter opened the hit instead"
        );
    }

    #[gpui::test]
    async fn test_chip_click_toggles_and_keeps_the_query_focused(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        let regex = cx.debug_bounds("zenith-find-regex").expect("chip").center();
        cx.simulate_click(regex, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.regex_on()));
        assert_eq!(focused_control(&modal, cx), Some("query"));
    }

    #[gpui::test]
    async fn test_include_row_mask_icon_toggles_the_mask(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php", window, cx));
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.mask_enabled()));
        let icon = cx
            .debug_bounds("zenith-find-mask-on")
            .expect("mask icon")
            .center();
        cx.simulate_click(icon, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!modal.read_with(cx, |m, _| m.mask_enabled()));
        cx.simulate_click(icon, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.mask_enabled()));
    }

    #[gpui::test]
    async fn test_scope_button_opens_the_scope_menu(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        assert!(!modal.read_with(cx, |m, _| m.scope_menu_open()));
        let button = cx
            .debug_bounds("zenith-find-scope")
            .expect("scope")
            .center();
        cx.simulate_click(button, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(modal.read_with(cx, |m, _| m.scope_menu_open()));
    }

    // ---- UI-15 15.2 ----

    #[gpui::test]
    async fn test_scope_libraries_searches_ignored_files(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let (_, modal, cx) = open_find_in_files(
            serde_json::json!({
                ".gitignore": "vendor/\n",
                "a.php": "needle\n",
                "vendor": { "b.php": "needle\n" },
            }),
            cx,
        )
        .await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1"], "Project skips the ignored vendor/");
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(Scope::ProjectAndLibraries, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "b.php:1"]);
        modal.update_in(cx, |m, window, cx| m.pick_scope(Scope::Project, window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1"]);
    }

    /// A project with a git repo where `a.php` is modified, `b.php` is clean and `c.php` is new.
    async fn open_find_with_changes(
        cx: &mut TestAppContext,
    ) -> (
        Entity<find_in_files::FindInFilesModal>,
        &mut VisualTestContext,
    ) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                serde_json::json!({
                    ".git": {},
                    "a.php": "needle\n",
                    "b.php": "needle\n",
                    "c.php": "needle\n",
                }),
            )
            .await;
        app_state.fs.as_fake().set_head_and_index_for_repo(
            path!("/root/.git").as_ref(),
            &[
                ("a.php", "old\n".to_string()),
                ("b.php", "needle\n".to_string()),
            ],
        );
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        (modal, cx)
    }

    #[gpui::test]
    async fn test_scope_changed_searches_only_changed_files(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let (modal, cx) = open_find_with_changes(cx).await;
        let rows = |cx: &mut VisualTestContext| modal.read_with(cx, |m, _| m.hit_labels());
        modal.update_in(cx, |m, window, cx| m.set_query("needle", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), ["a.php:1", "b.php:1", "c.php:1"]);
        modal.update_in(cx, |m, window, cx| m.pick_scope(Scope::Changed, window, cx));
        cx.run_until_parked();
        // The modified and the new file; the clean one is out.
        assert_eq!(rows(cx), ["a.php:1", "c.php:1"]);
        assert_eq!(modal.read_with(cx, |m, cx| m.files_in_scope(cx)), 2);
        // Leaving the scope lets the opened buffers go.
        modal.update_in(cx, |m, window, cx| m.pick_scope(Scope::Project, window, cx));
        cx.run_until_parked();
        assert_eq!(modal.read_with(cx, |m, _| m.changed_buffer_count()), 0);
        assert_eq!(rows(cx).len(), 3);
    }

    #[gpui::test]
    async fn test_cycle_scope_reaches_libraries_and_changed_files(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        let mut seen = vec![modal.read_with(cx, |m, _| m.scope())];
        for _ in 0..6 {
            cx.dispatch_action(CycleFindScope);
            cx.run_until_parked();
            seen.push(modal.read_with(cx, |m, _| m.scope()));
        }
        assert_eq!(
            seen,
            [
                Scope::Project,
                Scope::ProjectAndLibraries,
                Scope::Module,
                Scope::Directory,
                Scope::Changed,
                Scope::OpenFiles,
                Scope::Project,
            ]
        );
    }

    /// The numbers beside the menu entries (the menu itself cannot be keyboard-driven in a test).
    #[gpui::test]
    async fn test_scope_menu_counts_changed_and_project_files(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let (modal, cx) = open_find_with_changes(cx).await;
        let counts = modal.read_with(cx, |m, cx| m.scope_counts(cx));
        let count = |scope: Scope| {
            counts
                .iter()
                .find(|(s, _)| *s == scope)
                .map(|(_, n)| n.as_str())
        };
        assert_eq!(count(Scope::Changed), Some("2"));
        assert_eq!(count(Scope::OpenFiles), Some("0"));
        // a, b, c (the .git folder's contents are not project files).
        assert_eq!(count(Scope::Project), Some("3"));
        // Nothing cheap to say about libraries.
        assert_eq!(count(Scope::ProjectAndLibraries), None);
    }

    // ---- UI-15 15.2 R1 ----

    /// Every `DeploySearch` the app gets from now on.
    fn capture_deploys(cx: &mut VisualTestContext) -> Rc<RefCell<Vec<workspace::DeploySearch>>> {
        let deployed = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let deployed = deployed.clone();
            cx.on_action(move |action: &workspace::DeploySearch, _| {
                deployed.borrow_mut().push(action.clone())
            });
        });
        deployed
    }

    /// Opens a fresh popup with "needle" typed in, in `scope`.
    fn reopen_find(
        workspace: &Entity<Workspace>,
        scope: find_in_files::Scope,
        cx: &mut VisualTestContext,
    ) -> Entity<find_in_files::FindInFilesModal> {
        // Opening an open popup closes it.
        workspace.update_in(cx, |workspace, window, cx| workspace.hide_modal(window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            find_in_files::FindInFilesModal::open(workspace, false, window, cx)
        });
        cx.run_until_parked();
        let modal = workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<find_in_files::FindInFilesModal>(cx)
                .expect("open")
        });
        modal.update_in(cx, |m, window, cx| {
            m.set_query("needle", window, cx);
            m.pick_scope(scope, window, cx);
        });
        cx.run_until_parked();
        modal
    }

    /// "Open in Find Window" (the secondary confirm key): the hand-off to the search tab.
    fn hand_off(cx: &mut VisualTestContext) {
        cx.dispatch_action(menu::SecondaryConfirm);
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn test_hand_off_is_unchanged_for_project_libraries_and_directory(
        cx: &mut TestAppContext,
    ) {
        use find_in_files::Scope;
        let (workspace, _, cx) = open_find_in_files(
            serde_json::json!({
                ".gitignore": "vendor/\n",
                "inc": { "a.php": "needle\n" },
                "vendor": { "b.php": "needle\n" },
            }),
            cx,
        )
        .await;
        let deployed = capture_deploys(cx);
        let last = |deployed: &Rc<RefCell<Vec<workspace::DeploySearch>>>| {
            deployed.borrow().last().cloned().expect("handed over")
        };
        let modal = reopen_find(&workspace, Scope::Project, cx);
        hand_off(cx);
        let action = last(&deployed);
        assert_eq!(action.included_files.as_deref(), Some(""));
        assert_eq!(action.include_ignored, Some(false));
        assert_eq!(action.query.as_deref(), Some("needle"));
        drop(modal);
        // The mask goes over; the next time, without it, the includes are sent empty again.
        let modal = reopen_find(&workspace, Scope::Project, cx);
        modal.update_in(cx, |m, window, cx| m.set_mask("*.php", window, cx));
        cx.run_until_parked();
        hand_off(cx);
        assert_eq!(last(&deployed).included_files.as_deref(), Some("*.php"));
        reopen_find(&workspace, Scope::Project, cx);
        hand_off(cx);
        assert_eq!(last(&deployed).included_files.as_deref(), Some(""));
        reopen_find(&workspace, Scope::ProjectAndLibraries, cx);
        hand_off(cx);
        assert_eq!(last(&deployed).include_ignored, Some(true));
        let modal = reopen_find(&workspace, Scope::Directory, cx);
        modal.update_in(cx, |m, window, cx| m.set_directory("inc", window, cx));
        cx.run_until_parked();
        hand_off(cx);
        assert_eq!(last(&deployed).included_files.as_deref(), Some("inc"));
        assert_eq!(deployed.borrow().len(), 5);
    }

    /// A search tab has no buffer set: for the two file-list scopes the hand-off does nothing.
    #[gpui::test]
    async fn test_hand_off_does_nothing_for_open_files_and_changed_files(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let (modal, cx) = open_find_with_changes(cx).await;
        let workspace = cx.update(|window, cx| {
            window
                .root::<MultiWorkspace>()
                .flatten()
                .map(|mw| mw.read(cx).workspace().clone())
                .expect("root")
        });
        drop(modal);
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    path!("/root/a.php").into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .unwrap();
        let deployed = capture_deploys(cx);
        for scope in [Scope::OpenFiles, Scope::Changed] {
            let modal = reopen_find(&workspace, scope, cx);
            assert!(
                !modal.read_with(cx, |m, _| m.hit_labels().is_empty()),
                "{scope:?}"
            );
            hand_off(cx);
            assert!(deployed.borrow().is_empty(), "{scope:?}");
            assert!(
                workspace.read_with(cx, |w, cx| {
                    w.active_modal::<find_in_files::FindInFilesModal>(cx)
                        .is_some()
                }),
                "{scope:?}: the popup stays open"
            );
            // Enter with "Open results in new tab" ticked opens the hit instead.
            modal.update(cx, |m, _| m.set_open_in_tab(true));
            cx.dispatch_action(menu::Confirm);
            cx.run_until_parked();
            assert!(deployed.borrow().is_empty(), "{scope:?}");
            assert!(
                workspace.read_with(cx, |w, cx| {
                    w.active_modal::<find_in_files::FindInFilesModal>(cx)
                        .is_none()
                }),
                "{scope:?}: Enter opened the hit"
            );
        }
    }

    #[gpui::test]
    async fn test_open_files_scope_searches_open_tabs_in_ignored_folders(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                serde_json::json!({
                    ".gitignore": "vendor/\n",
                    "a.php": "needle\n",
                    "vendor": { "b.php": "needle\n" },
                }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    path!("/root/vendor/b.php").into(),
                    workspace::OpenOptions::default(),
                    window,
                    cx,
                )
            })
            .await
            .unwrap();
        let modal = reopen_find(&workspace, Scope::OpenFiles, cx);
        assert_eq!(
            modal.read_with(cx, |m, _| m.hit_labels()),
            ["b.php:1"],
            "the open vendor tab is searched"
        );
    }

    #[gpui::test]
    async fn test_changed_files_scope_searches_changed_files_in_ignored_folders(
        cx: &mut TestAppContext,
    ) {
        use find_in_files::Scope;
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/root"),
                serde_json::json!({
                    ".git": {},
                    ".gitignore": "vendor/\n",
                    "vendor": { "b.php": "needle\n" },
                }),
            )
            .await;
        // Tracked in spite of the ignore rule (force-added), and edited since.
        app_state.fs.as_fake().set_head_and_index_for_repo(
            path!("/root/.git").as_ref(),
            &[("vendor/b.php", "old\n".to_string())],
        );
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let modal = reopen_find(&workspace, Scope::Changed, cx);
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels()), ["b.php:1"]);
    }

    #[gpui::test]
    async fn test_changed_files_are_capped_and_say_so(cx: &mut TestAppContext) {
        use find_in_files::Scope;
        let app_state = init_test(cx);
        let mut tree = serde_json::Map::new();
        tree.insert(".git".into(), serde_json::json!({}));
        let mut head = Vec::new();
        for ix in 0..205 {
            tree.insert(format!("f{ix:03}.php"), "needle\n".into());
            head.push((format!("f{ix:03}.php"), "old\n".to_string()));
        }
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/root"), serde_json::Value::Object(tree))
            .await;
        let head: Vec<(&str, String)> = head.iter().map(|(p, c)| (p.as_str(), c.clone())).collect();
        app_state
            .fs
            .as_fake()
            .set_head_and_index_for_repo(path!("/root/.git").as_ref(), &head);
        let project = Project::test(app_state.fs.clone(), [path!("/root").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        cx.run_until_parked();
        let modal = reopen_find(&workspace, Scope::Changed, cx);
        assert_eq!(modal.read_with(cx, |m, cx| m.files_in_scope(cx)), 200);
        let counts = modal.read_with(cx, |m, cx| m.scope_counts(cx));
        assert!(counts.contains(&(Scope::Changed, "200+".to_string())));
        assert_eq!(modal.read_with(cx, |m, _| m.hit_labels().len()), 200);
        let count = modal.read_with(cx, |m, cx| m.count_text(cx)).expect("done");
        assert_eq!(count, "200+ in 200+ files");
    }

    #[gpui::test]
    async fn test_changed_files_say_searching_not_no_matches_while_they_open(
        cx: &mut TestAppContext,
    ) {
        use find_in_files::Scope;
        let (modal, cx) = open_find_with_changes(cx).await;
        modal.update_in(cx, |m, window, cx| {
            m.set_query("needle", window, cx);
            m.pick_scope(Scope::Changed, window, cx);
        });
        // The files are not open yet.
        let text = modal.read_with(cx, |m, cx| m.empty_text(cx));
        assert_eq!(text, "Searching…");
        // Typing meanwhile does not flip it to "No matches" either, at any step on the way.
        modal.update_in(cx, |m, window, cx| m.set_query("needl", window, cx));
        for _ in 0..200 {
            let hits = modal.read_with(cx, |m, _| m.hit_labels().len());
            let text = modal.read_with(cx, |m, cx| m.empty_text(cx));
            assert!(hits > 0 || text == "Searching…", "{text}");
            if !cx.executor().tick() {
                break;
            }
        }
        cx.run_until_parked();
        assert_eq!(
            modal.read_with(cx, |m, _| m.hit_labels()),
            ["a.php:1", "c.php:1"]
        );
    }

    // ---- UI-15 15.1 R1 ----

    /// Tab indents the real file in the preview and closing saves it: Tab must never go there.
    #[gpui::test]
    async fn test_tab_never_enters_the_preview(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        bind_find_keys(cx);
        let preview = modal
            .read_with(cx, |m, _| m.preview_editor())
            .expect("preview");
        let in_preview = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                preview
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            })
        };
        modal.update_in(cx, |m, window, cx| m.focus_control("splitter", window, cx));
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_control(&modal, cx), Some("query"));
        for _ in 0..12 {
            cx.simulate_keystrokes("tab");
            assert!(!in_preview(cx));
        }
        assert!(
            !modal.read_with(cx, |m, _| m.preview_edited()),
            "the preview was typed in"
        );
    }

    #[gpui::test]
    async fn test_directory_follows_history_in_the_tab_order(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_find_in_files(serde_json::json!({ "a.php": "x\n" }), cx).await;
        bind_find_keys(cx);
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(find_in_files::Scope::Directory, window, cx);
            m.focus_query(window, cx);
        });
        for expected in [
            "case",
            "word",
            "regex",
            "scope",
            "mask-toggle",
            "mask",
            "history",
            "directory",
            "splitter",
            "query",
        ] {
            cx.simulate_keystrokes("tab");
            assert_eq!(focused_control(&modal, cx), Some(expected));
        }
    }

    #[gpui::test]
    async fn test_picking_from_a_menu_puts_the_keyboard_in_the_box(cx: &mut TestAppContext) {
        let (_, modal, cx) =
            open_find_in_files(serde_json::json!({ "a.php": "needle\n" }), cx).await;
        cx.update(|_, cx| mask_history::remember("*.php", cx));
        // The mask history: open it with the mouse, pick, then typing reaches the mask.
        let history = cx
            .debug_bounds("zenith-find-mask-history")
            .expect("history")
            .center();
        cx.simulate_click(history, gpui::Modifiers::none());
        cx.run_until_parked();
        modal.update_in(cx, |m, window, cx| m.pick_history_entry(0, window, cx));
        cx.run_until_parked();
        assert_eq!(focused_control(&modal, cx), Some("mask"));
        cx.simulate_input("x");
        assert_eq!(modal.read_with(cx, |m, cx| m.mask_text(cx)), "*.phpx");
        // The scope menu: a scope that has no box of its own returns to the query.
        modal.update_in(cx, |m, window, cx| m.focus_control("scope", window, cx));
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(find_in_files::Scope::OpenFiles, window, cx)
        });
        assert_eq!(focused_control(&modal, cx), Some("query"));
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(find_in_files::Scope::Directory, window, cx)
        });
        assert_eq!(focused_control(&modal, cx), Some("directory"));
    }

    #[gpui::test]
    async fn test_directory_row_leaves_the_list_its_rows_in_a_small_popup(cx: &mut TestAppContext) {
        let (_, modal, cx) = open_with_hit(cx).await;
        modal.update_in(cx, |m, window, cx| {
            m.pick_scope(find_in_files::Scope::Directory, window, cx)
        });
        cx.run_until_parked();
        let grip = cx.debug_bounds("zenith-popup-resize").unwrap().center();
        modal.update_in(cx, |m, window, cx| {
            m.resize_between(grip, grip - gpui::point(px(0.), px(9000.)), window, cx)
        });
        cx.run_until_parked();
        let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
        assert!(list >= px(3. * 24.) - px(0.5), "{list:?}");
    }
}

#[cfg(test)]
mod zenith_look_tests {
    use super::*;

    #[test]
    fn test_split_path_label() {
        assert_eq!(
            split_path_label("includes/Core/Assets.php", &[0, 9, 14, 15]),
            (
                "Assets.php".to_string(),
                Some("includes/Core".to_string()),
                vec![0, 1]
            )
        );
        assert_eq!(
            split_path_label("composer.json", &[0, 1]),
            ("composer.json".to_string(), None, vec![0, 1])
        );
    }

    #[test]
    fn test_symbol_badges() {
        assert_eq!(
            symbol_badge_letter(SymbolKind::Class),
            ("C", BadgeColor::Type)
        );
        assert_eq!(symbol_badge_letter(SymbolKind::Interface).0, "I");
        assert_eq!(symbol_badge_letter(SymbolKind::Module).0, "T");
        assert_eq!(
            symbol_badge_letter(SymbolKind::Method),
            ("m", BadgeColor::Member)
        );
        assert_eq!(symbol_badge_letter(SymbolKind::Function).0, "f");
        assert_eq!(symbol_badge_letter(SymbolKind::Property).0, "p");
    }

    #[test]
    fn test_group_label_only_on_first_row_of_a_kind() {
        let kinds = ["Class", "Class", "File", "File", "Action"];
        let starts: Vec<bool> = (0..kinds.len())
            .map(|ix| starts_group(ix.checked_sub(1).map(|p| kinds[p]), kinds[ix]))
            .collect();
        assert_eq!(starts, [true, false, true, false, true]);
    }
}

#[cfg(test)]
mod zenith_filter_tests {
    use super::*;

    fn file(name: &str) -> SearchMatch {
        SearchMatch::File {
            project_path: ProjectPath {
                worktree_id: WorktreeId::from_usize(0),
                path: RelPath::empty().into(),
            },
            label: name.to_string().into(),
            positions: Vec::new(),
        }
    }

    fn action(name: &str) -> SearchMatch {
        SearchMatch::Action(StringMatch {
            candidate_id: 0,
            score: 0.,
            positions: Vec::new(),
            string: name.to_string().into(),
        })
    }

    fn kinds(matches: &[SearchMatch]) -> Vec<&'static str> {
        matches
            .iter()
            .map(|search_match| match search_match {
                SearchMatch::File { .. } => "file",
                SearchMatch::Action(_) => "action",
                SearchMatch::Header { .. } => "header",
                _ => "other",
            })
            .collect()
    }

    #[test]
    fn test_all_tab_filter_hides_groups() {
        let all = merge_all_tab(
            &[],
            Vec::new(),
            vec![file("a")],
            vec![action("b")],
            AllFilter::default(),
            "Files",
        );
        assert_eq!(kinds(&all), ["header", "file", "header", "action"]);
        let no_files = AllFilter {
            files: false,
            ..AllFilter::default()
        };
        let filtered = merge_all_tab(
            &[],
            Vec::new(),
            vec![file("a")],
            vec![action("b")],
            no_files,
            "Files",
        );
        assert_eq!(kinds(&filtered), ["header", "action"]);
    }
}
