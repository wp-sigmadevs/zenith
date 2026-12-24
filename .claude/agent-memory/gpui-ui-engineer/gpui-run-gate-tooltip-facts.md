---
name: gpui-run-gate-tooltip-facts
description: Hover-testing tooltips in gpui tests (simulate_mouse_move + advance_clock 500 ms), no a11y tree in test platform, first-gate counter test (zenith_title_bar run.rs 9.4 R1)
metadata:
  type: project
---

- Tooltip text is not readable from the frame in tests (Tooltip view private, no debug_selector). Record it inside the closure passed to `.tooltip(...)` (cfg(test) thread_local push); it runs only when the tooltip is really shown, so `simulate_mouse_move(center, None, Modifiers::none())` + `cx.executor().advance_clock(1s)` + `run_until_parked` proves hover-render. Move the mouse away first (+advance) before re-hovering a button.
- Aria labels cannot be read back (no accessibility tree in the test platform): record the value at the `.aria_label(...)` call site.
- A test-only `PAST_FIRST_GATE` Cell in `launch` proves the first trust gate separately from the second one (second gate alone also stops the run, only later).
- Sabotage via a python script with an anchored substring, cp -p backup, `trap` restore + touch; all 5 sabotages failed at runtime (not compile).
