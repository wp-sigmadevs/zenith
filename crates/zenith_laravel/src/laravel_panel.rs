use editor::Editor;
use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Pixels, Render, Role, ScrollStrategy, SharedString, Styled, Subscription,
    UniformListScrollHandle, WeakEntity, Window, px, uniform_list,
};
use settings::Settings as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use text::Point;
use ui::prelude::*;
use ui::utils::format_number_with_commas;
use ui::{Color, IconName, Label, LabelCommon};
use util::{ResultExt as _, truncate_and_remove_front, truncate_and_trailoff};
use workspace::dock::{DockPosition, Panel, PanelEvent, RailsActive, zenith_panel_menu};
use workspace::{OpenOptions, Workspace};
use zenith_ui::{
    EmptyState, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt as _, Pill,
    Spinner, TextField, Tone, ToolFooter, ToolWindowHeader, ZButton, ZButtonVariant, ZTab,
    ZTooltip, badge_ink, tokens as T, tool_columns, tool_row, tool_row_muted, tool_skeleton,
    visible_text,
};

use super::{LaravelIndex, LaravelSettings, Listing, RouteEntry, ViewDefinition, sort_views};

/// The name widths of the grey rows shown while nothing has been read yet (board 28).
const SKELETON_WIDTHS: [f32; 9] = [110., 90., 130., 100., 120., 80., 140., 110., 95.];

gpui::actions!(
    zenith_laravel,
    [
        /// Toggles focus on the Laravel panel.
        ToggleLaravelPanel,
        /// Shows the routes in the Laravel panel.
        ShowRoutes,
        /// Shows the views in the Laravel panel.
        ShowViews
    ]
);

/// Who a row is: a route's (name or empty, file, line, method, address), a view's (dot name,
/// file, 0, empty, empty). Two files can give the same name, and unnamed routes have none.
type RowKey = (String, PathBuf, usize, String, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaravelPanelTab {
    Routes,
    Views,
}

/// The panel asks for the project's route files and views to be read again.
pub struct Reindex;

/// The Routes tab's chips. A route of any other route file counts in All only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteChip {
    All,
    Web,
    Api,
}

impl RouteChip {
    fn holds(self, route_file: &Path) -> bool {
        match self {
            Self::All => true,
            Self::Web => route_file.ends_with("routes/web.php"),
            Self::Api => route_file.ends_with("routes/api.php"),
        }
    }
}

/// What a route shows and is searched by, worked out when the index changes.
struct RouteText {
    uri: SharedString,
    /// A dash for a route without a name.
    name: SharedString,
    action: SharedString,
}

/// What the panel lists, read from the index. Made off the main thread when the index changes.
pub(crate) struct Lists {
    routes: Vec<RouteEntry>,
    route_text: Vec<RouteText>,
    views: Vec<ViewDefinition>,
    web_routes: Option<PathBuf>,
    web_count: usize,
    api_count: usize,
    /// Per chip, the routes whose address cannot be read.
    unread: [usize; 3],
    /// Route files that were not read, and whether there are more than counted.
    unread_files: (usize, bool),
    /// Per chip, those of them that are remembered.
    chip_unread_files: [usize; 3],
    /// A route file has routes that were left out.
    routes_cut: bool,
    /// A folder has views that were left out.
    views_left_out: bool,
}

impl Lists {
    pub(crate) fn read(index: &RwLock<LaravelIndex>) -> Self {
        Self::sorted(Self::copy(index))
    }

    /// The index is locked for this long only.
    fn copy(index: &RwLock<LaravelIndex>) -> Listing {
        read_index(index).listing()
    }

    /// Files by path, each file's routes as written; views by name.
    fn sorted(listing: Listing) -> Self {
        let Listing {
            mut route_files,
            mut views,
            web_routes,
            unread_files,
            more_unread_files,
            unread_paths,
            routes_cut,
            views_left_out,
        } = listing;
        route_files.sort_by(|a, b| a.0.cmp(&b.0));
        sort_views(&mut views);
        let unread = [RouteChip::All, RouteChip::Web, RouteChip::Api].map(|chip| {
            route_files
                .iter()
                .filter(|(path, ..)| chip.holds(path))
                .map(|(.., unplaced)| unplaced)
                .sum::<usize>()
        });
        let chip_unread_files = [RouteChip::All, RouteChip::Web, RouteChip::Api]
            .map(|chip| unread_paths.iter().filter(|path| chip.holds(path)).count());
        let routes: Vec<RouteEntry> = route_files
            .into_iter()
            .flat_map(|(_, routes, _)| routes)
            .collect();
        let count = |chip: RouteChip| {
            routes
                .iter()
                .filter(|route| chip.holds(&route.file_path))
                .count()
        };
        let (web_count, api_count) = (count(RouteChip::Web), count(RouteChip::Api));
        let route_text = routes
            .iter()
            .map(|route| RouteText {
                uri: uri_text(&route.uri).into(),
                name: route.name.clone().unwrap_or_else(|| "–".into()).into(),
                action: action_text(route.action.as_deref()).into(),
            })
            .collect();
        Self {
            routes,
            route_text,
            views,
            web_routes,
            web_count,
            api_count,
            unread,
            unread_files: (unread_files, more_unread_files),
            chip_unread_files,
            routes_cut,
            views_left_out,
        }
    }
}

/// The filter field of one tab; its placeholder and spoken name differ by tab.
struct Filter {
    tab: LaravelPanelTab,
    field: Entity<TextField>,
    _changed: Subscription,
}

pub struct LaravelPanel {
    /// The whole panel's handle, so the workspace sees focus in the filter as focus in the
    /// panel. Focus given to it goes on to the list.
    focus_handle: FocusHandle,
    /// The list's handle, and a Tab stop.
    list_focus: FocusHandle,
    /// Made on the first render, which has the window `new` lacks.
    forward_focus: Option<Subscription>,
    pub(crate) index: Arc<RwLock<LaravelIndex>>,
    search_query: String,
    active_tab: LaravelPanelTab,
    workspace: WeakEntity<Workspace>,
    /// Every route of the index, the files by path and each in the order written, and every view
    /// by name. Replaced when the index changes, not rebuilt per frame.
    routes: Vec<RouteEntry>,
    views: Vec<ViewDefinition>,
    /// Parallel to `routes`.
    route_text: Vec<RouteText>,
    chip: RouteChip,
    /// How many of `routes` are in routes/web.php and in routes/api.php.
    web_count: usize,
    api_count: usize,
    /// As [`Lists::unread`], indexed by [`RouteChip`].
    unread: [usize; 3],
    /// As [`Lists::unread_files`].
    unread_files: (usize, bool),
    /// As [`Lists::chip_unread_files`], indexed by [`RouteChip`].
    chip_unread_files: [usize; 3],
    /// As [`Lists::routes_cut`] and [`Lists::views_left_out`].
    routes_cut: bool,
    views_left_out: bool,
    /// `routes/web.php`, when it was read.
    web_routes: Option<PathBuf>,
    /// Made on the first render, which has the window `new` lacks.
    filter: Option<Filter>,
    /// What the list shows: positions in `routes` or `views` (whichever tab is active) that pass
    /// the query.
    pub(crate) rows: Vec<usize>,
    /// The keyboard-selected line of `rows`.
    selected: Option<usize>,
    scroll_handle: UniformListScrollHandle,
    /// The chip row's, only to tell that the keyboard is on a chip; not a tab stop.
    chips_focus: FocusHandle,
    /// The same for the buttons of the empty card.
    empty_focus: FocusHandle,
    /// The same for the filter row and the chips together.
    controls_focus: FocusHandle,
    /// The empty card's "Open routes/web.php" button, which can go while the card stays.
    open_web_focus: FocusHandle,
    /// The first list has not arrived yet. Set by whoever indexes; never set again.
    pub(crate) loading: bool,
    /// How many lists the indexer has handed over.
    #[cfg(test)]
    pub(crate) published: usize,
    /// The colour of each row's muted cell: a painted glyph's colour cannot be read back.
    #[cfg(test)]
    quiet_colors: std::cell::RefCell<std::collections::HashMap<usize, Color>>,
}

impl LaravelPanel {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        index: Arc<RwLock<LaravelIndex>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self {
            focus_handle: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            forward_focus: None,
            chips_focus: cx.focus_handle(),
            empty_focus: cx.focus_handle(),
            controls_focus: cx.focus_handle(),
            open_web_focus: cx.focus_handle(),
            #[cfg(test)]
            quiet_colors: Default::default(),
            loading: false,
            #[cfg(test)]
            published: 0,
            index,
            search_query: String::new(),
            active_tab: LaravelPanelTab::Routes,
            workspace,
            routes: Vec::new(),
            views: Vec::new(),
            route_text: Vec::new(),
            chip: RouteChip::All,
            web_count: 0,
            api_count: 0,
            unread: [0; 3],
            unread_files: (0, false),
            chip_unread_files: [0; 3],
            routes_cut: false,
            views_left_out: false,
            web_routes: None,
            filter: None,
            rows: Vec::new(),
            selected: None,
            scroll_handle: UniformListScrollHandle::new(),
        };
        panel.reload();
        panel
    }

    /// Reads the index on the spot; the indexer reads it in the background and calls
    /// `set_lists`.
    #[cfg(test)]
    pub(crate) fn index_changed(&mut self, cx: &mut Context<Self>) {
        self.reload();
        cx.notify();
    }

    fn reload(&mut self) {
        self.replace_lists(Lists::read(&self.index));
    }

    /// The indexer has a new list.
    pub(crate) fn set_lists(&mut self, lists: Lists, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.published += 1;
        }
        self.replace_lists(lists);
        cx.notify();
    }

    /// Nothing is being listed or indexed any more: an empty list is now really empty.
    pub(crate) fn loaded(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.loading = false;
            cx.notify();
        }
    }

    fn replace_lists(&mut self, lists: Lists) {
        let selected = self.selected_key();
        self.routes = lists.routes;
        self.route_text = lists.route_text;
        self.views = lists.views;
        self.web_routes = lists.web_routes;
        (self.web_count, self.api_count) = (lists.web_count, lists.api_count);
        self.unread = lists.unread;
        self.unread_files = lists.unread_files;
        self.chip_unread_files = lists.chip_unread_files;
        (self.routes_cut, self.views_left_out) = (lists.routes_cut, lists.views_left_out);
        self.build_rows(selected);
    }

    pub fn set_tab(&mut self, tab: LaravelPanelTab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.active_tab = tab;
            // A selection of the other tab means nothing here.
            self.selected = None;
            self.build_rows(None);
        }
        cx.notify();
    }

    /// `set_tab` from the keyboard. The chips and the empty card's buttons belong to their tab,
    /// so focus on one of them moves to the list instead of being left on nothing.
    fn switch_tab(&mut self, tab: LaravelPanelTab, window: &mut Window, cx: &mut Context<Self>) {
        if tab != self.active_tab
            && (self.chips_focus.contains_focused(window, cx)
                || self.empty_focus.contains_focused(window, cx))
        {
            window.focus(&self.list_focus, cx);
        }
        self.set_tab(tab, cx);
    }

    pub fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.search_query = query;
        let selected = self.selected_key();
        self.build_rows(selected);
        cx.notify();
    }

    /// Shows the routes of `chip`. A selection it hides moves to the first row shown.
    fn set_chip(&mut self, chip: RouteChip, cx: &mut Context<Self>) {
        if self.chip != chip {
            let selected = self.selected_key();
            self.chip = chip;
            // No old position to fall back on: the first row is taken.
            self.selected = None;
            self.build_rows(selected);
        }
        cx.notify();
    }

    /// Who the selected line is, so the selection can follow it when `rows` changes.
    fn selected_key(&self) -> Option<RowKey> {
        let ix = *self.rows.get(self.selected?)?;
        Some(match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[ix];
                (
                    route.name.clone().unwrap_or_default(),
                    route.file_path.clone(),
                    route.line,
                    route.method.clone(),
                    route.uri.clone(),
                )
            }
            LaravelPanelTab::Views => {
                let view = &self.views[ix];
                (
                    view.dot_name.clone(),
                    view.file_path.clone(),
                    0,
                    String::new(),
                    String::new(),
                )
            }
        })
    }

    fn is_key(&self, ix: usize, key: &RowKey) -> bool {
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[ix];
                (
                    route.name.as_deref().unwrap_or(""),
                    &route.file_path,
                    route.line,
                    &route.method,
                    &route.uri,
                ) == (key.0.as_str(), &key.1, key.2, &key.3, &key.4)
            }
            LaravelPanelTab::Views => {
                let view = &self.views[ix];
                (&view.dot_name, &view.file_path, 0) == (&key.0, &key.1, key.2)
            }
        }
    }

    /// Rebuilds `rows`, then selects `selected` again: its own line, else (it is gone) the old
    /// position kept within the list, else (there was none) the first row, so Enter works on
    /// arrival.
    fn build_rows(&mut self, selected: Option<RowKey>) {
        let query = self.search_query.to_lowercase();
        let contains = |text: &str| query.is_empty() || text.to_lowercase().contains(&query);
        let chip = self.chip;
        self.rows = match self.active_tab {
            LaravelPanelTab::Routes => self
                .routes
                .iter()
                .zip(&self.route_text)
                .enumerate()
                .filter(|(_, (route, text))| {
                    chip.holds(&route.file_path)
                        && (contains(route.name.as_deref().unwrap_or(""))
                            || contains(&text.uri)
                            || contains(route.action.as_deref().unwrap_or(""))
                            || contains(&text.action))
                })
                .map(|(ix, _)| ix)
                .collect(),
            LaravelPanelTab::Views => self
                .views
                .iter()
                .enumerate()
                .filter(|(_, view)| contains(&view.dot_name))
                .map(|(ix, _)| ix)
                .collect(),
        };
        let previous = self.selected;
        self.selected = selected
            .and_then(|key| self.rows.iter().position(|&ix| self.is_key(ix, &key)))
            .or_else(|| {
                let last = self.rows.len().checked_sub(1)?;
                Some(previous.map_or(0, |ix| ix.min(last)))
            });
        if let Some(ix) = self.selected.filter(|ix| Some(*ix) != previous) {
            self.scroll_handle
                .scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = Some(ix);
        self.scroll_handle
            .scroll_to_item(ix, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn select_next(&mut self, _: &menu::SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        self.select(self.selected.map_or(0, |ix| (ix + 1).min(last)), cx);
    }

    fn select_previous(
        &mut self,
        _: &menu::SelectPrevious,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rows.is_empty() {
            return;
        }
        self.select(self.selected.map_or(0, |ix| ix.saturating_sub(1)), cx);
    }

    fn select_first(&mut self, _: &menu::SelectFirst, _: &mut Window, cx: &mut Context<Self>) {
        if !self.rows.is_empty() {
            self.select(0, cx);
        }
    }

    fn select_last(&mut self, _: &menu::SelectLast, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(last) = self.rows.len().checked_sub(1) {
            self.select(last, cx);
        }
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        // A button that holds the keyboard, as Options or Hide, takes Enter for itself.
        // A click on the padding around the filter or the chips leaves the keyboard on their
        // wrapper, which is no button.
        if !(self.focus_handle.is_focused(window)
            || self.list_focus.is_focused(window)
            || self.controls_focus.is_focused(window)
            || self.chips_focus.is_focused(window)
            || self.filter_focused(window, cx))
        {
            cx.propagate();
            return;
        }
        if let Some(ix) = self.selected {
            self.activate(ix, window, cx);
        }
    }

    /// Escape: in the filter it clears the text, then goes to the list; from anywhere else it
    /// hands the keyboard back to the editor.
    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(filter) = &self.filter
            && filter.field.focus_handle(cx).contains_focused(window, cx)
        {
            let field = filter.field.clone();
            if field.read(cx).text(cx).is_empty() {
                window.focus(&self.list_focus, cx);
            } else {
                field.update(cx, |field, cx| field.set_text("", window, cx));
            }
            return;
        }
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| workspace.focus_center_pane(window, cx));
        }
    }

    fn forward_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_handle.is_focused(window) {
            window.focus(&self.list_focus, cx);
        }
    }

    fn focus_filter(&mut self, _: &FocusFilter, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(filter) = &self.filter {
            window.focus(&filter.field.focus_handle(cx), cx);
        }
    }

    fn filter_focused(&self, window: &Window, cx: &App) -> bool {
        self.filter
            .as_ref()
            .is_some_and(|filter| filter.field.focus_handle(cx).contains_focused(window, cx))
    }

    /// The active tab's filter field, made when first shown and again after a tab change.
    fn filter_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextField> {
        if let Some(filter) = &self.filter
            && filter.tab == self.active_tab
        {
            return filter.field.clone();
        }
        let refocus = self.filter_focused(window, cx);
        let placeholder = match self.active_tab {
            LaravelPanelTab::Routes => "Filter routes by URI, name or action",
            LaravelPanelTab::Views => "Filter views",
        };
        let query = self.search_query.clone();
        let field = cx.new(|cx| {
            let field = TextField::search(window, cx, placeholder)
                .aria_label(placeholder)
                .key_hint(&FocusFilter)
                .tab_index(0);
            field.set_text(&query, window, cx);
            field
        });
        let panel = cx.weak_entity();
        let changed = field.update(cx, |field, cx| {
            field.on_change(
                move |text, _, cx| {
                    panel
                        .update(cx, |panel, cx| panel.set_search_query(text.to_string(), cx))
                        .log_err();
                },
                window,
                cx,
            )
        });
        if refocus {
            window.focus(&field.focus_handle(cx), cx);
        }
        self.filter = Some(Filter {
            tab: self.active_tab,
            field: field.clone(),
            _changed: changed,
        });
        field
    }

    /// Enter or click: a route opens its file at its line, a view opens its file.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&row) = self.rows.get(ix) else {
            return;
        };
        self.select(ix, cx);
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[row];
                open(
                    &self.workspace,
                    route.file_path.clone(),
                    Some(route.line),
                    window,
                    cx,
                );
            }
            LaravelPanelTab::Views => {
                let view = &self.views[row];
                open(&self.workspace, view.file_path.clone(), None, window, cx);
            }
        }
    }

    /// A row's element id: file, line, column, method and address tell routes apart, the file
    /// tells views apart.
    fn row_id(&self, ix: usize) -> SharedString {
        let row = self.rows[ix];
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[row];
                format!(
                    "route-{}-{}-{}-{}-{}",
                    route.file_path.display(),
                    route.line,
                    route.column,
                    route.method,
                    route.uri
                )
            }
            LaravelPanelTab::Views => {
                let view = &self.views[row];
                format!("view-{}-{}", view.dot_name, view.file_path.display())
            }
        }
        .into()
    }

    /// What assistive technology reads for a row; the selection is said in words, not only by
    /// the row's colour.
    fn row_label(&self, ix: usize) -> String {
        let row = self.rows[ix];
        let text = match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[row];
                let name = route
                    .name
                    .as_ref()
                    .map_or_else(|| "no name".to_string(), |name| format!("name {name}"));
                format!(
                    "Route {} {}, {name}, at {}:{}",
                    method_words(route),
                    self.route_text[row].uri,
                    file_name(&route.file_path),
                    route.line
                )
            }
            LaravelPanelTab::Views => {
                let view = &self.views[row];
                format!("View {}, {}", view.dot_name, file_name(&view.file_path))
            }
        };
        if self.selected == Some(ix) {
            format!("{text}, selected")
        } else {
            text
        }
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = self.rows[ix];
        let selected = self.selected == Some(ix);
        // Board `--syn-meth`: the theme's own method colour.
        let action_color = cx
            .theme()
            .syntax()
            .style_for_name("function.method")
            .and_then(|style| style.color)
            .map_or(Color::Default, Color::Custom);
        let item = |id: SharedString| {
            tool_row(id, selected, cx)
                .gap(px(8.))
                .px(px(8.))
                .role(Role::ListItem)
                .aria_label(self.row_label(ix))
                .when(selected, |row| row.aria_active_descendant())
                .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
        };
        let base = |text: SharedString| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_BASE))
                .buffer_font(cx)
                .truncate()
        };
        let plain = |text: SharedString, color: Color| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(color)
                .buffer_font(cx)
        };
        let small = |text: SharedString, color: Color| plain(text, color).truncate();
        // A route's name and a view's file.
        let quiet = |text: SharedString| {
            let color = tool_row_muted(selected, cx);
            #[cfg(test)]
            self.quiet_colors.borrow_mut().insert(ix, color);
            small(text, color)
        };
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[row];
                let text = &self.route_text[row];
                let tooltip = row_tooltip(route);
                let (background, foreground) =
                    method_tone(&route.method).colors_on_row(cx.theme(), selected);
                let method = route.method.clone();
                item(self.row_id(ix))
                    // The label already says the file and line.
                    .aria_description(format!("Action {}", text.action))
                    .tooltip(ZTooltip::text(tooltip))
                    .child(
                        // The method is spelled out; the colour only adds to it. The kit
                        // `Badge` takes no width, and the board's badges are all 56 px.
                        method_cell().child(
                            h_flex()
                                .debug_selector(move || badge_ink(&method, foreground))
                                .w_full()
                                .h(rems(18. / 16.))
                                .justify_center()
                                .rounded(T::R_BADGE)
                                .bg(background)
                                .child(
                                    Label::new(route.method.clone())
                                        .size(LabelSize::Custom(T::FS_CAPS))
                                        .weight(gpui::FontWeight::SEMIBOLD)
                                        .color(Color::Custom(foreground)),
                                ),
                        ),
                    )
                    .child(
                        uri_cell()
                            .debug_selector(move || format!("zenith-laravel-uri-{ix}"))
                            .child(base(text.uri.clone())),
                    )
                    .child(
                        name_cell()
                            .debug_selector(move || format!("zenith-laravel-name-{ix}"))
                            .child(name_content(
                                format!("zenith-laravel-name-text-{ix}"),
                                quiet(text.name.clone()),
                            )),
                    )
                    // Cut at its start: the method is what tells the actions apart.
                    .child(
                        action_cell()
                            .child(plain(text.action.clone(), action_color).truncate_start()),
                    )
                    .into_any_element()
            }
            LaravelPanelTab::Views => {
                let view = &self.views[row];
                item(self.row_id(ix))
                    .child(uri_cell().child(base(view.dot_name.clone().into())))
                    .child(action_cell().child(quiet(file_name(&view.file_path).into())))
                    .into_any_element()
            }
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = cx.theme().colors().border_variant;
        let tab = |id: &'static str, label: &'static str, count: usize, tab: LaravelPanelTab| {
            let button = ZTab::new(id, label, self.active_tab == tab)
                .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)));
            // While nothing has been read there is no number to show.
            if self.loading && count == 0 {
                button
            } else {
                button.count(count)
            }
        };
        h_flex()
            .id("zenith-laravel-tabs")
            .role(Role::TabList)
            .aria_label("Laravel sections")
            .relative()
            .flex_none()
            .w_full()
            .h(T::H_TAB)
            // Painted first, so the selected tab's underline covers it.
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .h(px(1.))
                    .bg(line),
            )
            .child(tab(
                "zenith-laravel-tab-routes",
                "Routes",
                self.routes.len(),
                LaravelPanelTab::Routes,
            ))
            .child(tab(
                "zenith-laravel-tab-views",
                "Views",
                self.views.len(),
                LaravelPanelTab::Views,
            ))
    }

    fn render_chips(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chip = |id: &'static str, name: &str, count: usize, chip: RouteChip| {
            let active = self.chip == chip;
            let label = format!("{name} {}", format_number_with_commas(count as u128));
            let pill = Pill::new(id, label)
                .selected(active)
                .on_click(cx.listener(move |this, _, _, cx| this.set_chip(chip, cx)));
            let pill = if active {
                pill.icon(IconName::Check)
            } else {
                pill
            };
            div().debug_selector(move || id.into()).child(pill)
        };
        h_flex()
            .track_focus(&self.chips_focus)
            .flex_none()
            .flex_wrap()
            .w_full()
            .pt(px(2.))
            .px(px(10.))
            .pb(px(8.))
            .gap(px(6.))
            .child(chip(
                "zenith-laravel-chip-all",
                "All",
                self.routes.len(),
                RouteChip::All,
            ))
            .child(chip(
                "zenith-laravel-chip-web",
                "Web",
                self.web_count,
                RouteChip::Web,
            ))
            .child(chip(
                "zenith-laravel-chip-api",
                "API",
                self.api_count,
                RouteChip::Api,
            ))
    }

    fn render_columns(&self, cx: &App) -> impl IntoElement + use<> {
        // The board's table pads 14 px on both sides, as the rows do.
        let columns = tool_columns(cx).pr(px(14.));
        match self.active_tab {
            LaravelPanelTab::Routes => columns
                .child(method_cell().truncate().child("METHOD"))
                .child(
                    uri_cell()
                        .truncate()
                        .debug_selector(|| "zenith-laravel-col-uri".into())
                        .child("URI"),
                )
                .child(
                    name_cell()
                        .truncate()
                        .debug_selector(|| "zenith-laravel-col-name".into())
                        .child(name_content(
                            "zenith-laravel-col-name-text".into(),
                            div().truncate().child("NAME"),
                        )),
                )
                .child(
                    action_cell()
                        .truncate()
                        .debug_selector(|| "zenith-laravel-col-action".into())
                        .child("ACTION"),
                ),
            LaravelPanelTab::Views => columns
                .child(uri_cell().truncate().child("VIEW"))
                .child(action_cell().truncate().child("FILE")),
        }
    }

    /// Own header, with the tool window menu. In the bottom dock the dock's tabs carry both.
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut header = ToolWindowHeader::new("laravel-header", "Laravel")
            .on_hide(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close)));
        if let Some(workspace) = self.workspace.upgrade() {
            let dock = workspace
                .read(cx)
                .dock_at_position(LaravelSettings::get_global(cx).dock)
                .downgrade();
            header = header.menu(zenith_panel_menu(Arc::new(cx.entity()), dock));
        }
        div()
            .debug_selector(|| "zenith-laravel-header".into())
            .child(header)
    }

    /// Nothing has been read yet: what is being read, and grey rows in place of the list.
    fn render_loading(&self) -> AnyElement {
        let text = match self.active_tab {
            LaravelPanelTab::Routes => "Reading routes/*.php",
            LaravelPanelTab::Views => "Reading resources/views",
        };
        v_flex()
            .child(
                h_flex()
                    .id("zenith-laravel-loading")
                    .role(Role::Status)
                    .aria_label(text)
                    .p(px(12.))
                    .gap(px(8.))
                    .child(Spinner::new("Loading").size(px(15.)))
                    .child(Label::new(text).size(LabelSize::Custom(T::FS_BASE))),
            )
            .child(tool_skeleton(
                "zenith-laravel-skeleton",
                &SKELETON_WIDTHS.map(px),
            ))
            .into_any_element()
    }

    /// The tab has nothing to list: what was looked for, and what to do about it.
    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let (title, description) = match self.active_tab {
            LaravelPanelTab::Routes => match self.unread[RouteChip::All as usize] {
                0 => match unread_files_text(self.unread_files) {
                    Some(files) => (files, Some(UNREAD_FILES_WHY)),
                    None => (
                        "No routes found".to_string(),
                        Some("Add routes to routes/web.php or routes/api.php."),
                    ),
                },
                count => (unread_text(count), None),
            },
            LaravelPanelTab::Views => (
                "No views found".to_string(),
                Some("Views are read from resources/views."),
            ),
        };
        // One handle over the buttons: they go when a list arrives, and focus must not go too.
        let mut actions = h_flex()
            .track_focus(&self.empty_focus)
            .w_full()
            .flex_wrap()
            .justify_center()
            .gap(px(8.));
        if let Some(path) = self
            .web_routes
            .clone()
            .filter(|_| self.active_tab == LaravelPanelTab::Routes)
        {
            actions = actions.child(
                ZButton::primary("zenith-laravel-open-web", "Open routes/web.php")
                    .track_focus(&self.open_web_focus)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        open(&this.workspace, path.clone(), None, window, cx)
                    })),
            );
        }
        let refresh = ZButton::secondary("zenith-laravel-refresh", "Refresh")
            .icon(IconName::RotateCw)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Reindex)));
        let spoken = match description {
            Some(description) => format!("{title}. {description}"),
            None => title.clone(),
        };
        let mut empty = EmptyState::new(IconName::ZenithRoute, title).tool();
        if let Some(description) = description {
            empty = empty.description(description);
        }
        let empty = empty.action(actions.child(refresh));
        div()
            .id("zenith-laravel-empty")
            .role(Role::Status)
            .aria_label(spoken)
            .size_full()
            .overflow_y_scroll()
            .child(v_flex().min_h_full().justify_center().child(empty))
            .into_any_element()
    }

    /// How many routes `chip` covers.
    fn listed(&self, chip: RouteChip) -> usize {
        match chip {
            RouteChip::All => self.routes.len(),
            RouteChip::Web => self.web_count,
            RouteChip::Api => self.api_count,
        }
    }

    /// The rows, or what stands in for them.
    fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let total = match self.active_tab {
            LaravelPanelTab::Routes => self.routes.len(),
            LaravelPanelTab::Views => self.views.len(),
        };
        if total == 0 {
            return if self.loading {
                self.render_loading()
            } else {
                self.render_empty(cx)
            };
        }
        if self.rows.is_empty() {
            let unread = self.unread[self.chip as usize];
            let none_listed =
                self.active_tab == LaravelPanelTab::Routes && self.listed(self.chip) == 0;
            // A folder still being read may bring some.
            if none_listed && self.loading {
                return self.render_loading();
            }
            // One of the chip's files may be among those not read, so it is not denied.
            let unread_files = none_listed
                .then(|| {
                    let count = self.chip_unread_files[self.chip as usize];
                    unread_files_text((count, self.unread_files.1))
                })
                .flatten();
            let (message, spoken) = if none_listed && unread > 0 {
                let message = unread_text(unread);
                (message.clone(), message)
            } else if let Some(files) = unread_files {
                let spoken = format!("{files}. {UNREAD_FILES_WHY}");
                (files, spoken)
            } else {
                let message = no_match_text(self.active_tab, self.chip, &self.search_query);
                (message.clone(), message)
            };
            return div()
                .id("zenith-laravel-no-match")
                .role(Role::Status)
                .aria_label(spoken)
                .p(px(12.))
                .child(
                    Label::new(message)
                        .size(LabelSize::Custom(T::FS_SMALL))
                        .color(Color::Muted),
                )
                .into_any_element();
        }
        // Only the rows in view are built; an app can have thousands of views.
        uniform_list(
            "laravel-rows",
            self.rows.len(),
            cx.processor(|this, range: Range<usize>, _, cx| {
                range
                    .map(|ix| {
                        div()
                            .w_full()
                            .h(T::H_ROW)
                            .px(px(6.))
                            .debug_selector(move || format!("zenith-laravel-row-{ix}"))
                            .child(this.render_row(ix, cx))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll_handle)
        .flex_1()
        .py(px(4.))
        .into_any_element()
    }
}

// The column widths, shared by the header and the rows so that they line up at any panel width.

fn method_cell() -> gpui::Div {
    div().flex_none().w(px(56.))
}

/// Takes the room that is left; also the Views tab's first column.
fn uri_cell() -> gpui::Div {
    div()
        .flex_basis(px(160.))
        .flex_grow(1.)
        // 1 against the other two's 1000: it gives way only once they have no room left.
        .flex_shrink(1.)
        .min_w_0()
}

fn name_cell() -> gpui::Div {
    div()
        .w(px(128.))
        .min_w_0()
        // 1000000 against Action's 1000: the name gives way first.
        .flex_shrink(1_000_000.)
        .overflow_hidden()
}

/// The Name column's heading or text, whole column or nothing: in a cell under 64 px it wraps to
/// a second line, which the one-line height hides.
fn name_content(selector: String, content: impl IntoElement) -> impl IntoElement {
    h_flex()
        .flex_wrap()
        .content_start()
        .h(T::H_ROW)
        // The empty first item lets the content wrap.
        .child(div().w_0().h(T::H_ROW))
        .child(
            div()
                .flex_basis(px(64.))
                .flex_grow(1.)
                .min_w(px(64.))
                .debug_selector(move || selector)
                .child(content),
        )
}

/// Also the Views tab's File column.
fn action_cell() -> gpui::Div {
    div()
        .w(px(190.))
        .min_w_0()
        .flex_shrink(1000.)
        .overflow_hidden()
}

/// A route's method in words: a resource's update route also answers PATCH.
fn method_words(route: &RouteEntry) -> &str {
    if route.also_patch {
        "PUT or PATCH"
    } else {
        &route.method
    }
}

/// Where the route is written, after what its method badge does not say.
fn tooltip_text(route: &RouteEntry) -> String {
    let place = format!("{}:{}", file_name(&route.file_path), route.line);
    if route.also_patch {
        format!("{} · {place}", method_words(route))
    } else {
        place
    }
}

/// What a route's row says on hover: all that a narrow panel may cut.
fn row_tooltip(route: &RouteEntry) -> String {
    // A project's text: bounded, with nothing hidden in it.
    let part = |text: &str| truncate_and_trailoff(&visible_text(text), 200);
    let uri = part(&uri_text(&route.uri));
    // A resource's update route says its two methods with the place.
    let mut parts = vec![if route.also_patch {
        uri
    } else {
        format!("{} {uri}", part(&route.method))
    }];
    parts.extend(route.name.as_deref().map(part));
    parts.extend(
        route
            .action
            .as_deref()
            .map(|action| part(&action_text(Some(action)))),
    );
    // The file's name is the project's too; its end has the line.
    parts.push(truncate_and_remove_front(
        &visible_text(&tooltip_text(route)),
        200,
    ));
    parts.join(" \u{b7} ")
}

/// A URI as shown: with its leading slash. No prefix is made up.
fn uri_text(uri: &str) -> String {
    if uri.starts_with('/') {
        uri.to_string()
    } else {
        format!("/{uri}")
    }
}

/// `[OrderController::class, 'index']` as `OrderController@index`; a dash where the route has no
/// action. Anything else is shown as written.
fn action_text(action: Option<&str>) -> String {
    let Some(action) = action else {
        return "–".to_string();
    };
    array_action(action).unwrap_or_else(|| action.to_string())
}

fn array_action(action: &str) -> Option<String> {
    let inner = action.strip_prefix('[')?.strip_suffix(']')?;
    let (class, method) = inner.split_once(',')?;
    let class = class
        .trim()
        .strip_suffix("::class")?
        .trim_start_matches('\\');
    let method = method
        .trim()
        .trim_end_matches(',')
        .trim_end()
        .trim_matches(['\'', '"']);
    (!class.is_empty() && !method.is_empty()).then(|| format!("{class}@{method}"))
}

fn method_tone(method: &str) -> Tone {
    match method {
        "GET" => Tone::Ok,
        "POST" => Tone::Info,
        "PUT" | "PATCH" => Tone::Warn,
        "DELETE" => Tone::Error,
        _ => Tone::Neutral,
    }
}

/// Why the list is empty though the tab has entries.
fn no_match_text(tab: LaravelPanelTab, chip: RouteChip, query: &str) -> String {
    let noun = match (tab, chip) {
        (LaravelPanelTab::Views, _) => "views",
        (LaravelPanelTab::Routes, RouteChip::All) => "routes",
        (LaravelPanelTab::Routes, RouteChip::Web) => "Web routes",
        (LaravelPanelTab::Routes, RouteChip::Api) => "API routes",
    };
    if query.is_empty() {
        format!("No {noun}")
    } else {
        format!("No {noun} match \"{query}\"")
    }
}

/// Said instead of "No routes" where there are routes but none has an address to list.
fn unread_text(count: usize) -> String {
    match count {
        1 => "1 route has an address that cannot be read".to_string(),
        _ => format!(
            "{} routes have an address that cannot be read",
            format_number_with_commas(count as u128)
        ),
    }
}

/// Added to the footer: the routes that are not among the listed ones, if any.
fn more_unread_text(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 more has an address that cannot be read".to_string()),
        _ => Some(format!(
            "{} more have an address that cannot be read",
            format_number_with_commas(count as u128)
        )),
    }
}

const UNREAD_FILES_WHY: &str = "A route file over 1 MiB, past the limit of 2,000 files or \
    100,000 routes, or that cannot be opened, is not read.";

/// The footer's short text for routes left out of a file, and why.
const ROUTES_CUT: (&str, &str) = (
    "not all routes read",
    "Only the first 5,000 routes of a file are read.",
);

/// The same for the views of a folder.
const VIEWS_LEFT_OUT: (&str, &str) = (
    "not all views read",
    "Only the first 20,000 views of a folder are read.",
);

/// What to say of the route files that were not read, if any: their number, and whether there
/// are more than that.
fn unread_files_text((count, more): (usize, bool)) -> Option<String> {
    let number = format_number_with_commas(count as u128);
    match (count, more) {
        (0, false) => None,
        (0, true) => Some("some files not read".to_string()),
        (_, true) => Some(format!("{number} or more files not read")),
        (1, false) => Some("1 file not read".to_string()),
        (_, false) => Some(format!("{number} files not read")),
    }
}

/// Puts `problem` after the footer's count and before its place, so that a narrow panel cuts the
/// place and not the problem.
fn with_problem(footer: &str, problem: &str) -> String {
    match footer.rsplit_once(" · ") {
        Some((before, place)) => format!("{before} · {problem} · {place}"),
        None => format!("{footer} · {problem}"),
    }
}

/// The footer's count: the tab's total, with how many of it the filter shows while filtering.
fn footer_text(tab: LaravelPanelTab, shown: usize, total: usize, filtering: bool) -> String {
    let (noun, place) = match tab {
        LaravelPanelTab::Routes => ("route", "routes/*.php"),
        LaravelPanelTab::Views => ("view", "resources/views"),
    };
    let plural = if total == 1 { "" } else { "s" };
    let number = |count: usize| format_number_with_commas(count as u128);
    let count = if filtering {
        format!("{} of {}", number(shown), number(total))
    } else {
        number(total)
    };
    format!("{count} {noun}{plural} · {place}")
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where a 1-based `line` of the index sits in the editor: column 0 of that line.
/// The column stored in the index is a byte offset into a scan that may be stale, so it is
/// not used.
pub(crate) fn line_to_point(line: usize) -> Point {
    Point::new(line.saturating_sub(1).try_into().unwrap_or(u32::MAX), 0)
}

/// Opens `path`, with the cursor on `line` (1-based, as in the index) when there is one.
fn open(
    workspace: &WeakEntity<Workspace>,
    path: PathBuf,
    line: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(workspace) = workspace.upgrade() else {
        return;
    };
    let open = workspace.update(cx, |workspace, cx| {
        workspace.open_abs_path(path, OpenOptions::default(), window, cx)
    });
    window
        .spawn(cx, async move |cx| {
            let item = open.await?;
            if let (Some(line), Some(editor)) = (line, item.downcast::<Editor>()) {
                cx.update(|window, cx| {
                    editor.update(cx, |editor, cx| {
                        editor.go_to_singleton_buffer_point(line_to_point(line), window, cx)
                    })
                })?;
            }
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
}

impl Focusable for LaravelPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<PanelEvent> for LaravelPanel {}
impl EventEmitter<Reindex> for LaravelPanel {}

impl Panel for LaravelPanel {
    fn persistent_name() -> &'static str {
        "LaravelPanel"
    }

    fn panel_key() -> &'static str {
        "laravel_panel"
    }

    fn position(&self, _window: &Window, cx: &App) -> DockPosition {
        LaravelSettings::get_global(cx).dock
    }

    fn position_is_valid(&self, position: DockPosition) -> bool {
        matches!(
            position,
            DockPosition::Left | DockPosition::Right | DockPosition::Bottom
        )
    }

    fn set_position(
        &mut self,
        position: DockPosition,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = self.workspace.clone();
        // Deferred: the caller can be in the middle of updating the workspace, which holds the
        // file system.
        cx.defer(move |cx| {
            let Some(workspace) = workspace.upgrade() else {
                return;
            };
            let fs = workspace.read(cx).app_state().fs.clone();
            settings::update_settings_file(fs, cx, move |settings, _| {
                let dock = match position {
                    DockPosition::Left => settings::DockPosition::Left,
                    DockPosition::Bottom => settings::DockPosition::Bottom,
                    DockPosition::Right => settings::DockPosition::Right,
                };
                settings
                    .zenith
                    .get_or_insert_default()
                    .laravel
                    .get_or_insert_default()
                    .dock = Some(dock);
            });
        });
    }

    fn default_size(&self, _window: &Window, _cx: &App) -> Pixels {
        px(620.)
    }

    fn icon(&self, _window: &Window, _cx: &App) -> Option<IconName> {
        Some(IconName::ZenithRoute)
    }

    fn icon_tooltip(&self, _window: &Window, _cx: &App) -> Option<&'static str> {
        Some("Laravel Routes & Views")
    }

    fn toggle_action(&self) -> Box<dyn Action> {
        Box::new(ToggleLaravelPanel)
    }

    fn activation_priority(&self) -> u32 {
        ACTIVATION_PRIORITY
    }
}

impl Render for LaravelPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.forward_focus.is_none() {
            self.forward_focus = Some(cx.on_focus(&self.focus_handle, window, Self::forward_focus));
            // Focus given before this first render raised no event for the listener.
            cx.defer_in(window, Self::forward_focus);
        }
        let (total, list_name, hint) = match self.active_tab {
            LaravelPanelTab::Routes => (self.routes.len(), "Routes", "open route"),
            LaravelPanelTab::Views => (self.views.len(), "Views", "open view"),
        };
        // "Open routes/web.php" goes when its file does, and the whole card when a list arrives;
        // a button with the keyboard hands it to the list here, in the frame that drops it. The
        // workspace's handling of lost focus is too late: it runs at the end of a draw, where no
        // further frame is asked for, and with the card still there it picks the card's wrapper.
        let open_web = total == 0
            && !self.loading
            && self.active_tab == LaravelPanelTab::Routes
            && self.web_routes.is_some();
        if (!open_web && self.open_web_focus.is_focused(window))
            || (total > 0 && self.empty_focus.contains_focused(window, cx))
        {
            window.focus(&self.list_focus, cx);
        }
        // With nothing to filter the filter row and the chips go, so focus must not stay there.
        let filter = if total == 0 {
            if self.controls_focus.contains_focused(window, cx) {
                window.focus(&self.list_focus, cx);
            }
            self.filter = None;
            None
        } else {
            Some(self.filter_field(window, cx))
        };
        if let Some(filter) = &filter {
            // The filter keeps the keyboard while Up and Down move through the rows, and only a
            // node inside the focused one can stand in for it: the field says the selected row.
            let spoken = self
                .selected
                .filter(|_| self.filter_focused(window, cx))
                .map(|ix| self.row_label(ix).into());
            filter.update(cx, |field, cx| field.set_aria_description(spoken, cx));
        }
        let unread_files = unread_files_text(self.unread_files)
            .filter(|_| self.active_tab == LaravelPanelTab::Routes);
        // What a cap left out of this tab.
        let left_out = match self.active_tab {
            LaravelPanelTab::Routes => self.routes_cut.then_some(ROUTES_CUT),
            LaravelPanelTab::Views => self.views_left_out.then_some(VIEWS_LEFT_OUT),
        };
        let footer = (total > 0 || unread_files.is_some() || left_out.is_some()).then(|| {
            let mut text = footer_text(
                self.active_tab,
                self.rows.len(),
                total,
                !self.search_query.is_empty()
                    || (self.active_tab == LaravelPanelTab::Routes && self.chip != RouteChip::All),
            );
            let mut full = text.clone();
            // With no route under the chip the list's place says it instead. A search does not
            // change the count: it is about the files.
            let unreadable =
                if self.active_tab == LaravelPanelTab::Routes && self.listed(self.chip) > 0 {
                    self.unread[self.chip as usize]
                } else {
                    0
                };
            if let Some(more) = more_unread_text(unreadable) {
                full = format!("{full} · {more}");
                let number = format_number_with_commas(unreadable as u128);
                text = with_problem(&text, &format!("{number} not readable"));
            }
            if let Some(files) = &unread_files {
                full = format!("{full} · {files}. {UNREAD_FILES_WHY}");
                text = with_problem(&text, files);
            }
            if let Some((problem, why)) = left_out {
                full = format!("{full} · {problem}. {why}");
                text = with_problem(&text, problem);
            }
            // A narrow panel cuts the text short: the tooltip has all of it.
            div()
                .id("laravel-footer")
                .flex_none()
                .w_full()
                .tooltip(ZTooltip::text(full))
                .child(
                    ToolFooter::new(text)
                        .warning(
                            unread_files.is_some()
                                || left_out.is_some()
                                || (self.active_tab == LaravelPanelTab::Routes
                                    && self.unread[self.chip as usize] > 0),
                        )
                        .when(total > 0, |footer| footer.hint(["⏎"], hint)),
                )
        });
        let in_bottom_tabs = LaravelSettings::get_global(cx).dock == DockPosition::Bottom
            && cx.has_global::<RailsActive>();
        let header = (!in_bottom_tabs).then(|| self.render_header(cx));
        v_flex()
            .id("laravel-panel")
            .key_context("LaravelPanel")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::focus_filter))
            // The panel is not modal: Tab and Shift-Tab leave it at its ends.
            .on_action(cx.listener(|_, _: &FocusNextControl, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPreviousControl, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &ShowRoutes, window, cx| {
                this.switch_tab(LaravelPanelTab::Routes, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowViews, window, cx| {
                this.switch_tab(LaravelPanelTab::Views, window, cx)
            }))
            .size_full()
            .bg(cx.theme().colors().panel_background)
            .overflow_hidden()
            .children(header)
            .child(self.render_tabs(cx))
            .when_some(filter, |this, filter| {
                let filter_row = h_flex()
                    .debug_selector(|| "zenith-laravel-filter-row".into())
                    .flex_none()
                    .w_full()
                    .pt(px(8.))
                    .px(px(10.))
                    .pb(px(6.))
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(filter))
                    .child(
                        ZButton::icon_only(
                            "zenith-laravel-reindex",
                            IconName::RotateCw,
                            "Re-index",
                            ZButtonVariant::Ghost,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Reindex))),
                    );
                this.child(
                    v_flex()
                        .track_focus(&self.controls_focus)
                        .flex_none()
                        .w_full()
                        .child(filter_row)
                        .when(self.active_tab == LaravelPanelTab::Routes, |this| {
                            this.child(self.render_chips(cx))
                        }),
                )
                .child(self.render_columns(cx))
            })
            .child(
                v_flex()
                    .id("zenith-laravel-list")
                    .role(Role::List)
                    .aria_label(list_name)
                    .track_focus(&self.list_focus)
                    .focus_ring_inset(cx)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_content(cx)),
            )
            .children(footer)
    }
}

/// Dock panels need unique priorities (a debug build panics on a clash). Taken: 0 agent,
/// 1 project, 2 terminal, 3 git, 5 collab, 6 outline, 7 debugger, 8 todo, 9 problems,
/// 10 scratches, 11 WordPress hooks, 12 Laravel, 13 Next.js, 99 search, 200 workspace tests.
const ACTIVATION_PRIORITY: u32 = 12;

/// Reads the shared index; a lock poisoned by a panicked indexer still yields the last index
/// instead of panicking the render.
pub(crate) fn read_index<T>(index: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    index.read().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext, VisualTestContext};

    const WEB: &str = "<?php\nRoute::get('/b', 'C@m')->name('b.two');\nRoute::get('/d', 'C@m')->name('d.four');\n";

    fn index_with(files: &[(&str, &str)]) -> Arc<RwLock<LaravelIndex>> {
        let index = Arc::new(RwLock::new(LaravelIndex::new()));
        for (path, source) in files {
            index
                .write()
                .unwrap()
                .index_route_file(PathBuf::from(path), source);
        }
        index
    }

    /// The name of the selected route or view.
    fn selected_key(panel: &LaravelPanel) -> Option<String> {
        panel.selected_key().map(|key| key.0)
    }

    #[gpui::test]
    fn test_laravel_panel_state(cx: &mut App) {
        let index = Arc::new(RwLock::new(LaravelIndex::new()));
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));

        panel.update(cx, |this, cx| {
            assert_eq!(this.active_tab, LaravelPanelTab::Routes);
            this.set_tab(LaravelPanelTab::Views, cx);
            assert_eq!(this.active_tab, LaravelPanelTab::Views);

            assert_eq!(this.search_query, "");
            this.set_search_query("users".to_string(), cx);
            assert_eq!(this.search_query, "users");
        });
    }

    #[gpui::test]
    fn test_rows_follow_the_index_the_query_and_the_tab(cx: &mut App) {
        let index = index_with(&[("/p/routes/web.php", WEB)]);
        index.write().unwrap().index_view_path(
            Path::new("/p/resources/views"),
            Path::new("/p/resources/views/home.blade.php"),
        );
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 2));

        // A new route shows up only once the panel is told the index changed.
        index.write().unwrap().index_route_file(
            PathBuf::from("/p/routes/api.php"),
            &WEB.replace("b.two", "a.one").replace("d.four", "a.two"),
        );
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 2));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| assert_eq!(panel.rows.len(), 4));

        panel.update(cx, |panel, cx| {
            panel.set_search_query("D.F".into(), cx);
            assert_eq!(panel.rows.len(), 1);
            panel.set_search_query("/b".into(), cx);
            // The uri matches too: a.one and b.two both answer to /b.
            assert_eq!(panel.rows.len(), 2);
            panel.set_search_query(String::new(), cx);
            panel.set_tab(LaravelPanelTab::Views, cx);
            assert_eq!(panel.rows.len(), 1);
        });
    }

    #[gpui::test]
    fn test_selection_follows_its_route_when_the_index_changes(cx: &mut App) {
        let index = index_with(&[("/p/routes/web.php", WEB)]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.update(cx, |panel, _| {
            // Rows: b.two, d.four. Select d.four.
            panel.selected = Some(1);
            assert_eq!(selected_key(panel).as_deref(), Some("d.four"));
        });

        // A route sorting above the selected one arrives: the selected row moves down by one.
        index.write().unwrap().index_route_file(
            PathBuf::from("/p/routes/api.php"),
            &WEB.replace("b.two", "a.one").replace("d.four", "a.two"),
        );
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.rows.len(), 4);
            assert_eq!(panel.selected, Some(3));
            assert_eq!(selected_key(panel).as_deref(), Some("d.four"));
        });

        // The query filters rows out and back: the selection stays on its route.
        panel.update(cx, |panel, cx| {
            panel.set_search_query("d.f".into(), cx);
            assert_eq!((panel.rows.len(), panel.selected), (1, Some(0)));
            panel.set_search_query(String::new(), cx);
            assert_eq!((panel.rows.len(), panel.selected), (4, Some(3)));
        });

        // The selected route goes away: the position is kept within the list.
        index
            .write()
            .unwrap()
            .remove_file(Path::new("/p/routes/web.php"));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!((panel.rows.len(), panel.selected), (2, Some(1)));
        });
    }

    #[gpui::test]
    fn test_selection_follows_its_view_and_is_cleared_by_a_tab_change(cx: &mut App) {
        let index = Arc::new(RwLock::new(LaravelIndex::new()));
        let base = Path::new("/p/resources/views");
        for name in ["b", "c"] {
            index
                .write()
                .unwrap()
                .index_view_path(base, &base.join(format!("{name}.blade.php")));
        }
        // The routes tab has rows too, so a selection kept by mistake would show.
        index
            .write()
            .unwrap()
            .index_route_file(PathBuf::from("/p/routes/web.php"), WEB);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.update(cx, |panel, cx| {
            panel.set_tab(LaravelPanelTab::Views, cx);
            panel.selected = Some(1);
            assert_eq!(selected_key(panel).as_deref(), Some("c"));
        });
        index
            .write()
            .unwrap()
            .index_view_path(base, &base.join("a.blade.php"));
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.selected, Some(2));
            assert_eq!(selected_key(panel).as_deref(), Some("c"));
        });
        panel.update(cx, |panel, cx| {
            // The views selection (row 2) is dropped, not carried over; the first row is taken.
            panel.set_tab(LaravelPanelTab::Routes, cx);
            assert_eq!(panel.selected, Some(0));
        });
    }

    #[gpui::test]
    fn test_first_row_is_selected_on_arrival_and_none_when_empty(cx: &mut App) {
        let index = Arc::new(RwLock::new(LaravelIndex::new()));
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.read_with(cx, |panel, _| assert_eq!(panel.selected, None));
        index
            .write()
            .unwrap()
            .index_route_file(PathBuf::from("/p/routes/web.php"), WEB);
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(selected_key(panel).as_deref(), Some("b.two"));
        });
    }

    #[gpui::test]
    fn test_duplicate_names_are_listed_and_selected_by_file_and_line(cx: &mut App) {
        let index = index_with(&[
            ("/p/routes/web.php", WEB),
            ("/p/routes/web2.php", WEB),
            ("/p/routes/web3.php", WEB),
        ]);
        let base = Path::new("/p/resources/views");
        for dir in ["a", "b"] {
            index
                .write()
                .unwrap()
                .index_view_path(&base.join(dir), &base.join(dir).join("home.blade.php"));
        }
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index.clone(), cx));
        panel.update(cx, |panel, _| {
            // b.two x3, d.four x3, each with its own file; ids and labels tell them apart.
            assert_eq!(panel.rows.len(), 6);
            let ids: std::collections::HashSet<_> = (0..6).map(|ix| panel.row_id(ix)).collect();
            assert_eq!(ids.len(), 6);
            // Select the second copy of b.two; a copy arriving above it must not take the
            // selection over.
            panel.selected = Some(2);
            assert_eq!(
                panel.selected_key().unwrap().1,
                Path::new("/p/routes/web2.php")
            );
        });
        index
            .write()
            .unwrap()
            .index_route_file(PathBuf::from("/p/routes/web1.php"), WEB);
        panel.update(cx, |panel, cx| panel.index_changed(cx));
        panel.update(cx, |panel, _| {
            assert_eq!(panel.rows.len(), 8);
            assert_eq!(panel.selected, Some(4));
            assert_eq!(
                panel.selected_key().unwrap().1,
                Path::new("/p/routes/web2.php")
            );
        });
        // The views tab lists both copies of home, and ids stay unique.
        panel.update(cx, |panel, cx| {
            panel.set_tab(LaravelPanelTab::Views, cx);
            assert_eq!(panel.rows.len(), 2);
            assert_ne!(panel.row_id(0), panel.row_id(1));
        });
    }

    #[gpui::test]
    fn test_row_labels_say_which_row_is_selected(cx: &mut App) {
        let index = index_with(&[("/p/routes/web.php", WEB)]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(
                panel.row_label(0),
                "Route GET /b, name b.two, at web.php:2, selected"
            );
            assert_eq!(
                panel.row_label(1),
                "Route GET /d, name d.four, at web.php:3"
            );
        });
    }

    struct Fixture {
        workspace: Entity<Workspace>,
        panel: Entity<LaravelPanel>,
    }

    /// A workspace over `/p` (routes `b.two` at line 2 and `d.four` at line 3 of routes/web.php,
    /// view `home`) with the panel added by hand and the keys a keymap file would give it.
    async fn fixture(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
        fixture_with(cx, WEB).await
    }

    /// The same, with `web` as routes/web.php.
    async fn fixture_with<'a>(
        cx: &'a mut TestAppContext,
        web: &str,
    ) -> (Fixture, &'a mut VisualTestContext) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            let panel = Some("LaravelPanel");
            cx.bind_keys([
                gpui::KeyBinding::new("down", menu::SelectNext, panel),
                gpui::KeyBinding::new("up", menu::SelectPrevious, panel),
                gpui::KeyBinding::new("enter", menu::Confirm, panel),
                gpui::KeyBinding::new("escape", menu::Cancel, panel),
                gpui::KeyBinding::new("left", ShowRoutes, panel),
                gpui::KeyBinding::new("right", ShowViews, panel),
            ]);
            app_state
        });
        app_state
            .fs
            .as_fake()
            .insert_tree(
                "/p",
                serde_json::json!({
                    "routes": { "web.php": web },
                    "resources": { "views": { "home.blade.php": "<html>\n<body>\n" } },
                }),
            )
            .await;
        let project = project::Project::test(app_state.fs.clone(), ["/p".as_ref()], cx).await;
        let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(project.clone(), window, cx)
        });
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        let index = index_with(&[("/p/routes/web.php", web)]);
        index.write().unwrap().index_view_path(
            Path::new("/p/resources/views"),
            Path::new("/p/resources/views/home.blade.php"),
        );
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            let weak = cx.entity().downgrade();
            let panel = cx.new(|cx| LaravelPanel::new(weak, index, cx));
            workspace.add_panel(panel.clone(), window, cx);
            panel
        });
        (Fixture { workspace, panel }, cx)
    }

    fn selected(fixture: &Fixture, cx: &mut VisualTestContext) -> (Option<usize>, usize) {
        fixture
            .panel
            .read_with(cx, |panel, _| (panel.selected, panel.rows.len()))
    }

    fn cursor(fixture: &Fixture, cx: &mut VisualTestContext) -> (String, Point) {
        let editor = fixture
            .workspace
            .read_with(cx, |workspace, cx| workspace.active_item_as::<Editor>(cx))
            .expect("a file is open");
        let path = editor.read_with(cx, |editor, cx| {
            editor
                .buffer()
                .read(cx)
                .as_singleton()
                .and_then(|buffer| buffer.read(cx).file())
                .map(|file| file.path().as_unix_str().to_string())
                .unwrap_or_default()
        });
        let head = editor.update(cx, |editor, cx| {
            let snapshot = editor.display_snapshot(cx);
            editor.selections.newest::<Point>(&snapshot).head()
        });
        (path, head)
    }

    #[gpui::test]
    async fn keyboard_selects_switches_tabs_and_opens(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        // The toggle action puts the keyboard on the panel itself.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<LaravelPanel>(window, cx);
        });
        cx.run_until_parked();
        let focused = |cx: &mut VisualTestContext| {
            fixture
                .panel
                .update_in(cx, |panel, window, _| panel.list_focus.is_focused(window))
        };
        assert!(focused(cx));

        // Rows: b.two, d.four. The first is selected on arrival.
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
        cx.simulate_keystrokes("down down down up");
        assert_eq!(selected(&fixture, cx), (Some(0), 2));

        // Enter on a route opens its file with the cursor on the route's line (3, 1-based).
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(
            cursor(&fixture, cx),
            ("routes/web.php".to_string(), Point::new(2, 0))
        );

        // Escape hands the keyboard to the editor.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<LaravelPanel>(window, cx);
        });
        cx.run_until_parked();
        assert!(focused(cx));
        cx.simulate_keystrokes("escape");
        assert!(!focused(cx));
        assert!(!fixture.panel.update_in(cx, |panel, window, cx| {
            panel.focus_handle.contains_focused(window, cx)
        }));

        // Right and left switch the tab; a view opens at the top.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<LaravelPanel>(window, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        assert_eq!(selected(&fixture, cx), (Some(0), 1));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            cursor(&fixture, cx),
            (
                "resources/views/home.blade.php".to_string(),
                Point::new(0, 0)
            )
        );
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.focus_panel::<LaravelPanel>(window, cx);
        });
        cx.simulate_keystrokes("left");
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
    }

    /// A click on a row that is no longer there (the list shrank) selects nothing.
    #[gpui::test]
    async fn activating_a_missing_row_changes_nothing(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.activate(99, window, cx);
        });
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
    }

    /// The shipped Zenith keymap gives the panel its toggle key.
    #[gpui::test]
    fn test_zenith_keymap_binds_the_panel(cx: &mut App) {
        // The file itself, not the asset loader: a dev build reads assets from the checkout that
        // owns the test binary, which is not this one when the target dir is shared.
        let bindings = match settings::KeymapFile::load(
            include_str!("../../../assets/keymaps/zenith.json"),
            cx,
        ) {
            settings::KeymapFileLoadResult::Success { key_bindings }
            | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => key_bindings,
            settings::KeymapFileLoadResult::JsonParseFailure { error } => panic!("{error:#}"),
        };
        let bound = |action: &dyn Action, key: &str, context: &str| {
            bindings.iter().any(|binding| {
                binding.action().partial_eq(action)
                    && binding.keystrokes().len() == 1
                    && binding.keystrokes()[0].inner().key == key
                    && binding.predicate().map(|p| p.to_string()).as_deref() == Some(context)
            })
        };
        assert!(bound(&ToggleLaravelPanel, "8", "Workspace"));
        assert!(bound(&ShowRoutes, "left", "LaravelPanel"));
        assert!(bound(&ShowViews, "right", "LaravelPanel"));
    }

    #[test]
    fn test_index_lines_are_one_based_editor_rows_are_zero_based() {
        assert_eq!(line_to_point(1), Point::new(0, 0));
        assert_eq!(line_to_point(42), Point::new(41, 0));
        // A line of 0 never occurs in the index; it must not underflow.
        assert_eq!(line_to_point(0), Point::new(0, 0));
    }

    #[test]
    fn test_read_index_survives_a_poisoned_lock() {
        let index = Arc::new(RwLock::new(7));
        let writer = index.clone();
        std::thread::spawn(move || {
            let _guard = writer.write().unwrap();
            panic!("indexer died");
        })
        .join()
        .unwrap_err();
        assert!(index.is_poisoned());
        assert_eq!(*read_index(&index), 7);
    }

    #[test]
    fn test_activation_priority_is_not_taken_by_another_panel() {
        const TAKEN_BY_OTHERS: [u32; 12] = [0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 99];
        assert!(!TAKEN_BY_OTHERS.contains(&ACTIVATION_PRIORITY));
        assert_ne!(ACTIVATION_PRIORITY, 200);
        assert_eq!(ACTIVATION_PRIORITY, 12);
    }

    fn set_ui_font_16(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(16.0.into())
                });
            });
        });
        cx.run_until_parked();
    }

    fn height(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
        cx.debug_bounds(selector).expect(selector).size.height
    }

    #[gpui::test]
    async fn rows_are_24_px_and_the_header_36_px(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<LaravelPanel>(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(height(cx, "zenith-laravel-row-0"), px(24.));
        assert_eq!(height(cx, "zenith-laravel-header"), px(36.));
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(LaravelPanelTab::Views, cx));
        cx.run_until_parked();
        assert_eq!(height(cx, "zenith-laravel-row-0"), px(24.));
        // The kit header's hide button closes the dock that holds the panel.
        let hide = cx.debug_bounds("tool-window-hide").expect("hide button");
        cx.simulate_click(hide.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!fixture.workspace.read_with(cx, |workspace, cx| {
            workspace
                .dock_at_position(DockPosition::Right)
                .read(cx)
                .is_open()
        }));
    }

    /// The shipped macOS keys with Zenith's over them.
    fn load_keymaps(cx: &mut VisualTestContext) {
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

    /// Draws every view anew: a cached panel that is reused leaves its nodes out of the tree.
    fn draw_a11y(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    fn a11y_tree(cx: &mut VisualTestContext) -> String {
        draw_a11y(cx);
        cx.update(|window, _| window.debug_a11y_tree_json())
            .expect("a tree")
    }

    /// The accessible name of the node that is reported as focused.
    fn focused_label(cx: &mut VisualTestContext) -> String {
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

    /// What is spoken after the name of the focused node.
    fn focused_description(cx: &mut VisualTestContext) -> String {
        draw_a11y(cx);
        cx.update(|window, _| {
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .find(|(id, _)| *id == update.focus)
                .and_then(|(_, node)| node.description())
                .unwrap_or_default()
                .to_string()
        })
    }

    fn focus_panel(fixture: &Fixture, cx: &mut VisualTestContext) {
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_panel_focus::<LaravelPanel>(window, cx);
        });
        cx.run_until_parked();
    }

    /// Whether the list, and whether the filter field, holds the keyboard.
    fn focus_is(fixture: &Fixture, cx: &mut VisualTestContext) -> (bool, bool) {
        fixture.panel.update_in(cx, |panel, window, cx| {
            (
                panel.list_focus.is_focused(window),
                panel.filter_focused(window, cx),
            )
        })
    }

    fn filter_text(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
        fixture.panel.read_with(cx, |panel, cx| {
            let filter = panel.filter.as_ref().expect("a filter field");
            filter.field.read(cx).text(cx)
        })
    }

    #[gpui::test]
    async fn tab_find_and_escape_move_between_the_controls(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        let reindexed = std::rc::Rc::new(std::cell::Cell::new(0));
        cx.update(|_, cx| {
            let reindexed = reindexed.clone();
            cx.subscribe(&fixture.panel, move |_, _: &Reindex, _| {
                reindexed.set(reindexed.get() + 1)
            })
            .detach();
        });
        focus_panel(&fixture, cx);
        assert_eq!(focus_is(&fixture, cx), (true, false));
        // The list holds the keyboard; the selected row is what is announced.
        assert_eq!(
            focused_label(cx),
            "Route GET /b, name b.two, at web.php:2, selected"
        );
        let find = if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        };

        cx.simulate_keystrokes(find);
        assert_eq!(focus_is(&fixture, cx), (false, true));
        assert!(focused_description(cx).starts_with("Route GET /b, name b.two"));
        cx.simulate_keystrokes("tab");
        assert!(!focused_description(cx).starts_with("Route GET /b, name b.two"));
        assert_eq!(focused_label(cx), "Re-index");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(reindexed.get(), 1);
        for chip in ["All 2", "Web 2", "API 0"] {
            cx.simulate_keystrokes("tab");
            assert_eq!(focused_label(cx), chip);
        }
        cx.simulate_keystrokes("tab");
        assert_eq!(focus_is(&fixture, cx), (true, false));
        cx.simulate_keystrokes("shift-tab shift-tab shift-tab shift-tab shift-tab");
        assert_eq!(focus_is(&fixture, cx), (false, true));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focused_label(cx), "Views, 1");
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focused_label(cx), "Routes, 2");

        cx.simulate_keystrokes(find);
        cx.simulate_input("zz");
        cx.run_until_parked();
        assert_eq!(selected(&fixture, cx), (None, 0));
        assert!(a11y_tree(cx).contains(r#"No routes match \"zz\""#));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(filter_text(&fixture, cx), "");
        assert_eq!(focus_is(&fixture, cx), (false, true));
        assert_eq!(selected(&fixture, cx), (Some(0), 2));
        cx.simulate_keystrokes("escape");
        assert_eq!(focus_is(&fixture, cx), (true, false));

        // The list's keys work from the field.
        cx.simulate_keystrokes(find);
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(
            cursor(&fixture, cx),
            ("routes/web.php".to_string(), Point::new(2, 0))
        );
    }

    #[gpui::test]
    async fn tabs_and_footer_say_the_counts(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"Routes, 2\""), "{tree}");
        assert!(tree.contains("\"Views, 1\""), "{tree}");
        assert!(tree.contains("2 routes · routes/*.php"), "{tree}");
        // The row's label says the file and line; the description adds only the action.
        assert!(tree.contains("\"Action C@m\""), "{tree}");

        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("b.two".into(), cx));
        assert!(a11y_tree(cx).contains("1 of 2 routes · routes/*.php"));

        fixture.panel.update(cx, |panel, cx| {
            panel.set_search_query(String::new(), cx);
            panel.set_tab(LaravelPanelTab::Views, cx);
        });
        let tree = a11y_tree(cx);
        assert!(tree.contains("1 view · resources/views"), "{tree}");
        assert!(tree.contains("Filter views"), "{tree}");
    }

    #[gpui::test]
    async fn no_named_route_offers_the_web_routes_file(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(tree.contains("No routes found"), "{tree}");
        assert!(tree.contains("\"Refresh\""), "{tree}");

        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Open routes/web.php");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            cursor(&fixture, cx),
            ("routes/web.php".to_string(), Point::new(0, 0))
        );
    }

    #[gpui::test]
    async fn header_and_rows_share_their_columns(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        let default_size = fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.default_size(window, cx));
        assert_eq!(default_size, px(620.));
        let mut name_columns = Vec::new();
        for width in [360., 620.] {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.right_dock().update(cx, |dock, cx| {
                    dock.resize_panel_sizes(Some(px(width)), None, window, cx)
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let header = cx.debug_bounds("zenith-laravel-col-name").expect("header");
            let row = cx.debug_bounds("zenith-laravel-name-0").expect("row");
            assert_eq!(header.left(), row.left(), "at {width}");
            assert_eq!(header.size.width, row.size.width, "at {width}");
            name_columns.push(row.size.width);
        }
        assert!(name_columns[0] < px(128.), "{name_columns:?}");
        assert_eq!(name_columns[1], px(128.));
    }

    #[gpui::test]
    async fn a_narrow_panel_drops_the_name_column_before_it_cuts_action(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        // No room for the name, a cell too thin for it, and the full column.
        for width in [320., 490., 620.] {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.right_dock().update(cx, |dock, cx| {
                    dock.resize_panel_sizes(Some(px(width)), None, window, cx)
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
                cx.debug_bounds(selector).expect(selector)
            };
            let cell = bounds(cx, "zenith-laravel-name-0");
            let action = bounds(cx, "zenith-laravel-col-action");
            for (cell, text) in [
                ("zenith-laravel-name-0", "zenith-laravel-name-text-0"),
                ("zenith-laravel-col-name", "zenith-laravel-col-name-text"),
            ] {
                let cell = bounds(cx, cell);
                let text = bounds(cx, text);
                if width == 620. {
                    assert_eq!(cell.size.width, px(128.));
                    assert_eq!(text.size.width, px(128.));
                    assert!(text.top() >= cell.top() && text.bottom() <= cell.bottom());
                } else {
                    assert!(text.top() >= cell.bottom(), "{text:?} {cell:?} at {width}");
                }
            }
            if width == 320. {
                assert!(cell.size.width < px(1.), "{cell:?}");
                assert!(action.size.width > px(24.), "{action:?}");
            }
            if width == 490. {
                assert!(
                    cell.size.width > px(1.) && cell.size.width < px(64.),
                    "{cell:?}"
                );
                assert!(action.size.width > px(189.), "{action:?}");
            }
        }
    }

    #[gpui::test]
    async fn a_cut_footer_says_all_of_it_on_hover(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.right_dock().update(cx, |dock, cx| {
                dock.resize_panel_sizes(Some(px(240.)), None, window, cx)
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let at = cx
            .debug_bounds("zenith-footer-mark")
            .expect("footer")
            .center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("zenith-tooltip-2 routes · routes/*.php")
                .is_some()
        );
    }

    #[gpui::test]
    async fn the_short_footer_is_explained_on_hover(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        index_web(&fixture, &format!("{WEB}Route::get('/x'.$x, 'C@m');\n"), cx);
        a11y_tree(cx);
        let at = cx
            .debug_bounds("zenith-footer-mark")
            .expect("footer")
            .center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds(
                "zenith-tooltip-2 routes · routes/*.php · 1 more has an address that cannot be read"
            )
            .is_some()
        );
    }

    /// The test text system, keeping every line it is asked to lay out: what is painted.
    struct Painted {
        inner: gpui::NoopTextSystem,
        lines: std::sync::Mutex<Vec<String>>,
    }

    impl gpui::PlatformTextSystem for Painted {
        fn add_fonts(&self, fonts: Vec<std::borrow::Cow<'static, [u8]>>) -> anyhow::Result<()> {
            self.inner.add_fonts(fonts)
        }
        fn all_font_names(&self) -> Vec<String> {
            self.inner.all_font_names()
        }
        fn font_id(&self, font: &gpui::Font) -> anyhow::Result<gpui::FontId> {
            self.inner.font_id(font)
        }
        fn font_metrics(&self, font: gpui::FontId) -> gpui::FontMetrics {
            self.inner.font_metrics(font)
        }
        fn typographic_bounds(
            &self,
            font: gpui::FontId,
            glyph: gpui::GlyphId,
        ) -> anyhow::Result<gpui::Bounds<f32>> {
            self.inner.typographic_bounds(font, glyph)
        }
        fn advance(
            &self,
            font: gpui::FontId,
            glyph: gpui::GlyphId,
        ) -> anyhow::Result<gpui::Size<f32>> {
            self.inner.advance(font, glyph)
        }
        fn glyph_for_char(&self, font: gpui::FontId, ch: char) -> Option<gpui::GlyphId> {
            self.inner.glyph_for_char(font, ch)
        }
        fn glyph_raster_bounds(
            &self,
            params: &gpui::RenderGlyphParams,
        ) -> anyhow::Result<gpui::Bounds<gpui::DevicePixels>> {
            self.inner.glyph_raster_bounds(params)
        }
        fn rasterize_glyph(
            &self,
            params: &gpui::RenderGlyphParams,
            bounds: gpui::Bounds<gpui::DevicePixels>,
        ) -> anyhow::Result<(gpui::Size<gpui::DevicePixels>, Vec<u8>)> {
            self.inner.rasterize_glyph(params, bounds)
        }
        fn layout_line(
            &self,
            text: &str,
            font_size: Pixels,
            runs: &[gpui::FontRun],
        ) -> gpui::LineLayout {
            self.lines.lock().unwrap().push(text.to_string());
            self.inner.layout_line(text, font_size, runs)
        }
        fn recommended_rendering_mode(
            &self,
            font: gpui::FontId,
            font_size: Pixels,
        ) -> gpui::TextRenderingMode {
            self.inner.recommended_rendering_mode(font, font_size)
        }
    }

    #[test]
    fn a_narrow_action_is_cut_at_its_start() {
        let painted = Arc::new(Painted {
            inner: gpui::NoopTextSystem::new(),
            lines: Default::default(),
        });
        let mut cx = gpui::HeadlessAppContext::new(painted.clone());
        cx.update(|cx| {
            workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
        });
        let index = index_with(&[(
            "/p/routes/web.php",
            "<?php\nRoute::get('/i', 'App\\Http\\Controllers\\Billing\\InvoiceController@index');\n",
        )]);
        let window = cx
            .open_window(gpui::size(px(360.), px(600.)), |_, cx| {
                cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx))
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
        })
        .unwrap();
        let lines = painted.lines.lock().unwrap();
        let cut: Vec<&String> = lines.iter().filter(|line| line.contains('…')).collect();
        assert!(
            cut.iter()
                .any(|line| line.starts_with('…') && line.ends_with("@index")),
            "{cut:?}"
        );
    }

    #[gpui::test]
    async fn a_route_row_says_all_of_it_on_hover(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        draw_a11y(cx);
        let at = cx
            .debug_bounds("zenith-laravel-row-0")
            .expect("row")
            .center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("zenith-tooltip-GET /b \u{b7} b.two \u{b7} C@m \u{b7} web.php:2")
                .is_some()
        );
    }

    #[test]
    fn a_tooltip_of_long_project_text_is_bounded() {
        let long = "a\n".repeat(5_000);
        let tooltip = row_tooltip(&RouteEntry {
            name: Some(long.clone()),
            method: "GET".to_string(),
            uri: long.clone(),
            action: Some(long),
            file_path: PathBuf::from("/p/routes/web.php"),
            line: 2,
            column: 0,
            also_patch: false,
        });
        assert!(tooltip.chars().count() < 700, "{}", tooltip.len());
        assert!(!tooltip.contains('\n'), "one line");
    }

    #[test]
    fn a_tooltip_shows_what_would_hide_or_reorder_text() {
        let tooltip = row_tooltip(&RouteEntry {
            name: Some("a\u{202e}b".to_string()),
            method: "GET".to_string(),
            uri: "/a\u{2066}b".to_string(),
            action: Some("C\u{200b}@m".to_string()),
            file_path: PathBuf::from("/p/routes/a\u{202e}php.web.php"),
            line: 2,
            column: 0,
            also_patch: false,
        });
        for hidden in ['\u{202e}', '\u{2066}', '\u{200b}'] {
            assert!(!tooltip.contains(hidden), "{tooltip:?}");
        }
        assert!(tooltip.ends_with("a\\u{202e}php.web.php:2"), "{tooltip}");
    }

    #[gpui::test]
    async fn unlisted_routes_mark_the_footer_with_a_warning(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());
        index_web(&fixture, &format!("{WEB}Route::get('/x'.$x, 'C@m');\n"), cx);
        let tree = a11y_tree(cx);
        assert!(cx.debug_bounds("zenith-footer-warning").is_some());
        assert!(
            tree.contains("Warning: the results are incomplete"),
            "{tree}"
        );
    }

    #[gpui::test]
    fn test_chips_narrow_the_routes_by_their_file(cx: &mut App) {
        // Files by path: c.admin, a.api, b.two, d.four.
        let index = index_with(&[
            ("/p/routes/web.php", WEB),
            (
                "/p/routes/api.php",
                "<?php\nRoute::get('/a', 'C@m')->name('a.api');\n",
            ),
            (
                "/p/routes/admin.php",
                "<?php\nRoute::get('/c', 'C@m')->name('c.admin');\n",
            ),
        ]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            assert_eq!((panel.web_count, panel.api_count), (2, 1));
            panel.set_chip(RouteChip::Api, cx);
            assert_eq!(panel.rows, [1]);

            // A selection the chip keeps stays on its route.
            panel.set_chip(RouteChip::All, cx);
            panel.selected = Some(3);
            panel.set_chip(RouteChip::Web, cx);
            assert_eq!(panel.rows, [2, 3]);
            assert_eq!(panel.selected, Some(1));

            // One it hides (a.api) moves to the first row, not to the same position.
            panel.set_chip(RouteChip::All, cx);
            panel.selected = Some(1);
            panel.set_chip(RouteChip::Web, cx);
            assert_eq!(panel.selected, Some(0));

            panel.set_search_query("d.f".into(), cx);
            assert_eq!(panel.rows, [3]);
            panel.set_chip(RouteChip::Api, cx);
            assert!(panel.rows.is_empty());
            // The totals do not follow the filters.
            assert_eq!(
                (panel.routes.len(), panel.web_count, panel.api_count),
                (4, 2, 1)
            );
        });
    }

    #[gpui::test]
    async fn a_chip_is_pressed_by_keyboard_and_the_texts_follow(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        // Back from the list: API, then Web.
        cx.simulate_keystrokes("shift-tab shift-tab");
        assert_eq!(focused_label(cx), "Web 2");
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert_eq!(selected(&fixture, cx), (None, 0));
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"No API routes\""), "{tree}");
        assert!(tree.contains("0 of 2 routes · routes/*.php"), "{tree}");

        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("zz".into(), cx));
        assert!(a11y_tree(cx).contains(r#"No API routes match \"zz\""#));
    }

    #[gpui::test]
    async fn the_toggle_action_leaves_the_panel_from_the_filter_as_from_the_list(
        cx: &mut TestAppContext,
    ) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        // Open a file, so there is an editor to go back to.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let toggle = |cx: &mut VisualTestContext| {
            let focused_panel = fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.toggle_panel_focus::<LaravelPanel>(window, cx)
            });
            cx.run_until_parked();
            focused_panel
        };
        // (the editor has focus, the panel holds focus, its dock is open)
        let state = |cx: &mut VisualTestContext| {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                let editor = workspace
                    .active_item_as::<Editor>(cx)
                    .expect("a file is open");
                let panel = workspace.panel::<LaravelPanel>(cx).expect("the panel");
                (
                    editor.focus_handle(cx).is_focused(window),
                    panel.focus_handle(cx).contains_focused(window, cx),
                    workspace
                        .dock_at_position(DockPosition::Right)
                        .read(cx)
                        .is_open(),
                )
            })
        };

        assert!(toggle(cx));
        assert_eq!(focus_is(&fixture, cx), (true, false));
        assert!(!toggle(cx));
        let from_list = state(cx);
        assert_eq!((from_list.0, from_list.1), (true, false));

        assert!(toggle(cx));
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        });
        assert_eq!(focus_is(&fixture, cx), (false, true));
        assert!(!toggle(cx));
        assert_eq!(state(cx), from_list);
    }

    #[gpui::test]
    fn test_an_array_action_is_shown_and_found_as_controller_at_method(cx: &mut App) {
        let index = index_with(&[(
            "/p/routes/web.php",
            "<?php\nRoute::get('orders', [OrderController::class, 'index'])->name('o.i');\nRoute::get('/up', fn () => 1)->name('up');\n",
        )]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            assert_eq!(panel.route_text[0].uri.as_ref(), "/orders");
            assert_eq!(panel.route_text[0].action.as_ref(), "OrderController@index");
            assert_eq!(panel.route_text[1].action.as_ref(), "Closure");
            panel.set_search_query("ordercontroller@index".into(), cx);
            assert_eq!(panel.rows, [0]);
            panel.set_search_query("/orders".into(), cx);
            assert_eq!(panel.rows, [0]);
        });
    }

    #[test]
    fn test_action_text() {
        assert_eq!(
            action_text(Some("[OrderController::class, 'index']")),
            "OrderController@index"
        );
        assert_eq!(
            action_text(Some(r#"[\Api\OrderController::class, "show",]"#)),
            "Api\\OrderController@show"
        );
        assert_eq!(action_text(Some("Ctrl@m")), "Ctrl@m");
        assert_eq!(action_text(Some("[$this, 'm']")), "[$this, 'm']");
        assert_eq!(action_text(None), "–");
    }

    #[test]
    fn test_method_tones() {
        for (method, tone) in [
            ("GET", Tone::Ok),
            ("POST", Tone::Info),
            ("PUT", Tone::Warn),
            ("PATCH", Tone::Warn),
            ("DELETE", Tone::Error),
            ("ANY", Tone::Neutral),
        ] {
            assert_eq!(method_tone(method), tone, "{method}");
        }
    }

    #[test]
    fn test_footer_text_counts_one_in_the_singular() {
        use LaravelPanelTab::{Routes, Views};
        assert_eq!(footer_text(Routes, 1, 1, false), "1 route · routes/*.php");
        assert_eq!(
            footer_text(Routes, 42, 42, false),
            "42 routes · routes/*.php"
        );
        assert_eq!(
            footer_text(Views, 0, 1, true),
            "0 of 1 view · resources/views"
        );
        assert_eq!(
            no_match_text(Routes, RouteChip::Web, "x"),
            r#"No Web routes match "x""#
        );
        assert_eq!(no_match_text(Views, RouteChip::Api, ""), "No views");
    }

    #[gpui::test]
    async fn a_narrow_panel_keeps_its_columns_apart_and_inside(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        for width in [300., 240.] {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.right_dock().update(cx, |dock, cx| {
                    dock.resize_panel_sizes(Some(px(width)), None, window, cx)
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
                cx.debug_bounds(selector).expect(selector)
            };
            let row = bounds(cx, "zenith-laravel-row-0");
            let uri = bounds(cx, "zenith-laravel-uri-0");
            let head_uri = bounds(cx, "zenith-laravel-col-uri");
            let head_name = bounds(cx, "zenith-laravel-col-name");
            let head_action = bounds(cx, "zenith-laravel-col-action");
            assert!(row.size.width <= px(width), "{row:?} at {width}");
            assert!(
                uri.right() <= row.right() - px(13.5),
                "URI {uri:?} leaves row {row:?} at {width}"
            );
            assert_eq!(uri.size.width, head_uri.size.width, "at {width}");
            assert!(head_uri.right() <= head_name.left(), "at {width}");
            assert!(head_name.right() <= head_action.left(), "at {width}");
            assert!(head_action.right() <= row.right(), "at {width}");
        }
    }

    #[gpui::test]
    async fn right_on_a_chip_shows_views_with_the_list_focused(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("shift-tab shift-tab");
        assert_eq!(focused_label(cx), "Web 2");
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        draw_a11y(cx);
        assert_eq!(
            fixture.panel.read_with(cx, |panel, _| panel.rows.len()),
            1,
            "not on Views"
        );
        assert_eq!(focus_is(&fixture, cx), (true, false));
    }

    /// Stands in for the command palette.
    struct Cover(FocusHandle);

    impl EventEmitter<gpui::DismissEvent> for Cover {}
    impl workspace::ModalView for Cover {}

    impl Focusable for Cover {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }

    impl Render for Cover {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div().track_focus(&self.0)
        }
    }

    #[gpui::test]
    async fn show_views_from_the_palette_leaves_a_chip_for_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("shift-tab shift-tab");
        assert_eq!(focused_label(cx), "Web 2");
        let chip = cx.update(|window, cx| window.focused(cx).unwrap());
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_modal(window, cx, |_, cx| Cover(cx.focus_handle()));
        });
        cx.run_until_parked();
        // The palette focuses what had the keyboard, closes and runs the action, all before the
        // next draw.
        fixture.workspace.update_in(cx, |workspace, window, cx| {
            window.focus(&chip, cx);
            workspace.hide_modal(window, cx);
            window.dispatch_action(Box::new(ShowViews), cx);
        });
        cx.run_until_parked();
        assert_eq!(
            fixture.panel.read_with(cx, |panel, _| panel.rows.len()),
            1,
            "not on Views"
        );
        assert_eq!(focus_is(&fixture, cx), (true, false));
    }

    #[gpui::test]
    fn test_routes_without_a_name_are_listed_with_their_action(cx: &mut App) {
        let index = index_with(&[(
            "/p/routes/web.php",
            "<?php\nRoute::get('/up', fn () => 'ok');\nRoute::get('/dashboard', DashboardController::class)->name('dashboard');\nRoute::post('/hook', [HookController::class, 'store']);\n",
        )]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.update(cx, |panel, cx| {
            let shown: Vec<(&str, &str, &str)> = panel
                .route_text
                .iter()
                .map(|text| (&*text.uri, &*text.name, &*text.action))
                .collect();
            assert_eq!(
                shown,
                [
                    ("/up", "–", "Closure"),
                    ("/dashboard", "dashboard", "DashboardController"),
                    ("/hook", "–", "HookController@store"),
                ]
            );
            assert_eq!(
                panel.row_label(0),
                "Route GET /up, no name, at web.php:2, selected"
            );
            panel.set_search_query("closure".into(), cx);
            assert_eq!(panel.rows, [0]);
        });
    }

    #[gpui::test]
    fn test_a_resource_update_says_put_or_patch(cx: &mut App) {
        let index = index_with(&[(
            "/p/routes/web.php",
            "<?php\nRoute::resource('orders', C::class)->only(['show', 'update']);\n",
        )]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(
                panel.row_label(1),
                "Route PUT or PATCH /orders/{order}, name orders.update, at web.php:2"
            );
            assert_eq!(tooltip_text(&panel.routes[1]), "PUT or PATCH · web.php:2");
            assert_eq!(tooltip_text(&panel.routes[0]), "web.php:2");
            // Both stand on one line and column.
            assert_ne!(panel.row_id(0), panel.row_id(1));
        });
    }

    #[gpui::test]
    fn test_routes_are_listed_in_the_order_of_their_files(cx: &mut App) {
        let index = index_with(&[
            (
                "/p/routes/web.php",
                "<?php\nRoute::get('/z', 'C@m')->name('z');\nRoute::get('/a', 'C@m')->name('a');\n",
            ),
            (
                "/p/routes/api.php",
                "<?php\nRoute::get('/m', 'C@m')->name('m');\n",
            ),
        ]);
        let panel = cx.new(|cx| LaravelPanel::new(WeakEntity::new_invalid(), index, cx));
        panel.read_with(cx, |panel, _| {
            let names: Vec<&str> = panel.route_text.iter().map(|text| &*text.name).collect();
            assert_eq!(names, ["m", "z", "a"]);
        });
    }

    #[test]
    fn test_counts_of_thousands_have_commas() {
        use LaravelPanelTab::Routes;
        assert_eq!(
            footer_text(Routes, 1_204, 10_000, true),
            "1,204 of 10,000 routes · routes/*.php"
        );
    }

    #[gpui::test]
    async fn loading_says_what_is_read_until_the_first_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.loading = true;
            cx.notify();
        });
        let tree = a11y_tree(cx);
        assert!(tree.contains("Reading routes/*.php"), "{tree}");
        assert!(!tree.contains("No routes found"), "{tree}");
        // No count is claimed while nothing has been read.
        assert!(!tree.contains("\"Routes, 0\""), "{tree}");
        assert!(cx.debug_bounds("zenith-skeleton-row").is_some());

        fixture.panel.update(cx, |panel, cx| panel.loaded(cx));
        let tree = a11y_tree(cx);
        assert!(!tree.contains("Reading routes/*.php"), "{tree}");
        assert!(tree.contains("No routes found"), "{tree}");
        assert!(tree.contains("\"Routes, 0\""), "{tree}");
    }

    #[gpui::test]
    async fn a_list_arriving_takes_the_focus_from_the_empty_card(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Open routes/web.php");

        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .index_route_file(PathBuf::from("/p/routes/web.php"), WEB);
            panel.index_changed(cx);
        });
        cx.run_until_parked();
        draw_a11y(cx);
        assert_eq!(focus_is(&fixture, cx), (true, false));
    }

    #[gpui::test]
    async fn the_frame_that_drops_refresh_has_the_focus_on_the_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("tab tab");
        assert_eq!(focused_label(cx), "Refresh");

        // Exactly one frame: by the next one, or once effects run, the focus has been moved
        // for us.
        let spoken = cx.update(|window, cx| {
            fixture.panel.update(cx, |panel, cx| {
                panel
                    .index
                    .write()
                    .unwrap()
                    .index_route_file(PathBuf::from("/p/routes/web.php"), WEB);
                panel.index_changed(cx);
            });
            window.refresh();
            window.draw(cx).clear(cx);
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .find(|(id, _)| *id == update.focus)
                .and_then(|(_, node)| node.label())
                .unwrap_or_default()
                .to_string()
        });
        // The list holds the keyboard, so its selected row is what is announced.
        assert_eq!(spoken, "Route GET /b, name b.two, at web.php:2, selected");
    }

    /// The same from the card's own button. One frame only, read from what that frame spoke: by
    /// its end the workspace has brought a lost focus to the list by itself.
    #[gpui::test]
    async fn the_frame_that_drops_the_empty_card_has_the_focus_on_the_list(
        cx: &mut TestAppContext,
    ) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Open routes/web.php");

        let spoken = cx.update(|window, cx| {
            fixture.panel.update(cx, |panel, cx| {
                panel
                    .index
                    .write()
                    .unwrap()
                    .index_route_file(PathBuf::from("/p/routes/web.php"), WEB);
                panel.index_changed(cx);
            });
            window.refresh();
            window.draw(cx).clear(cx);
            let update = window.last_a11y_tree_update().expect("a tree");
            update
                .nodes
                .iter()
                .find(|(id, _)| *id == update.focus)
                .and_then(|(_, node)| node.label())
                .unwrap_or_default()
                .to_string()
        });
        assert_eq!(spoken, "Route GET /b, name b.two, at web.php:2, selected");
    }

    #[gpui::test]
    async fn the_header_has_options_and_gives_way_to_the_bottom_tabs(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"Options\""), "{tree}");
        assert!(cx.debug_bounds("zenith-laravel-header").is_some());
        let icon = fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.icon(window, cx));
        assert_eq!(icon, Some(IconName::ZenithRoute));

        cx.update(|_, cx| {
            cx.set_global(RailsActive);
            set_dock(DockPosition::Bottom, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        assert_eq!(docked(&fixture, cx).0, [DockPosition::Bottom]);
        assert!(cx.debug_bounds("zenith-laravel-header").is_none());
    }

    #[gpui::test]
    async fn chips_with_long_counts_wrap_inside_a_narrow_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            let source = "Route::get('/a', 'C@m');\n".repeat(5_000);
            for file in ["/p/routes/web.php", "/p/routes/api.php"] {
                panel
                    .index
                    .write()
                    .unwrap()
                    .index_route_file(PathBuf::from(file), &source);
            }
            panel.index_changed(cx);
        });
        for width in [300., 240.] {
            fixture.workspace.update_in(cx, |workspace, window, cx| {
                workspace.right_dock().update(cx, |dock, cx| {
                    dock.resize_panel_sizes(Some(px(width)), None, window, cx)
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let row = cx.debug_bounds("zenith-laravel-row-0").expect("row");
            for chip in [
                "zenith-laravel-chip-all",
                "zenith-laravel-chip-web",
                "zenith-laravel-chip-api",
            ] {
                let chip_bounds = cx.debug_bounds(chip).expect(chip);
                assert!(chip_bounds.right() <= row.right(), "{chip} at {width}");
            }
        }
        // At 240 the three do not fit on one line.
        let all = cx.debug_bounds("zenith-laravel-chip-all").expect("all");
        let api = cx.debug_bounds("zenith-laravel-chip-api").expect("api");
        assert!(api.top() >= all.bottom(), "{all:?} {api:?}");
    }

    /// Writes `zenith.laravel.dock` into the user settings, as an edited settings file would.
    fn set_dock(dock: DockPosition, cx: &mut App) {
        let dock = match dock {
            DockPosition::Left => settings::DockPosition::Left,
            DockPosition::Bottom => settings::DockPosition::Bottom,
            DockPosition::Right => settings::DockPosition::Right,
        };
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .laravel
                    .get_or_insert_default()
                    .dock = Some(dock);
            });
        });
    }

    /// The dock that holds the panel, and the panel's own word for it.
    fn docked(fixture: &Fixture, cx: &mut VisualTestContext) -> (Vec<DockPosition>, DockPosition) {
        let holding = fixture.workspace.read_with(cx, |workspace, cx| {
            [
                DockPosition::Left,
                DockPosition::Bottom,
                DockPosition::Right,
            ]
            .into_iter()
            .filter(|position| {
                let dock = workspace.dock_at_position(*position);
                dock.read(cx).panel::<LaravelPanel>().is_some()
            })
            .collect()
        });
        let said = fixture
            .panel
            .update_in(cx, |panel, window, cx| Panel::position(&*panel, window, cx));
        (holding, said)
    }

    /// The middle of the node with this accessible name.
    fn node_center(cx: &mut VisualTestContext, label: &str) -> gpui::Point<Pixels> {
        a11y_tree(cx);
        cx.update(|window, _| {
            let scale = f64::from(window.scale_factor());
            let update = window.last_a11y_tree_update().expect("a tree");
            let bounds = update
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .and_then(|(_, node)| node.bounds())
                .expect("a node with that name");
            gpui::point(
                px(((bounds.x0 + bounds.x1) / 2. / scale) as f32),
                px(((bounds.y0 + bounds.y1) / 2. / scale) as f32),
            )
        })
    }

    #[test]
    fn the_dock_setting_is_read_and_defaults_to_the_right() {
        let mut content = settings::SettingsContent::default();
        assert_eq!(
            LaravelSettings::from_settings(&content).dock,
            DockPosition::Right
        );
        content
            .zenith
            .get_or_insert_default()
            .laravel
            .get_or_insert_default()
            .dock = Some(settings::DockPosition::Left);
        assert_eq!(
            LaravelSettings::from_settings(&content).dock,
            DockPosition::Left
        );
    }

    #[gpui::test]
    async fn the_panel_follows_a_changed_dock_setting(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Right], DockPosition::Right)
        );
        cx.update(|_, cx| set_dock(DockPosition::Left, cx));
        cx.run_until_parked();
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Left], DockPosition::Left)
        );
    }

    #[gpui::test]
    async fn choosing_the_bottom_dock_saves_it_and_moves_the_panel(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update_in(cx, |panel, window, cx| {
            panel.set_position(DockPosition::Bottom, window, cx);
        });
        cx.run_until_parked();
        let fs = fixture
            .workspace
            .read_with(cx, |workspace, _| workspace.app_state().fs.clone());
        let file = fs
            .as_fake()
            .files()
            .into_iter()
            .find(|path| path.ends_with("settings.json"))
            .expect("a settings file");
        let saved = fs.load(&file).await.unwrap();
        assert!(saved.contains("\"laravel\""), "{saved}");
        assert!(saved.contains("\"dock\": \"bottom\""), "{saved}");
        assert_eq!(
            docked(&fixture, cx),
            (vec![DockPosition::Bottom], DockPosition::Bottom)
        );
    }

    /// Leaves the Views tab with nothing to list.
    fn remove_views(fixture: &Fixture, cx: &mut VisualTestContext) {
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .remove_file(Path::new("/p/resources/views/home.blade.php"));
            panel.index_changed(cx);
        });
        cx.run_until_parked();
    }

    fn index_web(fixture: &Fixture, source: &str, cx: &mut VisualTestContext) {
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .index_route_file(PathBuf::from("/p/routes/web.php"), source);
            panel.index_changed(cx);
        });
        // One frame is drawn here, by gpui. Forcing another would hide a late focus move.
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn focus_leaves_an_empty_card_button_for_an_empty_tab(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        remove_views(&fixture, cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Open routes/web.php");
        cx.simulate_keystrokes("right");
        draw_a11y(cx);
        assert_eq!(focus_is(&fixture, cx), (true, false));
    }

    #[gpui::test]
    async fn focus_leaves_the_filter_row_when_it_goes(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        remove_views(&fixture, cx);
        focus_panel(&fixture, cx);
        let find = if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        };

        // No redraw is forced before these checks: left to gpui, the focus goes to the panel's
        // own handle and reaches the list only when something else draws another frame.

        // Re-index, then a tab with nothing in it.
        cx.simulate_keystrokes(find);
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Re-index");
        cx.simulate_keystrokes("right");
        assert_eq!(focus_is(&fixture, cx), (true, false));
        cx.simulate_keystrokes("left");
        draw_a11y(cx);

        // Re-index, then the last route goes.
        cx.simulate_keystrokes(find);
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Re-index");
        index_web(&fixture, "<?php\n", cx);
        assert_eq!(focus_is(&fixture, cx), (true, false));

        // A chip, then the last route goes.
        index_web(&fixture, WEB, cx);
        cx.simulate_keystrokes(find);
        cx.simulate_keystrokes("tab tab");
        assert_eq!(focused_label(cx), "All 2");
        index_web(&fixture, "<?php\n", cx);
        assert_eq!(focus_is(&fixture, cx), (true, false));
    }

    #[gpui::test]
    async fn the_filter_keeps_focus_between_tabs_with_rows(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        });
        cx.dispatch_action(ShowViews);
        draw_a11y(cx);
        assert_eq!(focus_is(&fixture, cx), (false, true));
        cx.dispatch_action(ShowRoutes);
        draw_a11y(cx);
        assert_eq!(focus_is(&fixture, cx), (false, true));
    }

    #[gpui::test]
    async fn enter_on_a_header_button_presses_that_button(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("down");
        for _ in 0..12 {
            if focused_label(cx) == "Options" {
                break;
            }
            cx.simulate_keystrokes("shift-tab");
        }
        assert_eq!(focused_label(cx), "Options");
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        a11y_tree(cx);
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"Move to\""), "{tree}");
        assert_eq!(selected(&fixture, cx), (Some(1), 2));
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item(cx).is_none(), "no route was opened");
        });
    }

    #[gpui::test]
    async fn enter_in_the_filter_opens_the_selected_route(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        fixture.workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.active_item_as::<Editor>(cx).is_some());
        });
    }

    #[gpui::test]
    async fn the_muted_cell_of_the_selected_row_has_its_own_colour(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        for tab in [LaravelPanelTab::Routes, LaravelPanelTab::Views] {
            fixture.panel.update(cx, |panel, cx| {
                panel.quiet_colors.borrow_mut().clear();
                panel.set_tab(tab, cx);
                panel.select(0, cx);
            });
            cx.run_until_parked();
            draw_a11y(cx);
            fixture.panel.read_with(cx, |panel, _| {
                let colors = panel.quiet_colors.borrow();
                assert!(
                    matches!(colors.get(&0), Some(Color::Custom(_))),
                    "{colors:?}"
                );
                if tab == LaravelPanelTab::Routes {
                    assert_eq!(colors.get(&1), Some(&Color::Muted));
                }
            });
        }
    }

    #[gpui::test]
    async fn routes_without_a_readable_address_are_counted_not_denied(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(
            cx,
            "<?php\nRoute::get('/a'.$x, 'C@m')->name('a');\nRoute::get('/b'.$x, 'C@m')->name('b');\n",
        )
        .await;
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(
            tree.contains("\"2 routes have an address that cannot be read\""),
            "{tree}"
        );
        assert!(!tree.contains("No routes found"), "{tree}");

        // Web has routes; api.php has one name and no address.
        index_web(&fixture, WEB, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.index.write().unwrap().index_route_file(
                PathBuf::from("/p/routes/api.php"),
                "<?php\nRoute::get('/c'.$x, 'C@m')->name('c');\n",
            );
            panel.index_changed(cx);
            panel.set_chip(RouteChip::Api, cx);
        });
        let tree = a11y_tree(cx);
        assert!(
            tree.contains("\"1 route has an address that cannot be read\""),
            "{tree}"
        );
        assert!(!tree.contains("No API routes"), "{tree}");
    }

    const NOT_READ_WHY: &str = "A route file over 1 MiB, past the limit of 2,000 files or \
        100,000 routes, or that cannot be opened, is not read.";

    /// Changes the index and tells the panel.
    fn change_index(
        fixture: &Fixture,
        cx: &mut VisualTestContext,
        change: impl FnOnce(&mut LaravelIndex),
    ) {
        fixture.panel.update(cx, |panel, cx| {
            change(&mut panel.index.write().unwrap());
            panel.index_changed(cx);
        });
    }

    fn tooltip_up(full: &str, cx: &mut VisualTestContext) -> bool {
        draw_a11y(cx);
        let footer = cx.debug_bounds("zenith-footer-warning").expect("a warning");
        cx.simulate_mouse_move(footer.center(), None, gpui::Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        draw_a11y(cx);
        cx.debug_bounds(Box::leak(format!("zenith-tooltip-{full}").into_boxed_str()))
            .is_some()
    }

    #[gpui::test]
    async fn a_chip_does_not_deny_routes_while_reading(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        fixture.panel.update(cx, |panel, cx| {
            panel.loading = true;
            panel.set_chip(RouteChip::Api, cx);
        });
        let tree = a11y_tree(cx);
        assert!(!tree.contains("No API routes"), "{tree}");
        assert!(tree.contains("Reading routes/*.php"), "{tree}");
        fixture.panel.update(cx, |panel, cx| panel.loaded(cx));
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"No API routes\""), "{tree}");
    }

    #[gpui::test]
    async fn a_chip_whose_route_file_was_not_read_does_not_deny_routes(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        focus_panel(&fixture, cx);
        let chip = |chip: RouteChip, cx: &mut VisualTestContext| {
            fixture
                .panel
                .update(cx, |panel, cx| panel.set_chip(chip, cx));
            a11y_tree(cx)
        };
        let not_read = format!("\"1 file not read. {NOT_READ_WHY}\"");
        change_index(&fixture, cx, |index| {
            index.index_route_file(
                PathBuf::from("/p/routes/admin.php"),
                "<?php\nRoute::get('/a', 'C@m');\n",
            );
            index.note_unread(Path::new("/p"), PathBuf::from("/p/routes/api.php"));
        });

        let tree = chip(RouteChip::Api, cx);
        assert!(tree.contains(&not_read), "{tree}");
        assert!(!tree.contains("No API routes"), "{tree}");
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("zz".into(), cx));
        let tree = a11y_tree(cx);
        assert!(tree.contains(&not_read), "{tree}");
        assert!(!tree.contains("No API routes"), "{tree}");
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query(String::new(), cx));

        // web.php was read and has none.
        let tree = chip(RouteChip::Web, cx);
        assert!(tree.contains("\"No Web routes\""), "{tree}");

        // A route with no address is said first.
        change_index(&fixture, cx, |index| {
            index.index_route_file(
                PathBuf::from("/p/shop/routes/api.php"),
                "<?php\nRoute::get('/c'.$x, 'C@m');\n",
            );
        });
        let tree = chip(RouteChip::Api, cx);
        assert!(
            tree.contains("\"1 route has an address that cannot be read\""),
            "{tree}"
        );

        // Read and empty, then absent.
        change_index(&fixture, cx, |index| {
            index.remove_file(Path::new("/p/shop/routes/api.php"));
            index.index_route_file(PathBuf::from("/p/routes/api.php"), "<?php\n");
        });
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"No API routes\""), "{tree}");
        change_index(&fixture, cx, |index| {
            index.remove_file(Path::new("/p/routes/api.php"));
        });
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"No API routes\""), "{tree}");

        // More were not read than are remembered: one of them may be api.php.
        change_index(&fixture, cx, |index| {
            index.max_unread = Some(0);
            index.note_unread(Path::new("/p"), PathBuf::from("/p/routes/x.php"));
        });
        let tree = a11y_tree(cx);
        assert!(
            tree.contains(&format!("\"some files not read. {NOT_READ_WHY}\"")),
            "{tree}"
        );
        assert!(!tree.contains("No API routes"), "{tree}");
    }

    /// `named` named routes, `unnamed` without a name and `unplaced` without an address.
    fn many_routes(named: usize, unnamed: usize, unplaced: usize) -> String {
        let named = (0..named).map(|n| format!("Route::get('/r{n}', 'C@m')->name('n{n}');\n"));
        let unnamed = (0..unnamed).map(|n| format!("Route::get('/u{n}', 'C@m');\n"));
        let unplaced = (0..unplaced).map(|n| format!("Route::get('/p{n}'.$x, 'C@m');\n"));
        std::iter::once("<?php\n".to_string())
            .chain(named)
            .chain(unnamed)
            .chain(unplaced)
            .collect()
    }

    #[gpui::test]
    async fn a_file_with_routes_left_out_is_said(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);

        index_web(&fixture, &many_routes(4_998, 1, 1), cx);
        let tree = a11y_tree(cx);
        assert!(!tree.contains("not all routes read"), "{tree}");

        for one_over in [many_routes(4_998, 2, 1), many_routes(4_998, 1, 2)] {
            index_web(&fixture, &one_over, cx);
            let tree = a11y_tree(cx);
            assert!(tree.contains("not all routes read"), "{tree}");
            assert!(cx.debug_bounds("zenith-footer-warning").is_some());
        }

        index_web(&fixture, WEB, cx);
        let tree = a11y_tree(cx);
        assert!(!tree.contains("not all routes read"), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());
    }

    #[gpui::test]
    async fn two_route_problems_are_both_said_on_the_routes_tab_only(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        index_web(&fixture, &many_routes(5_001, 0, 0), cx);
        change_index(&fixture, cx, |index| {
            index.note_unread(Path::new("/p"), PathBuf::from("/p/routes/api.php"));
        });
        let tree = a11y_tree(cx);
        assert!(
            tree.contains(
                "\"5,000 routes \u{b7} 1 file not read \u{b7} not all routes read \u{b7} routes/*.php\""
            ),
            "{tree}"
        );
        assert!(tooltip_up(
            &format!(
                "5,000 routes \u{b7} routes/*.php \u{b7} 1 file not read. {NOT_READ_WHY} \u{b7} \
                 not all routes read. Only the first 5,000 routes of a file are read."
            ),
            cx
        ));

        fixture
            .panel
            .update(cx, |panel, cx| panel.set_tab(LaravelPanelTab::Views, cx));
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"1 view \u{b7} resources/views\""), "{tree}");
        assert!(cx.debug_bounds("zenith-footer-warning").is_none());
    }

    #[gpui::test]
    async fn the_empty_card_stays_right_with_a_file_cut_or_not_read(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, &many_routes(0, 0, 5_001)).await;
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(
            tree.contains("\"5,000 routes have an address that cannot be read\""),
            "{tree}"
        );
        assert!(
            tree.contains("\"0 routes \u{b7} not all routes read \u{b7} routes/*.php\""),
            "{tree}"
        );

        change_index(&fixture, cx, |index| {
            index.remove_file(Path::new("/p/routes/web.php"));
            index.note_unread(Path::new("/p"), PathBuf::from("/p/routes/web.php"));
        });
        let tree = a11y_tree(cx);
        assert!(
            tree.contains(&format!("\"1 file not read. {NOT_READ_WHY}\"")),
            "{tree}"
        );
        assert!(!tree.contains("No routes found"), "{tree}");
        assert!(!tree.contains("not all routes read"), "{tree}");
    }

    #[gpui::test]
    async fn the_filter_shows_the_magnifier(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        set_ui_font_16(cx);
        focus_panel(&fixture, cx);
        // The magnifier is drawn at 14 px, the funnel at 13.
        let icon = cx.debug_bounds("zenith-field-icon").expect("the icon");
        assert_eq!(icon.size.width, px(14.));
    }

    #[gpui::test]
    async fn enter_works_after_a_click_beside_the_filter_or_a_chip(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        set_ui_font_16(cx);
        draw_a11y(cx);

        // The padding of the filter row.
        let row = cx
            .debug_bounds("zenith-laravel-filter-row")
            .expect("filter row");
        cx.simulate_click(
            // Clear of the dock's resize handle on the left edge.
            row.origin + gpui::point(px(8.), px(3.)),
            gpui::Modifiers::none(),
        );
        fixture.panel.update_in(cx, |panel, window, _| {
            assert!(panel.controls_focus.is_focused(window));
        });
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(
            cursor(&fixture, cx),
            ("routes/web.php".to_string(), Point::new(2, 0))
        );

        // The empty end of the chip row. Not the gap between two chips: their focus rings reach
        // 3 px into it from each side, so a click there takes a chip.
        draw_a11y(cx);
        let api = cx.debug_bounds("zenith-laravel-chip-api").expect("api");
        cx.simulate_click(
            gpui::point(api.right() + px(20.), api.center().y),
            gpui::Modifiers::none(),
        );
        fixture.panel.update_in(cx, |panel, window, cx| {
            assert!(
                panel.chips_focus.is_focused(window),
                "filter row {}, list {}, a chip {}",
                panel.controls_focus.is_focused(window),
                panel.list_focus.is_focused(window),
                panel.chips_focus.contains_focused(window, cx)
            );
        });
        cx.simulate_keystrokes("up enter");
        cx.run_until_parked();
        assert_eq!(
            cursor(&fixture, cx),
            ("routes/web.php".to_string(), Point::new(1, 0))
        );
    }

    #[gpui::test]
    async fn focus_leaves_the_open_button_when_its_file_goes(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("tab");
        assert_eq!(focused_label(cx), "Open routes/web.php");
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .remove_file(Path::new("/p/routes/web.php"));
            panel.index_changed(cx);
        });
        cx.run_until_parked();
        draw_a11y(cx);
        assert_eq!(focus_is(&fixture, cx), (true, false));
    }

    #[gpui::test]
    async fn focus_stays_on_refresh_when_the_open_button_goes(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\n").await;
        load_keymaps(cx);
        focus_panel(&fixture, cx);
        cx.simulate_keystrokes("tab tab");
        assert_eq!(focused_label(cx), "Refresh");
        fixture.panel.update(cx, |panel, cx| {
            panel
                .index
                .write()
                .unwrap()
                .remove_file(Path::new("/p/routes/web.php"));
            panel.index_changed(cx);
        });
        cx.run_until_parked();
        assert_eq!(focused_label(cx), "Refresh");
    }

    #[gpui::test]
    async fn the_footer_counts_the_routes_it_cannot_list(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        let index_api = |source: &str, cx: &mut VisualTestContext| {
            fixture.panel.update(cx, |panel, cx| {
                panel
                    .index
                    .write()
                    .unwrap()
                    .index_route_file(PathBuf::from("/p/routes/api.php"), source);
                panel.index_changed(cx);
            });
        };
        let footer_is = |chip: RouteChip, footer: &str, cx: &mut VisualTestContext| {
            fixture
                .panel
                .update(cx, |panel, cx| panel.set_chip(chip, cx));
            let tree = a11y_tree(cx);
            assert!(tree.contains(&format!("\"{footer}\"")), "{footer}: {tree}");
        };

        // Every route is read: nothing is added.
        footer_is(RouteChip::All, "2 routes · routes/*.php", cx);

        // api.php has nothing to list, so the list's place speaks for that chip.
        index_api("<?php\nRoute::get('/c'.$x, 'C@m');\n", cx);
        footer_is(RouteChip::Web, "2 of 2 routes · routes/*.php", cx);
        footer_is(RouteChip::Api, "0 of 2 routes · routes/*.php", cx);
        footer_is(
            RouteChip::All,
            "2 routes · 1 not readable · routes/*.php",
            cx,
        );

        index_web(&fixture, &format!("{WEB}Route::get('/x'.$x, 'C@m');\n"), cx);
        index_api(
            "<?php\nRoute::get('/a', 'C@m');\nRoute::get('/b'.$x, 'C@m');\nRoute::get('/c'.$x, 'C@m');\n",
            cx,
        );
        footer_is(
            RouteChip::All,
            "3 routes · 3 not readable · routes/*.php",
            cx,
        );
        footer_is(
            RouteChip::Web,
            "2 of 3 routes · 1 not readable · routes/*.php",
            cx,
        );
        footer_is(
            RouteChip::Api,
            "1 of 3 routes · 2 not readable · routes/*.php",
            cx,
        );

        // A search changes what is shown, not what the files hold.
        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("zz".into(), cx));
        footer_is(
            RouteChip::All,
            "0 of 3 routes · 3 not readable · routes/*.php",
            cx,
        );

        // Not the Views tab's business.
        fixture.panel.update(cx, |panel, cx| {
            panel.set_search_query(String::new(), cx);
            panel.set_tab(LaravelPanelTab::Views, cx);
        });
        let tree = a11y_tree(cx);
        assert!(tree.contains("\"1 view · resources/views\""), "{tree}");
    }

    #[gpui::test]
    async fn an_unnamed_route_without_a_readable_address_is_counted(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture_with(cx, "<?php\nRoute::get('/a'.$x, 'C@m');\n").await;
        focus_panel(&fixture, cx);
        let tree = a11y_tree(cx);
        assert!(
            tree.contains("\"1 route has an address that cannot be read\""),
            "{tree}"
        );

        index_web(
            &fixture,
            "<?php\nRoute::get('/a'.$x, 'C@m');\nRoute::get('/b'.$x, 'C@m')->name('b');\n",
            cx,
        );
        let tree = a11y_tree(cx);
        assert!(
            tree.contains("\"2 routes have an address that cannot be read\""),
            "{tree}"
        );
    }

    #[test]
    fn the_list_is_put_in_order_once_the_index_is_free() {
        let index = index_with(&[
            (
                "/p/routes/web.php",
                "<?php\nRoute::get('/w', 'C@m')->name('w');\n",
            ),
            (
                "/p/routes/api.php",
                "<?php\nRoute::get('/a', 'C@m')->name('a');\n",
            ),
        ]);
        let listing = Lists::copy(&index);
        assert!(index.try_write().is_ok(), "the copy lets the index go");
        let lists = Lists::sorted(listing);
        let names: Vec<Option<&str>> = lists
            .routes
            .iter()
            .map(|route| route.name.as_deref())
            .collect();
        assert_eq!(names, [Some("a"), Some("w")]);
    }

    #[gpui::test]
    async fn move_to_offers_the_three_docks(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        let options = node_center(cx, "Options");
        cx.simulate_click(options, gpui::Modifiers::none());
        cx.run_until_parked();
        a11y_tree(cx);
        cx.run_until_parked();
        // Its submenu opens under the pointer.
        let move_to = node_center(cx, "Move to");
        cx.simulate_mouse_move(move_to, None, gpui::Modifiers::none());
        cx.run_until_parked();
        a11y_tree(cx);
        cx.run_until_parked();
        let tree = a11y_tree(cx);
        for dock in ["Left Top", "Left Bottom", "Right Top"] {
            assert!(tree.contains(dock), "{dock}: {tree}");
        }
    }

    #[gpui::test]
    async fn the_method_badge_of_the_selected_row_is_drawn_readable_on_it(cx: &mut TestAppContext) {
        let (fixture, cx) = fixture(cx).await;
        focus_panel(&fixture, cx);
        cx.update(|_, cx| {
            // A selection the badge's own colour does not read on.
            let mut theme = (**cx.theme()).clone();
            theme.styles.colors.ghost_element_selected = gpui::hsla(0., 0., 0.45, 1.);
            theme.styles.status.success_background = gpui::transparent_black();
            theme::GlobalTheme::update_theme(cx, Arc::new(theme));
        });
        fixture.panel.update(cx, |panel, cx| {
            panel.selected = Some(0);
            cx.notify();
        });
        draw_a11y(cx);
        let (ink, plain) = cx.update(|_, cx| {
            (
                Tone::Ok.colors_on_row(cx.theme(), true).1,
                Tone::Ok.colors(cx.theme()).1,
            )
        });
        assert_ne!(ink, plain);
        let selector = Box::leak(badge_ink("GET", ink).into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some());
    }
}
