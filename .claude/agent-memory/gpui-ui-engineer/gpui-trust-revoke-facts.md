---
name: gpui-trust-revoke-facts
description: Trust revoke flow (UI-09 9.3b ii) - zenith_revoke_trust oneshot save, test seeding without save_trusted_worktrees, prompt/restart/toast test APIs, sabotage mtime trap (zenith_title_bar, fork a24a2f947a)
metadata:
  type: project
---

- `WorkspaceDb::save_trusted_worktrees` is `pub(crate)`; fork tests seed the DB by `store.trust(AbsPath)` + `cx.executor().advance_clock(1s)` (Workspace::new subscribes to `Trusted`, saves after the 200 ms throttle, merging `db_trusted_paths`). Read back with `WorkspaceDb::global(cx).fetch_trusted_worktrees()` (pub, sync, `.get(&None)`).
- A replaced `schedule_serialization` drops the old task, so the oneshot sender drops: model "replaced save" as revoke + `trust` in the same `cx.update`.
- Test APIs: `window.prompt` + `cx.pending_prompt()` / `simulate_prompt_answer("label")`; `cx.expect_restart()` then `try_recv()` `Ok(None)` = no restart, `Ok(Some(_))` = `cx.restart()` ran via `workspace::reload` (confirm_quit off in tests); toast check `workspace.notification_ids().len()`; trust-all via `update_user_settings(|c| c.session.get_or_insert_default().trust_all_worktrees = Some(true))`.
- `Project::is_local(&self)` takes no cx (project.rs:3155); `DirectoryLister::is_local` takes cx.
- Sabotage harness `gpui-ui/sab9b2.py`: restore with `os.utime(f, None)` (now), NOT old mtime+5: a stale mtime leaves the sabotaged binary in use for the next run and for the clean re-run.
- Flow-level replaced save: `cx.subscribe(&trusted, ..)` for `TrustedWorktreesEvent::Restricted` that calls `trust(AbsPath(/z/w))` runs after `revoke` returns (effects flush), the Workspace `Trusted` subscriber then replaces the save: flow shows the `RevokeFailed` toast. Remote guard test: `project.mark_as_collab_for_testing()` (project.rs:2239). Toast identity: `workspace.notification_ids() == vec![NotificationId::unique::<T>()]`.
