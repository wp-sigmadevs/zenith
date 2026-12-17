---
name: answers-56-6e2-facts
description: 56.6e-2 answers API design in zenith_settings_sync (RunAnswers, ConflictId, settle, runtime/answers.rs) and test traps
metadata:
  type: project
---

Built 2026-12-17 (uncommitted at ui/00-design-tokens d760ebfbbb):
- `run.rs`: `ConflictId::of` (sha256_hex over `+len:text`/`-` of local, remote, base_text), `RunAnswers{resolutions, exec_approved, accept_rollback: Option<u64>}`, `settle(sent, plans)` drops only what the finished run was sent (answers given mid-run survive); resolutions kept while the file waits on NeedsExecConfirm. Rollback accept = remote generation shown; `reseal = accepted && remote < seen` forces `dirty`.
- `runtime/answers.rs` (child module of runtime, sees private fields): pending_conflicts/resolve_conflicts/pending_exec/approve_exec/rollback/accept_rollback; none starts a run (UI calls sync_now). Guard `answerable()` = enabled && session.state.is_some(). Test seam `answers()`.
- `ExecChange.remote_full` private field + `remote_full()`; RunReport got `conflict_ids` (struct literal in toasts/tests.rs needed the field).

Traps: test World has no watcher, so re-enabling sync does NOT auto-run: call `go`. `after_ready` accumulates all runs ([G] conflict run, then [G,G,P]). rustfmt reflows sabotage anchors: grep the formatted text first.

**Why:** UI chunks 56.6e-3/4/5 build on these methods. **How to apply:** re-check line refs after merges.
