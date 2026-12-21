//! One status drawn as an icon: what a feature hands the title bar so the title bar needs no
//! knowledge of the feature (plan UI-56 item 3).
use gpui::{AnyElement, IntoElement as _, SharedString};
use ui::{Color, CommonAnimationExt as _, Icon, IconSize};

/// An icon path, its colour, whether it spins and the words for the screen reader and the tooltip.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusIcon {
    /// An embedded icon, e.g. `icons/zenith_cloud_sync.svg`.
    pub path: SharedString,
    pub color: Color,
    /// One full turn every two seconds.
    pub spin: bool,
    pub label: SharedString,
}

impl StatusIcon {
    pub fn render(&self, size: IconSize) -> AnyElement {
        let icon = Icon::from_path(self.path.clone())
            .size(size)
            .color(self.color);
        if self.spin {
            icon.with_rotate_animation(2).into_any_element()
        } else {
            icon.into_any_element()
        }
    }
}
