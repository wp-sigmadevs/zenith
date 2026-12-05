---
name: gpui-owner-review-fixes-facts
description: 2026-12-05 owner-review fixes: About auto height + test platform resize, shadow_popup token, php toasts, rail hover pill (zenith_about/ui/php_tools/rails)
metadata:
  type: reference
---

- Test platform `Window::resize` only edits bounds, never calls the window back: tests must `simulate_resize` to the size the code asked for (About keeps `wanted_height`; `follow_resize` in window.rs tests).
- `--bg-ring` = `colors().border` (UI-00-01-NAMES.md); the board's status wells use it, not `element_background`.
- Board HTML sources sit next to the PNGs (`project-docs/mockups/claude-design-v3/**.html`): read the CSS, don't eyeball.
- `MessageNotification::zenith` + `new_from_builder` + `.show_suppress_button(false)` give the board toast (shift shows a Minimize icon otherwise). `zenith_php_tools/src/toasts.rs`.
- One popup shadow: `zenith_ui::tokens::shadow_popup()`; `.elevation_3(cx)` users append `.shadow(...)`.
- Rail pill: `zenith_rail_wash(item, name, active, cx)` in `workspace/src/dock.rs`; closed items debug id `zenith-rail-item-{name}`.
- Auto-mode classifier denied a python heredoc that edited dock.rs; the same edits via the Edit tool went through.
