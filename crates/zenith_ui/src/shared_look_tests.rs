use gpui::{AbsoluteLength, Context, IntoElement, Render, Styled, TestAppContext, Window, div, px};
use ui::prelude::*;
use ui::{Switch, ToggleState, tooltip_container};

use crate::tokens;

fn corners(element: &mut Div) -> [Option<AbsoluteLength>; 4] {
    let corners = &element.style().corner_radii;
    [
        corners.top_left,
        corners.top_right,
        corners.bottom_left,
        corners.bottom_right,
    ]
}

#[gpui::test]
fn test_popup_corners_are_the_popover_token(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.update(|cx| {
        let want = [Some(AbsoluteLength::Pixels(tokens::R_POPOVER)); 4];
        assert_eq!(corners(&mut div().elevation_2(cx)), want);
        assert_eq!(corners(&mut div().elevation_2_borderless(cx)), want);
        assert_eq!(corners(&mut div().elevation_3(cx)), want);
    });
}

#[gpui::test]
fn test_tooltip_corner_is_the_control_token(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.update(|cx| {
        let mut seen = None;
        let _ = tooltip_container(cx, |mut element, _| {
            seen = Some(corners(&mut element));
            element
        });
        assert_eq!(seen, Some([Some(AbsoluteLength::Pixels(tokens::R_CTL)); 4]));
    });
}

struct SwitchProbe;

impl Render for SwitchProbe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().flex().items_start().child(
            div()
                .debug_selector(|| "switch".into())
                .child(Switch::new("probe", ToggleState::Selected)),
        )
    }
}

/// The track is 32 by 18; the focus border and its gap add 3 px on each side.
#[gpui::test]
fn test_switch_is_32_by_18(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let (_, cx) = cx.add_window_view(|_, _| SwitchProbe);
    cx.run_until_parked();
    let bounds = cx.debug_bounds("switch").expect("switch drawn");
    assert_eq!(bounds.size, gpui::size(px(38.), px(24.)));
}
