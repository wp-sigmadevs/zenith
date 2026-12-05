---
name: gpui-rail-php-toast-facts
description: Rail pressed-tile cause, rail pill gap maths, PHP modal on AlertDialog, ping-pong progress thumb (workspace/dock.rs, zenith_php_tools, zenith_ui/progress; 2026-12-05)
metadata:
  type: reference
---

- Pressed tile on a rail icon = `ButtonLike`'s `.active(|a| a.bg(active_background))`; default `style.active().background` is `element_active` even for `OutlinedCustom(transparent)`. Fix is `IconButton::active_background(transparent_black())` next to `hover_background` (dock.rs `zenith_rail_*_button`).
- Test for painted fills: `window.painted_quads()` (test-support) after `simulate_mouse_down` + `window.refresh()` + `window.draw(cx).clear(cx)`; filter quads whose origin is inside the pill's `debug_bounds` and whose width != pill width. Existing pattern in `zenith_rails.rs` tests.
- Rail pill hangs 2 px above and 4 px below its layout box (negative margins), so a layout gap of 4 gave pills overlapping by 2 px. Layout gap = pad_top + pad_bottom + visible gap (`zenith_rail_item_gap()`, 10 px for a 4 px visible gap, board `.rail{gap:4px}`).
- A second test panel type needs its own struct (persistent_name is a static fn): macro `rail_panel!` in the zenith_rails tests.
- `ZButton` handles `menu::Confirm` itself when focused (Enter presses that button); old `ui::Button` let Enter bubble to the dialog root.
- `AlertDialog` (`.wide()`, `.icon()`, `.child()` body, `.footer()` items right-aligned, no left footer slot) tracks the host's focus handle; host root is a plain `div().on_action(..)`; a modal also needs `ModalView::fade_out_background -> true` and `vertically_centered -> true`. Its `ZenithDialog` context is deeper than a wrapper's own, so zenith_ui's Tab handler wins; PhpModal's own Tab actions are unused there (still used by status_view).
- `gpui::bounce(gpui::ease_in_out)` is a ready ping-pong easing (0 -> 1 -> 0, zero slope at ends). `with_animation` respects `App::reduce_motion`: repeating animations render their start state (t = 0). Tests: `cx.executor().advance_clock(..)` then `window.draw`.
