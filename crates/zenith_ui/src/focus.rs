use gpui::{App, FocusHandle, InteractiveElement, Pixels, Styled, Window, px};
use theme::ActiveTheme as _;

use crate::tokens;

gpui::actions!(
    zenith_ui,
    [
        /// Moves focus to the next control of a Zenith dialog (Tab).
        FocusNextControl,
        /// Moves focus to the previous control of a Zenith dialog (Shift-Tab).
        FocusPreviousControl,
        /// Focuses the filter field of a Zenith tool window.
        FocusFilter
    ]
);

/// Key context of `DialogFrame`; `assets/keymaps/zenith.json` binds Tab and Shift-Tab in it.
pub const DIALOG_CONTEXT: &str = "ZenithDialog";

/// Tab / Shift-Tab inside `container`; a step that leaves it wraps to the first control
/// (forward) or the last one (backward).
pub fn move_focus(container: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
    if forward {
        window.focus_next(cx);
    } else {
        window.focus_prev(cx);
    }
    if container.contains_focused(window, cx) {
        return;
    }
    container.focus(window, cx);
    window.focus_next(cx);
    if !forward {
        // Walks forward to the last control; a dialog has far fewer than 256 controls.
        for _ in 0..256 {
            window.focus_next(cx);
            if !container.contains_focused(window, cx) {
                window.focus_prev(cx);
                break;
            }
        }
    }
}

/// The theme's focus colour, lightened or darkened until it is 3:1 on the page (WCAG 1.4.11).
pub fn ring_accent(colors: &theme::ThemeColors) -> gpui::Hsla {
    tokens::readable_on_min(
        colors.border_focused,
        colors.background,
        tokens::MIN_ICON_CONTRAST,
    )
}

pub trait FocusRingExt: InteractiveElement + Styled + Sized {
    /// Board 54 ring: 2 px (3 px high contrast), 1 px outside, radius + 1. Takes no layout
    /// space. Call on the focusable outer element; draw the control in a child.
    fn focus_ring(self, radius: Pixels, cx: &App) -> Self {
        let w = if tokens::is_high_contrast(cx) { 3. } else { 2. };
        let colors = cx.theme().colors();
        let accent = ring_accent(colors);
        let this = self
            .p(px(1.))
            .m(px(-(1. + w)))
            .rounded(radius + px(1. + w))
            .border_color(colors.border_transparent);
        let this = if w > 2. {
            this.border_3()
        } else {
            this.border_2()
        };
        this.focus_visible(move |s| s.border_color(accent))
    }

    /// Inset ring for tabs, segmented items and rows (board 54: "inset -2 px").
    fn focus_ring_inset(self, cx: &App) -> Self {
        let w = tokens::focus_ring_width(cx);
        let accent = ring_accent(cx.theme().colors());
        self.focus_visible(move |s| {
            s.shadow(vec![
                gpui::BoxShadow::new(px(0.), px(0.), accent)
                    .spread_radius(w)
                    .inset(),
            ])
        })
    }
}

impl<E: InteractiveElement + Styled> FocusRingExt for E {}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Focusable, IntoElement, ParentElement, Render, div};

    #[test]
    fn test_ring_accent_is_three_to_one_on_the_page() {
        let mut colors = theme::ThemeColors::dark();
        colors.background = tokens::rgb(0x2b2d30);
        // The stock Driftwood ring (#2e4d89) is about 1.6:1 on the page.
        colors.border_focused = tokens::rgb(0x2e4d89);
        assert!(tokens::contrast(colors.border_focused, colors.background) < 3.);
        assert!(tokens::contrast(ring_accent(&colors), colors.background) >= 3.);
        // The shipped overrides already pass untouched.
        for (ring, page) in [(0x538af9, 0x2b2d30), (0x4f56c9, 0xdcdcdd)] {
            let (ring, page) = (tokens::rgb(ring), tokens::rgb(page));
            assert!(tokens::contrast(ring, page) >= 3., "{ring:?} on {page:?}");
        }
    }

    struct Probe {
        dialog: FocusHandle,
        items: [FocusHandle; 3],
        outside: FocusHandle,
    }

    impl Probe {
        fn new(cx: &mut Context<Self>) -> Self {
            Self {
                dialog: cx.focus_handle(),
                items: [
                    cx.focus_handle().tab_stop(true),
                    cx.focus_handle().tab_stop(true),
                    cx.focus_handle().tab_stop(true),
                ],
                outside: cx.focus_handle().tab_stop(true),
            }
        }
    }

    impl Focusable for Probe {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.dialog.clone()
        }
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let dialog_handle = self.dialog.clone();
            div()
                .child(
                    div()
                        .key_context(DIALOG_CONTEXT)
                        .tab_group()
                        .track_focus(&self.dialog)
                        .on_action({
                            let h = dialog_handle.clone();
                            move |_: &FocusNextControl, window, cx| move_focus(&h, true, window, cx)
                        })
                        .on_action(move |_: &FocusPreviousControl, window, cx| {
                            move_focus(&dialog_handle, false, window, cx)
                        })
                        .child(div().id("c0").track_focus(&self.items[0]).tab_index(0))
                        .child(div().id("c1").track_focus(&self.items[1]).tab_index(1))
                        .child(div().id("c2").track_focus(&self.items[2]).tab_index(2)),
                )
                .child(div().id("outside").track_focus(&self.outside).tab_index(0))
        }
    }

    #[gpui::test]
    fn test_tab_wraps_inside_dialog_context(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (view, cx) = cx.add_window_view(|_, cx| Probe::new(cx));
        cx.run_until_parked();

        cx.update(|window, app| {
            let target = view.read(app).items[2].clone();
            target.focus(window, app);
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("tab");
        cx.update(|window, app| {
            let p = view.read(app);
            assert!(p.items[0].is_focused(window));
            assert!(!p.outside.is_focused(window));
        });

        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, app| {
            let p = view.read(app);
            assert!(p.items[2].is_focused(window));
            assert!(!p.outside.is_focused(window));
        });
    }
}
