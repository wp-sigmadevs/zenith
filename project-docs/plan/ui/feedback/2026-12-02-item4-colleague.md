# Item 4 evidence: colleague's Mac (2026-12-02)

Item 4 of [2026-12-02.md](2026-12-02.md). The colleague's log was read on the owner's machine and is not stored here.

## Setup

| What | Value |
|---|---|
| Mac | iMac M3, 16 GB, macOS 14.4.1 |
| Zenith | `1.32.0+stable`, sha `1fc71e9` (2026-11-30), 99 commits behind `develop` |
| Opened folder | `~/GithubProjects/foodmenu`: a parent folder holding several plugin repos; it is not a git repo itself |
| `git check-ignore` | `vendor` is ignored (`.gitignore:22`); there is no `wp-includes` or `wp-admin` (plugin repos, no WordPress core) |
| PHP language server | `phpantom_lsp` (bundled) |

## Findings from the log

1. `[worktree] deferred indexing of 740 directories in ".../foodmenu" that are outside of git repositories and deeper than file_scan_depth=5`
   - The worktree does not scan deep folders outside a git repo.
   - Library detection (`zenith_external_libraries::detect`) reads the worktree snapshot, so libraries below that depth are never found.
   - **Likely root cause of "External Libraries not shown by default".**
2. Adding a library (`sources/woocommerce`) creates a new worktree, which triggers detection. This matches "works after I add a library".
3. A hang trace points at `crates/zenith_wordpress/src/setup.rs:296` (131 ms and 109 ms on the main thread).
   - The worker loop's `this.update(.. next_batch ..)` does work on the main thread.
   - Perf issue: the batch building should move to the background.
4. Stubs "not live": the log shows no stub or config push to `phpantom_lsp`. UNKNOWN; to check with the WordPress/stubs code.
5. There are no WordPress or zenith_external_libraries errors in the log. Detection simply finds nothing.

## Plan (Batch 3)

- **Detection:** scan library roots from disk (fs walk with a depth/time cap, in the background), not from the snapshot. Re-run when a worktree is added or a scan completes.
- **WordPress:** detection must work when the opened folder is a parent of plugin repos (plugin header in a child folder). Check `zenith_wordpress` detection against this layout.
- **Stubs:** after detection, push stubs/include paths to the PHP server without a restart.
- **Perf:** move `next_batch` work in `setup.rs` off the main thread.
- **First step for the colleague:** update to the latest build, because his is 99 commits behind.
