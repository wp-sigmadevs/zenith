---
name: gpui-trust-via-chip-facts
description: Trusted via chip + Revoke popover (UI-09 9.3b iii) - shared popover_shell, label-wrap test for truncate, two-button tab order unobservable, sabotage harness traps (zenith_title_bar, fork 71295486af)
metadata:
  type: project
---

- `popover_shell<V: EventEmitter<DismissEvent>>(id, selector, label, focus, window, cx) -> Stateful<Div>` in restricted.rs is the shared 340 px dialog frame; both popovers use it.
- `Slot` is no longer Copy; `Via(TrustSource)` last in order. Chip copy lives in `ViaCopy::new(folder)`.
- A bounded-width chip hides a missing `.truncate()` (max_w + overflow_hidden still clamp the chip). Detect it with a debug_selector on the text wrapper and a folder name WITH spaces: untruncated text wraps and the wrapper becomes taller than the chip.
- With two buttons the Tab order and its reverse are indistinguishable; sabotage `tab_index(-1)` on one button instead.
- `util::paths::home_dir()` (no `paths` dev-dep in zenith_title_bar); needs `db::AppDatabase::test_new()` set BEFORE `AppState::test` for a confirmed revoke.
- Sabotage script: `open(path,'w').write(f(s))` truncates before f runs; evaluate f first. Scratch copy at gpui-ui/sab93b3.py in the session scratchpad.
- R1: keyboard users reach the title bar with F6 (`workspace::FocusNextPart`), NOT Tab: Tab from the editor is swallowed (`editor::Tab`/`menu::SelectNext`). Tests: focus editor, loop `f6` until `window.focused == chip`.
- A PopoverMenu whose trigger leaves the tree on the next frame loses its popover: a stale-click test on a "vanished" state cannot be written; use `remove_worktree` (chip stays, label changes, popover persists, same element id) for changed-folder tests.
- A detached `cx.focus_handle()` cannot hold focus in tests; use a tiny view with `.track_focus` set as `set_titlebar_item`, then `window.draw`. `workspace.focus_handle` focus forwards to the centre pane (useless as "elsewhere").
- `ZButton::tab_index` always makes a tab stop (negative sorts first); a 2-button popover cannot distinguish tab orders; sabotage the `FocusNextControl` handler instead.
- `trusted_via::source` is per worktree: a project with one covered and one restricted root still returns Some; the chip is hidden only by slot order.
- Upstream sabotage (project crate `is_single_file` in `trusted_via`) works through the harness with an absolute path; rebuild is ~2 min, restore with sha + utime.
