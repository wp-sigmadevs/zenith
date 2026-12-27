---
name: gpui-custom-row-facts
description: What custom rows and buttons lose when they replace ListItem or ButtonLike, and how to size name plus location rows
metadata:
  type: project
---

- `ButtonLike` prevents the default on mouse down; a plain `div` does not, so a click moves the focus. Add `on_mouse_down` with `window.prevent_default()` when the old control had it. `ListItem` rows never had it.
- Set `aria_toggled` or `aria_expanded`, role and label again by hand.
- Footer buttons of a popup need `.key_context(DIALOG_CONTEXT)` for Tab, and a handler for `menu::SecondaryConfirm` (cmd-enter).
- Name plus location: truncate the file name, keep `:line` in a `flex_none` child, give the name a minimum width. Test the bounds at the panel's default width with a long file name.
- `bg_ring_for` can equal the panel background: use `border_variant` for separators.
- Row state such as "busy" is stored by identity (worktree id, path), never by index.

**Why:** each point was a review finding in the board batch of 2026-12-27 (nav bar, switcher, Recover, WordPress, Problems, TODO).
**How to apply:** check this list whenever a shared component is replaced to match a board. See [[gpui-picker-close-facts]].
