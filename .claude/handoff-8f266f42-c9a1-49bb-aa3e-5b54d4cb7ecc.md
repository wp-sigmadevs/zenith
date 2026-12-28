## Handoff — Zenith — 2026-12-27, 18:32, office

The only brief. The one before it: `git show 3aec534b13:.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md` (its Issues list and working rules still hold).

### Resume With

> Continue Zenith from `.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md` on branch `ui/boards-batch-1`. The first batch of board work is committed as one work-in-progress commit, not finished. Do "Next" in order, commit phase by phase, push only on my word.

### Update 2026-12-28, 14:50 (replaces In Flight and Next 1 to 5 below)

- Batch 1 is reviewed (all SHIP) and committed up to `096c416d7d`; not pushed since `7176f426f6`. `cargo check -p zenith -p zed` and one `cargo build -p zed` passed.
- Test app: `target/debug/zed --user-data-dir "$PWD/target/test-profile" <project>`. The owner tried it briefly: settings sub-row dropdowns not aligned, spinner in the indexing banner off centre, banner never goes away. A builder works on these in settings_ui and zenith_search. The rest is not checked by eye.
- A second builder makes the shared parts S0 + K0. After its review: Problems and TODO, then WordPress, Laravel, Next.js.
- Open: proof run of `test_reopened_switcher_lists_the_windows_open_now` without its fix (`sab_switcher.sh`; it changes `project_switcher.rs` for a while and restores it).
- Open, needs the owner's yes: number and text fields in Settings can save to the file shown before a switch (`components/number_field.rs`, `components/input_field.rs`, Zed's files); one fix is the file in the row id in `settings_ui.rs`.
- Finishing agents trigger `writer-gate.sh`, which runs cargo outside the queue.

### Start With

none. Read this file, then `git status --short`.

### Done

| What | State |
|---|---|
| Held Enter in the tool permission menus, font picker test (office tasks 2 and 4) | `ca8ef09b72`, pushed, Opus SHIP |
| Find in Files, Usages, New… (boards 17, 67, 72, 73) | `d248e2f413`, pushed, Opus SHIP |
| Plans and owner decisions for the batch | `project-docs/plan/ui/README.md`, line "Board batch 2026-12-27", pushed |
| Office task 1 (private item) | on its own LOCAL branch, not in this batch. Do not push, merge or describe it until the owner says so; one open point waits for the owner |

### In Flight (committed together as work in progress on the owner's word, NOT finished)

Clippy (`--all-targets -D warnings`) is clean for all 16 crates of the batch. No file is left in a broken test state.

| Work | Where | Tests | Left |
|---|---|---|---|
| Project switcher (board 15) | zenith_title_bar, zenith_ui `badge.rs` `button.rs`, zenith_welcome `view.rs`, `assets/icons/zenith_window.svg` | 139 pass | Opus review of the fix diff `switcher-fix1.diff` |
| Recover | zenith_local_history (+ its `Cargo.lock` line) | 112 pass | Opus review of the fix diff `popups-fix1.diff` |
| Nav bar | zenith_navbar | 22 pass | the same diff |
| Find preview 210 to 214 px | zenith_search | 212 pass, 3 fail | Next 1, then the same diff |
| Settings dropdowns, "+N", sub-page header (office task 3) | settings_ui, zenith_ui `field.rs` | 133 and 104 pass | first Opus review |
| Rows and headers in six panels | zenith_wordpress, laravel, nextjs, todo, problems, agent_review, `Cargo.lock` | 183 pass | fixes below, then review of those |
| Open Project dialog, chunk B | zenith_welcome `open_dialog*`, `open_choice.rs`, `zenith.rs`, one line in `zed.rs` | 108 pass | app check, red proof, Opus R1 and R2, security, performance, accessibility |

Panel review, round 1 (Opus, read from code, not run). Laravel, Next.js, Agent review: SHIP. To fix, each with a test:

- **MUST**, `wp_hooks_panel.rs` `render_row`: at the default 340 px a long file name squeezes the callback to nothing and cuts off the line number. Let the file name truncate, keep `:line` in a `flex_none` child, give the callback at least 25 %. Test the callback's bounds with `class-wc-rest-orders-controller.php:120`; `Assets.php:18` still shows in full.
- **SHOULD**, `zenith_problems.rs:657`, `zenith_todo.rs:1372`: toolbar lines use `bg_ring_for`, which equals the panel background in light and some dark themes. Use `border_variant` there.
- Small, `zenith_problems.rs`: line number box `.w(px(48.))`; `.min_w` for large UI fonts.

### Next

1. The 3 zenith_search failures are old expected values built on 210: `popup.rs:464` 545 to 549 (449 + 100), `zenith_search.rs:8384` 250 to 254 (214 + 40), `:8975` 260 to 264 (214 + 50). After changing them run the whole crate: later lines of those tests have not run yet.
2. `cargo check --locked -p zenith -p zed`: the dialog's two app lines were never compiled.
3. Panel fixes above. Then the reviews in the table. Commit one feature at a time, by path.
4. Dialog red proof: `od_sab.py` (backup folder) breaks one guard per test and does NOT restore. Copy `open_dialog.rs`, `view.rs`, `model.rs` first.
5. One `cargo build --locked -p zed` (no bundle), run with `--user-data-dir <empty folder>`, screenshots against the boards, ux-reviewer. Dialog: `"use_system_path_prompts": false`, then cmd-O.
6. Shared parts S0 and K0 (in the two panel plans) as one chunk, then phases 3 to 5: Problems and TODO; WordPress, Laravel, Next.js; Local History, Scratches, Agent review.
7. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 stays on hold.

### Decisions Made

In `project-docs/plan/ui/feedback/2026-12-27-board-batch-decisions.md`. Working method, same day: one branch in the same checkout collects all agents' work (a worktree needs its own `target/`); a commit per phase without asking; one test build at the end; no new push without a word.

### Questions for the owner

1. Switcher: show the path when two open windows have the same folder name? Rec: yes.
2. Switcher: a second project in the same window says "Switch to window". Rec: "Switch to project".
3. Switcher: preselect the first recent project, as on the board? Rec: yes.
4. Sub-page heading: ours "AI › Configure Providers", board 102 "AI › Edit Prediction". Rec: the board.
5. Problems and TODO no longer repeat their title under the dock tabs, and Problems has no ⋮ and hide button there. Rec: keep it so.
6. File group rows in Problems and TODO: 26 px on the board, 24 px in the token. Rec: 24.
7. With the system file panel off, cmd-O opens one folder only; the old picker also opened files. Decide before a release.
8. The open point of office task 1.

### What Failed

- Cleaning `target/` while holding several of cargo's lock files: deadlock, about 10 minutes. Take only `target/debug/.cargo-build-lock`.
- A different `-p` list per agent: up to 7 copies of large libraries, free disk 64 to 28 GiB.
- Builds beside the Zed editor's rust-analyzer and other Claude sessions: load 350 to 670 on 8 cores.
- Very long shell commands on the loaded Mac: the safety hook times out and blocks them. Use short ones.

### Rejected, do not rebuild

- Cargo `-Z feature-unification`: unstable flag. The fixed crate set in `merged.py` does the same job.
- More Claude sessions on this Mac: they compete for the same 8 cores and 16 GB.

### Measurements

- Clippy over the 16 crates: 10 min 31 s under load (`p5-clippy.log`), 1 min 54 s later with a warmer cache and less load (`sw-fix1-clippy.log`). Not a like-for-like comparison.
- Free disk at 18:31: 38 GiB. Floor for any build: 30.

### Dead Ends

none.

### Open Questions (evidence needed)

- How anything of this batch looks: only screenshots settle it.
- After a permission menu opened by mouse, can a held Enter press the earlier control, or save a typed, unconfirmed pattern? Read from code only; an app check settles it.

### Reproduce

`target/zenith-session-2026-12-27/` (git-ignored) holds `q.sh`, `merged.py`, `prune2*`, all patches, fix diffs, `c2/`, `od_sab.py`, `p123-fix1-green.log`, and a copy of the unfinished work: `worktree-all.patch`, `untracked.tar`. The scripts point at the old scratchpad: change `S=` first.

`q.sh <log name> cargo test --locked --offline -p <crate>`: one job at a time, stops under 30 GiB, prints `rc=`. It skips doctests, so the final gate also needs a plain `cargo test`.

### Blockers

none.

### Worktrees

none. Only the main checkout.

### Files Touched

The work-in-progress commit: the In Flight table. Notes: `fork-findings.md` (2026-12-27 office), `project-docs/HANDOFF.md` §2, `.claude/agent-memory/gpui-ui-engineer/gpui-custom-row-facts.md`.

### Issues

- **BROKEN:** 3 zenith_search tests (Next 1); WordPress rows and Problems/TODO lines (panel review). Fix: not done.
- **NOT DONE:** app check, reviews, red proof of the dialog, phases 3 to 5. Dialog keys (cmd-up, shift-cmd-., right) and keyboard use of its folder rows come with chunk C.
- **UNKNOWN:** nothing of this batch was seen in the running app.
- **RISK:** the branch holds unreviewed code and 3 failing tests. Do not merge it before Next 1 to 5. The fix diffs and queue scripts are only in `target/` on the office Mac.
