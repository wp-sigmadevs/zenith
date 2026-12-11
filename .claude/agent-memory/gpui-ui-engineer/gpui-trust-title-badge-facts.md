---
name: gpui-trust-title-badge-facts
description: Title-bar Restricted badge/popover/Trusted chip (UI-09 9.3a) - test host via set_titlebar_item, PopoverMenu focus needs a platform frame, per-store RecentlyTrusted, trigger pattern, sabotage harness (zenith_title_bar, fork 1402a6544f)
metadata:
  type: project
---

- The real `TitleBar` is not in a test workspace. Mount a small host view with `workspace.set_titlebar_item(host.into(), window, cx)` (`workspace.rs:3505`); it renders in the workspace window, so `show_worktree_trust_security_modal(true, window, cx)` gets the right window. In `update_in`, take `cx.weak_entity()` into a local before `cx.new(..)` (E0502).
- `PopoverMenu` focuses its menu through two `on_next_frame` hops that `window.draw` never runs, so after opening in a test the popover is NOT focused. Fix used: `#[cfg(test)] OpenPopover(WeakEntity<..>)` global set in the view's `new`; the test focuses `Focusable::focus_handle(popover)` then draws 3 times. The root's `cx.on_focus` redirect to the first button then fires. Badge focus without activating: `simulate_mouse_down` only (no up).
- `PopoverMenu` closing restores focus to the focus held when it opened (`show_menu`, `popover_menu.rs:~265`): open the badge by Enter (badge focused), Escape returns to the same `window.focused(cx)` handle.
- Anchor: the title-bar badge sits at the LEFT edge, so `Anchor::TopLeft` (plan said TopRight, which grows off-screen to the left).
- Trigger shape for `PopoverMenu::trigger`: `#[derive(IntoElement)]` struct + `Clickable` (`on_click`, `cursor_style`) + `Toggleable` + `RenderOnce`, copied from `zenith_ui::Select` (`field.rs:134`). `Clickable::on_click` takes `impl Fn(&ClickEvent,&mut Window,&mut App)`.
- Chip state: `RecentlyTrusted(HashMap<EntityId, Task<()>>)` global; `observe_new::<Workspace>` + `cx.subscribe(&trust_store, ..)` on the Workspace context (dies with the workspace, no marker global); match `Trusted(store, _)` against THIS workspace's `worktree_store().downgrade()`. Timer via `cx.background_executor().timer(4s)`; test with `advance_clock`. Saved-trusted projects emit no event (tests: `DbTrustedPaths::from_iter([(None, once(path).collect())])` into `trusted_worktrees::init`).
- Contrast: composite `status().warning_background` / `success_background` onto `colors().title_bar_background`, then `T::readable_on`.
- Hook fmt trap: rustfmt splits the one-line upstream hook into 4 lines (still one site). The PostToolUse formatter rewrites new files; Read before editing again.
- Sabotage harness: scratchpad `gpui-ui/sab93.py` (16 specs; backup + restore in `finally` + utime; anchors must occur once in rustfmt-formatted source).
