//! Sizes, spacing and colours the popups share, so a look change is one edit here.
//! Every colour comes from the theme, so light themes get light popups.

use gpui::{App, Hsla, Pixels, Rems, px, rems};
use theme::ActiveTheme;

/// The popups' title band and footer: the theme's surface, one step off the list.
pub(crate) fn popup_band(cx: &App) -> Hsla {
    cx.theme().colors().surface_background
}

/// The card's own background (`elevation_3`): what the result rows and icons are drawn on.
pub(crate) fn popup_surface(cx: &App) -> Hsla {
    cx.theme().colors().elevated_surface_background
}

/// Header and footer heights.
pub(crate) const HEADER_HEIGHT: Rems = rems(2.75);
pub(crate) const FOOTER_HEIGHT: Rems = rems(3.);
/// The side padding of every band and row, and the gap between header controls.
pub(crate) const PADDING: Rems = rems(1.);
pub(crate) const HEADER_GAP: Rems = rems(0.75);

/// A result row, and how many the list shows before it scrolls.
pub(crate) const ROW_HEIGHT: f32 = 26.;
pub(crate) const VISIBLE_ROWS: f32 = 7.;
/// About nine lines of the preview's code. The splitter changes it, within the
/// least the preview keeps and the result rows the list keeps.
pub(crate) const PREVIEW_HEIGHT: f32 = 210.;
pub(crate) const MIN_PREVIEW_HEIGHT: f32 = 80.;
pub(crate) const MIN_LIST_ROWS: f32 = 3.;
/// The splitter's hit area, a thin line between the list and the preview.
pub(crate) const SPLITTER_HEIGHT: f32 = 5.;

/// The small boxes (mask, directory, replace) and the search box.
pub(crate) const FIELD_HEIGHT: Pixels = px(30.);
pub(crate) const SEARCH_BOX_HEIGHT: Pixels = px(36.);
pub(crate) const MASK_WIDTH: Rems = rems(10.);

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, hsla};

    /// A light theme's popups must be light: the band and footer follow the theme's
    /// surface, not a fixed dark value.
    #[gpui::test]
    fn popup_band_follows_the_theme(cx: &mut TestAppContext) {
        cx.update(|cx| {
            theme::init(theme::LoadThemes::JustBase, cx);
            let mut light = (*cx.theme().clone()).clone();
            light.styles.colors.surface_background = hsla(0., 0., 0.97, 1.);
            theme::GlobalTheme::update_theme(cx, std::sync::Arc::new(light));
            assert_eq!(popup_band(cx), hsla(0., 0., 0.97, 1.));
        });
    }
}
