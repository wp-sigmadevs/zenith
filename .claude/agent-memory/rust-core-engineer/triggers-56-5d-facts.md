---
name: triggers-56-5d-facts
description: 56.5d settings-sync triggers: FakeFs watch semantics, rerun gate trap, row-8 sabotage needs two drop sites, sabotage.py recipe
metadata:
  type: project
---

Verified at e773bc6820 (+ 56.5d work, uncommitted when written):
- `Fs::watch` on `FakeFs` (`crates/fs/src/fs.rs` ~3729) forces latency 0, records `watch_roots` as Weak; `watched_paths()` (:3032) lists only live watchers, so dropping the watcher task is observable. `emit_fs_event(path, Some(kind))` only reaches paths under a registered root. `FakeFs::new(cx.executor())` + `insert_tree(C, json!({}))` is enough; files stay on the real disk.
- The "run again after own writes" rerun MUST be gated on `deps.watch.is_some()`: else every old 56.5c row that pulls gets an extra G.
- Row 8 sabotage "drop trigger during run" is not red if only `sync_now` drops it: the debounce still queues a Change that reruns. Drop both `queued` sites (sync_now and debounce_fired) to see it red.
- Sabotage script lives only in the scratchpad (not kept); recipe: python edit with `assert count==1`, nextest filter `triggers`, restore all touched files from a `cp` backup via atexit, `os.utime` after each write. After `cargo fmt` a sabotage anchor string can change (multi-line `&&`), re-run affected cases.
- `Deps::system` calls `<dyn Fs>::global(cx)` which panics if no global Fs: fine in the app, wire order matters for 56.5e `zenith::init`.

**Why:** saves re-deriving these when 56.5e / 56.6 touch the same runtime. **How to apply:** re-check the line refs after an upstream merge.

Fix round 1 (same chunk): `start_run` arms the watcher for Startup/Now (so a queued Sync now re-arms) and drops a waiting `pending`+debounce only when `pending.take()` was Some (never clear the debounce slot from inside `debounce_fired`: that is the running task). The watch registration runs in a background task that sends `(root, batch)` over a futures mpsc to a foreground task; dropping the foreground task cancels and drops the watcher on the executor. FsWatcher::add polls a missing path (fs_watcher.rs:241-243, 594-683) — deliberately unused. Sabotage "arm before key" must also force the load-end Ready condition true now.
