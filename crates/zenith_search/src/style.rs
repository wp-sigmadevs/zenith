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

/// Find in Files' header (44 px) and the footer it shares with Usages (34 px).
pub(crate) const HEADER_HEIGHT: Rems = rems(2.75);
pub(crate) const FOOTER_HEIGHT: Rems = rems(2.125);
/// The side padding of every band and row.
pub(crate) const PADDING: Rems = rems(1.);

/// A result row, and how many the list shows before it scrolls.
pub(crate) const ROW_HEIGHT: f32 = 24.;
pub(crate) const VISIBLE_ROWS: f32 = 7.;
/// About nine lines of the preview's code. The splitter changes it, within the
/// least the preview keeps and the result rows the list keeps.
pub(crate) const PREVIEW_HEIGHT: f32 = 214.;
pub(crate) const MIN_PREVIEW_HEIGHT: f32 = 80.;
pub(crate) const MIN_LIST_ROWS: f32 = 3.;
/// The splitter bar between the list and the preview, and the taller area that drags it.
pub(crate) const SPLITTER_HEIGHT: f32 = 12.;
pub(crate) const SPLITTER_HIT_HEIGHT: f32 = 24.;

/// The Usages popup (boards 67, 72): its header, rows and side padding.
pub(crate) const USAGES_HEADER_HEIGHT: Rems = rems(2.5);
pub(crate) const USAGES_ROW_HEIGHT: f32 = 28.;
pub(crate) const USAGES_PADDING: Rems = rems(0.75);

/// Find in Files' rows (board 17): the Find field is 34 px in a 44 px row, every other field
/// 32 px in a 40 px row; the label column is 74 px.
pub(crate) const FIND_QUERY_HEIGHT: Pixels = px(34.);
pub(crate) const FIND_QUERY_ROW_HEIGHT: Pixels = px(44.);
pub(crate) const FIND_ROW_HEIGHT: Pixels = px(40.);
pub(crate) const FIND_FIELD_HEIGHT: Pixels = px(32.);
pub(crate) const FIND_LABEL_WIDTH: Pixels = px(74.);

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
