//! The frame Search Everywhere, Recent Files and Find in Files share: a card the
//! header drags around and a bottom-right grip resizes. Its width and height
//! are the one place the popups are sized, so the list, the footer and the
//! header always span the same width.

use std::{cell::Cell, collections::HashMap, rc::Rc};

use gpui::{
    Bounds, Context, DragMoveEvent, Global, MouseButton, MouseDownEvent, Pixels, Point, Rems, Size,
    Window, canvas, point, px, rems, size,
};
use ui::{Tooltip, prelude::*};

use theme::ActiveTheme;

use crate::style::{
    MIN_LIST_ROWS, MIN_PREVIEW_HEIGHT, PREVIEW_HEIGHT, ROW_HEIGHT, VISIBLE_ROWS, popup_surface,
};

/// The card's border, both sides: its children are this much narrower than it.
pub(crate) const BORDER: Pixels = px(2.);

/// Which popup: each remembers its own size for the session.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PopupKind {
    /// Search Everywhere and its tabs.
    Search,
    /// Recent Files, with the tool-window column.
    Recent,
    /// Find in Files and Replace in Files.
    Find,
    /// The Usages popup.
    Usages,
}

impl PopupKind {
    /// Boards 17, 67 and 72 round Find in Files and Usages by the popover radius;
    /// Search Everywhere keeps the dialog radius of UI-14.
    pub(crate) fn radius(self) -> Pixels {
        match self {
            Self::Find | Self::Usages => zenith_ui::tokens::R_POPOVER,
            Self::Search | Self::Recent => zenith_ui::tokens::R_MODAL,
        }
    }

    fn default_width(self) -> Rems {
        match self {
            Self::Search => rems(40.),
            // The 372 px list column and the preview beside it (UI-16 D8).
            Self::Recent => rems(70.),
            Self::Find => rems(44.),
            Self::Usages => rems(40.),
        }
    }

    fn min_width(self) -> Rems {
        match self {
            Self::Search => rems(28.),
            Self::Recent => rems(48.),
            Self::Find => rems(36.),
            Self::Usages => rems(30.),
        }
    }

    /// The body's height until the user drags the grip, for the popups whose body is a fixed
    /// frame (the list column beside the preview) and cannot grow with its rows.
    fn default_body_height(self) -> Option<Pixels> {
        match self {
            Self::Recent => Some(px(600.)),
            Self::Search | Self::Find | Self::Usages => None,
        }
    }

    /// The least height the content below the header can shrink to.
    fn min_body_height(self) -> Pixels {
        match self {
            // The search box and two rows.
            Self::Search => px(120.),
            // The 52 px header, three 32 px rows and the 34 px footer.
            Self::Recent => px(182.),
            // The query fields, three result rows, the default preview and the footer.
            Self::Find => px(445.),
            // Three rows and the footer.
            Self::Usages => px(160.),
        }
    }
}

/// A Replace or Directory row: a 32 px field in a 40 px row.
const EXTRA_ROW: f32 = 40.;

/// What the user dragged each popup to this session: the card width and the
/// height of everything under the header, and the Find in Files preview's height.
#[derive(Default)]
struct PopupSizes {
    cards: HashMap<PopupKind, Size<Pixels>>,
    find_preview: Option<Pixels>,
}

impl Global for PopupSizes {}

/// Marks a header drag, which moves the popup.
pub(crate) struct DragPopup;

/// Marks a grip drag, which resizes the popup.
struct ResizePopup;

pub(crate) struct NoDragPreview;

impl Render for NoDragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The Find in Files preview's height: what the splitter set this session,
/// held to what this window has room for. The setting is app-wide and may have
/// been made in a bigger window, so it is clamped here, on every read: the
/// body's minimum grows with the preview, and past the window's cap the
/// footer and grip would leave the screen.
pub(crate) fn preview_height(extra_rows: f32, window: &Window, cx: &gpui::App) -> Pixels {
    let sizes = cx.try_global::<PopupSizes>();
    let stored = sizes
        .and_then(|sizes| sizes.find_preview)
        .unwrap_or(px(PREVIEW_HEIGHT));
    let sized = sizes.is_some_and(|sizes| sizes.cards.contains_key(&PopupKind::Find));
    // The body minimum (list rows included) was set for the default preview.
    let mut chrome = PopupKind::Find.min_body_height() - px(PREVIEW_HEIGHT);
    // The Replace and Directory rows and the gaps above them.
    chrome += px(EXTRA_ROW * extra_rows);
    if !sized {
        // The list shows its fixed rows, not the least it keeps, and the body
        // grows with the preview.
        chrome += px(ROW_HEIGHT * (VISIBLE_ROWS - MIN_LIST_ROWS));
    }
    let room = Frame::max_size(window.viewport_size()).height - chrome;
    stored.min(room).max(px(MIN_PREVIEW_HEIGHT))
}

/// Remembers the preview's height for the session.
pub(crate) fn set_preview_height(height: Pixels, cx: &mut gpui::App) {
    cx.default_global::<PopupSizes>().find_preview = Some(height);
}

/// How much taller than its default the Find in Files body must be: the body's
/// minimum was set for the default preview, and the list needs the same room.
fn preview_extra(kind: PopupKind, rows: f32, window: &Window, cx: &gpui::App) -> Pixels {
    match kind {
        // The preview's growth, and the rows the body holds beyond the minimum's own.
        PopupKind::Find => {
            preview_height(rows, window, cx) - px(PREVIEW_HEIGHT) + px(EXTRA_ROW * rows)
        }
        _ => Pixels::ZERO,
    }
}

/// Limits `wanted` to what fits in `max`. The kind's minimum (plus `extra`
/// height) applies unless the window is smaller still: then the card fits the
/// window, so its footer and grip stay on screen.
fn clamp_size(
    kind: PopupKind,
    extra: Pixels,
    wanted: Size<Pixels>,
    max: Size<Pixels>,
    rem: Pixels,
) -> Size<Pixels> {
    let min_width = kind.min_width().to_pixels(rem).min(max.width);
    let min_height = (kind.min_body_height() + extra).min(max.height);
    size(
        wanted.width.min(max.width).max(min_width),
        wanted.height.min(max.height).max(min_height),
    )
}

/// The popup chrome's state, held by each modal.
#[derive(Default)]
pub(crate) struct Frame {
    /// How far the popup has been dragged from where the modal layer put it.
    pub(crate) offset: Point<Pixels>,
    /// Last pointer position of the drag in progress.
    drag_last: Option<Point<Pixels>>,
    /// Last pointer position of the resize in progress.
    resize_last: Option<Point<Pixels>>,
    /// Where the body (everything under the header) was last painted.
    body: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Find in Files shows its Replace row, which the body must also hold.
    pub(crate) replace_row: bool,
    /// ... and, while that scope is picked, its Directory row.
    pub(crate) directory_row: bool,
}

impl Frame {
    /// A frame for Find in Files, which may show its Replace row.
    pub(crate) fn with_replace_row(replace_row: bool) -> Self {
        Self {
            replace_row,
            ..Self::default()
        }
    }

    /// How many rows beyond the minimum's own the body holds.
    pub(crate) fn extra_rows(&self) -> f32 {
        f32::from(u8::from(self.replace_row)) + f32::from(u8::from(self.directory_row))
    }

    /// The largest card: most of the window, leaving the header and some air.
    fn max_size(viewport: Size<Pixels>) -> Size<Pixels> {
        size(
            viewport.width * 0.95,
            (viewport.height - px(180.)).max(Pixels::ZERO),
        )
    }

    /// The card width, and the body height once the user has set one.
    pub(crate) fn size(
        &self,
        kind: PopupKind,
        window: &Window,
        cx: &gpui::App,
    ) -> (Pixels, Option<Pixels>) {
        let rem = window.rem_size();
        let viewport = window.viewport_size();
        let max = Self::max_size(viewport);
        let stored = cx
            .try_global::<PopupSizes>()
            .and_then(|sizes| sizes.cards.get(&kind))
            .copied();
        let default_height = kind.default_body_height();
        let wanted = size(
            stored.map_or(kind.default_width().to_pixels(rem), |size| size.width),
            stored.map_or(default_height.unwrap_or(Pixels::ZERO), |size| size.height),
        );
        let clamped = clamp_size(
            kind,
            preview_extra(kind, self.extra_rows(), window, cx),
            wanted,
            max,
            rem,
        );
        (
            clamped.width,
            (stored.is_some() || default_height.is_some()).then_some(clamped.height),
        )
    }

    /// Fixes the popup at the height it is painted at, if the user has not sized
    /// it. An unsized card grows with its content, and the modal layer anchors
    /// its top, so a splitter dragged in one would run away from the pointer.
    pub(crate) fn pin(&self, kind: PopupKind, window: &Window, cx: &mut gpui::App) {
        if let (None, Some(body)) = (self.size(kind, window, cx).1, self.body.get()) {
            let width = self.size(kind, window, cx).0;
            cx.default_global::<PopupSizes>()
                .cards
                .insert(kind, size(width, body.size.height));
        }
    }

    /// Moves the popup with the pointer, keeping it within reach of the window.
    pub(crate) fn drag_to(&mut self, position: Point<Pixels>, window: &Window) {
        if let Some(last) = self.drag_last {
            let viewport = window.viewport_size();
            let offset = self.offset + (position - last);
            self.offset = point(
                offset.x.clamp(-viewport.width / 2., viewport.width / 2.),
                offset.y.clamp(-viewport.height / 4., viewport.height / 2.),
            );
        }
        self.drag_last = Some(position);
    }

    /// Grows or shrinks the popup with the pointer, from its top-left corner,
    /// and remembers the size. Stays inside the window and above the minimum.
    pub(crate) fn resize_to(
        &mut self,
        kind: PopupKind,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut gpui::App,
    ) {
        if let Some(last) = self.resize_last {
            let rem = window.rem_size();
            let viewport = window.viewport_size();
            let (width, height) = self.size(kind, window, cx);
            let body = self.body.get();
            let height = height
                .or(body.map(|body| body.size.height))
                .unwrap_or(kind.min_body_height());
            let origin = body.map_or(Point::default(), |body| body.origin);
            let margin = px(8.);
            // The same cap `size` applies, or the card would drift when the two disagree.
            let cap = Self::max_size(viewport);
            let max = size(
                cap.width.min(viewport.width - origin.x - margin),
                cap.height.min(viewport.height - origin.y - margin),
            );
            let delta = position - last;
            let extra = preview_extra(kind, self.extra_rows(), window, cx);
            let next = clamp_size(
                kind,
                extra,
                size(width + delta.x, height + delta.y),
                max,
                rem,
            );
            // The modal layer centres the card: keep its left edge still, so
            // the corner follows the pointer.
            self.offset.x += (next.width - width) / 2.;
            cx.default_global::<PopupSizes>().cards.insert(kind, next);
        }
        self.resize_last = Some(position);
    }

    #[cfg(test)]
    pub(crate) fn moved(&self) -> bool {
        self.offset.x > px(0.) && self.offset.y > px(0.)
    }

    /// Wraps `header` and `body` in the card. `root` carries the caller's key
    /// context and actions; `frame` finds this state in the modal.
    pub(crate) fn render<T: 'static>(
        &self,
        kind: PopupKind,
        root: Div,
        header: impl IntoElement,
        body: impl IntoElement,
        frame: fn(&mut T) -> &mut Frame,
        window: &Window,
        cx: &mut Context<T>,
    ) -> Div {
        let (width, height) = self.size(kind, window, cx);
        let measured = self.body.clone();
        let header = div()
            .id("zenith-popup-drag")
            .debug_selector(|| "zenith-popup-drag".into())
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    frame(this).drag_last = Some(event.position)
                }),
            )
            .on_drag(DragPopup, |_, _, _, cx| cx.new(|_| NoDragPreview))
            .child(header);
        let body = v_flex()
            .relative()
            .when_some(height, |this, height| this.h(height))
            .child(
                canvas(
                    move |bounds, _, _| measured.set(Some(bounds)),
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(body);
        let grip = div()
            .id("zenith-popup-resize")
            .debug_selector(|| "zenith-popup-resize".into())
            .absolute()
            .bottom_0()
            .right_0()
            .size_4()
            .flex()
            .items_end()
            .justify_end()
            .cursor_nwse_resize()
            .tooltip(Tooltip::text("Drag to resize"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    frame(this).resize_last = Some(event.position)
                }),
            )
            .on_drag(ResizePopup, |_, _, _, cx| cx.new(|_| NoDragPreview))
            .child(
                Icon::from_path("icons/zenith_resize_grip.svg")
                    .size(IconSize::XSmall)
                    .color(Color::Muted),
            );
        root.relative()
            .left(self.offset.x)
            .top(self.offset.y)
            .on_drag_move::<DragPopup>(cx.listener(
                move |this, event: &DragMoveEvent<DragPopup>, window, cx| {
                    frame(this).drag_to(event.event.position, window);
                    cx.notify();
                },
            ))
            .on_drag_move::<ResizePopup>(cx.listener(
                move |this, event: &DragMoveEvent<ResizePopup>, window, cx| {
                    frame(this).resize_to(kind, event.event.position, window, cx);
                    cx.notify();
                },
            ))
            .w(width)
            .bg(popup_surface(cx))
            .rounded(kind.radius())
            .border_1()
            .border_color(cx.theme().colors().border_variant)
            .shadow(zenith_ui::tokens::shadow_popup())
            .overflow_hidden()
            .child(header)
            .child(body)
            .child(grip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_card_default_width_is_640() {
        // The v3 board's Search Everywhere card, at the 16 px rem.
        assert_eq!(
            PopupKind::Search.default_width().to_pixels(px(16.)),
            px(640.)
        );
    }

    /// Boards 17, 67 and 72 round these two cards by `--r-popover`.
    #[test]
    fn test_find_and_usages_cards_take_the_popover_radius() {
        assert_eq!(
            [PopupKind::Find, PopupKind::Usages, PopupKind::Search].map(PopupKind::radius),
            [px(10.), px(10.), px(12.)]
        );
    }

    #[test]
    fn test_card_fits_a_window_smaller_than_its_minimum() {
        let rem = px(14.);
        let window = size(px(300.), px(100.));
        let max = Frame::max_size(window);
        let card = clamp_size(
            PopupKind::Find,
            Pixels::ZERO,
            size(px(900.), px(900.)),
            max,
            rem,
        );
        assert!(card.width <= window.width, "{card:?}");
        assert!(card.height <= window.height, "{card:?}");
        // In a roomy window the minimum holds.
        let roomy_max = Frame::max_size(size(px(1900.), px(1000.)));
        let roomy = clamp_size(
            PopupKind::Find,
            Pixels::ZERO,
            size(px(1.), px(1.)),
            roomy_max,
            rem,
        );
        assert_eq!(roomy, size(rems(36.).to_pixels(rem), px(445.)));
        // A taller preview raises the floor by as much.
        let tall = clamp_size(
            PopupKind::Find,
            px(100.),
            size(px(1.), px(1.)),
            roomy_max,
            rem,
        );
        assert_eq!(tall.height, px(545.));
    }
}
