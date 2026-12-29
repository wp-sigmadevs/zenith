---
name: gpui-list-panel-a11y-facts
description: Keyboard and screen-reader pattern of the Problems, TODO, WordPress, Laravel and Next.js panels, and how their tests read labels
metadata:
  type: project
---

- One Tab stop for the list: the container has the focus (`track_focus`, role Tree, a label, an inset focus ring) and the selected row calls `aria_active_descendant()`. Then a screen reader speaks the row, not only "list".
- Status text ("Found 3 items", "No items match") needs `Role::Status` and an `aria_label`, or it is never spoken.
- Row labels are built by one function and tested as whole literal strings. Do not repeat a part: a file at the project root says its name once.
- Escape in a panel without the `menu` crate: `cx.build_action("menu::Cancel", None)` with `on_boxed_action`.
- Columns that depend on the panel's width use `container_query`, not the window's width: a side dock is 240 to 360 px wide.
- Tests: panels in a dock are cached, so call `window.refresh()` before drawing, then read the accessibility tree. Send the key-up event after `simulate_keystrokes` as well, as the `press` helpers do.
- A menu takes the focus two frames after it opens. A test that presses Escape earlier finds the menu still in the tree; draw first.
- An action that hides a focused control (the Laravel chips go with the Routes tab) must move the focus itself. The workspace gives lost focus back to the panel after a direct key, but not from the command palette: the palette refocuses the control, closes and runs the action before the next draw, and the keyboard lands in the editor. Test both ways; `show_views_from_the_palette_leaves_a_chip_for_the_list` shows how.

**Why:** accessibility and code reviews of the board batch (2026-12-29) returned these points for more than one panel.
**How to apply:** start a new list panel from this list. None of it has been checked with VoiceOver in the running app. See [[gpui-custom-row-facts]].
