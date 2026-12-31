---
name: gpui-painted-text-and-panel-title-facts
description: Test what text is painted (truncation end) with a recording text system; a zenith_panel_title entry also adds a side-dock header (2026-12-31)
metadata:
  type: reference
---

- Which end a label is cut at: wrap `gpui::NoopTextSystem::new()` in a `PlatformTextSystem` that records `layout_line` text, render under `gpui::HeadlessAppContext::new(arc)`, look for lines with an ellipsis. See `a_narrow_action_is_cut_at_its_start` (laravel_panel.rs).
- `workspace::dock::zenith_panel_title` also draws a `ToolWindowHeader` in side docks under `RailsActive` (dock.rs ~1878). WordPress, Laravel and Next.js draw their own header there, so naming them stacks two (probed 2026-12-31). Next.js test `the_header_has_the_options_menu_and_goes_in_the_bottom_dock` pins the panel's own.
- Badges on `tool_row`: `Badge::on_row(selected)`, `tokens::readable_on_row`.

Drawn text colour (@ gpui ae352876, 2026-12-31): `painted_quads()` has no glyph/sprite colour. Test a badge's ink through `zenith_ui::badge_ink(label, ink)` used as `debug_selector` (no-op outside test builds), then `cx.debug_bounds(Box::leak(..))`. Force a visible change with a mid-grey `ghost_element_selected` and a transparent status background, else the adjusted colour equals the plain one.
