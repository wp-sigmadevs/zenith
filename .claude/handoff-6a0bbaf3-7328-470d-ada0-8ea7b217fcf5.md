## Handoff — Zenith — 2026-12-29, night

The only brief. Before it: `git show dd345ef9e2:.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md`.

### Resume With

> Continue Zenith from the one `.claude/handoff-*.md` on branch `ui/boards-batch-1`. First look at GitHub run 52368385759; when it is green, download the DMG and do the on-screen check under "Next" 1. Do not start the number field redesign: the owner said no to starting it on 2026-12-29.

### Update 2026-12-29, noon (office)

- **No Rust builds or tests on the office Mac** (owner: it stops them from working). Write the code without cargo, then ONE combined test on GitHub: a snapshot commit pushed to `test/<name>` starts `.github/workflows/zenith-tests.yml` (test, clippy, app check). Finishing writer agents also run cargo through `writer-gate.sh`, so do not start them here during work hours.
- Build `52368385759` checked on screen: settings alignment, indexing banner, saving to the project file, Tab in WordPress, Open Project, trust: fine.
- In the tree, written, not reviewed, not committed: Problems (P-A), TODO (T-A), switcher decisions, `theme$` fix, terminal chunk 1. Snapshot `8cce54a3c5` on `test/batch-2026-12-29`, run `52458134675`. Red proofs seen: Problems 12 tests, TODO 13, switcher 3. Still owed: terminal chunk 1.
- Afternoon: run 1 compiled, 8 tests failed; fixed. The whole-app check found `theme` missing from `zenith_todo`'s dependencies (tests hid it). Third snapshots: `8fcf267138` on `test/batch-2026-12-29`, broken on purpose `44e1d35032` on `test/batch-2026-12-29-red`.
- Owner, 2026-12-29: snapshots, fixes and the new parts may be pushed to those two test branches without asking each time. `ui/boards-batch-1` and production builds still need a yes.
- Being written without cargo: terminal close warning (chunk 2), W1, L1, N1.
- Then: Opus review, one commit per part, terminal chunks 2 to 4 (`2026-12-29-terminal-close-reopen-plan.md`), W1, L1, N1, production build after the owner's yes.
- Backup: `target/zenith-session-2026-12-29/tree-final.diff`.

### Start With

none. Then `git status --short`, `git log --oneline -5`, `gh run view 52368385759 -R wp-sigmadevs/zenith`.

### Done

- Settings and search chunk: `69557e7c05` + `f6ab04a3eb`. Reviewed (Opus: SHIP), pushed.
- Shared panel parts: `cee91ff5d3` + `0303eb7279` (Tab moves the row again in Problems, WordPress, Laravel, Next.js). Reviewed (round 1 FIX, round 2 SHIP), pushed.
- Branch pushed up to `dd345ef9e2`; remote hash compared.
- Build `52291590410` (`2155ee8bf5`) checked on screen, dark and light: trust, switcher, Open dialog, Welcome, Search Everywhere, Problems, Settings and the Next.js panel work. WordPress, Laravel and TODO panels work with the old design.

### In Flight

- Production build `52368385759` of `dd345ef9e2` (`profile=release`), started on the owner's word. It was still queued when this was written.
- Number field saves: local branch `wip/number-field-saves` (`18549e49fd`), NOT pushed, NOT for merge, on hold. See "Rejected".

### Next

1. Build green: `gh run download 52368385759 -R wp-sigmadevs/zenith -n Zenith-aarch64-dmg -D <new empty folder>`, compare the checksum, then check on screen: Tab in the four panels, number text after a theme change, sub-row dropdown edge, search indexing banner, settings saving to the file shown. Also still unseen: boards in detail, narrow windows, full keyboard use. Then ux-reviewer (Opus).
2. Problems and TODO (P-A and T-A). Include: no Tab or arrow keys in TODO, no Escape in Problems.
3. Terminal (owner, 2026-12-29): warning before closing a busy terminal, then cmd-shift-t to reopen a closed one. Then WordPress, Laravel, Next.js (W1, L1, N1), then Local History, Scratches, Agent review, dialog chunk C.
4. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 on hold.

### Decisions Made (owner)

- 2026-12-29: edit Zed's `number_field.rs` for the lost typed number and the text colour: yes, done. An open dropdown closes when the settings file changes, and its test says so.
- 2026-12-29: one extra review round for the number field, and leave the change out if it finds a blocker. It did.
- 2026-12-29: starting the number field redesign: **no**. Ask before starting it.
- 2026-12-28: test builds are production builds, never debug. Two changed lines in `settings_ui.rs`: yes.
- Older: `project-docs/plan/ui/feedback/2026-12-27-board-batch-decisions.md`.

### Questions for the owner

1 to 3 (switcher): answered yes on 2026-12-29, being built.
4. Sub-page heading "AI › Edit Prediction" as on board 102? Rec: yes.
5. Problems and TODO without a repeated title, ⋮ and hide under the dock tabs? Rec: keep.
6. File group rows 24 px (token), not 26 (board)? Rec: 24.
7. With the system file panel off, cmd-O opens one folder only. Decide before a release.
8. The open point of the private item. Its branch stays local: do not push, merge or describe it.

### What Failed

- Patching the number field four times: every Opus round found a new blocker in the previous fix, each time with green tests and clippy.
- Running `Contents/MacOS/*` of the downloaded app with `--help`: the glob ran `cli` and opened the owner's REAL profile for about 90 seconds. Four junk tabs (`--help`, `phpantom_lsp`, `git`, `zed`) may come back in the `zenith` window.

### Blockers

none. The on-screen check waits for the build.

### Worktrees

none. Local branch without a remote besides the one above: `ui-07b-b4-r3` (not looked at).

### Files Touched

`git log --stat 30b6399351..`. Engineering notes: `fork-findings.md`, 2026-12-29. Untracked and not ours: `.claude/settings.local.json.bak`.

### Measurements

- Tests on the committed code: settings_ui 143, zenith_search 218, zenith_ui 127, WordPress 44, Laravel 47, Next.js 42, TODO 17, Problems 22; 0 failed. The 8-crate run before the push had settings_ui at 149 because the number field change was in the tree.
- `wip/number-field-saves`: settings_ui 156 pass; 7 parts taken out one at a time, exactly one test fails each time.
- `cargo check --locked --offline -p zenith -p zed`: 46.85 s with most of it cached.
- `target/debug`: 33 GB after one day, 14 GB of it `incremental`. Deleting it gave 55 GiB free; 34 GiB after the later runs. `CARGO_INCREMENTAL=0` was used from then on.
- DMG of run `52291590410`: sha256 `0fd30f1e360cff6ab56a64ef268571d511ae79aaed147c21d22291a9fce404cf`, in `target/zenith-build-52291590410/`.

### Rejected — do not rebuild

- **Number field: telling the field's own saves from outside changes by value** (`sent_values`, `same_on_file`). Killed by four rounds: a limit of 72 left 100 on screen; 0.8 plus a step is 0.90000004 and comes back as 0.9; correcting the text when a save lands turned a typed 60 into 660; 0.75 over 0.8 is dropped because Inactive Opacity and Minimum Contrast show one decimal.
- Proposed instead, not approved and not built: remember the exact text at focus-in, save on leaving only if the text changed, never replace text while there is unsaved typing. Reject `NaN`. Reuse the 13 tests of the branch and add a one-decimal case that compares raw values.

### Dead Ends

- Granting computer use for a bare `target/debug/zed`: no bundle id. Use the DMG.
- "The All tab omits symbols": wrong, the screenshot was taken before they loaded.

### Open Questions

- Why the first unpacked app would not relaunch ("Code Signature Invalid") although `codesign --verify` passed. A fresh copy from the DMG worked. A stale signature cache is a guess.
- Unverified: whether macOS Find fires on cmd-F in the three framework panels, where Zenith's binding has no handler yet.

### Reproduce

- Tests: `CARGO_INCREMENTAL=0 cargo test --locked --offline --no-fail-fast -p settings_ui -p zenith_search -p zenith_ui -p zenith_wordpress -p zenith_laravel -p zenith_nextjs -p zenith_problems -p zenith_todo`; clippy the same list with `--all-targets -- -D warnings`.
- Start a downloaded build: `open -g -n -a <copy>/Zenith.app --args --user-data-dir <empty folder> <project>`. A macOS password prompt may cover it: the owner answers it.
- Free disk below 30 GiB: with no cargo running and the owner's OK, delete `target/debug`.

### Issues

- **BROKEN (older):** a click in and out of a number field on a project page writes the value to the project file. Fix: on hold.
- **RISK (older):** a number typed right after an arrow-key step can be lost. Fix: on hold.
- **BROKEN (older):** decimal number fields accept `NaN`. Fix: on hold.
- **BROKEN (minor):** "1 routes" in the Laravel and Next.js panels; Welcome says "Node" for a Next.js project without `next.config.js`. Fix: next batch.
- **RISK:** `mcp_servers_page.rs:91` has no file in its row id (unreachable today); `key_hint_text` shows only the first keystroke; a `ToolSwitch` without a label has an empty accessible name. Fix: not done.
- **NOT DONE:** on-screen check of `dd345ef9e2`, ux-reviewer, accessibility review of the shared parts.
