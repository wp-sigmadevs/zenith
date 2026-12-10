//! Search Everywhere (plan 34, step 4): one modal, a tab per source. All merges
//! Classes, Files, Symbols and Actions; Hooks lights up in 4e.

use command_palette::{
    action_last_invoked, humanize_action_name, normalize_action_query, record_command_invocation,
};
use command_palette_hooks::CommandPaletteFilter;
use editor::{Bias, Editor, SelectionEffects, scroll::Autoscroll};
use file_icons::FileIcons;
use fuzzy_nucleo::{
    MaxResults, PathMatchOptions, StringMatch, StringMatchCandidate, StringMatchOptions,
};
use gpui::{
    Action, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, Hsla, Render,
    Role, SharedString, Task, WeakEntity, Window, actions,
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
mod find_in_files;
mod mask_history;
mod popup;
mod se_view;
mod style;
mod usages;
use popup::{Frame, PopupKind};
use style::{popup_band, popup_surface};
use text::Point;
use ui::{ListItem, ListItemSpacing, prelude::*};
use util::{
    ResultExt as _,
    paths::{PathStyle, PathWithPosition},
    rel_path::RelPath,
};
use workspace::{
    ModalView, Workspace,
    notifications::{NotifyResultExt as _, NotifyTaskExt as _},
};
use zenith_ui::KeyCaps;
use zenith_ui::tokens::{MIN_ICON_CONTRAST, MIN_TEXT_CONTRAST, composite, readable_on_min, rgb};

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
        /// Moves Find in Files to the next scope tab: In Project, Module, Directory, Scope.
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
        PreviousTab
    ]
);

const RECENT_FILES_LIMIT: usize = 20;
const RECENT_LOCATIONS_LIMIT: usize = 50;
const SYMBOL_QUERY_DEBOUNCE: Duration = Duration::from_millis(100);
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
            Tab::Recent => "Search recent files…",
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
    /// Recent Files' left column: every panel, as PhpStorm lists tool windows.
    tool_windows: Vec<ToolWindow>,
    /// Switcher: the modifiers held when it opened; releasing them opens the pick.
    init_modifiers: Option<gpui::Modifiers>,
    /// The card: dragging the header moves it, the corner grip resizes it.
    frame: Frame,
}

struct ToolWindow {
    name: SharedString,
    icon: IconName,
    toggle: Box<dyn Action>,
    /// The key that toggles it, as text ("⌘1"); empty when unbound.
    shortcut: String,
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

/// PhpStorm tints each tool window's icon; the ones Zenith has get the same hue, adjusted on
/// a light theme so it reads.
fn tool_window_color(name: &str, cx: &App) -> Hsla {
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
    // Tool-window rows are hovered, never picked.
    readable_in_popup(hue, MIN_ICON_CONTRAST, false, cx)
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

/// Recent Files' left column of tool windows, in rems.
const TOOL_WINDOWS_WIDTH: f32 = 12.;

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
        let shortcut = window
            .highest_precedence_binding_for_action(&*toggle)
            .map(|_| window.keystroke_text_for(&*toggle, cx))
            .unwrap_or_default();
        Some(ToolWindow {
            name: panel
                .icon_tooltip(window, cx)?
                .trim_end_matches(" Panel")
                .to_string()
                .into(),
            icon: panel.icon(window, cx)?,
            shortcut,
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
    /// Opens on `tab`; asking for the tab already shown closes the modal, asking
    /// for another switches to it (⇧⇧ then ⌘⇧A goes All → Actions).
    fn open(workspace: &mut Workspace, tab: Tab, window: &mut Window, cx: &mut Context<Workspace>) {
        if let Some(modal) = workspace.active_modal::<Self>(cx) {
            if modal.read(cx).picker.read(cx).delegate.tab == tab {
                workspace.hide_modal(window, cx);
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
        let recent_files = workspace
            .recent_navigation_history(Some(RECENT_FILES_LIMIT), cx)
            .into_iter()
            .map(|(project_path, _)| project_path)
            .collect();
        let recent_locations = recent_locations(workspace, cx);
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
                    modal.tool_windows = tool_windows;
                    cx.notify();
                });
            }
        });
        workspace.toggle_modal(window, cx, move |window, cx| {
            let this = Self::new(
                tab,
                workspace_handle,
                project,
                recent_files,
                recent_locations,
                previous_focus_handle,
                window,
                cx,
            );
            if tab == Tab::Locations {
                this.load_closed_file_snippets(cx);
            }
            this
        });
    }

    fn new(
        tab: Tab,
        workspace: WeakEntity<Workspace>,
        project: Entity<Project>,
        recent_files: Vec<ProjectPath>,
        recent_locations: Vec<Location>,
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
            project,
            recent_files,
            recent_locations,
            previous_focus_handle,
            tab,
            commands,
            symbols: Vec::new(),
            matches: Vec::new(),
            selected_ix: 0,
            latest_query: String::new(),
            file_target: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            edited_only: false,
            select_previous_file: false,
            all_filter: AllFilter::default(),
            focus: None,
        };
        let picker = cx.new(|cx| Picker::uniform_list(delegate, window, cx).embedded());
        Self {
            picker,
            tool_windows: Vec::new(),
            init_modifiers: None,
            frame: Frame::default(),
        }
    }

    fn switch_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.picker.update(cx, |picker, cx| {
            picker.delegate.tab = tab;
            picker.refresh_placeholder(window, cx);
            picker.refresh(window, cx);
        });
        cx.notify();
    }

    fn cycle_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        // The Recent popups have no tab strip: Tab must not leave them.
        if matches!(
            self.picker.read(cx).delegate.tab,
            Tab::Recent | Tab::Locations
        ) {
            return;
        }
        let tab = self.picker.read(cx).delegate.tab.cycle(step);
        self.switch_tab(tab, window, cx);
    }
}

impl Render for SearchEverywhere {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current_tab = self.picker.read(cx).delegate.tab;
        let header = match current_tab {
            Tab::Recent | Tab::Locations => {
                self.render_popup_header(current_tab, cx).into_any_element()
            }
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
        // The list and its footer fill the card, beside the tool-window column in Recent Files.
        let (width, height) = self.frame.size(kind, window, cx);
        let inner = width - popup::BORDER;
        let picker_width = if current_tab == Tab::Recent {
            inner - rems(TOOL_WINDOWS_WIDTH).to_pixels(window.rem_size())
        } else {
            inner
        };
        self.picker.update(cx, |picker, cx| {
            picker.delegate.focus = Some(picker.focus_handle(cx));
            picker.set_embedded_size((picker_width, height), cx)
        });
        let body = if current_tab == Tab::Recent {
            h_flex()
                .items_start()
                .child(self.render_tool_windows(cx))
                .child(div().flex_1().min_w_0().child(self.picker.clone()))
                .into_any_element()
        } else {
            self.picker.clone().into_any_element()
        };
        let root = v_flex()
            .key_context("SearchEverywhere")
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousTab, window, cx| this.cycle_tab(-1, window, cx)),
            );
        self.frame.render(
            kind,
            root,
            header,
            body,
            |this: &mut Self| &mut this.frame,
            window,
            cx,
        )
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
            if self.picker.read(cx).delegate.matches.is_empty() {
                cx.emit(DismissEvent);
            } else {
                window.dispatch_action(menu::Confirm.boxed_clone(), cx);
            }
        }
    }

    /// PhpStorm's popup title row: "Recent Files  [ ] Show edited only".
    fn render_popup_header(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let edited_only = self.picker.read(cx).delegate.edited_only;
        h_flex()
            .debug_selector(|| "zenith-popup-header".into())
            .h_11()
            .px_4()
            .justify_between()
            .bg(popup_band(cx))
            .child(Label::new(tab.label()).weight(gpui::FontWeight::SEMIBOLD))
            .when(tab == Tab::Recent, |this| {
                this.child(
                    h_flex()
                        .gap_2()
                        .child(
                            ui::Checkbox::new("zenith-edited-only", edited_only.into())
                                .label("Show edited only")
                                .label_size(LabelSize::Small)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.picker.update(cx, |picker, cx| {
                                        picker.delegate.edited_only = !picker.delegate.edited_only;
                                        picker.refresh(window, cx);
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            Label::new(if cfg!(target_os = "macos") {
                                "⌘E"
                            } else {
                                "Ctrl+E"
                            })
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                        ),
                )
            })
    }

    /// PhpStorm lists the tool windows beside the recent files.
    fn render_tool_windows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .debug_selector(|| "zenith-tool-windows".into())
            .w(rems(TOOL_WINDOWS_WIDTH))
            .flex_none()
            .py_1()
            .border_r_1()
            .border_color(cx.theme().colors().border_variant)
            .children(
                self.tool_windows
                    .iter()
                    .enumerate()
                    .map(|(ix, tool_window)| {
                        let toggle = tool_window.toggle.boxed_clone();
                        ListItem::new(("zenith-tool-window", ix))
                            .inset(true)
                            .spacing(ListItemSpacing::Sparse)
                            .start_slot(
                                Icon::new(tool_window.icon)
                                    .size(IconSize::Small)
                                    .color(Color::Custom(tool_window_color(&tool_window.name, cx))),
                            )
                            .child(Label::new(tool_window.name.clone()).truncate())
                            .when(!tool_window.shortcut.is_empty(), |item| {
                                item.end_slot(
                                    Label::new(tool_window.shortcut.clone()).color(Color::Muted),
                                )
                            })
                            .on_click(cx.listener(move |_, _, window, cx| {
                                cx.emit(DismissEvent);
                                window.dispatch_action(toggle.boxed_clone(), cx);
                            }))
                    }),
            )
            .child(
                div()
                    .mt_1()
                    .pt_1()
                    .border_t_1()
                    .border_color(cx.theme().colors().border_variant)
                    .child(
                        ListItem::new("zenith-recent-locations")
                            .inset(true)
                            .spacing(ListItemSpacing::Sparse)
                            .child(Label::new("Recent Locations"))
                            .end_slot(
                                Label::new(if cfg!(target_os = "macos") {
                                    "⇧⌘E"
                                } else {
                                    "Ctrl+Shift+E"
                                })
                                .color(Color::Muted),
                            )
                            .on_click(cx.listener(|_, _, window, cx| {
                                cx.emit(DismissEvent);
                                window.dispatch_action(RecentLocations.boxed_clone(), cx);
                            })),
                    ),
            )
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
    /// Recent Files' "Show edited only".
    edited_only: bool,
    /// Switcher: start on the second recent file (the one before the current).
    select_previous_file: bool,
    /// Groups the All tab shows.
    all_filter: AllFilter,
    /// The query field's focus handle (set while the modal renders; the footer reads the
    /// keys bound in its context from it).
    focus: Option<FocusHandle>,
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
                &candidates,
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
                        SymbolLocation::InProject(path) => project
                            .entry_for_path(path, cx)
                            .is_some_and(|entry| !entry.is_ignored),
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
                &candidates,
                &filter_query,
                StringMatchOptions {
                    max_results: MaxResults::limit::<100>(),
                    ..Default::default()
                },
                cx.background_executor().clone(),
            )
            .await;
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
                &candidates,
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

    /// Recent Files: the recently opened files, fuzzy-filtered by the query; with
    /// "Show edited only", just those changed this session.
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
            .filter(|project_path| {
                !self.edited_only
                    || project
                        .get_open_buffer(project_path, cx)
                        .is_some_and(|buffer| {
                            let buffer = buffer.read(cx);
                            buffer.is_dirty() || buffer.peek_undo_stack().is_some()
                        })
            })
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
        if query.is_empty() {
            return Task::ready(
                recent
                    .into_iter()
                    .map(|(project_path, label)| SearchMatch::File {
                        project_path,
                        label,
                        positions: Vec::new(),
                    })
                    .collect(),
            );
        }
        let candidates = recent
            .iter()
            .enumerate()
            .map(|(ix, (_, label))| StringMatchCandidate::new(ix, label))
            .collect::<Vec<_>>();
        let executor = cx.background_executor().clone();
        cx.background_spawn(async move {
            fuzzy_nucleo::match_strings_async(
                &candidates,
                &query,
                StringMatchOptions::default(),
                executor,
            )
            .await
            .into_iter()
            .map(|string_match| SearchMatch::File {
                project_path: recent[string_match.candidate_id].0.clone(),
                label: string_match.string,
                positions: string_match.positions,
            })
            .collect()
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
                    include_ignored: include_ignored.unwrap_or_else(|| {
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
                candidate_sets.as_slice(),
                &query,
                &None,
                PathMatchOptions {
                    max_results: MaxResults::limit::<100>(),
                    cancel_flag: Some(&cancel_flag),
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
            1.min(self.matches.len().saturating_sub(1))
        } else if reset_selection {
            0
        } else {
            self.selected_ix.min(self.matches.len().saturating_sub(1))
        };
        cx.notify();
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

    fn kind_label(&self, search_match: &SearchMatch) -> &'static str {
        match search_match {
            SearchMatch::Action(_) => "Action",
            SearchMatch::File { .. } => "File",
            SearchMatch::Location { .. } => "Location",
            SearchMatch::Symbol(string_match) => {
                match self.symbols.get(string_match.candidate_id) {
                    Some(symbol) if is_class_like(symbol) => "Class",
                    _ => "Symbol",
                }
            }
        }
    }
}

/// The All tab: classes, files, other symbols, actions, as PhpStorm groups them.
fn merge_all_tab(
    symbols: &[Symbol],
    symbol_matches: Vec<StringMatch>,
    files: Vec<SearchMatch>,
    actions: Vec<SearchMatch>,
    filter: AllFilter,
) -> Vec<SearchMatch> {
    let (classes, other_symbols): (Vec<_>, Vec<_>) = symbol_matches
        .into_iter()
        .partition(|string_match| is_class_like(&symbols[string_match.candidate_id]));
    let keep = |on: bool, group: Vec<SearchMatch>| {
        if on {
            group.into_iter().take(ALL_TAB_GROUP_LIMIT).collect()
        } else {
            Vec::new()
        }
    };
    let mut merged = keep(
        filter.classes,
        classes.into_iter().map(SearchMatch::Symbol).collect(),
    );
    merged.extend(keep(filter.files, files));
    merged.extend(keep(
        filter.symbols,
        other_symbols.into_iter().map(SearchMatch::Symbol).collect(),
    ));
    merged.extend(keep(filter.actions, actions));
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
        Some(se_view::search_row(editor, window, cx))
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

    /// The picked row keeps its highlight while another row is hovered (the row's own hover
    /// wash shows the pointer); a click or the keyboard moves the pick.
    fn select_on_hover(&self) -> bool {
        false
    }

    fn update_matches(
        &mut self,
        query: String,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        self.latest_query = query.clone();
        // Reset before the early returns, or a `file:12` typed on All sticks to other tabs.
        self.file_target = None;
        let tab = self.tab;
        if tab == Tab::Hooks {
            self.set_matches(Vec::new(), Vec::new(), true, cx);
            return Task::ready(());
        }
        if tab == Tab::Recent {
            let recent = self.search_recent(query, cx);
            return cx.spawn_in(window, async move |picker, cx| {
                let matches = recent.await;
                picker
                    .update(cx, |picker, cx| {
                        picker.delegate.set_matches(Vec::new(), matches, true, cx)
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
        let symbols = if matches!(tab, Tab::All | Tab::Classes | Tab::Symbols) {
            self.search_symbols(query, tab == Tab::Classes, window, cx)
        } else {
            Task::ready(Default::default())
        };
        let all_filter = self.all_filter;
        cx.spawn_in(window, async move |picker, cx| {
            let files = files.await;
            let actions = actions.await;
            if tab == Tab::All && !is_empty_query {
                // Files and actions are local; show them before the language server answers.
                let matches =
                    merge_all_tab(&[], Vec::new(), files.clone(), actions.clone(), all_filter);
                picker
                    .update(cx, |picker, cx| {
                        picker.delegate.set_matches(Vec::new(), matches, true, cx)
                    })
                    .log_err();
            }
            let (symbols, symbol_matches) = symbols.await;
            let matches = if tab == Tab::All {
                merge_all_tab(&symbols, symbol_matches, files, actions, all_filter)
            } else {
                files
                    .into_iter()
                    .chain(symbol_matches.into_iter().map(SearchMatch::Symbol))
                    .chain(actions)
                    .collect()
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
        match self.matches.get(self.selected_ix) {
            None => self.dismissed(window, cx),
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
        Some(se_view::footer(path, hints, cx))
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
        // PhpStorm labels each group once, on its first row.
        let kind = self.kind_label(search_match);
        let group_starts = starts_group(
            ix.checked_sub(1)
                .and_then(|previous| self.matches.get(previous))
                .map(|previous| self.kind_label(previous)),
            kind,
        );
        let end = if self.tab == Tab::All && group_starts {
            Some(se_view::kind_caps(ix, kind, muted))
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
                let keys = ui::text_for_action(&*command.action, window, cx);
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
            muted,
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
            _ => se_view::row(se_view::ROW_HEIGHT, spec, cx),
        })
    }
}

/// A row opens a group when the row before it is of another kind (or there is none).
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
    use futures::StreamExt as _;
    use gpui::{TestAppContext, VisualTestContext};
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

        open_on(Tab::Recent, &workspace, cx);
        let picker = open_picker(&workspace, cx);
        assert!(
            cx.debug_bounds("zenith-popup-header").is_some(),
            "title row"
        );
        assert!(
            cx.debug_bounds("zenith-tool-windows").is_some(),
            "tool windows column"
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

        // Switcher: ⌃ held, ⌃Tab picks the previous file; letting go opens it.
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.dispatch_action(Switcher);
        cx.run_until_parked();
        let picker = open_picker(&workspace, cx);
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.tab, Tab::Recent);
            assert_eq!(picker.delegate.selected_ix, 1);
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

    /// On the All tab the kind caps sit on a group's first row only.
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
        let firsts = (0..rows)
            .filter(|&ix| starts_group(ix.checked_sub(1).map(|p| kinds[p]), kinds[ix]))
            .count();
        // Non-vacuous: two groups, and a group with more than one row.
        assert!(firsts >= 2 && firsts < rows, "{kinds:?}");
        // `debug_bounds` wants a `'static` selector; a test may leak a few.
        let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        for ix in 0..rows {
            assert!(
                cx.debug_bounds(leak(format!("zenith-se-row-{ix}")))
                    .is_some()
            );
            let expected = starts_group(ix.checked_sub(1).map(|p| kinds[p]), kinds[ix]);
            assert_eq!(
                cx.debug_bounds(leak(format!("zenith-se-kind-{ix}")))
                    .is_some(),
                expected,
                "row {ix} of {kinds:?}"
            );
        }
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
            menu::Cancel.boxed_clone()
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
                    .tool_windows
                    .iter()
                    .any(|tool_window| tool_window.name.as_ref() == "Reader")
            );
        });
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
            assert!(matches!(
                picker.delegate.matches.first(),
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
        cx.simulate_input("widget");
        cx.run_until_parked();
        // Files show before the language server answers.
        let early = kinds(&picker, cx);
        assert_eq!(early[..2], ["File", "File"]);
        assert!(!early.contains(&"Class") && !early.contains(&"Symbol"));

        cx.executor().advance_clock(SYMBOL_QUERY_DEBOUNCE);
        cx.run_until_parked();
        let all = kinds(&picker, cx);
        assert_eq!(
            all[..7],
            [
                "Class", "Class", "Class", "File", "File", "Symbol", "Symbol"
            ]
        );
        assert!(all[7..].iter().all(|kind| *kind == "Action"));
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
        assert!(card_size(cx).height >= px(445.));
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
        assert_eq!(default, px(210.));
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
        assert_eq!(preview_height_of(cx), room - px(3. * 26.));
        let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
        assert!(list >= px(3. * 26.) - px(0.5), "{list:?}");
        // Shrinking the popup afterwards still leaves the list its rows.
        let grip = cx.debug_bounds("zenith-popup-resize").unwrap().center();
        modal.update_in(cx, |m, window, cx| {
            m.resize_between(grip, grip - gpui::point(px(0.), px(9000.)), window, cx)
        });
        cx.run_until_parked();
        let list = cx.debug_bounds("zenith-find-results").unwrap().size.height;
        assert!(list >= px(3. * 26.) - px(0.5), "{list:?}");
    }

    #[gpui::test]
    async fn test_splitter_follows_the_pointer_in_a_popup_nobody_resized(cx: &mut TestAppContext) {
        let (_, _, cx) = open_with_hit(cx).await;
        let before = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        drag_splitter(cx, px(-40.));
        let after = cx.debug_bounds("zenith-find-splitter").unwrap().center();
        // The preview took its room from the list, not from the window below.
        assert_eq!(after.y, before.y - px(40.));
        assert_eq!(preview_height_of(cx), px(250.));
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
        assert!(preview < px(210.), "{preview:?}");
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
        assert_eq!(preview_height_of(cx), px(210.));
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
        let focus = |cx: &mut VisualTestContext| {
            modal.update_in(cx, |m, window, cx| {
                (m.query_focused(window, cx), m.splitter_focused(window))
            })
        };
        // Tab from the query box reaches the splitter: the file mask is between.
        assert_eq!(focus(cx), (true, false));
        cx.simulate_keystrokes("tab tab");
        assert_eq!(focus(cx), (false, true));
        cx.simulate_keystrokes("up");
        let grown = preview_height_of(cx);
        // Tab goes on to the query box and does not resize the preview.
        cx.simulate_keystrokes("tab");
        assert_eq!(focus(cx), (true, false));
        assert_eq!(preview_height_of(cx), grown);
        // Shift-Tab goes back, to the box before the splitter.
        cx.simulate_keystrokes("tab tab");
        assert_eq!(focus(cx), (false, true));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focus(cx), (false, false));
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
        assert!(list >= px(3. * 26.) - px(0.5), "{list:?}");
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
            assert!(list >= px(3. * 26.) - px(0.5), "{list:?} in {window:?}");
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
        assert_eq!(preview_height_of(cx), px(260.));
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
        assert_eq!(preview_height_of(cx), px(260.));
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
        assert_eq!(preview_height_of(cx), px(210.));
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
        );
        assert_eq!(kinds(&all), ["file", "action"]);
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
        );
        assert_eq!(kinds(&filtered), ["action"]);
    }
}
