use gpui::{
    AnyView, App, DismissEvent, Entity, EventEmitter, FocusHandle, Global, ManagedView,
    MouseButton, Subscription, WeakFocusHandle,
};
use ui::prelude::*;

#[derive(Debug)]
pub enum DismissDecision {
    Dismiss(bool),
    Pending,
}

// A modal that hosts a picker forwards its own focus handle to the inner picker,
// so the modal layer recognizes a reopenable picker by focus identity rather than
// requiring each modal wrapper to implement its own opt-in.
#[derive(Default)]
struct ReopenablePickerRegistry {
    handles: Vec<WeakFocusHandle>,
}

impl Global for ReopenablePickerRegistry {}

pub fn register_reopenable_picker(focus_handle: &FocusHandle, cx: &mut App) {
    let registry = cx.default_global::<ReopenablePickerRegistry>();
    registry.handles.retain(|handle| handle.upgrade().is_some());
    if !registry.handles.iter().any(|handle| handle == focus_handle) {
        registry.handles.push(focus_handle.downgrade());
    }
}

pub fn deregister_reopenable_picker(focus_handle: &FocusHandle, cx: &mut App) {
    let registry = cx.default_global::<ReopenablePickerRegistry>();
    registry
        .handles
        .retain(|handle| handle.upgrade().is_some() && handle != focus_handle);
}

fn focus_handle_is_reopenable(focus_handle: &FocusHandle, cx: &App) -> bool {
    cx.try_global::<ReopenablePickerRegistry>()
        .is_some_and(|registry| {
            registry
                .handles
                .iter()
                .filter_map(|handle| handle.upgrade())
                .any(|handle| &handle == focus_handle)
        })
}

pub trait ModalView: ManagedView {
    fn on_before_dismiss(
        &mut self,
        _window: &mut Window,
        _: &mut Context<Self>,
    ) -> DismissDecision {
        DismissDecision::Dismiss(true)
    }

    fn fade_out_background(&self) -> bool {
        false
    }

    /// Centres the modal vertically instead of the default position near the top.
    fn vertically_centered(&self) -> bool {
        false
    }
}

trait ModalViewHandle {
    fn on_before_dismiss(&mut self, window: &mut Window, cx: &mut App) -> DismissDecision;
    fn view(&self) -> AnyView;
    fn focus_handle(&self, cx: &App) -> FocusHandle;
    fn subscribe_dismiss(&self, window: &mut Window, cx: &mut Context<ModalLayer>) -> Subscription;
    fn fade_out_background(&self, cx: &mut App) -> bool;
    fn vertically_centered(&self, cx: &mut App) -> bool;
}

impl<V: ModalView> ModalViewHandle for Entity<V> {
    fn on_before_dismiss(&mut self, window: &mut Window, cx: &mut App) -> DismissDecision {
        self.update(cx, |this, cx| this.on_before_dismiss(window, cx))
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.read(cx).focus_handle(cx)
    }

    fn subscribe_dismiss(&self, window: &mut Window, cx: &mut Context<ModalLayer>) -> Subscription {
        cx.subscribe_in(self, window, |this, _, _: &DismissEvent, window, cx| {
            this.hide_modal(window, cx);
        })
    }

    fn fade_out_background(&self, cx: &mut App) -> bool {
        self.read(cx).fade_out_background()
    }

    fn vertically_centered(&self, cx: &mut App) -> bool {
        self.read(cx).vertically_centered()
    }
}

pub struct ActiveModal {
    modal: Box<dyn ModalViewHandle>,
    _subscriptions: [Subscription; 2],
    previous_focus_handle: Option<FocusHandle>,
    focus_handle: FocusHandle,
}

pub struct ModalLayer {
    active_modal: Option<ActiveModal>,
    // Kept alive (hidden) rather than dropped on dismissal so `ReopenLastPicker`
    // can reveal it again with its exact prior state. Left intact across
    // non-reopenable modals (e.g. the command palette), which may trigger the reopen.
    stashed_modal: Option<Box<dyn ModalViewHandle>>,
    // Set when a reveal was requested while another modal was still active (e.g. one
    // that is dismissed only after the reopen action fires). The reveal then happens
    // once that modal closes, so it doesn't matter whether the triggering modal is
    // dismissed before or after the action dispatches.
    reveal_stash_when_free: bool,
    dismiss_on_focus_lost: bool,
}

pub(crate) struct ModalOpenedEvent;

impl EventEmitter<ModalOpenedEvent> for ModalLayer {}

impl Default for ModalLayer {
    fn default() -> Self {
        Self::new()
    }
}

impl ModalLayer {
    pub fn new() -> Self {
        Self {
            active_modal: None,
            stashed_modal: None,
            reveal_stash_when_free: false,
            dismiss_on_focus_lost: false,
        }
    }

    /// Toggles a modal of type `V`. If a modal of the same type is currently active,
    /// it will be hidden. If a different modal is active, it will be replaced with the new one.
    /// If no modal is active, the new modal will be shown.
    ///
    /// If closing the current modal fails (e.g., due to `on_before_dismiss` returning
    /// `DismissDecision::Dismiss(false)` or `DismissDecision::Pending`), the new modal
    /// will not be shown.
    pub fn toggle_modal<V, B>(&mut self, window: &mut Window, cx: &mut Context<Self>, build_view: B)
    where
        V: ModalView,
        B: FnOnce(&mut Window, &mut Context<V>) -> V,
    {
        // Opening a modal explicitly supersedes any reveal that was waiting for the
        // layer to become free.
        self.reveal_stash_when_free = false;
        let mut previous_focus_handle = window.focused(cx);
        if let Some(active_modal) = &self.active_modal {
            let should_close = active_modal.modal.view().downcast::<V>().is_ok();
            previous_focus_handle = active_modal.previous_focus_handle.clone();
            let did_close = self.hide_modal(window, cx);
            if should_close || !did_close {
                return;
            }
        }
        let new_modal = cx.new(|cx| build_view(window, cx));
        self.show_modal(Box::new(new_modal), previous_focus_handle, window, cx);
        cx.emit(ModalOpenedEvent);
    }

    /// Shows a modal and sets up subscriptions for dismiss events and focus tracking.
    /// The modal is automatically focused after being shown.
    fn show_modal(
        &mut self,
        modal: Box<dyn ModalViewHandle>,
        previous_focus_handle: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus_handle = cx.focus_handle();
        let modal_focus_handle = modal.focus_handle(cx);
        let dismiss_subscription = modal.subscribe_dismiss(window, cx);
        self.active_modal = Some(ActiveModal {
            modal,
            _subscriptions: [
                dismiss_subscription,
                cx.on_focus_out(&focus_handle, window, |this, _event, window, cx| {
                    if this.dismiss_on_focus_lost {
                        this.hide_modal(window, cx);
                    }
                }),
            ],
            previous_focus_handle,
            focus_handle,
        });
        cx.defer_in(window, move |_, window, cx| {
            window.focus(&modal_focus_handle, cx);
        });
        cx.notify();
    }

    /// Reveals the most recently stashed reopenable modal, if any. Returns whether
    /// a modal was revealed.
    pub fn reveal_stashed_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.stashed_modal.is_none() {
            return false;
        }
        if self.active_modal.is_some() {
            // Another modal is still closing (e.g. one that dismisses only after this
            // action fires). Reveal once it is gone; see `hide_modal`.
            self.reveal_stash_when_free = true;
            return false;
        }
        let Some(modal) = self.stashed_modal.take() else {
            return false;
        };
        let previous_focus_handle = window.focused(cx);
        self.show_modal(modal, previous_focus_handle, window, cx);
        cx.emit(ModalOpenedEvent);
        true
    }

    /// Attempts to hide the currently active modal.
    ///
    /// The modal's `on_before_dismiss` method is called to determine if dismissal should proceed.
    /// If dismissal is allowed, the modal is removed and focus is restored to the previously
    /// focused element.
    ///
    /// Returns `true` if the modal was successfully hidden, `false` otherwise.
    pub fn hide_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(active_modal) = self.active_modal.as_mut() else {
            self.dismiss_on_focus_lost = false;
            return false;
        };

        match active_modal.modal.on_before_dismiss(window, cx) {
            DismissDecision::Dismiss(should_dismiss) => {
                if !should_dismiss {
                    self.dismiss_on_focus_lost = !should_dismiss;
                    return false;
                }
            }
            DismissDecision::Pending => {
                self.dismiss_on_focus_lost = false;
                return false;
            }
        }

        if let Some(active_modal) = self.active_modal.take() {
            let reopenable = focus_handle_is_reopenable(&active_modal.modal.focus_handle(cx), cx);
            if let Some(previous_focus) = active_modal.previous_focus_handle
                && active_modal.focus_handle.contains_focused(window, cx)
            {
                previous_focus.focus(window, cx);
            }
            if reopenable {
                self.stashed_modal = Some(active_modal.modal);
            }
            cx.notify();
        }
        self.dismiss_on_focus_lost = false;
        // A reveal was requested while this modal was still active; now that the layer
        // is free, honor it.
        if self.reveal_stash_when_free && self.active_modal.is_none() {
            self.reveal_stash_when_free = false;
            self.reveal_stashed_modal(window, cx);
        }
        true
    }

    /// Returns the currently active modal if it is of type `V`.
    pub fn active_modal<V>(&self) -> Option<Entity<V>>
    where
        V: 'static,
    {
        let active_modal = self.active_modal.as_ref()?;
        active_modal.modal.view().downcast::<V>().ok()
    }

    pub fn has_active_modal(&self) -> bool {
        self.active_modal.is_some()
    }
}

impl Render for ModalLayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(active_modal) = &self.active_modal else {
            return div().into_any_element();
        };
        let click_through = zenith_click_through(active_modal.modal.view().entity_id(), cx);

        div()
            .absolute()
            .size_full()
            .inset_0()
            .map(|this| zenith_layer_outer(this, click_through, cx))
            .when(active_modal.modal.fade_out_background(cx), |this| {
                let mut background = cx.theme().colors().elevated_surface_background;
                background.fade_out(0.2);
                this.bg(background)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.hide_modal(window, cx);
                }),
            )
            .child(
                v_flex()
                    .items_center()
                    .when(active_modal.modal.vertically_centered(cx), |this| {
                        this.size_full().justify_center()
                    })
                    .when(!active_modal.modal.vertically_centered(cx), |this| {
                        this.h(px(0.0)).top_20()
                    })
                    .track_focus(&active_modal.focus_handle)
                    .child(
                        h_flex()
                            .occlude()
                            .child(active_modal.modal.view())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .map(|this| zenith_layer_inner(this, click_through)),
                    ),
            )
            .into_any_element()
    }
}

// Zenith: a click-through modal (the Find in Files popup) leaves the window outside it
// live, so clicks and right-clicks reach what is under the layer. Registered by
// entity id because `workspace` cannot depend on the crate that owns the modal.
#[derive(Default)]
struct ClickThroughModals(collections::HashSet<gpui::EntityId>);

impl Global for ClickThroughModals {}

/// Marks or unmarks the modal `modal` as click-through.
pub fn zenith_set_click_through(modal: gpui::EntityId, on: bool, cx: &mut App) {
    let modals = &mut cx.default_global::<ClickThroughModals>().0;
    if on {
        modals.insert(modal);
    } else {
        modals.remove(&modal);
    }
}

/// Whether the layer's modal blocks the layout behind it (dock resizing, the floating dock).
/// A click-through modal does not: the window outside it stays live.
impl ModalLayer {
    pub fn zenith_blocking_modal(&self, cx: &App) -> bool {
        self.active_modal
            .as_ref()
            .is_some_and(|active| !zenith_click_through(active.modal.view().entity_id(), cx))
    }
}

pub fn zenith_click_through(modal: gpui::EntityId, cx: &App) -> bool {
    cx.try_global::<ClickThroughModals>()
        .is_some_and(|modals| modals.0.contains(&modal))
}

/// The layer blocks the mouse, unless the modal is click-through: then a right- or
/// middle-click outside the modal dismisses an unpinned one, as a left-click does, and
/// passes on.
fn zenith_layer_outer(layer: Div, click_through: bool, cx: &mut Context<ModalLayer>) -> Div {
    if !click_through {
        return layer.occlude();
    }
    [MouseButton::Right, MouseButton::Middle]
        .into_iter()
        .fold(layer, |layer, button| {
            layer.on_mouse_down(
                button,
                cx.listener(|this, _, window, cx| {
                    this.hide_modal(window, cx);
                }),
            )
        })
}

/// A right- or middle-click inside a click-through modal stays inside it.
fn zenith_layer_inner(body: Div, click_through: bool) -> Div {
    if click_through {
        body.on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
    } else {
        body
    }
}

#[cfg(test)]
mod zenith_tests {
    use super::*;
    use gpui::{Focusable, TestAppContext};

    struct Plain(FocusHandle);

    impl Focusable for Plain {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }
    impl EventEmitter<DismissEvent> for Plain {}
    impl Render for Plain {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    impl ModalView for Plain {}

    #[gpui::test]
    fn only_modals_that_ask_are_vertically_centered(cx: &mut TestAppContext) {
        let plain = cx.new(|cx| Plain(cx.focus_handle()));
        plain.read_with(cx, |plain, _| {
            assert!(
                !plain.vertically_centered(),
                "palette-style modals keep the upstream spot"
            );
        });
    }

    /// A sized modal; `pinned` refuses to be dismissed.
    struct Sized {
        focus: FocusHandle,
        pinned: bool,
    }
    impl Focusable for Sized {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }
    impl EventEmitter<DismissEvent> for Sized {}
    impl Render for Sized {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(200.)).h(px(100.))
        }
    }
    impl ModalView for Sized {
        fn on_before_dismiss(&mut self, _: &mut Window, _: &mut Context<Self>) -> DismissDecision {
            DismissDecision::Dismiss(!self.pinned)
        }
    }

    /// A layer over a page that counts the presses that reach it.
    struct Page {
        layer: Entity<ModalLayer>,
        presses: std::rc::Rc<std::cell::Cell<usize>>,
    }
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let presses = self.presses.clone();
            div()
                .size_full()
                .child(
                    div()
                        .size_full()
                        .on_mouse_down(MouseButton::Right, move |_, _, _| {
                            presses.set(presses.get() + 1)
                        }),
                )
                .on_mouse_down(MouseButton::Left, {
                    let presses = self.presses.clone();
                    move |_, _, _| presses.set(presses.get() + 10)
                })
                .on_mouse_down(MouseButton::Middle, {
                    let presses = self.presses.clone();
                    move |_, _, _| presses.set(presses.get() + 100)
                })
                .child(self.layer.clone())
        }
    }

    /// Opens a modal in a layer; the page counts right presses as 1, left as 10, middle as 100.
    fn open(
        click_through: bool,
        pinned: bool,
        cx: &mut TestAppContext,
    ) -> (
        Entity<ModalLayer>,
        std::rc::Rc<std::cell::Cell<usize>>,
        &mut gpui::VisualTestContext,
    ) {
        let presses = std::rc::Rc::new(std::cell::Cell::new(0));
        let layer = cx.new(|_| ModalLayer::new());
        let (_, cx) = cx.add_window_view({
            let (layer, presses) = (layer.clone(), presses.clone());
            |_, _| Page { layer, presses }
        });
        layer.update_in(cx, |layer, window, cx| {
            layer.toggle_modal(window, cx, |_, cx| Sized {
                focus: cx.focus_handle(),
                pinned,
            })
        });
        let modal = layer.read_with(cx, |layer, _| layer.active_modal::<Sized>().unwrap());
        cx.update(|_, cx| zenith_set_click_through(modal.entity_id(), click_through, cx));
        layer.update(cx, |_, cx| cx.notify());
        cx.simulate_resize(gpui::size(px(1000.), px(800.)));
        cx.run_until_parked();
        (layer, presses, cx)
    }

    fn press(cx: &mut gpui::VisualTestContext, button: MouseButton, x: f32, y: f32) {
        cx.simulate_mouse_down(gpui::point(px(x), px(y)), button, gpui::Modifiers::none());
    }

    #[gpui::test]
    fn click_through_modal_lets_right_clicks_reach_the_page(cx: &mut TestAppContext) {
        let (layer, presses, cx) = open(true, true, cx);
        // Outside the modal (it sits top-centre): the pinned modal stays, the page hears it.
        press(cx, MouseButton::Right, 10., 400.);
        assert_eq!(presses.get(), 1);
        assert!(layer.read_with(cx, |layer, _| layer.has_active_modal()));
        // Left-clicks pass through too.
        press(cx, MouseButton::Left, 10., 400.);
        assert_eq!(presses.get(), 11);
        assert!(layer.read_with(cx, |layer, _| layer.has_active_modal()));
        // Inside the modal nothing reaches the page.
        press(cx, MouseButton::Right, 500., 100.);
        press(cx, MouseButton::Left, 500., 100.);
        assert_eq!(presses.get(), 11);
    }

    #[gpui::test]
    fn unpinned_click_through_modal_closes_on_a_click_outside_and_still_passes_it(
        cx: &mut TestAppContext,
    ) {
        let (layer, presses, cx) = open(true, false, cx);
        press(cx, MouseButton::Right, 10., 400.);
        assert_eq!(presses.get(), 1);
        assert!(!layer.read_with(cx, |layer, _| layer.has_active_modal()));
    }

    #[gpui::test]
    fn middle_clicks_follow_right_clicks(cx: &mut TestAppContext) {
        // Pinned: the page hears a middle-click outside, the modal stays; inside, nothing passes.
        let (layer, presses, cx) = open(true, true, cx);
        press(cx, MouseButton::Middle, 10., 400.);
        assert_eq!(presses.get(), 100);
        assert!(layer.read_with(cx, |layer, _| layer.has_active_modal()));
        press(cx, MouseButton::Middle, 500., 100.);
        assert_eq!(presses.get(), 100);
    }

    #[gpui::test]
    fn unpinned_click_through_modal_closes_on_a_middle_click_outside(cx: &mut TestAppContext) {
        let (layer, presses, cx) = open(true, false, cx);
        press(cx, MouseButton::Middle, 10., 400.);
        assert_eq!(presses.get(), 100);
        assert!(!layer.read_with(cx, |layer, _| layer.has_active_modal()));
    }

    #[gpui::test]
    fn a_middle_click_inside_an_unpinned_click_through_modal_keeps_it_open(
        cx: &mut TestAppContext,
    ) {
        let (layer, presses, cx) = open(true, false, cx);
        press(cx, MouseButton::Middle, 500., 100.);
        assert_eq!(presses.get(), 0);
        assert!(layer.read_with(cx, |layer, _| layer.has_active_modal()));
    }

    #[gpui::test]
    fn unpinned_click_through_modal_closes_on_a_left_click_outside_and_the_page_hears_it(
        cx: &mut TestAppContext,
    ) {
        let (layer, presses, cx) = open(true, false, cx);
        press(cx, MouseButton::Left, 10., 400.);
        assert_eq!(presses.get(), 10);
        assert!(!layer.read_with(cx, |layer, _| layer.has_active_modal()));
    }

    #[gpui::test]
    fn other_modals_still_block_the_page(cx: &mut TestAppContext) {
        let (layer, presses, cx) = open(false, false, cx);
        press(cx, MouseButton::Right, 10., 400.);
        assert_eq!(presses.get(), 0);
        assert!(layer.read_with(cx, |layer, _| layer.has_active_modal()));
        press(cx, MouseButton::Left, 10., 400.);
        assert_eq!(presses.get(), 0);
        assert!(!layer.read_with(cx, |layer, _| layer.has_active_modal()));
    }
}
