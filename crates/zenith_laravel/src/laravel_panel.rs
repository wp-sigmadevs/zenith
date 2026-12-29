use editor::Editor;
use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Pixels, Render, Role, ScrollStrategy, SharedString, Styled, Subscription,
    UniformListScrollHandle, WeakEntity, Window, px, uniform_list,
};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use text::Point;
use ui::prelude::*;
use ui::{Color, IconName, Label, LabelCommon};
use util::ResultExt as _;
use workspace::dock::{DockPosition, Panel, PanelEvent};
use workspace::{OpenOptions, Workspace};
use zenith_ui::{
    EmptyState, FocusFilter, FocusNextControl, FocusPreviousControl, FocusRingExt as _, Pill,
    TextField, Tone, ToolFooter, ToolWindowHeader, ZButton, ZButtonVariant, ZTab, ZTooltip,
    tokens as T, tool_columns, tool_row,
};

use super::{LaravelIndex, RouteDefinition, ViewDefinition};

gpui::actions!(
    zenith_laravel,
    [
        /// Toggles focus on the Laravel panel.
        ToggleLaravelPanel,
        /// Shows the named routes in the Laravel panel.
        ShowRoutes,
        /// Shows the views in the Laravel panel.
        ShowViews
    ]
);

/// Who a row is: a route's (name, file, line), a view's (dot name, file, 0). Two files can give
/// the same name, so the name alone does not tell rows apart.
type RowKey = (String, PathBuf, usize);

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
    action: SharedString,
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
    /// Every route and view of the index, sorted by name. Rebuilt when the index changes, not
    /// per frame.
    routes: Vec<RouteDefinition>,
    views: Vec<ViewDefinition>,
    /// Parallel to `routes`.
    route_text: Vec<RouteText>,
    chip: RouteChip,
    /// How many of `routes` are in routes/web.php and in routes/api.php.
    web_count: usize,
    api_count: usize,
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
            web_routes: None,
            filter: None,
            rows: Vec::new(),
            selected: None,
            scroll_handle: UniformListScrollHandle::new(),
        };
        panel.reload();
        panel
    }

    /// The index changed (the indexer finished a round): take its routes and views again.
    pub(crate) fn index_changed(&mut self, cx: &mut Context<Self>) {
        self.reload();
        cx.notify();
    }

    fn reload(&mut self) {
        let selected = self.selected_key();
        {
            let index = read_index(&self.index);
            self.routes = index.routes_sorted();
            self.views = index.views_sorted();
            self.web_routes = index.web_routes_file().map(Path::to_path_buf);
        }
        let count = |chip: RouteChip| {
            self.routes
                .iter()
                .filter(|route| chip.holds(&route.file_path))
                .count()
        };
        (self.web_count, self.api_count) = (count(RouteChip::Web), count(RouteChip::Api));
        self.route_text = self
            .routes
            .iter()
            .map(|route| RouteText {
                uri: uri_text(&route.uri).into(),
                action: action_text(route.action.as_deref()).into(),
            })
            .collect();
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

    /// `set_tab` from the keyboard. The chips go with the Routes tab, so focus on one of them
    /// moves to the list instead of being left on nothing.
    fn switch_tab(&mut self, tab: LaravelPanelTab, window: &mut Window, cx: &mut Context<Self>) {
        if tab == LaravelPanelTab::Views && self.chips_focus.contains_focused(window, cx) {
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
                (route.name.clone(), route.file_path.clone(), route.line)
            }
            LaravelPanelTab::Views => {
                let view = &self.views[ix];
                (view.dot_name.clone(), view.file_path.clone(), 0)
            }
        })
    }

    fn is_key(&self, ix: usize, key: &RowKey) -> bool {
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[ix];
                (&route.name, &route.file_path, route.line) == (&key.0, &key.1, key.2)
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
                        && (contains(&route.name)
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
            let field = TextField::filter(window, cx, placeholder)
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

    /// A row's element id: the file (and line) keep it unique when two files share a name.
    fn row_id(&self, ix: usize) -> SharedString {
        let row = self.rows[ix];
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[row];
                format!(
                    "route-{}-{}-{}",
                    route.name,
                    route.file_path.display(),
                    route.line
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
                format!(
                    "Route {} {}, name {}, at {}:{}",
                    route.method,
                    route.uri,
                    route.name,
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
        let small = |text: SharedString, color: Color| {
            Label::new(text)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(color)
                .buffer_font(cx)
                .truncate()
        };
        match self.active_tab {
            LaravelPanelTab::Routes => {
                let route = &self.routes[row];
                let text = &self.route_text[row];
                let place = format!("{}:{}", file_name(&route.file_path), route.line);
                let (background, foreground) = method_tone(&route.method).colors(cx.theme());
                item(self.row_id(ix))
                    // The label already says the file and line.
                    .aria_description(format!("Action {}", text.action))
                    .tooltip(ZTooltip::text(place))
                    .child(
                        // The method is spelled out; the colour only adds to it. The kit
                        // `Badge` takes no width, and the board's badges are all 56 px.
                        method_cell().child(
                            h_flex()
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
                            .child(small(route.name.clone().into(), Color::Muted)),
                    )
                    .child(action_cell().child(small(text.action.clone(), action_color)))
                    .into_any_element()
            }
            LaravelPanelTab::Views => {
                let view = &self.views[row];
                item(self.row_id(ix))
                    .child(uri_cell().child(base(view.dot_name.clone().into())))
                    .child(
                        action_cell().child(small(file_name(&view.file_path).into(), Color::Muted)),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = cx.theme().colors().border_variant;
        let tab = |id: &'static str, label: &'static str, count: usize, tab: LaravelPanelTab| {
            ZTab::new(id, label, self.active_tab == tab)
                .count(count)
                .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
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
            let pill = Pill::new(id, format!("{name} {count}"))
                .selected(active)
                .on_click(cx.listener(move |this, _, _, cx| this.set_chip(chip, cx)));
            if active {
                pill.icon(IconName::Check)
            } else {
                pill
            }
        };
        h_flex()
            .track_focus(&self.chips_focus)
            .flex_none()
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
                        .child("NAME"),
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

    /// The tab has nothing to list: what was looked for, and what to do about it.
    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let (title, description) = match self.active_tab {
            LaravelPanelTab::Routes => (
                "No named routes found",
                "Only routes with ->name() are listed.",
            ),
            LaravelPanelTab::Views => ("No views found", "Views are read from resources/views."),
        };
        let mut empty = EmptyState::new(IconName::Server, title).description(description);
        if let Some(path) = self
            .web_routes
            .clone()
            .filter(|_| self.active_tab == LaravelPanelTab::Routes)
        {
            empty = empty.action(
                ZButton::primary("zenith-laravel-open-web", "Open routes/web.php").on_click(
                    cx.listener(move |this, _, window, cx| {
                        open(&this.workspace, path.clone(), None, window, cx)
                    }),
                ),
            );
        }
        let refresh = ZButton::secondary("zenith-laravel-refresh", "Refresh")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Reindex)));
        div()
            .id("zenith-laravel-empty")
            .role(Role::Status)
            .aria_label(format!("{title}. {description}"))
            .size_full()
            .child(empty.action(refresh))
            .into_any_element()
    }

    /// The rows, or what stands in for them.
    fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let total = match self.active_tab {
            LaravelPanelTab::Routes => self.routes.len(),
            LaravelPanelTab::Views => self.views.len(),
        };
        if total == 0 {
            return self.render_empty(cx);
        }
        if self.rows.is_empty() {
            let message = no_match_text(self.active_tab, self.chip, &self.search_query);
            return div()
                .id("zenith-laravel-no-match")
                .role(Role::Status)
                .aria_label(message.clone())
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
        .flex_shrink(1000.)
        .overflow_hidden()
}

/// Also the Views tab's File column.
fn action_cell() -> gpui::Div {
    div()
        .w(px(190.))
        .min_w_0()
        .flex_shrink(1000.)
        .overflow_hidden()
}

/// A URI as shown: with its leading slash. No prefix is made up.
fn uri_text(uri: &str) -> String {
    if uri.starts_with('/') {
        uri.to_string()
    } else {
        format!("/{uri}")
    }
}

/// `[OrderController::class, 'index']` as `OrderController@index`; a dash where the index holds no
/// action (a closure or an invokable controller). Anything else is shown as written.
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

/// The footer's count: the tab's total, with how many of it the filter shows while filtering.
fn footer_text(tab: LaravelPanelTab, shown: usize, total: usize, filtering: bool) -> String {
    let (noun, place) = match tab {
        LaravelPanelTab::Routes => ("named route", "routes/*.php"),
        LaravelPanelTab::Views => ("view", "resources/views"),
    };
    let plural = if total == 1 { "" } else { "s" };
    let count = if filtering {
        format!("{shown} of {total}")
    } else {
        total.to_string()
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

    fn position(&self, _window: &Window, _cx: &App) -> DockPosition {
        DockPosition::Right
    }

    fn position_is_valid(&self, position: DockPosition) -> bool {
        matches!(
            position,
            DockPosition::Left | DockPosition::Right | DockPosition::Bottom
        )
    }

    fn set_position(
        &mut self,
        _position: DockPosition,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    fn default_size(&self, _window: &Window, _cx: &App) -> Pixels {
        px(620.)
    }

    fn icon(&self, _window: &Window, _cx: &App) -> Option<IconName> {
        Some(IconName::Server)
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
        // With nothing to filter there is no field, so focus must not stay on it.
        let filter = if total == 0 {
            if self.filter_focused(window, cx) {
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
        let footer = (total > 0).then(|| {
            ToolFooter::new(footer_text(
                self.active_tab,
                self.rows.len(),
                total,
                !self.search_query.is_empty()
                    || (self.active_tab == LaravelPanelTab::Routes && self.chip != RouteChip::All),
            ))
            .hint(["⏎"], hint)
        });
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
            .child(
                div()
                    .debug_selector(|| "zenith-laravel-header".into())
                    .child(
                        ToolWindowHeader::new("laravel-header", "Laravel")
                            .on_hide(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close))),
                    ),
            )
            .child(self.render_tabs(cx))
            .when_some(filter, |this, filter| {
                this.child(
                    h_flex()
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
                        ),
                )
                .when(self.active_tab == LaravelPanelTab::Routes, |this| {
                    this.child(self.render_chips(cx))
                })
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
            panel.selected = Some(1);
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
            assert_eq!(panel.selected, Some(2));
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
        assert!(tree.contains("2 named routes · routes/*.php"), "{tree}");
        // The row's label says the file and line; the description adds only the action.
        assert!(tree.contains("\"Action C@m\""), "{tree}");

        fixture
            .panel
            .update(cx, |panel, cx| panel.set_search_query("b.two".into(), cx));
        assert!(a11y_tree(cx).contains("1 of 2 named routes · routes/*.php"));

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
        assert!(tree.contains("No named routes found"), "{tree}");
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
    fn test_chips_narrow_the_routes_by_their_file(cx: &mut App) {
        // Sorted: a.api, b.two, c.admin, d.four.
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
            assert_eq!(panel.rows, [0]);

            // A selection the chip keeps stays on its route.
            panel.set_chip(RouteChip::All, cx);
            panel.selected = Some(3);
            panel.set_chip(RouteChip::Web, cx);
            assert_eq!(panel.rows, [1, 3]);
            assert_eq!(panel.selected, Some(1));

            // One it hides (c.admin) moves to the first row, not to the same position.
            panel.set_chip(RouteChip::All, cx);
            panel.selected = Some(2);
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
        assert!(
            tree.contains("0 of 2 named routes · routes/*.php"),
            "{tree}"
        );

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
            assert_eq!(panel.route_text[1].action.as_ref(), "–");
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
        assert_eq!(
            footer_text(Routes, 1, 1, false),
            "1 named route · routes/*.php"
        );
        assert_eq!(
            footer_text(Routes, 42, 42, false),
            "42 named routes · routes/*.php"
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
}
