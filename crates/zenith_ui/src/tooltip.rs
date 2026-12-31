//! The tooltip chip of Zenith controls. Upstream's `ui::Tooltip` rounds with `rounded_lg()`
//! (a size that follows the UI font), which sat next to a 6 px button as a different corner.
//! This one takes the corner from the tokens: the same `R_CTL` as the control that raised it.

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Styled, Window};
use theme::ActiveTheme as _;
use ui::prelude::*;

use crate::tokens;

pub struct ZTooltip {
    title: SharedString,
}

impl ZTooltip {
    /// `.tooltip(ZTooltip::text("Close"))`, a drop-in for `ui::Tooltip::text`.
    pub fn text(title: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let title = title.into();
        move |_, cx| {
            cx.new(|_| Self {
                title: title.clone(),
            })
            .into()
        }
    }
}

/// The chip's frame: surface, border, shadow and the `R_CTL` corner.
fn chip<E: Styled>(chip: E, cx: &App) -> E {
    let colors = cx.theme().colors();
    chip.bg(colors.elevated_surface_background)
        .rounded(tokens::R_CTL)
        .border_1()
        .border_color(colors.border_variant)
        .shadow(tokens::shadow_popup())
}

impl Render for ZTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui_font = theme::theme_settings(cx).ui_font(cx).clone();
        // The outer padding keeps the chip off the pointer, as upstream's does.
        let title = self.title.clone();
        div().pl_2().pt_2p5().child(
            chip(v_flex(), cx)
                // Lets a test see which tooltip is up.
                .debug_selector(move || format!("zenith-tooltip-{title}"))
                .font(ui_font)
                .text_size(tokens::FS_BASE)
                .text_color(cx.theme().colors().text)
                .py_1()
                .px_2()
                .child(div().max_w_72().child(self.title.clone())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AbsoluteLength;

    #[gpui::test]
    fn test_chip_corner_is_the_button_corner(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            let mut frame = chip(div(), cx);
            let radii = &frame.style().corner_radii;
            let want = Some(AbsoluteLength::Pixels(tokens::R_CTL));
            assert_eq!(radii.top_left, want);
            assert_eq!(radii.top_right, want);
            assert_eq!(radii.bottom_left, want);
            assert_eq!(radii.bottom_right, want);
        });
    }
}
