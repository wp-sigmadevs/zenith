---
name: gpui-trust-banner-facts
description: Restricted Mode banner + status badge (UI-09 9.2) - trust-store reads, removal emits no trust event, project re-exports, test rem trap, sabotage harness (zenith_trust, fork f3a3108cd3)
metadata:
  type: project
---

- State source: `TrustedWorktrees::has_restricted_worktrees(&Entity<WorktreeStore>, cx)` (`crates/project/src/trusted_worktrees.rs:157`). It checks the restricted set AND that the worktree still exists, so removing the last restricted worktree changes the answer with NO trust event: also subscribe to the `WorktreeStore` (only `WorktreeAdded | WorktreeRemoved | WorktreeReleased` change it; `WorktreeUpdatedEntries` fires on every file change).
- `project::WorktreeStore` / `WorktreeStoreEvent` are private re-exports: import `project::worktree_store::{WorktreeStore, WorktreeStoreEvent}`. `TrustedWorktreesEvent::Restricted` is emitted only the first time a worktree is found untrusted (and by `restrict()`), so it is safe to clear a "dismissed" flag on it.
- Toolbar item recipe (copy of `zenith_external_libraries/src/banner.rs`): `observe_new` + `PaneAdded`, `toolbar.add_item(cx.new(..))`; the item emits `ToolbarItemEvent::ChangeLocation(self.location(cx))` itself from subscriptions and `set_active_pane_item` returns `self.location(cx)`. `Toolbar::item_of_type::<T>()` is public; there is no public per-item location, so tests expose `pub(crate) fn location`.
- Session flag as a Global: mutate with `cx.update_global::<G, _>(..)` (notifies `observe_global`); `default_global` + mutate does not. Set `G::default()` in `init`.
- Tests: trust through the store: `TrustedWorktrees::try_get_global(cx).update(cx, |t, cx| t.trust(&store, {PathTrust::Worktree(id)}, cx))`. A worktree for a path missing in `FakeFs` is never reported restricted: `insert_tree` the new folder first (`project.fs().as_fake()`).
- Test window rem is 14 px, the app's 16: compare to `tokens::H_TAB.to_pixels(window.rem_size())`, not a literal 36.
- `Toolbar` shows secondary items only for a pane with an active item: add a `TestItem` (`cx.new(TestItem::new)` needs `use gpui::AppContext as _`). Extra pane: `workspace.split_pane(pane, SplitDirection::Right, w, cx)` then `new_pane.update(cx, |p, cx| p.add_item(..))`.
- `Div::when(cond, |d| d.id(..))` fails (Div vs Stateful<Div>): put the id on a child div inside `when`.
- Status item first on the left = `left.insert(0, TypeId::of::<RestrictedStatus>())` in `crates/zenith/src/status_order.rs`; the old `test_problems_first_on_the_left` index shifts by one when the `trust` feature is on.
- Sabotage harness: scratchpad `gpui-ui/sab92.py` (specs of [name, file, old, new]; backup with `shutil.copy`, restore in `finally` + `os.utime`). 14 sabotages = 14 test-binary rebuilds, run it in the background.
