use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, DefiniteLength, ElementId, Pixels, Role, SharedString,
    TimedTransformation, Transformation, relative, svg,
};
use ui::prelude::*;

use crate::{Tone, motion, tokens};

#[derive(IntoElement)]
pub struct Progress {
    id: ElementId,
    value: Option<f32>,
    tone: Tone,
    label: SharedString,
}

impl Progress {
    /// `value` 0.0..=1.0 (clamped); `label` is the accessible name (e.g. `"Uploading theme.zip"`).
    pub fn new(id: impl Into<ElementId>, value: f32, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            // NaN would survive clamp and reach the bar width.
            value: Some(if value.is_nan() {
                0.0
            } else {
                value.clamp(0.0, 1.0)
            }),
            tone: Tone::Info,
            label: label.into(),
        }
    }

    pub fn indeterminate(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: None,
            tone: Tone::Info,
            label: label.into(),
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn clamped(&self) -> Option<f32> {
        self.value
    }
}

impl RenderOnce for Progress {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let track = cx.theme().status().hint_background;
        let fill_color = match self.tone {
            Tone::Ok | Tone::Error => self.tone.mark(cx.theme()),
            _ => tokens::rgb(tokens::PRIMARY),
        };

        let mut bar = div()
            .id(self.id.clone())
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .w_full()
            .h(px(4.))
            .rounded(tokens::R_HAIR)
            .bg(track)
            .overflow_hidden();

        if let Some(v) = self.value {
            bar = bar
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(100.)
                .aria_numeric_value(f64::from(v) * 100.)
                .child(
                    div()
                        .h_full()
                        .w(relative(v))
                        .rounded(tokens::R_HAIR)
                        .bg(fill_color),
                );
        } else {
            let pulse = div()
                .relative()
                .h_full()
                .w(relative(0.35))
                .rounded(tokens::R_HAIR)
                .bg(fill_color)
                .with_animation(
                    (self.id, "indeterminate"),
                    Animation::new(Duration::from_millis(1400)).repeat(),
                    |el, t| el.left(relative(t * 0.65)),
                );
            bar = bar.relative().child(pulse);
        }

        bar
    }
}

#[derive(IntoElement)]
pub struct Spinner {
    size: Pixels,
    label: SharedString,
}

impl Spinner {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            size: px(14.),
            label: label.into(),
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = cx.theme().colors().icon_accent;
        div()
            .id(SharedString::from(format!("spinner-{}", self.label)))
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .child(
                svg()
                    .path(IconName::LoadCircle.path())
                    .size(self.size)
                    .text_color(color)
                    .with_timed_transformation(TimedTransformation::rotation(
                        tokens::DUR_SPIN,
                        Transformation::default(),
                    )),
            )
    }
}

#[derive(IntoElement)]
pub struct Skeleton {
    id: ElementId,
    width: DefiniteLength,
    height: Pixels,
}

impl Skeleton {
    pub fn new(id: impl Into<ElementId>, width: impl Into<DefiniteLength>, height: Pixels) -> Self {
        Self {
            id: id.into(),
            width: width.into(),
            height,
        }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let bg = cx.theme().status().hint_background;
        let block = div()
            .w(self.width)
            .h(self.height)
            .rounded(tokens::R_HAIR)
            .bg(bg);
        motion::pulse(block, self.id, motion::SKELETON_PERIOD, 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_progress_clamps_values() {
        assert_eq!(Progress::new("p", 1.7, "x").clamped(), Some(1.0));
        assert_eq!(Progress::new("p", -1.0, "x").clamped(), Some(0.0));
        assert_eq!(Progress::indeterminate("p", "x").clamped(), None);
        assert_eq!(Progress::new("p", f32::NAN, "x").clamped(), Some(0.0));
    }
}
