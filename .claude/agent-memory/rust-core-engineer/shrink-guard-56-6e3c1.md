---
name: shrink-guard-56-6e3c1
description: 56.6e-3c-1 push shrink guard design in zenith_settings_sync (shrink.rs, guard() in engine.rs) and sabotage/test traps
metadata:
  type: project
---

Built 2026-12-17 (uncommitted on ui/00-design-tokens ca9f9c7436): `shrink.rs` (`Shrink`, `shrink_of(kind, local, remote)`), `engine.rs` `guard(prepared, action, automatic)` at the end of `plan_file` (true) and `resolve_conflict` (false); `FileAction::Conflict{keys,mergeable,shrink}`; `PendingConflict.shrink`; `resolve_conflicts` ignores Merge for non-mergeable.

Traps: a push run logs `[G,G,G,P]` (extra GET), not `[G,G,P]`; the `backup` flag is set in TWO places (finish `input.local.is_some()` and pull `|= use_remote`), sabotage both, and apply backs up regardless so a runtime backup assertion does not pin the flag; sabotage "guard on Push arm only" must also turn the end guard into attach-only; envelope PBKDF2 test can time out (60s) under full parallel nextest load, passes alone (rerun); blank local settings text is `Skipped(Local)` before the guard; `Edit`/Read hook elides fn bodies in some tests files: use awk with line numbers.

**Why:** UI chunk 56.6e-3c-2 (dialog) builds on `PendingConflict.shrink`. **How to apply:** re-check line refs after merges.
