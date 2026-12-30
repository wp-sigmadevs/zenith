---
name: overlapping-worktree-test-trap
description: find_or_create_worktree returns the containing worktree, so nested-worktree tests need Project::create_worktree
metadata:
  type: project
---

`Project::find_or_create_worktree(path_inside_open_folder)` returns the containing worktree and opens nothing. A test with `/p` and `/p/apps/web` both open must use `project.create_worktree(&inner, true, cx)` (crates/project/src/project.rs:5455 @ 495976942a) and assert the worktree count.

**Why:** the first overlap test (zenith_nextjs, 2026-12-30) failed for the wrong reason and looked like a real red.
**How to apply:** any test of overlapping or nested folders.
