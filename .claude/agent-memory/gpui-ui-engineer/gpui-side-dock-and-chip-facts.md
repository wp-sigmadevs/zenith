---
name: gpui-side-dock-and-chip-facts
description: What a production build showed at 240 and 360 px side docks and in One Light - wrapping toolbars, segmented width, chip mark contrast
metadata:
  type: project
---

Seen in the build of `92b3311db4` (2026-12-30); the TODO, Problems and chip fixes were built on 2026-12-31 (`cd12f42da5`).

- `overflow_x_scroll` toolbar rows (`zenith_todo.rs` ~2657, ~2851) hide controls in a side dock with no hint. Wrap them as Problems does (`zenith_problems.rs:1584`).
- Wrapping alone is not enough at 240 px: the Scope `Segmented` is about 285 px wide and has to wrap too (`choice.rs:355`, also used by zenith_search).
- `ToolSwitch` marks take the theme colour as it is. One Light's `error_border` on a pressed chip is 1.07:1 (computed). Pass marks through `tokens::readable_on_min` with the composited fill.
- From reading: `tool_skeleton(id, &[])` draws an empty box that keeps asking for frames; two `ZBanner`s with the same text share an id.

Seen in the build of `917f338bef` (2026-12-31), fixed in `1bd3443d9d` and `cbaa9236af`:

- Badges in a shrinking `overflow_hidden` row are cut in half ("PATT") or vanish (PAGE). Use one wrapping container of one badge's height with a zero-width first item; `flex_row_reverse` keeps the rightmost longest.
- Table columns that shrink together become stubs ("a...", "Pro..."). Give the least important one a 1000 times larger `flex_shrink`, and hide its text below 64 px.
- Test each badge as whole or absent against its container's bounds; `debug_bounds` also reports clipped children.

**Why:** green tests and dark bottom-dock screenshots showed none of this.
**How to apply:** every panel that can dock at the side: check 240 and 360 px, in light too. See [[gpui-list-panel-a11y-facts]].
