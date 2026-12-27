## Handoff — Zenith — 2026-12-27 evening, office

The only brief. The one before it: `git show 3aec534b13:.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md` (its Issues list and working rules still hold).

### Resume With

> Read this file. We are on `ui/boards-batch-1` on the office Mac. Phase 1 is written and uncommitted in the working tree. Do Next in order.

### Branches

- `ui/boards-batch-1`: collects this batch, one commit per phase, then merges into `ui/00-design-tokens` on the owner's word. GitHub Desktop is open on this Mac and can push it too.
- Task 1 of `.claude/office-tasks-2026-12-27.md` (private item): done, on its own LOCAL branch, not in this batch. Do not push, merge or describe it until the owner says so. One open point waits for the owner.

### Done

| What | State |
|---|---|
| Held Enter in the tool permission menus, font picker test (tasks 2 and 4) | `ca8ef09b72`, pushed |
| Find in Files, Usages, New… (boards 17, 67, 72, 73) | `d248e2f413`, pushed |

### In Flight (uncommitted, office Mac only; state at 18:00)

| Work | Where | State |
|---|---|---|
| Rows and headers in six panels (P5) | zenith_wordpress, laravel, nextjs, todo, problems, agent_review, Cargo.lock | 183 tests pass, clippy clean, Opus review started |
| Project switcher (P4 A, board 15) | zenith_title_bar, zenith_ui badge and button, zenith_welcome view, icon | review round 1 fixes written, 6 tests seen failing first; green run and clippy, then review of the fix diff |
| Recover, nav bar, preview height 214 (P2, P3) | zenith_local_history, zenith_navbar, zenith_search | the same |
| Settings dropdowns, "+N", sub-page header (task 3) | settings_ui, zenith_ui field.rs | written, failing runs done; full run, clippy, Opus review |
| Open Project dialog (P4 B) | zenith_welcome open_dialog, zenith.rs, one zed.rs line | 107 tests pass, 1 failed (`every_part_has_a_role_and_a_name`); its verify run was cancelled for the shutdown; T2 reviews to do |

The round 1 fixes of the switcher, Recover and nav bar, and the last `header.rs` import in settings_ui, were never compiled. Every file is in its final state (no test sabotage left). A copy of all of it: `target/zenith-session-2026-12-27/worktree-all.patch` and `untracked.tar`.

Panel rows, Opus review round 1 (read from code, not run). Laravel, Next.js, Agent review: SHIP. To fix, each with a test, then review the fix diff:

- MUST, `zenith_wordpress/src/wp_hooks_panel.rs` `render_row`: at the default 340 px a long file name squeezes the callback to nothing and cuts off the line number. Let the file name truncate, keep `:line` in a `flex_none` child, give the callback at least 25 %. Test the callback's bounds at 340 px with `class-wc-rest-orders-controller.php:120`; `Assets.php:18` still shows in full.
- SHOULD, `zenith_problems.rs:657` and `zenith_todo.rs:1372`: the toolbar lines use `bg_ring_for`, which equals the panel background in light and some dark themes. Use `border_variant` there.
- SHOULD, `Cargo.lock`: its `zenith_local_history` line belongs to the Recover commit. Commit it with that crate's `Cargo.toml`, or `--locked` builds fail.
- Small: the line number box in Problems is `.w(px(48.))`; use `.min_w` as TODO does, for large UI fonts.

Open Project dialog, builder's last report: the failing test was corrected (it counted a workspace button) but not run again. The `zed.rs` and `zenith.rs` lines were never compiled. No test is proven to fail without its guard yet: `od_sab.py` in the backup folder breaks one guard per test and does NOT restore, so copy `open_dialog.rs`, `view.rs` and `model.rs` first. To see it: `"use_system_path_prompts": false`, then cmd-O. Keys (cmd-up, shift-cmd-., right) and keyboard use of folder rows come with chunk C.

**Update 18:21, replaces the older test states above:** with the switcher fixes and the corrected dialog test, `cargo test` passed: zenith_ui 104, zenith_title_bar 139, zenith_welcome 108, zenith_trust 90, 0 failed. Still open for the switcher: clippy, review of the fix diff, screenshots. Still open for the dialog: the app check (`cargo check -p zenith -p zed`), proof that its tests fail without their guards, reviews. Recover, nav bar and the last settings_ui import are still not compiled.

**Update 18:23:** clippy (`--all-targets -D warnings`) is clean for all 16 crates of the batch, so Recover, nav bar and settings_ui compile too; only their test runs are missing. `zed.rs` and `zenith.rs` are not in that set and still need `cargo check -p zenith -p zed`.

**Update 18:27:** Recover (112) and nav bar (22) tests pass. zenith_search: 212 pass, 3 FAIL after the preview height change 210 to 214: `test_card_fits_a_window_smaller_than_its_minimum`, `test_splitter_follows_the_pointer_in_a_popup_nobody_resized`, `test_splitter_height_outlives_the_popup_and_double_click_resets_it`. Only the uncommitted change is affected, not `d248e2f413`. Log: `p123-fix1-green.log` in the backup folder. Find the cause before touching any expected value.

### Next

1. `git status --short`, then one combined test and clippy run over the crates above, then `cargo check --locked -p zenith -p zed`.
2. Finish the reviews. Commit one feature at a time, by path.
3. One `cargo build -p zed` (no bundle), screenshots against the boards, ux-reviewer.
4. Shared parts first (S0 and K0 in the two panel plans, as one chunk), then the panels in parallel.

Plans and owner decisions: `project-docs/plan/ui/README.md`, line "Board batch 2026-12-27".

### Build queue

`target/zenith-session-2026-12-27/` (git-ignored, this Mac only) holds the queue scripts, patches and red-run copies. `q.sh` runs one cargo job at a time, needs 30 GiB, builds one fixed set of 16 crates for every agent and runs only the requested tests. It points at the old session's scratchpad: change `S=` in `q.sh`, `merged.py` and `prune2*` first.

### What Failed

- Holding several of cargo's lock files by hand to clean `target/`: a deadlock. Take only `target/debug/.cargo-build-lock`.
- A different `-p` list per agent: up to 7 copies of large libraries, 34 GiB in an hour.
- Builds beside the Zed editor's rust-analyzer (4.5 GiB) and other Claude sessions: load over 400, a 15 minute job took over an hour.
- Very long shell commands on the loaded Mac: the safety hook times out and blocks them. Use short ones.

### Questions for the owner

1. Two windows with projects of the same folder name look the same in the switcher. Show the path only then? Rec: yes.
2. A second project in the same window says "Switch to window". Rec: "Switch to project".
3. Preselect the first recent project, as the board draws it? Rec: yes.

4. Sub-page heading for Edit Prediction: ours reads "AI › Configure Providers", board 102 "AI › Edit Prediction". Rec: the board.
5. Problems and TODO no longer repeat their title under the dock tab row, and Problems lost its ⋮ and hide button there. OK? Rec: yes.
6. File group rows in Problems and TODO: 26 px on the board, 24 px in the token. Rec: 24.

7. With the system file panel turned off, cmd-O now opens one folder only; the old picker could also open files. Decide before a release.

### Issues

- **UNKNOWN:** nothing of this batch was seen in the running app.
- **RISK:** after a permission menu opened by mouse, a held Enter can press the control that had the focus before, or save a typed, unconfirmed pattern (older problem, from reading the code). Fix: not done.
- **NOT DONE:** phases 3 to 5: Problems, TODO, WordPress, Laravel, Next.js, Local History, Scratches, Agent review.
