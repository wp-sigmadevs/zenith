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

## Root cause (code reading, Sonnet debugger, 2026-12-02)

This corrects the "likely root cause" above. The deferred indexing in finding 1 is **not** the cause: it only skips folders 5 levels deep, and detection checks just the top level of the opened folder. Updating his build will not help: none of the files involved changed after `1fc71e9`.

| # | Root cause | Fix | Size |
|---|---|---|---|
| 1 | External Libraries: `detect` / `LIBRARY_TABLE` (`zenith_external_libraries.rs:96-151`) and `row_kind_with` / `may_be_library_path` (`:169-209`) only look at the opened folder itself. `foodmenu/<plugin>/vendor` is one level down, so nothing is found. Adding a library works through a different path (`is_library_worktree`, `project_panel/src/zenith_libraries.rs:76-78`). | Also check the immediate child folders (cap ~64, skip hidden/library dirs) and label each library with its child folder. Tests: `test_detects_library_in_child_repo` and 3 more. | M |
| 2 | WordPress: `detect_project` (`zenith_php_tools.rs:50-102`) only looks at the opened folder itself. `setup.rs:150/157` remembers a "not WordPress" result for good. The added WooCommerce worktree has a plugin header in its top level, so detection flips. | Move the checks into `is_wordpress_root(dir)`; return WordPress if the root or any immediate child passes (cap ~64). This fixes all 9 callers. Tests: `test_detects_wordpress_plugin_in_child_folder` and 2 more. | S |
| 3 | Stubs: nothing pushes them. Zenith only writes `indexing.include` from `zenith.external_libraries.paths` and restarts PHPantom (`phpantom.rs:384-449`). Detection never reaches the server, and stub packages are deliberately not written (`phpantom.rs:3-4`, plan 42). Adding a library changes the include list, which restarts PHPantom. | Needs a design decision (per-project config route; plan 42 rejects a global one). Interim: offer detected child libraries as one-click "Add Library Path". | L (interim S) |
| 4 | Freeze: `next_batch` (`setup.rs:289-337`) reloads the hooks panel (a full `hook_summaries` and row rebuild) and runs `remove_dir` on the main thread every 500-file round, up to 40 rounds. | Build the summaries in the background step; notify the panel when it finishes or every ~500 ms. Test: count panel reloads against rounds. | M |

**Order:** 2 and 4 first (independent), then 1, then the interim for 3; full stubs after a design decision.

**UNKNOWN:**
- whether PHPantom re-reads its config without a restart;
- which workspace root it gets for child repos;
- whether a gitignored `<child>/vendor` shows in the snapshot (unloaded dir);
- the timing claims in row 4, which were not profiled.

## Owner decision (2026-12-02)

"If i open a parent folder, zenith should be able to detect the child folders as well and prepare the environment like that."

When the opened folder is a parent of projects:
- every direct child that is a project (has `composer.json`, `package.json`, a WordPress plugin or theme header, `wp-config.php`, or `.git`) is set up as its own project;
- each gets its own External Libraries, WordPress or Laravel detection, and PHP stubs and include paths. Nothing is shared between children, so one repo cannot affect another (the plan 42 concern);
- depth: direct children only, capped at ~64 children, skipping hidden folders, `vendor` and `node_modules`;
- the root itself still counts when it is a project.
