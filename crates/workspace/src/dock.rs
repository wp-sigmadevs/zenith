use crate::focus_follows_mouse::FocusFollowsMouse as _;
use crate::persistence::model::DockData;
use crate::status_bar::HideStatusItem;
use crate::{DraggedDock, Event, ModalLayer, Pane, WorkspaceSettings};
use crate::{Workspace, status_bar::StatusItemView};
use anyhow::Context as _;
use client::proto;
use db::kvp::KeyValueStore;

use gpui::{
    Action, Anchor, AnyView, App, Axis, Context, Entity, EntityId, EventEmitter, FocusHandle,
    Focusable, IntoElement, KeyContext, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement,
    Render, SharedString, StyleRefinement, Styled, Subscription, WeakEntity, Window, deferred, div,
    px,
};
use serde::{Deserialize, Serialize};
use settings::{Settings, SettingsStore, TerminalDockPosition};
use std::sync::Arc;
use ui::{
    ContextMenu, CountBadge, Divider, DividerColor, IconButton, Tooltip, prelude::*,
    right_click_menu,
};
use util::ResultExt as _;

pub(crate) const RESIZE_HANDLE_SIZE: Pixels = px(6.);

pub enum PanelEvent {
    ZoomIn,
    ZoomOut,
    Activate,
    Close,
}

pub use proto::PanelId;

pub trait Panel: Focusable + EventEmitter<PanelEvent> + Render + Sized {
    fn persistent_name() -> &'static str;
    fn panel_key() -> &'static str;
    /// The `Focusable::focus_handle` root identifies the panel's subtree for containment checks
    /// and must be tracked by the panel's root element. This method returns the handle that should
    /// receive focus when the panel is activated, such as a filter, commit, or message editor; it
    /// must be a focus-tree descendant of the root or containment checks such as Zen-mode auto-close
    /// and toggle-focus will misbehave.
    fn activation_focus_handle(&self, cx: &App) -> FocusHandle {
        self.focus_handle(cx)
    }
    fn position(&self, window: &Window, cx: &App) -> DockPosition;
    fn position_is_valid(&self, position: DockPosition) -> bool;
    fn set_position(&mut self, position: DockPosition, window: &mut Window, cx: &mut Context<Self>);
    fn default_size(&self, window: &Window, cx: &App) -> Pixels;
    fn min_size(&self, _window: &Window, _cx: &App) -> Option<Pixels> {
        None
    }
    fn initial_size_state(&self, _window: &Window, _cx: &App) -> PanelSizeState {
        PanelSizeState::default()
    }
    fn size_state_changed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
    fn supports_flexible_size(&self) -> bool {
        false
    }
    fn has_flexible_size(&self, _window: &Window, _cx: &App) -> bool {
        false
    }
    fn set_flexible_size(
        &mut self,
        _flexible: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }
    fn icon(&self, window: &Window, cx: &App) -> Option<ui::IconName>;
    fn icon_tooltip(&self, window: &Window, cx: &App) -> Option<&'static str>;
    fn toggle_action(&self) -> Box<dyn Action>;
    fn icon_label(&self, _window: &Window, _: &App) -> Option<String> {
        None
    }
    fn is_zoomed(&self, _window: &Window, _cx: &App) -> bool {
        false
    }
    fn starts_open(&self, _window: &Window, _cx: &App) -> bool {
        false
    }
    fn set_zoomed(&mut self, _zoomed: bool, _window: &mut Window, _cx: &mut Context<Self>) {}
    fn set_active(&mut self, _active: bool, _window: &mut Window, _cx: &mut Context<Self>) {}
    fn pane(&self) -> Option<Entity<Pane>> {
        None
    }
    fn remote_id() -> Option<proto::PanelId> {
        None
    }
    fn activation_priority(&self) -> u32;
    fn enabled(&self, _cx: &App) -> bool {
        true
    }
    /// Returns metadata describing how to hide this panel's button from the
    /// status bar by writing to user settings. Implementors should return
    /// `None` if the panel button cannot be hidden through settings.
    fn hide_button_setting(&self, _: &App) -> Option<HideStatusItem> {
        None
    }
}

pub trait PanelHandle: Send + Sync {
    fn panel_id(&self) -> EntityId;
    fn persistent_name(&self) -> &'static str;
    fn panel_key(&self) -> &'static str;
    fn position(&self, window: &Window, cx: &App) -> DockPosition;
    fn position_is_valid(&self, position: DockPosition, cx: &App) -> bool;
    fn set_position(&self, position: DockPosition, window: &mut Window, cx: &mut App);
    fn is_zoomed(&self, window: &Window, cx: &App) -> bool;
    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App);
    fn set_active(&self, active: bool, window: &mut Window, cx: &mut App);
    fn remote_id(&self) -> Option<proto::PanelId>;
    fn pane(&self, cx: &App) -> Option<Entity<Pane>>;
    fn default_size(&self, window: &Window, cx: &App) -> Pixels;
    fn min_size(&self, window: &Window, cx: &App) -> Option<Pixels>;
    fn initial_size_state(&self, window: &Window, cx: &App) -> PanelSizeState;
    fn size_state_changed(&self, window: &mut Window, cx: &mut App);
    fn supports_flexible_size(&self, cx: &App) -> bool;
    fn has_flexible_size(&self, window: &Window, cx: &App) -> bool;
    fn set_flexible_size(&self, flexible: bool, window: &mut Window, cx: &mut App);
    fn icon(&self, window: &Window, cx: &App) -> Option<ui::IconName>;
    fn icon_tooltip(&self, window: &Window, cx: &App) -> Option<&'static str>;
    fn toggle_action(&self, window: &Window, cx: &App) -> Box<dyn Action>;
    fn icon_label(&self, window: &Window, cx: &App) -> Option<String>;
    fn panel_focus_handle(&self, cx: &App) -> FocusHandle;
    /// See `Panel::activation_focus_handle`.
    fn activation_focus_handle(&self, cx: &App) -> FocusHandle;
    fn to_any(&self) -> AnyView;
    fn activation_priority(&self, cx: &App) -> u32;
    fn enabled(&self, cx: &App) -> bool;
    fn hide_button_setting(&self, cx: &App) -> Option<HideStatusItem>;
    fn move_to_next_position(&self, window: &mut Window, cx: &mut App) {
        let current_position = self.position(window, cx);
        let next_position = [
            DockPosition::Left,
            DockPosition::Bottom,
            DockPosition::Right,
        ]
        .into_iter()
        .filter(|position| self.position_is_valid(*position, cx))
        .skip_while(|valid_position| *valid_position != current_position)
        .nth(1)
        .unwrap_or(DockPosition::Left);

        self.set_position(next_position, window, cx);
    }
}

impl<T> PanelHandle for Entity<T>
where
    T: Panel,
{
    fn panel_id(&self) -> EntityId {
        Entity::entity_id(self)
    }

    fn persistent_name(&self) -> &'static str {
        T::persistent_name()
    }

    fn panel_key(&self) -> &'static str {
        T::panel_key()
    }

    fn position(&self, window: &Window, cx: &App) -> DockPosition {
        self.read(cx).position(window, cx)
    }

    fn position_is_valid(&self, position: DockPosition, cx: &App) -> bool {
        self.read(cx).position_is_valid(position)
    }

    fn set_position(&self, position: DockPosition, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.set_position(position, window, cx))
    }

    fn is_zoomed(&self, window: &Window, cx: &App) -> bool {
        self.read(cx).is_zoomed(window, cx)
    }

    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.set_zoomed(zoomed, window, cx))
    }

    fn set_active(&self, active: bool, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.set_active(active, window, cx))
    }

    fn pane(&self, cx: &App) -> Option<Entity<Pane>> {
        self.read(cx).pane()
    }

    fn remote_id(&self) -> Option<PanelId> {
        T::remote_id()
    }

    fn default_size(&self, window: &Window, cx: &App) -> Pixels {
        self.read(cx).default_size(window, cx)
    }

    fn min_size(&self, window: &Window, cx: &App) -> Option<Pixels> {
        self.read(cx).min_size(window, cx)
    }

    fn initial_size_state(&self, window: &Window, cx: &App) -> PanelSizeState {
        self.read(cx).initial_size_state(window, cx)
    }

    fn size_state_changed(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.size_state_changed(window, cx))
    }

    fn supports_flexible_size(&self, cx: &App) -> bool {
        self.read(cx).supports_flexible_size()
    }

    fn has_flexible_size(&self, window: &Window, cx: &App) -> bool {
        self.read(cx).has_flexible_size(window, cx)
    }

    fn set_flexible_size(&self, flexible: bool, window: &mut Window, cx: &mut App) {
        self.update(cx, |this, cx| this.set_flexible_size(flexible, window, cx))
    }

    fn icon(&self, window: &Window, cx: &App) -> Option<ui::IconName> {
        self.read(cx).icon(window, cx)
    }

    fn icon_tooltip(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.read(cx).icon_tooltip(window, cx)
    }

    fn toggle_action(&self, _: &Window, cx: &App) -> Box<dyn Action> {
        self.read(cx).toggle_action()
    }

    fn icon_label(&self, window: &Window, cx: &App) -> Option<String> {
        self.read(cx).icon_label(window, cx)
    }

    fn to_any(&self) -> AnyView {
        self.clone().into()
    }

    fn panel_focus_handle(&self, cx: &App) -> FocusHandle {
        self.read(cx).focus_handle(cx)
    }

    fn activation_focus_handle(&self, cx: &App) -> FocusHandle {
        self.read(cx).activation_focus_handle(cx)
    }

    fn activation_priority(&self, cx: &App) -> u32 {
        self.read(cx).activation_priority()
    }

    fn enabled(&self, cx: &App) -> bool {
        self.read(cx).enabled(cx)
    }

    fn hide_button_setting(&self, cx: &App) -> Option<HideStatusItem> {
        self.read(cx).hide_button_setting(cx)
    }
}

impl From<&dyn PanelHandle> for AnyView {
    fn from(val: &dyn PanelHandle) -> Self {
        val.to_any()
    }
}

/// A container with a fixed [`DockPosition`] adjacent to a certain widown edge.
/// Can contain multiple panels and show/hide itself with all contents.
pub struct Dock {
    position: DockPosition,
    panel_entries: Vec<PanelEntry>,
    workspace: WeakEntity<Workspace>,
    is_open: bool,
    active_panel_index: Option<usize>,
    focus_handle: FocusHandle,
    restoration: DockRestoreState,
    zoom_layer_open: bool,
    modal_layer: Entity<ModalLayer>,
    _subscriptions: [Subscription; 2],
}

enum DockRestoreState {
    Restoring { pending: Option<DockData> },
    Finished,
}

impl DockRestoreState {
    fn pending(&self) -> Option<&DockData> {
        match self {
            Self::Restoring { pending } => pending.as_ref(),
            Self::Finished => None,
        }
    }

    fn discard_pending(&mut self) {
        if let Self::Restoring { pending } = self {
            *pending = None;
        }
    }
}

impl Focusable for Dock {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DockPosition {
    Left,
    Bottom,
    Right,
}

impl From<settings::DockPosition> for DockPosition {
    fn from(value: settings::DockPosition) -> Self {
        match value {
            settings::DockPosition::Left => Self::Left,
            settings::DockPosition::Bottom => Self::Bottom,
            settings::DockPosition::Right => Self::Right,
        }
    }
}

impl Into<settings::DockPosition> for DockPosition {
    fn into(self) -> settings::DockPosition {
        match self {
            Self::Left => settings::DockPosition::Left,
            Self::Bottom => settings::DockPosition::Bottom,
            Self::Right => settings::DockPosition::Right,
        }
    }
}

impl From<TerminalDockPosition> for DockPosition {
    fn from(value: TerminalDockPosition) -> Self {
        match value {
            TerminalDockPosition::Left => DockPosition::Left,
            TerminalDockPosition::Bottom => DockPosition::Bottom,
            TerminalDockPosition::Right => DockPosition::Right,
        }
    }
}

impl DockPosition {
    fn label(&self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Bottom => "Bottom",
            Self::Right => "Right",
        }
    }

    pub fn axis(&self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Bottom => Axis::Vertical,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PanelSizeState {
    pub size: Option<Pixels>,
    #[serde(default)]
    pub flex: Option<f32>,
}

struct PanelEntry {
    panel: Arc<dyn PanelHandle>,
    size_state: PanelSizeState,
    _subscriptions: [Subscription; 4],
}

/// A rail button being dragged; dropping it on another rail docks its panel there.
#[derive(Clone)]
pub struct DraggedPanelButton {
    pub panel: Arc<dyn PanelHandle>,
    icon: IconName,
}

impl Render for DraggedPanelButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .p_1()
            .rounded_md()
            .bg(cx.theme().colors().elevated_surface_background)
            .child(Icon::new(self.icon).size(IconSize::Small))
    }
}

pub struct PanelButtons {
    dock: Entity<Dock>,
    /// Zenith rails: the buttons stack vertically.
    vertical: bool,
    _settings_subscription: Subscription,
}

pub(crate) const PANEL_SIZE_STATE_KEY: &str = "dock_panel_size";

fn panel_uses_flexible_width(
    position: DockPosition,
    panel: &dyn PanelHandle,
    window: &Window,
    cx: &App,
) -> bool {
    position.axis() == Axis::Horizontal && panel.has_flexible_size(window, cx)
}

fn resize_panel_entry(
    position: DockPosition,
    entry: &mut PanelEntry,
    size: Option<Pixels>,
    flex: Option<f32>,
    window: &mut Window,
    cx: &mut App,
) -> (&'static str, PanelSizeState) {
    let size = size.map(|size| size.max(RESIZE_HANDLE_SIZE).round());
    let uses_flexible_width = panel_uses_flexible_width(position, entry.panel.as_ref(), window, cx);
    if uses_flexible_width {
        entry.size_state.flex = flex;
    } else {
        entry.size_state.size = size;
    }
    entry.panel.size_state_changed(window, cx);
    (entry.panel.panel_key(), entry.size_state)
}

impl Dock {
    pub fn new(
        position: DockPosition,
        modal_layer: Entity<ModalLayer>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Entity<Self> {
        let focus_handle = cx.focus_handle();
        let workspace = cx.entity();
        let dock = cx.new(|cx| {
            let focus_subscription =
                cx.on_focus(&focus_handle, window, |dock: &mut Dock, window, cx| {
                    if let Some(active_entry) = dock.active_panel_entry() {
                        active_entry
                            .panel
                            .activation_focus_handle(cx)
                            .focus(window, cx)
                    }
                });
            let zoom_subscription = cx.subscribe(&workspace, |dock, workspace, e: &Event, cx| {
                if matches!(e, Event::ZoomChanged) {
                    let is_zoomed = workspace.read(cx).zoomed.is_some();
                    dock.zoom_layer_open = is_zoomed;
                }
            });
            Self {
                position,
                workspace: workspace.downgrade(),
                panel_entries: Default::default(),
                active_panel_index: None,
                is_open: false,
                focus_handle: focus_handle.clone(),
                _subscriptions: [focus_subscription, zoom_subscription],
                restoration: DockRestoreState::Restoring { pending: None },
                zoom_layer_open: false,
                modal_layer,
            }
        });

        cx.on_focus_in(&focus_handle, window, {
            let dock = dock.downgrade();
            move |workspace, window, cx| {
                let Some(dock) = dock.upgrade() else {
                    return;
                };
                let Some(panel) = dock.read(cx).active_panel() else {
                    return;
                };
                if panel.is_zoomed(window, cx) {
                    workspace.zoomed = Some(panel.to_any().downgrade());
                    workspace.zoomed_position = Some(position);
                } else {
                    workspace.zoomed = None;
                    workspace.zoomed_position = None;
                }
                cx.emit(Event::ZoomChanged);
                workspace.dismiss_zoomed_items_to_reveal(Some(position), window, cx);
                workspace.update_active_view_for_followers(window, cx)
            }
        })
        .detach();

        cx.observe_in(&dock, window, move |workspace, dock, window, cx| {
            if dock.read(cx).is_open()
                && let Some(panel) = dock.read(cx).active_panel()
                && panel.is_zoomed(window, cx)
            {
                workspace.zoomed = Some(panel.to_any().downgrade());
                workspace.zoomed_position = Some(position);
                cx.emit(Event::ZoomChanged);
                return;
            }
            if workspace.zoomed_position == Some(position) {
                workspace.zoomed = None;
                workspace.zoomed_position = None;
                cx.emit(Event::ZoomChanged);
            }
        })
        .detach();

        dock
    }

    pub fn position(&self) -> DockPosition {
        self.position
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    fn resizable(&self, cx: &App) -> bool {
        !(self.zoom_layer_open || self.modal_layer.read(cx).zenith_blocking_modal(cx))
    }

    pub fn panel<T: Panel>(&self) -> Option<Entity<T>> {
        self.panel_entries
            .iter()
            .find_map(|entry| entry.panel.to_any().downcast().ok())
    }

    pub fn panel_index_for_type<T: Panel>(&self) -> Option<usize> {
        self.panel_entries
            .iter()
            .position(|entry| entry.panel.to_any().downcast::<T>().is_ok())
    }

    pub fn panel_index_for_persistent_name(&self, ui_name: &str, _cx: &App) -> Option<usize> {
        self.panel_entries
            .iter()
            .position(|entry| entry.panel.persistent_name() == ui_name)
    }

    pub fn panel_index_for_proto_id(&self, panel_id: PanelId) -> Option<usize> {
        self.panel_entries
            .iter()
            .position(|entry| entry.panel.remote_id() == Some(panel_id))
    }

    pub fn panel_for_id(&self, panel_id: EntityId) -> Option<&Arc<dyn PanelHandle>> {
        self.panel_entries
            .iter()
            .find(|entry| entry.panel.panel_id() == panel_id)
            .map(|entry| &entry.panel)
    }

    pub fn first_enabled_panel_idx(&mut self, cx: &mut Context<Self>) -> anyhow::Result<usize> {
        self.panel_entries
            .iter()
            .position(|entry| entry.panel.enabled(cx))
            .with_context(|| {
                format!(
                    "Couldn't find any enabled panel for the {} dock.",
                    self.position.label()
                )
            })
    }

    fn active_panel_entry(&self) -> Option<&PanelEntry> {
        self.active_panel_index
            .and_then(|index| self.panel_entries.get(index))
    }

    fn active_panel_entry_mut(&mut self) -> Option<&mut PanelEntry> {
        self.active_panel_index
            .and_then(|index| self.panel_entries.get_mut(index))
    }

    pub fn active_panel_index(&self) -> Option<usize> {
        self.active_panel_index
    }

    pub fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open != self.is_open {
            self.restoration.discard_pending();
        }
        self.set_open_internal(open, window, cx);
    }

    fn set_open_internal(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open != self.is_open {
            self.is_open = open;
            if let Some(active_panel) = self.active_panel_entry() {
                active_panel.panel.set_active(open, window, cx);
            }

            cx.notify();
        }
    }

    pub fn set_panel_zoomed(
        &mut self,
        panel: &AnyView,
        zoomed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for entry in &mut self.panel_entries {
            if entry.panel.panel_id() == panel.entity_id() {
                if zoomed != entry.panel.is_zoomed(window, cx) {
                    entry.panel.set_zoomed(zoomed, window, cx);
                }
            } else if entry.panel.is_zoomed(window, cx) {
                entry.panel.set_zoomed(false, window, cx);
            }
        }

        self.workspace
            .update(cx, |workspace, cx| {
                workspace.serialize_workspace(window, cx);
            })
            .ok();
        cx.notify();
    }

    pub fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for entry in &mut self.panel_entries {
            if entry.panel.is_zoomed(window, cx) {
                entry.panel.set_zoomed(false, window, cx);
            }
        }
    }

    pub(crate) fn add_panel<T: Panel>(
        &mut self,
        panel: Entity<T>,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let subscriptions = [
            cx.observe(&panel, |_, _, cx| cx.notify()),
            cx.observe_global_in::<SettingsStore>(window, {
                let workspace = workspace.clone();
                let panel = panel.clone();

                move |this, window, cx| {
                    let new_position = panel.read(cx).position(window, cx);
                    if new_position == this.position {
                        return;
                    }

                    let Ok(new_dock) = workspace.update(cx, |workspace, cx| {
                        if panel.is_zoomed(window, cx) {
                            workspace.zoomed_position = Some(new_position);
                        }
                        match new_position {
                            DockPosition::Left => &workspace.left_dock,
                            DockPosition::Bottom => &workspace.bottom_dock,
                            DockPosition::Right => &workspace.right_dock,
                        }
                        .clone()
                    }) else {
                        return;
                    };

                    let panel_id = Entity::entity_id(&panel);
                    let was_visible = this.is_open()
                        && this
                            .visible_panel()
                            .is_some_and(|active_panel| active_panel.panel_id() == panel_id);
                    let size_state = this
                        .panel_entries
                        .iter()
                        .find(|entry| entry.panel.panel_id() == panel_id)
                        .map(|entry| entry.size_state)
                        .unwrap_or_default();

                    let previous_axis = this.position.axis();
                    let next_axis = new_position.axis();
                    let size_state = if previous_axis == next_axis {
                        size_state
                    } else {
                        PanelSizeState::default()
                    };

                    if !this.remove_panel(&panel, window, cx) {
                        // Panel was already moved from this dock
                        return;
                    }

                    new_dock.update(cx, |new_dock, cx| {
                        let index =
                            new_dock.add_panel(panel.clone(), workspace.clone(), window, cx);
                        if let Some(added_panel) = new_dock.panel_for_id(panel_id).cloned() {
                            new_dock.set_panel_size_state(added_panel.as_ref(), size_state, cx);
                        }
                        if was_visible {
                            new_dock.set_open(true, window, cx);
                            new_dock.activate_panel(index, window, cx);
                        }
                    });

                    workspace
                        .update(cx, |workspace, cx| {
                            workspace.serialize_workspace(window, cx);
                        })
                        .ok();
                }
            }),
            {
                let panel = panel.clone();
                let mut last_default_size = panel.read(cx).default_size(window, cx);

                cx.observe_global_in::<SettingsStore>(window, move |this, window, cx| {
                    let default_size = panel.read(cx).default_size(window, cx);
                    if default_size == last_default_size {
                        return;
                    }
                    last_default_size = default_size;

                    let panel_id = Entity::entity_id(&panel);
                    if let Some(entry) = this
                        .panel_entries
                        .iter_mut()
                        .find(|entry| entry.panel.panel_id() == panel_id)
                    {
                        entry.size_state.size = None;
                        entry.panel.size_state_changed(window, cx);
                        cx.notify();
                    }
                })
            },
            cx.subscribe_in(
                &panel,
                window,
                move |this, panel, event, window, cx| match event {
                    PanelEvent::ZoomIn => {
                        this.set_panel_zoomed(&panel.to_any(), true, window, cx);
                        if !PanelHandle::panel_focus_handle(panel, cx).contains_focused(window, cx)
                        {
                            window.focus(&panel.read(cx).activation_focus_handle(cx), cx);
                        }
                        workspace
                            .update(cx, |workspace, cx| {
                                workspace.zoomed = Some(panel.downgrade().into());
                                workspace.zoomed_position =
                                    Some(panel.read(cx).position(window, cx));
                                cx.emit(Event::ZoomChanged);
                            })
                            .ok();
                    }
                    PanelEvent::ZoomOut => {
                        this.set_panel_zoomed(&panel.to_any(), false, window, cx);
                        workspace
                            .update(cx, |workspace, cx| {
                                if workspace.zoomed_position == Some(this.position) {
                                    workspace.zoomed = None;
                                    workspace.zoomed_position = None;
                                    cx.emit(Event::ZoomChanged);
                                }
                                cx.notify();
                            })
                            .ok();
                    }
                    PanelEvent::Activate => {
                        if let Some(ix) = this
                            .panel_entries
                            .iter()
                            .position(|entry| entry.panel.panel_id() == Entity::entity_id(panel))
                        {
                            this.activate_panel(ix, window, cx);
                            this.set_open(true, window, cx);
                            window.focus(&panel.read(cx).activation_focus_handle(cx), cx);
                        }
                    }
                    PanelEvent::Close => {
                        if this
                            .visible_panel()
                            .is_some_and(|p| p.panel_id() == Entity::entity_id(panel))
                        {
                            this.set_open(false, window, cx);
                        }
                    }
                },
            ),
        ];

        let index = match self
            .panel_entries
            .binary_search_by_key(&panel.read(cx).activation_priority(), |entry| {
                entry.panel.activation_priority(cx)
            }) {
            Ok(ix) => {
                if cfg!(debug_assertions) {
                    panic!(
                        "Panels `{}` and `{}` have the same activation priority. Each panel must have a unique priority so the status bar order is deterministic.",
                        T::panel_key(),
                        self.panel_entries[ix].panel.panel_key()
                    );
                }
                ix
            }
            Err(ix) => ix,
        };
        if let Some(active_index) = self.active_panel_index.as_mut()
            && *active_index >= index
        {
            *active_index += 1;
        }
        let size_state = panel.read(cx).initial_size_state(window, cx);

        self.panel_entries.insert(
            index,
            PanelEntry {
                panel: Arc::new(panel.clone()),
                size_state,
                _subscriptions: subscriptions,
            },
        );

        self.replay_pending_serialized_state(window, cx);

        if panel.read(cx).starts_open(window, cx) {
            self.activate_panel_internal(index, window, cx);
            self.set_open_internal(true, window, cx);
        }

        cx.notify();
        index
    }

    pub(crate) fn restore_serialized_state(
        &mut self,
        serialized: DockData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &mut self.restoration {
            DockRestoreState::Restoring { pending } => {
                *pending = Some(serialized);
                self.replay_pending_serialized_state(window, cx);
            }
            DockRestoreState::Finished => {
                let active_panel_missing = serialized
                    .active_panel
                    .as_deref()
                    .filter(|_| serialized.visible)
                    .is_some_and(|name| self.panel_index_for_persistent_name(name, cx).is_none());
                if !active_panel_missing {
                    self.apply_serialized_state(&serialized, window, cx);
                }
            }
        }
    }

    fn replay_pending_serialized_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(serialized) = self.restoration.pending().cloned() else {
            return;
        };
        let waiting_for_active_panel = serialized
            .active_panel
            .as_deref()
            .filter(|_| serialized.visible)
            .is_some_and(|name| self.panel_index_for_persistent_name(name, cx).is_none());
        if waiting_for_active_panel {
            self.set_open_internal(serialized.visible, window, cx);
        } else {
            self.apply_serialized_state(&serialized, window, cx);
            self.restoration.discard_pending();
        }
    }

    fn apply_serialized_state(
        &mut self,
        serialized: &DockData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(active_panel) = serialized
            .active_panel
            .as_deref()
            .filter(|_| serialized.visible)
            && let Some(idx) = self.panel_index_for_persistent_name(active_panel, cx)
        {
            self.activate_panel_internal(idx, window, cx);
        }
        if serialized.zoom
            && let Some(panel) = self.active_panel()
        {
            panel.set_zoomed(true, window, cx)
        }
        self.set_open_internal(serialized.visible, window, cx);
    }

    pub(crate) fn finish_restoration(&mut self) {
        self.restoration = DockRestoreState::Finished;
    }

    pub fn remove_panel<T: Panel>(
        &mut self,
        panel: &Entity<T>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(panel_ix) = self
            .panel_entries
            .iter()
            .position(|entry| entry.panel.panel_id() == Entity::entity_id(panel))
        {
            if let Some(active_panel_index) = self.active_panel_index.as_mut() {
                match panel_ix.cmp(active_panel_index) {
                    std::cmp::Ordering::Less => {
                        *active_panel_index -= 1;
                    }
                    std::cmp::Ordering::Equal => {
                        self.active_panel_index = None;
                        self.set_open(false, window, cx);
                    }
                    std::cmp::Ordering::Greater => {}
                }
            }

            self.panel_entries.remove(panel_ix);
            cx.notify();

            true
        } else {
            false
        }
    }

    pub fn panels_len(&self) -> usize {
        self.panel_entries.len()
    }

    pub fn activate_panel(&mut self, panel_ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if Some(panel_ix) != self.active_panel_index {
            self.restoration.discard_pending();
        }
        self.activate_panel_internal(panel_ix, window, cx);
    }

    fn activate_panel_internal(
        &mut self,
        panel_ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Some(panel_ix) != self.active_panel_index {
            if let Some(active_panel) = self.active_panel_entry() {
                active_panel.panel.set_active(false, window, cx);
            }

            self.active_panel_index = Some(panel_ix);
            if let Some(active_panel) = self.active_panel_entry() {
                active_panel.panel.set_active(true, window, cx);
            }

            cx.notify();
        }
    }

    pub fn visible_panel(&self) -> Option<&Arc<dyn PanelHandle>> {
        let entry = self.visible_entry()?;
        Some(&entry.panel)
    }

    pub fn active_panel(&self) -> Option<&Arc<dyn PanelHandle>> {
        let panel_entry = self.active_panel_entry()?;
        Some(&panel_entry.panel)
    }

    fn visible_entry(&self) -> Option<&PanelEntry> {
        if self.is_open {
            self.active_panel_entry()
        } else {
            None
        }
    }

    pub fn zoomed_panel(&self, window: &Window, cx: &App) -> Option<Arc<dyn PanelHandle>> {
        let entry = self.visible_entry()?;
        if entry.panel.is_zoomed(window, cx) {
            Some(entry.panel.clone())
        } else {
            None
        }
    }

    /// Panel buttons focus this before dispatching their action. A zoomed panel isn't rendered
    /// inside its dock, so the dock's own handle would be outside the frame and the action dropped.
    pub(crate) fn panel_button_focus_handle(&self, window: &Window, cx: &App) -> FocusHandle {
        self.zoomed_panel(window, cx)
            .map(|panel| panel.panel_focus_handle(cx))
            .unwrap_or_else(|| self.focus_handle.clone())
    }

    pub fn active_panel_size(&self) -> Option<PanelSizeState> {
        if self.is_open {
            self.active_panel_entry().map(|entry| entry.size_state)
        } else {
            None
        }
    }

    pub fn stored_panel_size(
        &self,
        panel: &dyn PanelHandle,
        window: &Window,
        cx: &App,
    ) -> Option<Pixels> {
        self.panel_entries
            .iter()
            .find(|entry| entry.panel.panel_id() == panel.panel_id())
            .map(|entry| {
                entry
                    .size_state
                    .size
                    .unwrap_or_else(|| entry.panel.default_size(window, cx))
            })
    }

    pub fn stored_panel_size_state(&self, panel: &dyn PanelHandle) -> Option<PanelSizeState> {
        self.panel_entries
            .iter()
            .find(|entry| entry.panel.panel_id() == panel.panel_id())
            .map(|entry| entry.size_state)
    }

    pub fn stored_active_panel_size(&self, window: &Window, cx: &App) -> Option<Pixels> {
        if self.is_open {
            self.active_panel_entry().map(|entry| {
                entry
                    .size_state
                    .size
                    .unwrap_or_else(|| entry.panel.default_size(window, cx))
            })
        } else {
            None
        }
    }

    pub fn set_panel_size_state(
        &mut self,
        panel: &dyn PanelHandle,
        size_state: PanelSizeState,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(entry) = self
            .panel_entries
            .iter_mut()
            .find(|entry| entry.panel.panel_id() == panel.panel_id())
        {
            entry.size_state = size_state;
            cx.notify();
            true
        } else {
            false
        }
    }

    pub fn toggle_panel_flexible_size(
        &mut self,
        panel: &dyn PanelHandle,
        current_size: Option<Pixels>,
        current_flex: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self
            .panel_entries
            .iter_mut()
            .find(|entry| entry.panel.panel_id() == panel.panel_id())
        else {
            return;
        };
        let currently_flexible = entry.panel.has_flexible_size(window, cx);
        if currently_flexible {
            entry.size_state.size = current_size;
        } else {
            entry.size_state.flex = current_flex;
        }
        let panel_key = entry.panel.panel_key();
        let size_state = entry.size_state;
        let workspace = self.workspace.clone();
        entry
            .panel
            .set_flexible_size(!currently_flexible, window, cx);
        entry.panel.size_state_changed(window, cx);
        cx.defer(move |cx| {
            if let Some(workspace) = workspace.upgrade() {
                workspace.update(cx, |workspace, cx| {
                    workspace.persist_panel_size_state(panel_key, size_state, cx);
                });
            }
        });
        cx.notify();
    }

    fn resize_active_panel(
        &mut self,
        size: Option<Pixels>,
        flex: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.position;
        if let Some(entry) = self.active_panel_entry_mut() {
            let (panel_key, size_state) =
                resize_panel_entry(position, entry, size, flex, window, cx);

            let workspace = self.workspace.clone();
            cx.defer(move |cx| {
                if let Some(workspace) = workspace.upgrade() {
                    workspace.update(cx, |workspace, cx| {
                        workspace.persist_panel_size_state(panel_key, size_state, cx);
                    });
                }
            });
            cx.notify();
        }
    }

    /// Resizes the active panel and, when this dock is included in
    /// `resize_all_panels_in_dock`, all panels using the same sizing mode.
    pub fn resize_panel_sizes(
        &mut self,
        size: Option<Pixels>,
        flex: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.should_resize_all_panels(cx) {
            self.resize_all_panels(size, flex, window, cx);
        } else {
            self.resize_active_panel(size, flex, window, cx);
        }
    }

    /// Resets the active panel and, when this dock is included in
    /// `resize_all_panels_in_dock`, all panels using the same sizing mode.
    pub fn reset_panel_sizes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_resize_all_panels(cx) {
            self.reset_all_panel_sizes(window, cx);
        } else {
            self.reset_active_panel_size(window, cx);
        }
    }

    fn reset_active_panel_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = PanelSizeState::default();
        self.resize_active_panel(state.size, state.flex, window, cx);
    }

    fn reset_all_panel_sizes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(active_entry) = self.active_panel_entry() else {
            return;
        };
        let size =
            (!panel_uses_flexible_width(self.position, active_entry.panel.as_ref(), window, cx))
                .then(|| active_entry.panel.default_size(window, cx));
        self.resize_all_panels(size, None, window, cx);
    }

    fn should_resize_all_panels(&self, cx: &App) -> bool {
        WorkspaceSettings::get_global(cx)
            .resize_all_panels_in_dock
            .contains(&self.position)
    }

    fn resize_all_panels(
        &mut self,
        size: Option<Pixels>,
        flex: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(active_panel_index) = self.active_panel_index else {
            return;
        };

        let active_panel_uses_flexible_width = {
            let Some(active_entry) = self.panel_entries.get(active_panel_index) else {
                return;
            };
            panel_uses_flexible_width(self.position, active_entry.panel.as_ref(), window, cx)
        };
        let mut size_states_to_persist = Vec::new();
        for entry in &mut self.panel_entries {
            if panel_uses_flexible_width(self.position, entry.panel.as_ref(), window, cx)
                == active_panel_uses_flexible_width
            {
                size_states_to_persist.push(resize_panel_entry(
                    self.position,
                    entry,
                    size,
                    flex,
                    window,
                    cx,
                ));
            }
        }

        let workspace = self.workspace.clone();
        cx.defer(move |cx| {
            if let Some(workspace) = workspace.upgrade() {
                workspace.update(cx, |workspace, cx| {
                    for (panel_key, size_state) in size_states_to_persist {
                        workspace.persist_panel_size_state(panel_key, size_state, cx);
                    }
                });
            }
        });

        cx.notify();
    }

    pub fn toggle_action(&self) -> Box<dyn Action> {
        match self.position {
            DockPosition::Left => crate::ToggleLeftDock.boxed_clone(),
            DockPosition::Bottom => crate::ToggleBottomDock.boxed_clone(),
            DockPosition::Right => crate::ToggleRightDock.boxed_clone(),
        }
    }

    fn dispatch_context(cx: &App) -> KeyContext {
        let mut dispatch_context = KeyContext::new_with_defaults(cx.platform_info().os);
        dispatch_context.add("Dock");

        dispatch_context
    }

    pub fn clamp_panel_size(&mut self, max_size: Pixels, window: &Window, cx: &mut Context<Self>) {
        let max_size = (max_size - RESIZE_HANDLE_SIZE).abs();
        let mut clamped = false;
        for entry in &mut self.panel_entries {
            let uses_flexible_width =
                panel_uses_flexible_width(self.position, entry.panel.as_ref(), window, cx);
            if uses_flexible_width {
                continue;
            }

            let size = entry
                .size_state
                .size
                .unwrap_or_else(|| entry.panel.default_size(window, cx));
            if size > max_size {
                entry.size_state.size = Some(max_size.max(RESIZE_HANDLE_SIZE));
                clamped = true;
            }
        }
        if clamped {
            cx.notify();
        }
    }

    pub(crate) fn load_persisted_size_state(
        workspace: &Workspace,
        panel_key: &'static str,
        cx: &App,
    ) -> Option<PanelSizeState> {
        let workspace_id = workspace
            .database_id()
            .map(|id| i64::from(id).to_string())
            .or(workspace.session_id())?;
        let kvp = KeyValueStore::global(cx);
        let scope = kvp.scoped(PANEL_SIZE_STATE_KEY);
        scope
            .read(&format!("{workspace_id}:{panel_key}"))
            .log_err()
            .flatten()
            .and_then(|json| serde_json::from_str::<PanelSizeState>(&json).log_err())
    }
}

impl Render for Dock {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dispatch_context = Self::dispatch_context(cx);
        if let Some(entry) = self.visible_entry() {
            let panel_body = self.zenith_panel_body(&entry.panel.clone(), window, cx);
            let position = self.position;
            let create_resize_handle = || {
                let handle = div()
                    .id("resize-handle")
                    .on_drag(DraggedDock(position), |dock, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| dock.clone())
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|dock, e: &MouseUpEvent, window, cx| {
                            if e.click_count == 2 {
                                dock.reset_panel_sizes(window, cx);
                                dock.workspace
                                    .update(cx, |workspace, cx| {
                                        workspace.serialize_workspace(window, cx);
                                    })
                                    .ok();
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .occlude();
                match self.position() {
                    DockPosition::Left => deferred(
                        handle
                            .absolute()
                            .right(-RESIZE_HANDLE_SIZE / 2.)
                            .top(px(0.))
                            .h_full()
                            .w(RESIZE_HANDLE_SIZE)
                            .cursor_col_resize(),
                    ),
                    DockPosition::Bottom => deferred(
                        handle
                            .absolute()
                            .top(-RESIZE_HANDLE_SIZE / 2.)
                            .left(px(0.))
                            .w_full()
                            .h(RESIZE_HANDLE_SIZE)
                            .cursor_row_resize(),
                    ),
                    DockPosition::Right => deferred(
                        handle
                            .absolute()
                            .top(px(0.))
                            .left(-RESIZE_HANDLE_SIZE / 2.)
                            .h_full()
                            .w(RESIZE_HANDLE_SIZE)
                            .cursor_col_resize(),
                    ),
                }
            };

            div()
                .id("dock-panel")
                .key_context(dispatch_context)
                .track_focus(&self.focus_handle(cx))
                .focus_follows_mouse(WorkspaceSettings::get_global(cx).focus_follows_mouse, cx)
                .flex()
                .bg(cx.theme().colors().panel_background)
                .border_color(cx.theme().colors().border)
                .overflow_hidden()
                .map(|this| match self.position().axis() {
                    // Width and height are always set on the workspace wrapper in
                    // render_dock, so fill whatever space the wrapper provides.
                    Axis::Horizontal => this.w_full().h_full().flex_row(),
                    Axis::Vertical => this.h_full().w_full().flex_col(),
                })
                .map(|this| match self.position() {
                    DockPosition::Left => this.border_r_1(),
                    DockPosition::Right => this.border_l_1(),
                    DockPosition::Bottom => this.border_t_1(),
                })
                .when(cx.has_global::<crate::IslandsActive>(), |this| {
                    this.border_1().rounded(px(10.))
                })
                .child(
                    div()
                        .map(|this| match self.position().axis() {
                            Axis::Horizontal => this.w_full().h_full(),
                            Axis::Vertical => this.h_full().w_full(),
                        })
                        .child(panel_body),
                )
                .when(self.resizable(cx), |this| {
                    this.child(create_resize_handle())
                })
        } else {
            div()
                .id("dock-panel")
                .key_context(dispatch_context)
                .track_focus(&self.focus_handle(cx))
        }
    }
}

impl PanelButtons {
    pub fn new(dock: Entity<Dock>, cx: &mut Context<Self>) -> Self {
        cx.observe(&dock, |_, _, cx| cx.notify()).detach();
        let settings_subscription = cx.observe_global::<SettingsStore>(|_, cx| cx.notify());
        Self {
            dock,
            vertical: false,
            _settings_subscription: settings_subscription,
        }
    }

    /// Stacks the buttons top to bottom, for a Zenith rail.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }
}

/// Set when Zenith's rails show the dock buttons: the status bar's copies draw nothing.
pub struct RailsActive;

impl gpui::Global for RailsActive {}

impl Render for PanelButtons {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dock = self.dock.read(cx);
        let active_index = dock.active_panel_index;
        let is_open = dock.is_open;
        let dock_position = dock.position;

        let (menu_anchor, menu_attach) = match dock.position {
            DockPosition::Left => (Anchor::BottomLeft, Anchor::TopLeft),
            DockPosition::Bottom | DockPosition::Right => (Anchor::BottomRight, Anchor::TopRight),
        };

        let vertical = self.vertical;
        let dock_entity = self.dock.clone();
        let workspace = dock.workspace.clone();
        let mut buttons: Vec<_> = dock
            .panel_entries
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let icon = entry.panel.icon(window, cx)?;
                let icon_tooltip = entry
                    .panel
                    .icon_tooltip(window, cx)
                    .ok_or_else(|| {
                        anyhow::anyhow!("can't render a panel button without an icon tooltip")
                    })
                    .log_err()?;
                let name = entry.panel.persistent_name();
                let panel = entry.panel.clone();
                let supports_flexible = panel.supports_flexible_size(cx);
                let currently_flexible = panel.has_flexible_size(window, cx);
                let dock_for_menu = dock_entity.clone();
                let workspace_for_menu = workspace.clone();

                let is_active_button = Some(i) == active_index && is_open;
                let (action, tooltip) = if is_active_button {
                    let action = dock.toggle_action();

                    let tooltip: SharedString =
                        format!("Close {} Dock", dock.position.label()).into();

                    (action, tooltip)
                } else {
                    let action = entry.panel.toggle_action(window, cx);

                    (action, icon_tooltip.into())
                };

                let focus_handle = dock.panel_button_focus_handle(window, cx);
                let icon_label = entry.panel.icon_label(window, cx);
                let dragged = DraggedPanelButton {
                    panel: entry.panel.clone(),
                    icon,
                };

                Some(
                    right_click_menu(name)
                        .menu(move |window, cx| {
                            const POSITIONS: [DockPosition; 3] = [
                                DockPosition::Left,
                                DockPosition::Right,
                                DockPosition::Bottom,
                            ];

                            let panel_hide = panel.hide_button_setting(cx);
                            ContextMenu::build(window, cx, |mut menu, _, cx| {
                                let mut has_position_entries = false;
                                for position in POSITIONS {
                                    if panel.position_is_valid(position, cx) {
                                        let is_current = position == dock_position;
                                        let panel = panel.clone();
                                        menu = menu.toggleable_entry(
                                            format!("Dock {}", position.label()),
                                            is_current,
                                            IconPosition::Start,
                                            None,
                                            move |window, cx| {
                                                if !is_current {
                                                    panel.set_position(position, window, cx);
                                                }
                                            },
                                        );
                                        has_position_entries = true;
                                    }
                                }
                                if supports_flexible {
                                    if has_position_entries {
                                        menu = menu.separator();
                                    }
                                    let panel_for_flex = panel.clone();
                                    let dock_for_flex = dock_for_menu.clone();
                                    let workspace_for_flex = workspace_for_menu.clone();
                                    menu = menu.toggleable_entry(
                                        "Flex Width",
                                        currently_flexible,
                                        IconPosition::Start,
                                        None,
                                        move |window, cx| {
                                            if !currently_flexible {
                                                if let Some(ws) = workspace_for_flex.upgrade() {
                                                    ws.update(cx, |workspace, cx| {
                                                        workspace.toggle_dock_panel_flexible_size(
                                                            &dock_for_flex,
                                                            panel_for_flex.as_ref(),
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                }
                                            }
                                        },
                                    );
                                    let panel_for_fixed = panel.clone();
                                    let dock_for_fixed = dock_for_menu.clone();
                                    let workspace_for_fixed = workspace_for_menu.clone();
                                    menu = menu.toggleable_entry(
                                        "Fixed Width",
                                        !currently_flexible,
                                        IconPosition::Start,
                                        None,
                                        move |window, cx| {
                                            if currently_flexible {
                                                if let Some(ws) = workspace_for_fixed.upgrade() {
                                                    ws.update(cx, |workspace, cx| {
                                                        workspace.toggle_dock_panel_flexible_size(
                                                            &dock_for_fixed,
                                                            panel_for_fixed.as_ref(),
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                }
                                            }
                                        },
                                    );
                                }
                                if let Some(hide) = panel_hide {
                                    menu = crate::status_bar::add_hide_button_entry(
                                        menu.separator(),
                                        hide,
                                    );
                                }
                                menu
                            })
                        })
                        .anchor(menu_anchor)
                        .attach(menu_attach)
                        .trigger(move |is_active, _window, cx| {
                            // Include active state in element ID to invalidate the cached
                            // tooltip when panel state changes (e.g., via keyboard shortcut)
                            // The rail's label is part of the button: a click anywhere in the column.
                            let rail_press =
                                vertical.then(|| (action.boxed_clone(), focus_handle.clone()));
                            let button = IconButton::new((name, is_active_button as u64), icon)
                                .icon_size(zenith_rail_icon_size(vertical))
                                .toggle_state(is_active_button)
                                .tab_index(0isize)
                                .when(vertical, |this| {
                                    zenith_rail_button(this, is_active_button, cx)
                                })
                                .when(vertical, |this| {
                                    this.size(ButtonSize::Medium).width(px(30.))
                                })
                                .aria_label(icon_tooltip)
                                .on_click({
                                    let action = action.boxed_clone();
                                    move |_, window, cx| {
                                        window.focus(&focus_handle, cx);
                                        window.dispatch_action(action.boxed_clone(), cx)
                                    }
                                })
                                .when(!is_active, |this| {
                                    this.tooltip(move |_window, cx| {
                                        Tooltip::for_action(tooltip.clone(), &*action, cx)
                                    })
                                });

                            div()
                                .id(SharedString::from(format!("zenith-drag-{name}")))
                                .when(vertical, |this| {
                                    this.w_full()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .on_drag(dragged.clone(), |dragged, _, _, cx| {
                                            cx.new(|_| dragged.clone())
                                        })
                                })
                                .when(vertical, |this| {
                                    zenith_rail_wash(this, name, is_active_button, cx)
                                })
                                .when_some(rail_press, |this, (action, focus_handle)| {
                                    this.on_click(move |_, window, cx| {
                                        window.focus(&focus_handle, cx);
                                        window.dispatch_action(action.boxed_clone(), cx)
                                    })
                                })
                                .child(
                                    div().relative().child(button).when_some(
                                        icon_label
                                            .clone()
                                            .filter(|_| !is_active_button)
                                            .and_then(|label| label.parse::<usize>().ok()),
                                        |this, count| this.child(CountBadge::new(count)),
                                    ),
                                )
                                .when_some(
                                    zenith_rail_label(
                                        vertical,
                                        name,
                                        icon_tooltip,
                                        is_active_button,
                                        cx,
                                    ),
                                    |this, label| this.child(label),
                                )
                        }),
                )
            })
            .collect();

        if dock_position == DockPosition::Right && !self.vertical {
            buttons.reverse();
        }

        let has_buttons = !buttons.is_empty();
        if !self.vertical && cx.has_global::<RailsActive>() {
            return div();
        }

        (if self.vertical { v_flex() } else { h_flex() })
            .gap_1()
            .when(self.vertical, |this| this.gap(zenith_rail_item_gap()))
            .when(
                !self.vertical
                    && has_buttons
                    && (dock.position == DockPosition::Bottom
                        || dock.position == DockPosition::Right),
                |this| this.child(Divider::vertical().color(DividerColor::Border)),
            )
            .children(buttons)
            .when(
                !self.vertical && has_buttons && dock.position == DockPosition::Left,
                |this| this.child(Divider::vertical().color(DividerColor::Border)),
            )
    }
}

impl StatusItemView for PanelButtons {
    fn set_active_pane_item(
        &mut self,
        _active_pane_item: Option<&dyn crate::ItemHandle>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        // Nothing to do, panel buttons don't depend on the active center item
    }

    fn hide_setting(&self, _: &App) -> Option<HideStatusItem> {
        // Panel buttons are hidden on a per-panel basis through each panel
        // button's own context menu.
        None
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test {
    use super::*;
    use gpui::{App, Context, Window, actions, div};

    pub struct TestPanel {
        pub position: DockPosition,
        pub zoomed: bool,
        pub active: bool,
        /// Keeps track of the values provided to [`Self::set_active`], to allow
        /// inspecting whether the panel was activated or deactivated.
        pub activation_history: Vec<bool>,
        pub focus_handle: FocusHandle,
        pub activation_focus_handle: Option<FocusHandle>,
        /// Zenith: key context of the activation child, e.g. "menu" to stand in for a popup.
        pub activation_key_context: Option<&'static str>,
        pub default_size: Pixels,
        pub flexible: bool,
        pub activation_priority: u32,
        pub pane: Option<Entity<Pane>>,
        /// Zenith: a panel with an icon gets a button (in the status bar or a rail).
        pub icon: Option<ui::IconName>,
    }
    actions!(test_only, [ToggleTestPanel]);

    impl EventEmitter<PanelEvent> for TestPanel {}

    impl TestPanel {
        pub fn new(position: DockPosition, activation_priority: u32, cx: &mut App) -> Self {
            Self {
                position,
                zoomed: false,
                active: false,
                activation_history: Vec::new(),
                focus_handle: cx.focus_handle(),
                activation_focus_handle: None,
                activation_key_context: None,
                default_size: px(300.),
                flexible: false,
                activation_priority,
                pane: None,
                icon: None,
            }
        }

        pub fn new_flexible(
            position: DockPosition,
            activation_priority: u32,
            cx: &mut App,
        ) -> Self {
            Self {
                flexible: true,
                ..Self::new(position, activation_priority, cx)
            }
        }

        pub fn new_with_activation_child(
            position: DockPosition,
            activation_priority: u32,
            cx: &mut App,
        ) -> Self {
            Self {
                activation_focus_handle: Some(cx.focus_handle()),
                ..Self::new(position, activation_priority, cx)
            }
        }
    }

    impl Render for TestPanel {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("test")
                .track_focus(&self.focus_handle(cx))
                .children(self.activation_focus_handle.iter().map(|focus_handle| {
                    div()
                        .id("test-activation-child")
                        .when_some(self.activation_key_context, |div, context| {
                            div.key_context(context)
                        })
                        .track_focus(focus_handle)
                }))
        }
    }

    impl Panel for TestPanel {
        fn activation_focus_handle(&self, cx: &App) -> FocusHandle {
            self.activation_focus_handle
                .clone()
                .unwrap_or_else(|| self.focus_handle(cx))
        }

        fn persistent_name() -> &'static str {
            "TestPanel"
        }

        fn panel_key() -> &'static str {
            "TestPanel"
        }

        fn position(&self, _window: &Window, _: &App) -> super::DockPosition {
            self.position
        }

        fn position_is_valid(&self, _: super::DockPosition) -> bool {
            true
        }

        fn set_position(&mut self, position: DockPosition, _: &mut Window, cx: &mut Context<Self>) {
            self.position = position;
            cx.update_global::<SettingsStore, _>(|_, _| {});
        }

        fn default_size(&self, _window: &Window, _: &App) -> Pixels {
            self.default_size
        }

        fn initial_size_state(&self, _window: &Window, _: &App) -> PanelSizeState {
            PanelSizeState {
                size: None,
                flex: None,
            }
        }

        fn supports_flexible_size(&self) -> bool {
            self.flexible
        }

        fn has_flexible_size(&self, _window: &Window, _: &App) -> bool {
            self.flexible
        }

        fn set_flexible_size(
            &mut self,
            flexible: bool,
            _window: &mut Window,
            _cx: &mut Context<Self>,
        ) {
            self.flexible = flexible;
        }

        fn icon(&self, _window: &Window, _: &App) -> Option<ui::IconName> {
            self.icon
        }

        fn icon_tooltip(&self, _window: &Window, _cx: &App) -> Option<&'static str> {
            self.icon.map(|_| "Test Panel")
        }

        fn toggle_action(&self) -> Box<dyn Action> {
            ToggleTestPanel.boxed_clone()
        }

        fn is_zoomed(&self, _window: &Window, _: &App) -> bool {
            self.zoomed
        }

        fn set_zoomed(&mut self, zoomed: bool, _window: &mut Window, _cx: &mut Context<Self>) {
            self.zoomed = zoomed;
        }

        fn set_active(&mut self, active: bool, _window: &mut Window, _cx: &mut Context<Self>) {
            self.active = active;
            self.activation_history.push(active);
        }

        fn activation_priority(&self) -> u32 {
            self.activation_priority
        }

        fn pane(&self) -> Option<Entity<Pane>> {
            self.pane.clone()
        }
    }

    impl Focusable for TestPanel {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus_handle.clone()
        }
    }
}

// Zenith: PhpStorm-style tool window header ("Project  ×") on panels that draw none.
impl Dock {
    /// Every panel in this dock, for Zenith's Recent Files tool window list.
    pub fn zenith_panels(&self) -> impl Iterator<Item = &Arc<dyn PanelHandle>> {
        self.panel_entries.iter().map(|entry| &entry.panel)
    }

    fn zenith_panel_body(
        &self,
        panel: &Arc<dyn PanelHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if self.position == DockPosition::Bottom && cx.has_global::<RailsActive>() {
            return self.zenith_bottom_tabs(panel, window, cx);
        }
        let body = panel
            .to_any()
            .cached(StyleRefinement::default().v_flex().size_full());
        let title = cx
            .has_global::<RailsActive>()
            .then(|| zenith_panel_title(panel.persistent_name()))
            .flatten()
            .filter(|_| {
                !matches!(
                    panel.persistent_name(),
                    "WpHooksPanel" | "LaravelPanel" | "NextJsPanel"
                )
            });
        let Some(title) = title else {
            return body.into_any_element();
        };
        v_flex()
            .size_full()
            .child(
                div().debug_selector(|| "zenith-panel-header".into()).child(
                    zenith_ui::ToolWindowHeader::new("zenith-panel-header", title)
                        .menu(zenith_panel_menu(panel.clone(), cx.entity().downgrade()))
                        .on_hide(
                            cx.listener(|dock, _, window, cx| dock.set_open(false, window, cx)),
                        ),
                ),
            )
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn zenith_bottom_tabs(
        &self,
        panel: &Arc<dyn PanelHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let body = panel
            .to_any()
            .cached(StyleRefinement::default().v_flex().size_full());
        let mut tabs = zenith_ui::ToolWindowTabs::new("zenith-bottom-tabs")
            .menu(zenith_panel_menu(panel.clone(), cx.entity().downgrade()))
            .on_hide(cx.listener(|dock, _, window, cx| dock.set_open(false, window, cx)));
        for (ix, entry) in self.panel_entries.iter().enumerate() {
            let Some(icon) = entry.panel.icon(window, cx) else {
                continue;
            };
            let label = zenith_panel_title(entry.panel.persistent_name())
                .map(SharedString::from)
                .or_else(|| entry.panel.icon_tooltip(window, cx).map(SharedString::from))
                .unwrap_or_else(|| entry.panel.persistent_name().into());
            let count = entry.panel.icon_label(window, cx).map(SharedString::from);
            let selected = Some(ix) == self.active_panel_index;
            let on_click = std::rc::Rc::new(cx.listener(move |dock, _, window, cx| {
                dock.activate_panel(ix, window, cx);
            }));
            tabs = tabs.tab(zenith_ui::ToolWindowTab {
                label,
                icon,
                count,
                selected,
                on_click,
            });
        }
        v_flex()
            .size_full()
            .child(
                div()
                    .debug_selector(|| "zenith-bottom-tabs".into())
                    .child(tabs),
            )
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}

/// The header's ⋮ menu, in PhpStorm's order. Entries whose feature Zenith lacks (scopes, tab
/// groups, view modes, the "Help" link) are left out rather than shown dead.
pub fn zenith_panel_menu(panel: Arc<dyn PanelHandle>, dock: WeakEntity<Dock>) -> impl IntoElement {
    ui::PopoverMenu::new("zenith-panel-menu")
        .trigger(
            IconButton::new("zenith-panel-menu-button", IconName::ZenithMoreVertical)
                .icon_size(IconSize::Small)
                .icon_color(Color::Muted)
                .aria_label("Options")
                .tab_index(0isize),
        )
        .menu(move |window, cx| {
            let panel = panel.clone();
            let dock = dock.clone();
            let position = panel.position(window, cx);
            Some(ContextMenu::build(window, cx, move |mut menu, _, cx| {
                if panel.persistent_name() == "Project Panel" {
                    menu = zenith_project_panel_menu(menu).separator();
                }
                let docking = panel.clone();
                menu = menu.submenu("Move to", move |mut submenu, window, cx| {
                    let current = docking.position(window, cx);
                    // PhpStorm's names: the left rail's top, its bottom half, the right rail.
                    for (label, target) in [
                        ("Left Top", DockPosition::Left),
                        ("Left Bottom", DockPosition::Bottom),
                        ("Right Top", DockPosition::Right),
                    ] {
                        if !docking.position_is_valid(target, cx) {
                            continue;
                        }
                        let panel = docking.clone();
                        submenu = submenu.toggleable_entry(
                            label,
                            target == current,
                            IconPosition::Start,
                            None,
                            move |window, cx| panel.set_position(target, window, cx),
                        );
                    }
                    submenu
                });
                let resizing = panel.clone();
                menu = menu.submenu("Resize", move |mut submenu, _, _| {
                    let (grow, shrink) = match position {
                        DockPosition::Left => ("Stretch to Right", "Stretch to Left"),
                        DockPosition::Right => ("Stretch to Left", "Stretch to Right"),
                        DockPosition::Bottom => ("Stretch to Top", "Stretch to Bottom"),
                    };
                    for (label, grows) in [(grow, true), (shrink, false)] {
                        let panel = resizing.clone();
                        submenu = submenu.entry(label, None, move |window, cx| {
                            let focus = panel.panel_focus_handle(cx);
                            window.focus(&focus, cx);
                            let action: Box<dyn Action> = if grows {
                                Box::new(crate::IncreaseActiveDockSize { px: 40 })
                            } else {
                                Box::new(crate::DecreaseActiveDockSize { px: 40 })
                            };
                            window.dispatch_action(action, cx);
                        });
                    }
                    let panel = resizing.clone();
                    submenu
                        .separator()
                        .entry("Maximize Tool Window", None, move |window, cx| {
                            let focus = panel.panel_focus_handle(cx);
                            window.focus(&focus, cx);
                            window.dispatch_action(Box::new(crate::ToggleZoom), cx);
                        })
                });
                menu = menu.separator();
                if let Some(hide) = panel.hide_button_setting(cx) {
                    menu = menu.entry("Remove from Sidebar", None, move |_, cx| hide.apply(cx));
                }
                menu.entry("Hide", None, move |window, cx| {
                    dock.update(cx, |dock, cx| dock.set_open(false, window, cx))
                        .ok();
                })
            }))
        })
}

type SettingGet = fn(&settings::SettingsContent) -> bool;
type SettingSet = fn(&mut settings::SettingsContent, bool);

/// A checked menu item for a boolean setting; choosing it writes the opposite.
fn setting_entry(
    menu: ContextMenu,
    label: &'static str,
    get: SettingGet,
    set: SettingSet,
    cx: &App,
) -> ContextMenu {
    let checked = get(cx.global::<SettingsStore>().merged_settings());
    menu.toggleable_entry(label, checked, IconPosition::Start, None, move |_, cx| {
        let fs = <dyn fs::Fs>::global(cx);
        settings::update_settings_file(fs, cx, move |content, _| set(content, !checked));
    })
}

/// Behavior, Appearance and Sort By: each writes a project-panel or tab setting.
fn zenith_project_panel_menu(menu: ContextMenu) -> ContextMenu {
    use settings::{ProjectPanelSortMode as Sort, ProjectPanelSortOrder as Order};
    menu.submenu("Behavior", |submenu, _, cx| {
        let submenu = setting_entry(
            submenu,
            "Enable Preview Tab",
            |s| {
                s.preview_tabs
                    .as_ref()
                    .and_then(|p| p.enabled)
                    .unwrap_or(false)
            },
            |s, on| s.preview_tabs.get_or_insert_default().enabled = Some(on),
            cx,
        );
        let submenu = setting_entry(
            submenu,
            "Open Files with Single Click",
            |s| {
                s.preview_tabs
                    .as_ref()
                    .and_then(|p| p.enable_preview_from_project_panel)
                    .unwrap_or(false)
            },
            |s, on| {
                s.preview_tabs
                    .get_or_insert_default()
                    .enable_preview_from_project_panel = Some(on)
            },
            cx,
        );
        setting_entry(
            submenu,
            "Always Select Opened File",
            |s| {
                s.project_panel
                    .as_ref()
                    .and_then(|p| p.auto_reveal_entries)
                    .unwrap_or(false)
            },
            |s, on| s.project_panel.get_or_insert_default().auto_reveal_entries = Some(on),
            cx,
        )
    })
    .submenu("Appearance", |submenu, _, cx| {
        let mut submenu = submenu.header("Show");
        let toggles: [(&'static str, SettingGet, SettingSet); 6] = [
            (
                "Hidden Files",
                |s| !project_panel_flag(s, |p| p.hide_hidden),
                |s, on| s.project_panel.get_or_insert_default().hide_hidden = Some(!on),
            ),
            (
                "Ignored Files",
                |s| !project_panel_flag(s, |p| p.hide_gitignore),
                |s, on| s.project_panel.get_or_insert_default().hide_gitignore = Some(!on),
            ),
            (
                "File Icons",
                |s| project_panel_flag(s, |p| p.file_icons),
                |s, on| s.project_panel.get_or_insert_default().file_icons = Some(on),
            ),
            (
                "Git Status",
                |s| project_panel_flag(s, |p| p.git_status),
                |s, on| s.project_panel.get_or_insert_default().git_status = Some(on),
            ),
            (
                "Diagnostic Badges",
                |s| project_panel_flag(s, |p| p.diagnostic_badges),
                |s, on| s.project_panel.get_or_insert_default().diagnostic_badges = Some(on),
            ),
            (
                "Compact Folders",
                |s| project_panel_flag(s, |p| p.auto_fold_dirs),
                |s, on| s.project_panel.get_or_insert_default().auto_fold_dirs = Some(on),
            ),
        ];
        for (label, get, set) in toggles {
            submenu = setting_entry(submenu, label, get, set, cx);
        }
        submenu
    })
    .submenu("Sort By", move |mut submenu, _, cx| {
        let content = cx
            .global::<SettingsStore>()
            .merged_settings()
            .project_panel
            .clone()
            .unwrap_or_default();
        let order = content.sort_order.unwrap_or_default();
        let mode = content.sort_mode.unwrap_or_default();
        for (label, value) in [
            ("Name", Order::Default),
            ("Name (Uppercase First)", Order::Upper),
            ("Name (Lowercase First)", Order::Lower),
            ("Name (Unicode)", Order::Unicode),
        ] {
            submenu = submenu.toggleable_entry(
                label,
                order == value,
                IconPosition::Start,
                None,
                move |_, cx| {
                    let fs = <dyn fs::Fs>::global(cx);
                    settings::update_settings_file(fs, cx, move |content, _| {
                        content.project_panel.get_or_insert_default().sort_order = Some(value);
                    });
                },
            );
        }
        submenu = submenu.separator();
        for (label, on, off, target) in [
            (
                "Folders Always on Top",
                mode == Sort::DirectoriesFirst,
                Sort::Mixed,
                Sort::DirectoriesFirst,
            ),
            (
                "Files First",
                mode == Sort::FilesFirst,
                Sort::DirectoriesFirst,
                Sort::FilesFirst,
            ),
        ] {
            submenu =
                submenu.toggleable_entry(label, on, IconPosition::Start, None, move |_, cx| {
                    let fs = <dyn fs::Fs>::global(cx);
                    settings::update_settings_file(fs, cx, move |content, _| {
                        content.project_panel.get_or_insert_default().sort_mode =
                            Some(if on { off } else { target });
                    });
                });
        }
        submenu
    })
}

/// A project-panel boolean from the merged settings, false when unset.
fn project_panel_flag(
    settings: &settings::SettingsContent,
    field: fn(&settings::ProjectPanelSettingsContent) -> Option<bool>,
) -> bool {
    settings
        .project_panel
        .as_ref()
        .and_then(field)
        .unwrap_or(false)
}

/// Panel actions for the "···" menu, by action name so this crate needs no panel dependency.
pub fn zenith_panel_menu_actions(persistent_name: &str) -> &'static [(&'static str, &'static str)] {
    match persistent_name {
        "Project Panel" => &[
            ("New…", "zenith_templates::NewFromTemplate"),
            ("Expand All", "project_panel::ExpandAllEntries"),
            ("Collapse All", "project_panel::CollapseAllEntries"),
        ],
        "Outline Panel" => &[
            ("Expand All", "outline_panel::ExpandAllEntries"),
            ("Collapse All", "outline_panel::CollapseAllEntries"),
        ],
        _ => &[],
    }
}

/// PhpStorm's names for the panels that get a header; others keep their own chrome.
pub fn zenith_panel_title(persistent_name: &str) -> Option<&'static str> {
    match persistent_name {
        "Project Panel" => Some("Project"),
        "Outline Panel" => Some("Structure"),
        "TerminalPanel" => Some("Terminal"),
        "DebugPanel" => Some("Debug"),
        "Problems Panel" => Some("Problems"),
        "TODO Panel" => Some("TODO"),
        "WpHooksPanel" => Some("WordPress"),
        "LaravelPanel" => Some("Laravel"),
        "NextJsPanel" => Some("Next.js"),
        _ => None,
    }
}

/// Set while the rails draw a short name under each tool window icon (`zenith.rails.labels`).
pub struct RailLabels(pub bool);

impl gpui::Global for RailLabels {}

/// Rail width with `zenith.rails.labels` off: the board's `--w-rail`, holding 30 px buttons.
pub const RAIL_WIDTH_ICONS: gpui::Pixels = px(40.);

/// The rails' width, following `zenith.rails.labels` live: [`RAIL_WIDTH_ICONS`] with the names
/// hidden, [`crate::RAIL_WIDTH`] with them shown (and where nothing set the flag).
pub fn rail_width(cx: &App) -> gpui::Pixels {
    match cx.try_global::<RailLabels>() {
        Some(RailLabels(false)) => RAIL_WIDTH_ICONS,
        _ => crate::RAIL_WIDTH,
    }
}

/// Rail icons are larger than the status bar's.
fn zenith_rail_icon_size(vertical: bool) -> IconSize {
    if vertical {
        IconSize::Medium
    } else {
        IconSize::Small
    }
}

/// The wash behind the open tool window's rail item: the theme's selection colour, as the
/// project panel paints its selected row.
pub fn zenith_rail_selected_bg(cx: &App) -> gpui::Hsla {
    cx.theme().colors().ghost_element_selected
}

/// The fill a rail button paints under the pointer.
pub fn zenith_rail_hover_fill(cx: &App) -> gpui::Hsla {
    cx.theme().colors().ghost_element_hover
}

/// The open item's icon: the accent, darkened in a light theme until it reads on the wash (3:1).
pub fn zenith_rail_selected_icon(cx: &App) -> gpui::Hsla {
    use zenith_ui::tokens::{MIN_ICON_CONTRAST, composite, readable_on_min};
    let colors = cx.theme().colors();
    let wash = composite(zenith_rail_selected_bg(cx), colors.title_bar_background);
    readable_on_min(colors.text_accent, wash, MIN_ICON_CONTRAST)
}

/// The open item's icon button: its icon in [`zenith_rail_selected_icon`]'s colour, and no
/// hover or pressed fill of its own, so the wash stays one layer under the pointer. The outlined style
/// (transparent border) keeps the keyboard focus border, which a Transparent button would lose:
/// a non-outlined button shows focus as its hover fill.
fn zenith_rail_selected_button(button: IconButton, cx: &App) -> IconButton {
    button
        .style(ButtonStyle::OutlinedCustom(gpui::transparent_black()))
        .hover_background(gpui::transparent_black())
        .active_background(gpui::transparent_black())
        .selected_icon_color(Color::Custom(zenith_rail_selected_icon(cx)))
}

/// The rail icon button, open or resting: [`zenith_rail_selected_button`] or
/// [`zenith_rail_resting_button`].
fn zenith_rail_button(button: IconButton, active: bool, cx: &App) -> IconButton {
    if active {
        zenith_rail_selected_button(button, cx)
    } else {
        zenith_rail_resting_button(button)
    }
}

/// Padding of the open item's wash above its icon (the rail's own top padding: the first item
/// must not leave the rail) and below its label, in px.
const ZENITH_RAIL_WASH_PAD_TOP: f32 = 2.;
const ZENITH_RAIL_WASH_PAD_BOTTOM: f32 = 4.;

/// The board's gap between rail items (`.rail{gap:4px}`), in px, as seen between two pills.
const ZENITH_RAIL_ITEM_GAP: f32 = 4.;

/// The layout gap between rail items: the visible gap plus the wash padding, which hangs outside
/// an item's layout box (negative margins), so two pills end [`ZENITH_RAIL_ITEM_GAP`] apart.
pub fn zenith_rail_item_gap() -> gpui::Pixels {
    px(ZENITH_RAIL_WASH_PAD_TOP + ZENITH_RAIL_WASH_PAD_BOTTOM + ZENITH_RAIL_ITEM_GAP)
}

/// A closed item's icon button: no hover or pressed fill of its own, since the whole item (icon and label)
/// paints one fill under the pointer ([`zenith_rail_wash`]). Outlined for the same reason as
/// [`zenith_rail_selected_button`]: keyboard focus keeps a border.
fn zenith_rail_resting_button(button: IconButton) -> IconButton {
    button
        .style(ButtonStyle::OutlinedCustom(gpui::transparent_black()))
        .hover_background(gpui::transparent_black())
        .active_background(gpui::transparent_black())
}

/// The rail item's pill: icon and label inside one box, as wide as the rail less 2 px a side (a
/// label can use that much: [`ZENITH_RAIL_LABEL_MAX`]) and padded above and below (those padding
/// strips are not part of the button, so a right-click there does nothing; accepted); negative
/// margins keep the item's layout box, so nothing else moves. The open item is filled with
/// [`zenith_rail_selected_bg`]; a closed one has the same box and fills it with
/// [`zenith_rail_hover_fill`] under the pointer, so hover covers what the open item's wash does.
fn zenith_rail_wash(
    item: gpui::Stateful<gpui::Div>,
    name: &'static str,
    active: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let (top, bottom) = (
        px(ZENITH_RAIL_WASH_PAD_TOP),
        px(ZENITH_RAIL_WASH_PAD_BOTTOM),
    );
    let hover = zenith_rail_hover_fill(cx);
    item.debug_selector(move || {
        if active {
            format!("zenith-rail-selected-{name}")
        } else {
            format!("zenith-rail-item-{name}")
        }
    })
    .w(rail_width(cx) - px(4.))
    .pt(top)
    .pb(bottom)
    .mt(-top)
    .mb(-bottom)
    .rounded_md()
    .when(active, |this| this.bg(zenith_rail_selected_bg(cx)))
    .when(!active, |this| this.hover(move |s| s.bg(hover)))
}

/// The short name drawn under a rail icon: PhpStorm's title where there is one, else the panel's
/// own tooltip without its " Panel" suffix, trimmed for the rail's width.
pub fn zenith_rail_text(persistent_name: &str, tooltip: &str) -> String {
    let text = match zenith_panel_title(persistent_name) {
        Some(title) => title,
        None => match tooltip {
            "Agent Review" => "Review",
            "Remote Host" => "Remote",
            "Next.js App Router" => "Next.js",
            "WordPress Hooks" => "Hooks",
            "Laravel Routes & Views" => "Laravel",
            "Notification Panel" | "Notifications" => "Alerts",
            other => other.strip_suffix(" Panel").unwrap_or(other),
        },
    };
    // A name nobody shortened (a new panel) is cut rather than spilling out of the rail.
    if text.chars().count() > ZENITH_RAIL_LABEL_MAX {
        let cut: String = text.chars().take(ZENITH_RAIL_LABEL_MAX - 1).collect();
        return format!("{}…", cut.trim_end());
    }
    text.into()
}

/// Longest rail label, in characters. 60 px rail less 2 px of padding each side leaves 56 px; a
/// 10 px (XSmall) UI font advances at most about 0.62 em (6.2 px) per character in mixed text with
/// capitals, which gives 9. Estimated, not measured on screen.
pub const ZENITH_RAIL_LABEL_MAX: usize = 9;

/// The label under a rail icon; `None` outside the rails or with `zenith.rails.labels` off.
fn zenith_rail_label(
    vertical: bool,
    persistent_name: &str,
    tooltip: &str,
    active: bool,
    cx: &App,
) -> Option<impl IntoElement> {
    if !vertical || !cx.try_global::<RailLabels>().is_some_and(|labels| labels.0) {
        return None;
    }
    let selector = format!("zenith-rail-label-{persistent_name}");
    // The active label is also bolder, so the state is not colour alone.
    Some(
        div()
            .debug_selector(move || selector)
            .w_full()
            .flex()
            .justify_center()
            .overflow_hidden()
            .child(
                Label::new(zenith_rail_text(persistent_name, tooltip))
                    .size(LabelSize::XSmall)
                    .color(if active { Color::Default } else { Color::Muted })
                    .when(active, |label| label.weight(gpui::FontWeight::SEMIBOLD))
                    .single_line(),
            ),
    )
}

#[cfg(test)]
mod zenith_tests {
    use gpui::{AppContext as _, EventEmitter, FocusHandle, Focusable, IntoElement, Render, px};

    #[test]
    fn test_panel_titles() {
        assert_eq!(super::zenith_panel_title("Project Panel"), Some("Project"));
        assert_eq!(
            super::zenith_panel_title("Outline Panel"),
            Some("Structure")
        );
        assert_eq!(super::zenith_panel_title("Git Panel"), None);
    }

    #[test]
    fn test_bottom_panel_titles() {
        assert_eq!(super::zenith_panel_title("TerminalPanel"), Some("Terminal"));
        assert_eq!(super::zenith_panel_title("DebugPanel"), Some("Debug"));
        assert_eq!(
            super::zenith_panel_title("Problems Panel"),
            Some("Problems")
        );
        assert_eq!(super::zenith_panel_title("TODO Panel"), Some("TODO"));
    }

    macro_rules! test_tab_panel {
        ($name:ident, $label:expr, $priority:expr) => {
            struct $name(FocusHandle);
            impl EventEmitter<super::PanelEvent> for $name {}
            impl Render for $name {
                fn render(
                    &mut self,
                    _: &mut gpui::Window,
                    _: &mut gpui::Context<Self>,
                ) -> impl IntoElement {
                    gpui::div()
                }
            }
            impl Focusable for $name {
                fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
                    self.0.clone()
                }
            }
            impl super::Panel for $name {
                fn persistent_name() -> &'static str {
                    stringify!($name)
                }
                fn panel_key() -> &'static str {
                    stringify!($name)
                }
                fn position(&self, _: &gpui::Window, _: &gpui::App) -> super::DockPosition {
                    super::DockPosition::Bottom
                }
                fn position_is_valid(&self, _: super::DockPosition) -> bool {
                    true
                }
                fn set_position(
                    &mut self,
                    _: super::DockPosition,
                    _: &mut gpui::Window,
                    _: &mut gpui::Context<Self>,
                ) {
                }
                fn default_size(&self, _: &gpui::Window, _: &gpui::App) -> gpui::Pixels {
                    px(100.)
                }
                fn icon(&self, _: &gpui::Window, _: &gpui::App) -> Option<ui::IconName> {
                    Some(ui::IconName::Terminal)
                }
                fn icon_tooltip(&self, _: &gpui::Window, _: &gpui::App) -> Option<&'static str> {
                    Some($label)
                }
                fn toggle_action(&self) -> Box<dyn gpui::Action> {
                    Box::new(gpui::NoAction)
                }
                fn activation_priority(&self) -> u32 {
                    $priority
                }
            }
        };
    }

    test_tab_panel!(FirstTabPanel, "First", 100);
    test_tab_panel!(SecondTabPanel, "Second", 101);

    #[gpui::test]
    async fn test_bottom_dock_shows_tab_row_and_switches_panel(cx: &mut gpui::TestAppContext) {
        let fs = fs::FakeFs::new(cx.executor());
        cx.update(|cx| {
            let app_state = crate::AppState::test(cx);
            crate::init(app_state, cx);
            cx.set_global(super::RailsActive);
        });
        let project = project::Project::test(fs, [], cx).await;
        let (workspace, cx) =
            cx.add_window_view(|window, cx| crate::Workspace::test_new(project, window, cx));

        workspace.update_in(cx, |workspace, window, cx| {
            let p1 = cx.new(|cx| FirstTabPanel(cx.focus_handle()));
            let p2 = cx.new(|cx| SecondTabPanel(cx.focus_handle()));
            workspace.add_panel(p1, window, cx);
            workspace.add_panel(p2, window, cx);
            workspace.bottom_dock().update(cx, |dock, cx| {
                dock.activate_panel(0, window, cx);
                dock.set_open(true, window, cx);
            });
        });
        cx.run_until_parked();

        assert!(cx.debug_bounds("zenith-bottom-tabs").is_some());
        let tab1 = cx
            .debug_bounds("zenith-bottom-tab-1")
            .expect("second bottom tab rendered");
        cx.simulate_click(tab1.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert_eq!(
                workspace.bottom_dock().read(cx).active_panel_index(),
                Some(1)
            );
        });
    }

    test_tab_panel!(WpHooksPanel, "WordPress Hooks", 110);
    test_tab_panel!(LaravelPanel, "Laravel Routes & Views", 111);
    test_tab_panel!(NextJsPanel, "Next.js App Router", 112);
    test_tab_panel!(DebugPanel, "Debug Panel", 113);

    /// The dock at `position` holding the three framework panels and one titled panel.
    async fn framework_dock(
        position: super::DockPosition,
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<super::Dock>, &mut gpui::VisualTestContext) {
        let fs = fs::FakeFs::new(cx.executor());
        cx.update(|cx| {
            let app_state = crate::AppState::test(cx);
            crate::init(app_state, cx);
            cx.set_global(super::RailsActive);
        });
        let project = project::Project::test(fs, [], cx).await;
        let (workspace, cx) =
            cx.add_window_view(|window, cx| crate::Workspace::test_new(project, window, cx));
        let dock = workspace.update_in(cx, |workspace, window, cx| {
            let dock = workspace.dock_at_position(position).clone();
            let weak = cx.weak_entity();
            let wordpress = cx.new(|cx| WpHooksPanel(cx.focus_handle()));
            let laravel = cx.new(|cx| LaravelPanel(cx.focus_handle()));
            let nextjs = cx.new(|cx| NextJsPanel(cx.focus_handle()));
            let debug = cx.new(|cx| DebugPanel(cx.focus_handle()));
            dock.update(cx, |dock, cx| {
                dock.add_panel(wordpress, weak.clone(), window, cx);
                dock.add_panel(laravel, weak.clone(), window, cx);
                dock.add_panel(nextjs, weak.clone(), window, cx);
                dock.add_panel(debug, weak, window, cx);
                dock.activate_panel(0, window, cx);
                dock.set_open(true, window, cx);
            });
            dock
        });
        cx.run_until_parked();
        (dock, cx)
    }

    #[gpui::test]
    async fn test_framework_bottom_tabs_have_short_names(cx: &mut gpui::TestAppContext) {
        let (_dock, cx) = framework_dock(super::DockPosition::Bottom, cx).await;
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("a tree");
        for (short, long) in [
            ("WordPress", "WordPress Hooks"),
            ("Laravel", "Laravel Routes & Views"),
            ("Next.js", "Next.js App Router"),
        ] {
            assert!(tree.contains(&format!("\"{short}\"")), "no {short} tab");
            assert!(!tree.contains(&format!("\"{long}\"")), "a tab says {long}");
        }
    }

    /// The framework panels draw their own header in a side dock; the others get the dock's.
    #[gpui::test]
    async fn test_side_dock_adds_no_header_to_framework_panels(cx: &mut gpui::TestAppContext) {
        let (dock, cx) = framework_dock(super::DockPosition::Right, cx).await;
        for (ix, name, header) in [
            (0, "WpHooksPanel", false),
            (1, "LaravelPanel", false),
            (2, "NextJsPanel", false),
            (3, "DebugPanel", true),
        ] {
            dock.update_in(cx, |dock, window, cx| dock.activate_panel(ix, window, cx));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert_eq!(
                cx.debug_bounds("zenith-panel-header").is_some(),
                header,
                "{name}"
            );
        }
    }

    #[test]
    fn test_panel_menu_action_names_are_namespaced() {
        for name in ["Project Panel", "Outline Panel"] {
            for (_, action) in super::zenith_panel_menu_actions(name) {
                assert!(action.contains("::"), "{action}");
            }
        }
        assert!(super::zenith_panel_menu_actions("Git Panel").is_empty());
        assert_eq!(
            super::zenith_panel_menu_actions("Project Panel")[0],
            ("New…", "zenith_templates::NewFromTemplate")
        );
    }
}

#[cfg(test)]
mod zenith_modal_tests {
    use super::test::TestPanel;
    use super::*;
    use crate::{DismissDecision, IslandsActive, ModalView, modal_layer};
    use gpui::{DismissEvent, EventEmitter, FocusHandle, Focusable, px, size};
    use project::{FakeFs, Project};

    struct Popup(FocusHandle);
    impl Focusable for Popup {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }
    impl EventEmitter<DismissEvent> for Popup {}
    impl Render for Popup {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(100.)).h(px(50.))
        }
    }
    impl ModalView for Popup {
        fn on_before_dismiss(&mut self, _: &mut Window, _: &mut Context<Self>) -> DismissDecision {
            DismissDecision::Dismiss(false)
        }
    }

    #[gpui::test]
    async fn test_a_click_through_modal_leaves_the_dock_resizable_and_floating(
        cx: &mut gpui::TestAppContext,
    ) {
        crate::tests::init_test(cx);
        let project = Project::test(FakeFs::new(cx.executor()), [], cx).await;
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
        cx.update(|_, cx| cx.set_global(IslandsActive));
        workspace.update_in(cx, |workspace, window, cx| {
            let panel = cx.new(|cx| TestPanel::new(DockPosition::Left, 100, cx));
            workspace.add_panel(panel, window, cx);
            workspace.left_dock().update(cx, |dock, cx| {
                dock.activate_panel(0, window, cx);
                dock.set_open(true, window, cx)
            });
            workspace.toggle_modal(window, cx, |_, cx| Popup(cx.focus_handle()));
        });
        // Narrow window: the dock floats over the editor.
        cx.simulate_resize(size(px(800.), px(700.)));
        cx.run_until_parked();
        let dock_state = |cx: &mut gpui::VisualTestContext| {
            let resizable = workspace.read_with(cx, |workspace, cx| {
                workspace.left_dock().read(cx).resizable(cx)
            });
            let height = cx
                .debug_bounds("zenith-floating-dock-Left")
                .map(|bounds| bounds.size.height)
                .unwrap_or_default();
            (resizable, height > px(300.))
        };
        // An ordinary modal blocks both.
        assert_eq!(dock_state(cx), (false, false));
        // A click-through modal blocks neither.
        let modal = workspace.update(cx, |workspace, cx| {
            workspace.active_modal::<Popup>(cx).unwrap()
        });
        cx.update(|_, cx| modal_layer::zenith_set_click_through(modal.entity_id(), true, cx));
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(dock_state(cx), (true, true));
    }
}
