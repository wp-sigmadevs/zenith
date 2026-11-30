//! The Zenith mark: white glyph on the brand gradient tile (boards Main, 12).

use ui::{Vector, VectorName, prelude::*};

use crate::tokens as T;

#[derive(IntoElement)]
pub struct LogoMark {
    size: f32,
}

impl LogoMark {
    /// `size` in px: 22 in the title bar, 56 on the empty editor.
    pub fn new(size: f32) -> Self {
        Self { size }
    }
}

impl RenderOnce for LogoMark {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .size(px(self.size))
            // Board: rx 5 on a 24 px tile.
            .rounded(px(self.size * 5. / 24.))
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::linear_gradient(
                180.,
                gpui::linear_color_stop(T::rgb(T::LOGO_DEEP), 0.),
                gpui::linear_color_stop(T::rgb(T::AGENT), 1.),
            ))
            .child(
                Vector::square(VectorName::ZedLogo, rems_from_px(self.size * 0.7))
                    .color(Color::Custom(gpui::white())),
            )
    }
}
