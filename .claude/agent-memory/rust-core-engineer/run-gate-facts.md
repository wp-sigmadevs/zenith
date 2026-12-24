---
name: run-gate-facts
description: 9.4b run gate design and verified facts (ZenithRunGate, hook sites, test fixture), fork sha 0bb1e57ac1
metadata:
  type: reference
---

- `workspace::security_modal` appended block: `ZenithRunGate(fn(&Entity<Project>, &WeakEntity<Workspace>, &mut Window, &mut App) -> bool)` global, `zenith_refuse(...)` (renamed from `zenith_refuse_run`: the debugger_panel line must stay <=100 cols so rustfmt keeps the hook at 3 lines), `Workspace::zenith_run_gate(window, cx) -> Option<()>`.
- Hooks: tasks.rs inside `workspace.update_in` closure of `schedule_resolved_task_internal` (after `save_for_task`); debugger_panel.rs first line of `start_session`. The gate defers the trust modal with `window.defer` (rerun_last_session calls start_session inside a workspace update).
- Upstream records task history BEFORE the gate (refused tasks still land in `last_scheduled_task`): tests must count a fake `TerminalProvider`, not read history.
- Test recipe: `debugger_ui::tests::{init_test, init_test_workspace, start_debug_session, active_debug_session_panel}` are pub under feature test-support; `RunningState.scenario` is pub(crate) but `rerun_session` is pub; sync restrict = trust Worktree ids, `TrustedWorktrees::revoke(store, path, cx, |_, cx| cx.background_spawn(async {}))`, then `can_trust` per worktree.
- macOS sed needs `sed -i ''`.
- Invisible worktrees are held WEAKLY by the project: a test must keep the `Entity<Worktree>` from `find_or_create_worktree(path, false, cx)` alive, or it vanishes before the assert (hid two failing sabotages). `can_trust`/`has_restricted_worktrees` skip invisible worktrees.
- `show_worktree_trust_security_modal(true)` on an open SecurityModal emits DismissEvent, but `on_before_dismiss` returns Dismiss(false) while `trusted == None`, so the modal stays open: the `active_modal().is_none()` guard in run_gate.rs is untestable (sabotage passes). Held-open save test: subscribe to `EditorEvent::Saved` and `restrict()` there.
