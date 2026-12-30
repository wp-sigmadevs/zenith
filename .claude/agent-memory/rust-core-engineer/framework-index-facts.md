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
