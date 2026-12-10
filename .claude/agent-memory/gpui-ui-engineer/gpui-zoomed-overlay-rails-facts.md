---
name: gpui-zoomed-overlay-rails-facts
description: Zoomed panel overlay ignored rail padding (absolute child), fix + test recipe; rail click while zoomed (workspace.rs render, 2026-12-06)
metadata:
  type: reference
---

- Root cause of "zoomed terminal under the rails": the zoomed overlay in `Workspace::render` is `absolute().inset_0()` inside a container that has `.px(RAIL_WIDTH)`; taffy absolute children ignore the parent's padding, so the overlay covered the rail columns (and the tab-bar-end buttons, hence only "+" showed). Fix: `.left(RAIL_WIDTH).right(RAIL_WIDTH)` when `self.rails.is_some()`; the zoomed_padding gap (`_2`) becomes `RAIL_WIDTH + window.rem_size() * 0.5` on the padded sides.
- Overlay has `debug_selector("zenith-zoomed-overlay")`; zoom `IconButton` in terminal tab-bar-end is wrapped in `div().debug_selector("terminal-zoom-toggle")` (IconButton has no selector hook).
- Test recipe: `workspace.set_rails(AnyView, AnyView, cx)` with probe views that draw a RAIL_WIDTH-wide div with debug_selector; TestPanel + `cx.emit(PanelEvent::ZoomIn)` zooms (workspace tests); terminal: `TerminalPanel::new` + `add_panel` + `toggle_dock(Bottom)` + `add_terminal_shell` + `cx.dispatch_action(workspace::ToggleZoom)` then `simulate_resize`, `simulate_click(button.center())`.
- Rail click on the Terminal item while zoomed + focused = `toggle_panel_focus` -> `close_panel` (close_panel_on_toggle), i.e. the dock hides; stock behaviour, not changed.
- `rustfmt --check --edition 2024 <file>` on workspace.rs is safe (no stray module hunks for the diff checked); never `cargo fmt -p`.
