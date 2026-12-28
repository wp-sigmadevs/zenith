## Handoff — Zenith — 2026-12-28, 18:10, office

The only brief. Before it: `git show 2155ee8bf5:.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md` (batch 1 details, queue rejections, older dead ends).

### Resume With

> Continue Zenith from `.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md` on branch `ui/boards-batch-1`. Do "Next" in order and commit phase by phase. My yes for the push and the GitHub production build holds once the current fixes are reviewed and committed.

### Update 2026-12-29, 02:30 (newest; wins over everything below)

- **Both chunks are finished, reviewed by Opus and committed:** `f6ab04a3eb` (settings, search banner, on top of `69557e7c05`) and `0303eb7279` (Tab works again in the Problems, WordPress, Laravel and Next.js panels, on top of `cee91ff5d3`).
- **Number field saves: NOT in the branch or the build.** Kept on the local branch `wip/number-field-saves` (`18549e49fd`, not pushed). Goal: leaving a field saves only a changed number, and a late save does not replace what was typed. Four Opus rounds, the last one FIX: with 0.8 on file, a typed 0.75 is dropped on settings that show one decimal (Inactive Opacity, Minimum Contrast), because `same_on_file` compares the displayed numbers. Re-plan before more patches: compare the text and raw values, never `Display`; test with a one-decimal type.
- Until then, as before: a click in and out of a project number field writes it to the project file, and a number typed right after an arrow step can be lost.
- Gates: fmt, clippy (8 crates), `cargo check -p zenith -p zed`, tests of all 8 touched crates.
- Next: push, second production build, on-screen check of Tab in the four panels, faint numbers after a theme change, sub-row dropdown edge, indexing banner.
- **On-screen check of build `52291590410` done** (dark and light): trust, switcher, Open dialog, Welcome, Search Everywhere, Problems, Settings and the Next.js panel work. Not checked: boards in detail, narrow windows, full keyboard use, indexing banner, text fields.
- Launching a downloaded build: `open -g -n -a <app> --args --user-data-dir <empty folder> <project>`. NEVER run `Contents/MacOS/*` with a glob or `--help`: it opened the owner's real profile once. "Code Signature Invalid" on relaunch: copy the app again from the DMG. The first launch can bring up a macOS keychain prompt, which blocks background clicks.
- Disk: about 30 GiB free, the floor. Use `CARGO_INCREMENTAL=0`. `target/debug` was deleted on the owner's word at about 01:45. The session folder under Reproduce is gone.
- Open, not fixed: a decimal number field accepts `NaN`.
- Open, not fixed: `mcp_servers_page.rs:91` has no file in its row id (unreachable today); "1 routes" in the Laravel and Next.js panels; Welcome says "Node" for a Next.js project without `next.config.js`; `key_hint_text` shows only the first keystroke; `ToolSwitch` without a label has an empty accessible name; TODO has no row keyboard selection, Problems no Escape.

### Update 18:10

- Production build started on the owner's word: run `52291590410` (`profile=release`, code `2155ee8bf5`, WITHOUT the two In Flight chunks). First: `gh run view 52291590410 -R wp-sigmadevs/zenith`, then `gh run download 52291590410 -R wp-sigmadevs/zenith -n Zenith-aarch64-dmg -D <new empty folder>` and check the checksum. Use it for the on-screen check of batch 1 (Next 4). A second build follows after the fixes.
- In Flight is saved as two local work-in-progress commits, not reviewed: `69557e7c05` (settings, banner) and `cee91ff5d3` (shared parts). Both builders were stopped before their final reports. Settings and banner files were edited until 18:02, after the last test run (17:44).

### Start With

none. Read this file, then `git status --short` and `git log --oneline -5`.

### Done

- Batch 1: every review fix committed, all final Opus verdicts SHIP, `751a80c31d` to `096c416d7d`. Clippy clean for 16 crates. The owner pushed the branch up to `2155ee8bf5` (checked 18:06).
- `cargo build -p zed` passed at 14:36 on `096c416d7d` (debug).
- The switcher's reopen test is proven: it fails without the reload (`sab-switcher.log`).

### In Flight (two Sonnet builders, stopped for the shutdown, no review yet)

| Work | Files | Last run | Left |
|---|---|---|---|
| Owner's findings: sub-row dropdowns 16 px off, spinner off centre, indexing banner never goes away; plus number and text fields saving to the previous settings file | `settings_ui.rs` (two row ids, owner approved), `zenith_pages.rs`, `zenith_pages/row.rs`, `se_view.rs`, `zenith_search.rs` | red 16:15: 3 of 142 and 3 of 218 fail. 17:07 with some fixes in: 140 pass, 2 fail (number and text field); 217 pass, 1 fails (centre line). 17:44: the same 3 fail | find out why those 3 fail, green run, clippy, Opus review |
| Shared panel parts S0 + K0 | `zenith_ui` (new `tool_list.rs`, `badge` `choice` `field` `focus` `surface`), `zenith.json`, WordPress, Laravel, Next.js panels, Cargo files, `zenith_circle_check.svg` | red 21 of 126; green 126 pass for zenith_ui (17:43); clippy clean (17:57) | tests of the other panel crates (`k0-green2` was cut off), app check, Opus review, accessibility |

Do not trust the tree before running both test sets: a builder may have been stopped in the middle of an edit.

### Next

1. Finish both rows above. Commit them separately, by path; `Cargo.lock` goes with the shared parts.
2. `cargo check --locked --offline -p zenith -p zed`, and one plain `cargo test` for doctests of the touched crates.
3. Push the new commits of `ui/boards-batch-1`, then `gh workflow run build-mac-dmg.yml -R wp-sigmadevs/zenith --ref ui/boards-batch-1 -f profile=release`. It uploads an artifact only: no tag, no release. Earlier runs took 1 to 2 hours. Download the artifact, check its checksum, do not install over anything.
4. Test on screen with computer use: ask for access to the downloaded Zenith (`io.github.wp-sigmadevs.Zenith`), a separate `--user-data-dir`, a throwaway project. Every screen of the batch against the boards, then ux-reviewer (Opus).
5. Problems and TODO (P-A and T-A), then WordPress, Laravel, Next.js (W1, L1, N1), then Local History, Scratches, Agent review, dialog chunk C.
6. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 on hold.

### Decisions Made (owner, 2026-12-28)

- Test builds are production builds from now on, never debug.
- Yes to the two changed lines in Zed's `settings_ui.rs`.
- Yes to push, GitHub production build and download, after the current fixes are reviewed and committed.
- Older decisions: `project-docs/plan/ui/feedback/2026-12-27-board-batch-decisions.md`.

### Questions for the owner

1. Switcher: show the path when two open projects have the same folder name? Rec: yes.
2. Switcher: "Switch to project" for a second project in the same window? Rec: yes.
3. Switcher: preselect the first recent project, as on the board? Rec: yes.
4. Sub-page heading "AI › Edit Prediction" as on board 102? Rec: yes.
5. Problems and TODO without a repeated title, ⋮ and hide under the dock tabs? Rec: keep.
6. File group rows 24 px (token), not 26 (board)? Rec: 24.
7. With the system file panel off, cmd-O opens one folder only. Decide before a release.
8. The open point of the private item. Its branch stays local: do not push, merge or describe it.

### What Failed

- Two builders at once on one queue: each waits for the other, and one compile error costs a whole turn (`k0-red` at 15:44, next result about 16:20).
- Testing the debug build with computer use: a bare binary has no bundle id, so access cannot be requested for it. The "Zed" in the list is the owner's own editor: never touch it.
- A shell `sample` of the app and `ps` with a `find` hung for minutes under load. Keep status commands small.

### Blockers

- None for the code. The on-screen check waits for the production build.

### Worktrees

none. Only the main checkout.

### Files Touched

See the In Flight table and `git log 7176f426f6..`. Notes: `fork-findings.md` (2026-12-28).

### Measurements

- Load 460 to 690 on 8 cores, 16 GB memory, about 11 GB swap, all day; at least 5 Claude sessions, 67 node processes.
- Debug app build: 2043 s (`app-build.log`). Switcher proof run: 820 s for one test (`sab-switcher.log`).
- Free disk 36 to 37 GiB in the afternoon. Floor for a build: 30.
- GitHub release build: 2 h 03 min for the beta.4 tag; manual runs 1 h 05 min to 2 h 04 min (profiles not checked). Free, the repo is public.

### Rejected, do not rebuild

- A production build on this Mac: none exists yet in `target/`, so it starts cold beside this load and near the disk floor.
- A small wrapper `.app` around the debug binary: dropped when the owner asked for production builds.

### Dead Ends

- The running app told nothing about the banner: no log file in the profile, `sample` hung. The FakeFs test settled it.

### Open Questions (evidence needed)

- Will computer use allow typing in Zenith, or clicks only, as for editors? The access answer tells.
- Why do the number and text field tests still fail with the file in the row id? Unproven; check first whether the fix was in the tree for the 17:07 and 17:44 runs.
- How anything of this batch looks, apart from the owner's two screenshots.

### Reproduce

`target/zenith-session-2026-12-28/` (git-ignored): `q.sh`, `merged.py`, `sab_*.sh`, plans, fix diffs, red logs, `tree-before-stop.diff` (without the two untracked files). Scripts point at the old scratchpad: change `S=` first. `q.sh <log> cargo test --locked --offline --no-fail-fast -p settings_ui -p zenith_search`, and the same with `-p zenith_ui -p zenith_wordpress -p zenith_laravel -p zenith_nextjs -p zenith_problems -p zenith_todo`.

### Issues

- **BROKEN:** 3 tests in flight (table above). Fix: not done.
- **NOT DONE:** review of both chunks, push of the commits after `2155ee8bf5`, production build, on-screen check, phases 3 to 5.
- **UNKNOWN:** the rest of batch 1 on screen; the shared parts in the real app.
- **RISK:** with S0 but without the panel chunks, Tab does nothing in the WordPress, Laravel and Next.js panels (plan note). Check before the production build.
