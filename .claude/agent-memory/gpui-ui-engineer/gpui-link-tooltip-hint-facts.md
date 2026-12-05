---
name: gpui-link-tooltip-hint-facts
description: ZButton::link plain-text, ZTooltip R_CTL, inset-shadow accent, Enter-hint-follows-focus, Style-inspection radius tests (zenith_ui/about/welcome, 2026-12-05)
metadata:
  type: reference
---

- `ZButton::link` (button.rs) renders a text div, no box/padding/fill; hover = `link_hover(theme)` text colour only; focus ring radius `R_KEY`. Its text has debug selector `{id}-link-text`.
- `ui::Tooltip` uses `rounded_lg()` (font-relative). `zenith_ui::ZTooltip::text(..)` (tooltip.rs) is the drop-in with `R_CTL`; ZButton icon-only and ToolWindow Hide use it. Other upstream tooltips are unchanged (upstream hook would be `tooltip_container` in `crates/ui/src/components/tooltip.rs`).
- Radius tests without rendering: `div().rounded(..).style().corner_radii.top_left == Some(AbsoluteLength::Pixels(..))`; shadows `style().box_shadow`; `border_widths.left`.
- `border_l` + `rounded` draws a differently curved inner edge; board's `inset 3px 0 0` accent = `BoxShadow::new(px(3.), px(0.), c).inset()` (gpui inset shadow follows the element's corners).
- `zenith_ui::button::HintOpacity` is `pub` behind `zenith_ui` feature `test-support` (welcome dev-dep) so other crates can read which hints are drawn (opacity 0 = reserved, hidden).
- `capture_action` on a plain div stops the action before the focused child's `on_action`: used to make Enter on the checkbox choose This Window.
- Shared scratchpad: sabotage script in `scratchpad/gpui-ui-eng/sab.py` (backup-copy + restore in `finally`).
