use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, DefiniteLength, ElementId, Pixels, Role,
    SharedString, TimedTransformation, Transformation, relative, svg,
};
use ui::prelude::*;

use crate::{Tone, motion, tokens};

/// One left-to-right-and-back trip of the indeterminate bar's thumb.
pub const SWEEP_PERIOD: Duration = Duration::from_millis(2000);

/// The indeterminate thumb's share of the track.
const PULSE_WIDTH: f32 = 0.35;

/// Where the indeterminate thumb is at cycle phase `t` (0..=1): 0 = at the left end, 1 = at the
/// right end. It goes right, then back left, each leg eased in and out, so it stops smoothly at
/// both ends and the cycle's loop point (`sweep(0) == sweep(1) == 0`) has no jump. With reduced
/// motion the animation shows its start state: the thumb at the left.
pub fn sweep(t: f32) -> f32 {
    gpui::bounce(gpui::ease_in_out)(t)
}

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
                .debug_selector(|| "zenith-progress-thumb".into())
                .relative()
                .h_full()
                .w(relative(PULSE_WIDTH))
                .rounded(tokens::R_HAIR)
                .bg(fill_color)
                .with_animation(
                    (self.id, "indeterminate"),
                    Animation::new(SWEEP_PERIOD).repeat().with_easing(sweep),
                    |el, pos| el.left(relative(pos * (1. - PULSE_WIDTH))),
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

/// The grey rows of a tool window that is still reading (boards 27 to 29): per name width one
/// row of a badge, a name and a count. They pulse as one and are not in the accessibility tree.
pub fn tool_skeleton(id: impl Into<ElementId>, widths: &[Pixels]) -> AnyElement {
    ToolSkeleton {
        id: id.into(),
        widths: widths.to_vec(),
    }
    .into_any_element()
}

#[derive(IntoElement)]
struct ToolSkeleton {
    id: ElementId,
    widths: Vec<Pixels>,
}

impl RenderOnce for ToolSkeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let bg = tokens::bg_field(cx);
        let block = move |width: Pixels, height: f32| {
            div().w(width).h(px(height)).rounded(tokens::R_BADGE).bg(bg)
        };
        let rows = self.widths.into_iter().map(|name| {
            h_flex()
                .debug_selector(|| "zenith-skeleton-row".into())
                .w_full()
                .gap(px(10.))
                .child(
                    block(px(18.), 14.)
                        .debug_selector(|| "zenith-skeleton-badge".into())
                        .flex_none(),
                )
                // Only the name gives way in a narrow panel.
                .child(
                    block(name, 10.)
                        .debug_selector(|| "zenith-skeleton-name".into())
                        .flex_shrink(1.)
                        .min_w_0(),
                )
                .child(div().flex_1())
                .child(
                    block(px(22.), 10.)
                        .debug_selector(|| "zenith-skeleton-count".into())
                        .flex_none(),
                )
        });
        let list = v_flex()
            .w_full()
            .py(px(8.))
            .px(px(14.))
            .gap(px(14.))
            .children(rows);
        motion::pulse(list, self.id, motion::SKELETON_PERIOD, 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rows {
        width: f32,
    }

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rows = tool_skeleton("rows", &[px(170.)]);
            let slot = div().w(px(self.width)).debug_selector(|| "skeleton".into());
            div().child(slot.child(rows))
        }
    }

    #[gpui::test]
    fn test_tool_skeleton_row_is_the_boards(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Rows { width: 300. });
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let host = bounds("skeleton");
        let badge = bounds("zenith-skeleton-badge");
        let name = bounds("zenith-skeleton-name");
        let count = bounds("zenith-skeleton-count");
        assert_eq!(badge.size, gpui::size(px(18.), px(14.)));
        assert_eq!(name.size, gpui::size(px(170.), px(10.)));
        assert_eq!(count.size, gpui::size(px(22.), px(10.)));
        assert_eq!(badge.left() - host.left(), px(14.));
        assert_eq!(badge.top() - host.top(), px(8.));
        assert_eq!(name.left() - badge.right(), px(10.));
        assert_eq!(host.right() - count.right(), px(14.));
        // 8 above, one 14 px row, 8 below.
        assert_eq!(host.size.height, px(30.));
    }

    #[gpui::test]
    fn test_tool_skeleton_stays_inside_a_narrow_panel(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Rows { width: 200. });
        cx.run_until_parked();
        let mut bounds = |name: &'static str| cx.debug_bounds(name).expect(name);
        let host = bounds("skeleton");
        let count = bounds("zenith-skeleton-count");
        assert_eq!(count.size.width, px(22.));
        assert_eq!(host.right() - count.right(), px(14.));
        assert!(bounds("zenith-skeleton-name").size.width < px(170.));
    }

    struct TwoRows;

    impl Render for TwoRows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let slot = div().w(px(300.)).debug_selector(|| "two-rows".into());
            div().child(slot.child(tool_skeleton("rows", &[px(170.), px(120.)])))
        }
    }

    #[gpui::test]
    fn test_tool_skeleton_rows_are_14_px_apart(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| TwoRows);
        cx.run_until_parked();
        let host = cx.debug_bounds("two-rows").expect("two-rows");
        // 8 above, two 14 px rows with 14 px between them, 8 below.
        assert_eq!(host.size.height, px(58.));
    }

    #[test]
    fn test_sweep_goes_right_then_left_without_a_jump() {
        // Loop point and turnaround: both ends meet their neighbours.
        assert_eq!(sweep(0.), 0.);
        assert_eq!(sweep(1.), 0.);
        assert_eq!(sweep(0.5), 1.);
        // No step anywhere, including either side of the turnaround and the loop point.
        let n = 2000;
        let mut prev = sweep(0.);
        let mut max_step: f32 = 0.;
        for i in 1..=n {
            let pos = sweep(i as f32 / n as f32);
            assert!((0. ..=1.).contains(&pos), "{pos}");
            max_step = max_step.max((pos - prev).abs());
            prev = pos;
        }
        assert!(max_step < 0.01, "jump of {max_step}");
        // Right on the way out, left on the way back.
        let out: Vec<f32> = (0..=50).map(|i| sweep(i as f32 / 100.)).collect();
        let back: Vec<f32> = (50..=100).map(|i| sweep(i as f32 / 100.)).collect();
        assert!(out.windows(2).all(|w| w[1] >= w[0]), "outbound goes left");
        assert!(back.windows(2).all(|w| w[1] <= w[0]), "return goes right");
        // Eased: it lingers at the ends and moves fastest in the middle.
        assert!(sweep(0.05) < 0.05 && sweep(0.25) - sweep(0.2) > sweep(0.05) - sweep(0.));
        // Mirror image: the same speed either side of the turnaround.
        assert!((sweep(0.4) - sweep(0.6)).abs() < 1e-6);
    }

    #[test]
    fn test_progress_clamps_values() {
        assert_eq!(Progress::new("p", 1.7, "x").clamped(), Some(1.0));
        assert_eq!(Progress::new("p", -1.0, "x").clamped(), Some(0.0));
        assert_eq!(Progress::indeterminate("p", "x").clamped(), None);
        assert_eq!(Progress::new("p", f32::NAN, "x").clamped(), Some(0.0));
    }
}
