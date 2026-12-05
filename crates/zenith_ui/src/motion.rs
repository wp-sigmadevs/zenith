use std::time::Duration;

use gpui::{
    Animation, AnimationElement, AnimationExt as _, ElementId, IntoElement, Styled,
    pulsating_between, px,
};

use crate::tokens;

/// g9.css skeleton period; not in tokens.css.
pub const SKELETON_PERIOD: Duration = Duration::from_millis(1400);

/// Mouse-opened popover / hover card fade (MOTION.md; scale dropped, UI-01 D8).
/// Never use on keyboard-opened surfaces.
pub fn pop_in<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    el.with_animation(
        id,
        Animation::new(tokens::DUR_POP).with_easing(tokens::ease_out()),
        |el, t| el.opacity(t),
    )
}

/// Dialog fade-in, 150 ms. Exit is instant (ModalLayer drops the view).
pub fn dialog_in<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    el.with_animation(
        id,
        Animation::new(tokens::DUR_DIALOG_IN).with_easing(tokens::ease_out()),
        |el, t| el.opacity(t),
    )
}

/// Toast: fade + rise 8 px into place, 200 ms. The element must be `relative()`.
pub fn toast_in<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    el.with_animation(
        id,
        Animation::new(tokens::DUR_TOAST).with_easing(tokens::ease_out()),
        |el, t| el.opacity(t).top(px(8. * (1. - t))),
    )
}

/// Running dot / skeleton: opacity breathing between `min` and 1.
pub fn pulse<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
    period: Duration,
    min: f32,
) -> AnimationElement<E> {
    el.with_animation(
        id,
        Animation::new(period)
            .repeat()
            .with_easing(pulsating_between(min, 1.)),
        |el, t| el.opacity(t),
    )
}
