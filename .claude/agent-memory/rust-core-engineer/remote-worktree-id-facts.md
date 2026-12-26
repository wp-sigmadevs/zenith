---
name: remote-worktree-id-facts
description: Worktree ids are app-wide; use check_worktree_id in new client handlers; mock server traps in remote_server tests
metadata:
  type: project
---

- `WorktreeIdCounter` is one counter for the app, and `SettingsStore` keeps local settings by `(WorktreeId, path)`. New client handlers look an id up in their own `WorktreeStore` or call `check_worktree_id` (`crates/project/src/worktree_store.rs`). Collab guests use the host's ids.
- Tests: `crates/remote_server/src/zenith_client_state_tests.rs`. A hand-made server needs a `Ping` handler; context servers in test settings need `"enabled": false`; ask for ids with `AllocateWorktreeId`.

**Why:** the rules are spread over three crates and cost time to work out (2026-12-26).
**How to apply:** read this before adding a handler or a test for remote projects.
