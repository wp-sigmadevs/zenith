---
name: gpui-side-dock-and-chip-facts
description: What a production build showed at 240 and 360 px side docks and in One Light - wrapping toolbars, segmented width, chip mark contrast
metadata:
  type: project
---

Seen in the build of `92b3311db4` (2026-12-30); the fixes are proposed, not built or approved.

- `overflow_x_scroll` toolbar rows (`zenith_todo.rs` ~2657, ~2851) hide controls in a side dock with no hint. Wrap them as Problems does (`zenith_problems.rs:1584`).
- Wrapping alone is not enough at 240 px: the Scope `Segmented` is about 285 px wide and has to wrap too (`choice.rs:355`, also used by zenith_search).
- `ToolSwitch` marks take the theme colour as it is. One Light's `error_border` on a pressed chip is 1.07:1 (computed). Pass marks through `tokens::readable_on_min` with the composited fill.
- From reading: `tool_skeleton(id, &[])` draws an empty box that keeps asking for frames; two `ZBanner`s with the same text share an id.

**Why:** green tests and dark bottom-dock screenshots showed none of this.
**How to apply:** every panel that can dock at the side: check 240 and 360 px, in light too. See [[gpui-list-panel-a11y-facts]].
