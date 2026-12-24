---
name: trust-revoke-facts
description: TrustedWorktreesStore trusted_via/revoke design + verified trust-store internals, fork sha 78f4adb7b0
metadata:
  type: reference
---

- Appended block at end of `crates/project/src/trusted_worktrees.rs` @ 78f4adb7b0: `TrustSource {Covering(PathBuf), SingleFileVia(PathBuf)}`, `trusted_via(&self, &Entity<WorktreeStore>, WorktreeId, &App) -> Option<TrustSource>` (None = restricted/unknown/trust-all/invisible), `revoke(&mut self, &Entity<WorktreeStore>, &Path, cx, serialize) -> anyhow::Result<()>`.
- `revoke` takes the caller's `serialize` closure (same shape as `schedule_serialization`, workspace.rs:1801 builds it with `WorkspaceDb::save_trusted_worktrees` + 200 ms timer): the store knows no DB, and workspace only subscribes to `Trusted` events, so a Restricted emit alone never saves.
- `save_trusted_worktrees` (workspace/persistence.rs:2653) clears the table and rewrites the whole map: the map passed must already exclude revoked paths, incl. `db_trusted_paths` (merged back at `trusted_paths_for_serialization`).
- Re-restrict = just call `can_trust` on each worktree of each local store after removal: it inserts into `restricted` and emits `Restricted` once per newly restricted worktree.
- Remote/collab refusal: collab guest projects never call `track_worktree_trust`, so "untracked store or host Some" = refused. Local stores = `StoreData.host == None`.
- `trust()` drops a `Worktree(id)` entry that sits under a trusted AbsPath (line ~357 retain), but keeps nested AbsPaths: to get two covering entries in a test, trust two AbsPaths.
- `PathStyle::starts_with(path, prefix)` (crates/path/src/path.rs:183) is component-wise; empty prefix matches everything, so revoke checks `is_absolute`.
- Tests: new file `crates/project/tests/integration/trusted_worktrees_revoke.rs` + `mod` line in project_tests.rs. Filter `test(trusted)`. `RemoteConnectionIdentity::Mock{id}` available in project dev-deps. Sabotage runner pattern: python replacing exactly-once strings, restore in `finally`, absolute paths (scratchpad sab.py).
- Not handled: Windows case folding / symlinks in revoke compare (as spelled).
