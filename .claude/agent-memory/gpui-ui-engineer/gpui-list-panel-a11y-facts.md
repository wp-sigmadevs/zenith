---
name: gpui-list-panel-a11y-facts
description: Keyboard and screen-reader pattern of the Problems, TODO, WordPress, Laravel and Next.js panels, and how their tests read labels
metadata:
  type: project
---

- One Tab stop for the list: the container has the focus (`track_focus`, role Tree, a label, an inset focus ring) and the selected row calls `aria_active_descendant()`. Then a screen reader speaks the row, not only "list".
- Status text ("Found 3 items", "No items match") needs `Role::Status` and an `aria_label`, or it is never spoken.
- Row labels are built by one function and tested as whole literal strings. Do not repeat a part: a file at the project root is still spoken "a.txt, a.txt, 2 items" (open on 2026-12-29).
- Escape in a panel without the `menu` crate: `cx.build_action("menu::Cancel", None)` with `on_boxed_action`.
- Columns that depend on the panel's width use `container_query`, not the window's width: a side dock is 240 to 360 px wide.
- Tests: panels in a dock are cached, so call `window.refresh()` before drawing, then read the accessibility tree. Send the key-up event after `simulate_keystrokes` as well, as the `press` helpers do.
- Open on 2026-12-29: in the TODO test the author menu is still in the tree after Escape (`escape_hands_the_keyboard_to_the_editor`). Cause unknown; do not copy that pattern as proven.

**Why:** accessibility and code reviews of the board batch (2026-12-29) returned these points for more than one panel.
**How to apply:** start a new list panel from this list. None of it has been checked with VoiceOver in the running app. See [[gpui-custom-row-facts]].
