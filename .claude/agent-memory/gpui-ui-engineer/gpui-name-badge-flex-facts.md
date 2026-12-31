---
name: gpui-name-badge-flex-facts
description: Flex rule for a row where a name wins over wrapping badges, and traps when testing row tooltips and long output (2026-12-31)
metadata:
  type: reference
---

- "Name first, badges get the rest, name grows when there is one badge": name box `flex_grow(1.) flex_shrink(1.) min_w(relative(0.35))` (content basis), wrapping badge box content basis with `flex_shrink(1000.) min_w_0`. A zero-basis `flex_grow` badge box breaks `one_badge_leaves_the_url_the_rest_of_the_row` (the name stops at its own width). See [[gpui-side-dock-and-chip-facts]].
- Row tooltips in tests: `ZTooltip` sets debug selector `zenith-tooltip-{title}`; move the mouse, advance the clock 1 s, `run_until_parked`, draw. `ToolFooter::warning` draws `zenith-footer-warning`.
- A width test with one badge can pass before the fix: give the row every badge and RUNS ON.
- Tool output gets elided: write panic lines to a file with a script, then Read it.
- A label inside one row box cannot give way before a sibling box: `flex_shrink` only ranks siblings. In the Next.js row the group label yields before the name, not before the badges.
