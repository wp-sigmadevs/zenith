---
name: gpui-name-badge-flex-facts
description: Flex rule for a row where a name wins over wrapping badges, and traps when testing row tooltips and long output (2027-01-01)
metadata:
  type: reference
---

- "Name first, badges get the rest": ONE box holds name, group and badges, and only that box has the floor (`min_w(relative(0.35))`). A floor on the name box reserves room for short names and hides badges (the 2026-12-31 bug). Inside: name `min_w_0` (shrink 1); group `flex_1 min_w_0 overflow_hidden` with its gap as inner padding (left-over only); badges `flex_shrink(1_000_000_000.) min_w_0`, plus `flex_grow(1.)` when there is no group.
- A shrink ratio of 1000:1 still takes 0.01-0.04 px from the name, and gpui then cuts it with an ellipsis. Rounded `debug_bounds` cannot see it: read the drawn text (`a_short_name_is_not_cut_while_the_badges_shrink`, nextjs_panel.rs). See [[gpui-painted-text-and-panel-title-facts]].
- Row tooltips in tests: `ZTooltip` sets debug selector `zenith-tooltip-{title}`; move the mouse, advance the clock 1 s, `run_until_parked`, draw. `ToolFooter::warning` draws `zenith-footer-warning`.
- A width test with one badge can pass before the fix: give the row every badge and RUNS ON.
- Tool output gets elided: write panic lines to a file with a script, then Read it.
