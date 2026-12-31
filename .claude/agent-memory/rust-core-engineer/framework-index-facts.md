---
name: framework-index-facts
description: Rules for the WordPress, Laravel and Next.js file indexes that Opus reviews enforced (kept bytes, half-typed saves, stable cuts, skipped files)
metadata:
  type: project
---

State of zenith_wordpress `0fa7df7a2a`, zenith_laravel `7764cb548e`, zenith_nextjs `896e74269d` (2026-12-30).

- Assert the sum of kept bytes <= source length. A per-item cap (4 KiB) is not a bound when a line holds 64 items.
- Unpaired brackets: `scan_file` reports `unpaired`; the index keeps the last good routes under the same prefix. Open: the held entry's own `unpaired` is not checked (`zenith_laravel.rs:203-210`).
- Never `take(n)` before sorting: `insert_scanned` puts a saved file's listeners at the end. Select by (name, path, line) over references.
- Parse outside the index lock; the cfg(test) probe `ON_SCAN` proves it.
- Files skipped at the cap: mark the folder, relist once after the drain; test it with a small `caps` in `Wiring`.
- A speed test on unpaired input returns at once and proves nothing: close the brackets.

**Why:** each point was a real fault behind a green gate; three were caused by the fix of the round before.
**How to apply:** any scanner or index that reads project files. See [[overlapping-worktree-test-trap]], [[phpantom-config-facts]].
- Closing one of nested folders (WordPress, 2026-12-31): keep what the other folders' snapshots list (`covered_elsewhere`), not what merely lies under their roots (one may ignore it); the worker's stale pass must use the same set, or a running batch round drops it. A workspace test can reuse `test_tab_panel!` panels by `dock.add_panel` straight into any dock. "WordPress" is 53.6 px in Inter Bold 10 px, rail item 56 px.
- Waiting forgets (`(path, false)` in `pending`, or in the running batch) outlive a folder close: flip kept paths to `true`, and re-queue kept-but-unindexed ones after the batch (`queue_dropped`). Left folders are no cover. To catch one in a test, tick until `pending` holds it, after a real `.gitignore` write. The writer gate fails under 30 GiB free.
