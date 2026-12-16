---
name: toasts-cancel-56-5e2-facts
description: 56.5e-2 settings-sync toasts/cancel flag/gist parse: design, test recipe, traps
metadata:
  type: project
---

Verified at 9e4061589a (+ 56.5e-2 uncommitted):
- `toasts::init` is called in `crate::init` right after `init_with`; tests that use `init_with` directly must call `crate::toasts::init` themselves. Toast id = `NotificationId::unique::<SyncToast>()`; `show_app_notification` defers (`cx.defer`) and keeps a process-wide static, so run_until_parked before asserting `workspace.has_notification`.
- Workspace test window: `World::workspace_window(cx).await` (AppState::test keeps an existing SettingsStore, so call `settings(cx, true)` first); use the returned `VisualTestContext` for all later updates (cx is mutably borrowed).
- Cancel flag: `SettingsSync.cancel: Arc<AtomicBool>`, new `Arc::default()` in `start_run`, `store(true)` in `stop_triggers` (also hit by start_load/token_rejected); `local_pass` checks after seal, before `apply_local`. Test seam `cancel_flag()`.
- Gist parse: `check` is a free fn in `gist.rs`; `GithubClient::checked(body: Vec<u8>, ..)` spawns it on `transport.executor()` (BackgroundExecutor::spawn needs Send + 'static).
- Sabotage script recipe at scratchpad `sab.py` (not kept): python replace with `assert count==1`, nextest `-E 'test(<name>)'`, restore from cp backup via atexit + os.utime. macOS `sed -i` needs `''`: use the Edit tool.

**Why:** saves re-deriving when 56.6 adds Open/dialogs and per-file toasts. **How to apply:** re-check line refs after an upstream merge.
