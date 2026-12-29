## Handoff — Zenith — 2026-12-29, evening

The only brief. Before it: `git show dd345ef9e2:.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md`.

### Resume With

> Continue Zenith from the one `.claude/handoff-*.md` on branch `ui/boards-batch-1`. First read GitHub run 52513103226 (`gh run view 52513103226 -R wp-sigmadevs/zenith`); if its test job got no Mac, restart it with `gh run rerun 52513103226 --failed -R wp-sigmadevs/zenith`. Then go on with "Order of work". Run no Rust on the office Mac.

### Update 2026-12-29, 17:40 (office Mac shut down at 18:30)

**Rules learned today**
- **No Rust on the office Mac**: no cargo, clippy, rustc, rust-analyzer; only `rustfmt`. The `rust-analyzer-lsp` plugin is off for this project in `.claude/settings.local.json` (not in git): it had run `cargo check` on the whole workspace by itself. Another Mac needs its own choice.
- Tests run on GitHub: a snapshot commit (temporary index, `commit-tree`, parent = previous snapshot) pushed to `test/batch-2026-12-29` starts `zenith-tests.yml`. The branch ending in `-red` holds the same code with fixes taken out and must fail. The owner allows pushes to these two branches without asking; `ui/boards-batch-1`, production builds and merges need a yes each time.
- GitHub drops a job that finds no free Mac in 15 minutes (0 steps, "cancelled"): not a code failure, rerun with `--failed`. A push to the same branch cancels its running run.
- With a load above 400, Supercharger's `git-safety.sh` times out and blocks: no verdict on the command. Submit the same call again; use another tool only when the owner allows it.

**State of the batch.** Everything uncommitted in the tree equals snapshot `2ea696dd51` on `test/batch-2026-12-29`. On another Mac: `git fetch origin test/batch-2026-12-29`, then `git restore --source=2ea696dd51 --worktree -- crates assets Cargo.lock` in a clean checkout of `ui/boards-batch-1`. Run 52505059547 (the snapshot before, `c4f776a381`): clippy and app check passed for all of it, its test job never got a Mac. Run 52513103226 is the current one and adds only a corrected count in `close_guard.rs`.

| Part | Files | Tests | Review | Left |
|---|---|---|---|---|
| Settings `theme$` | committed `a36baca2cc` | green | SHIP | done |
| Project switcher | committed `9abd37d2d1` | green | code and a11y SHIP | done |
| Terminal: running program (chunk 1) | `crates/terminal/src/{pty_info,terminal,zenith_saved_text}.rs` | red proof 3 of 3 for the fixes, 9 before | R1 FIX, fixes written | green run, R2 on the fix diff |
| Problems (P-A) | `crates/zenith_problems` | fixes not run | code SHIP, a11y FIX, fixes written | green run, red proof of the fixes, R2 |
| TODO (T-A) | `crates/zenith_todo` | fixes not run | code FIX, a11y FIX, fixes written | same |
| WordPress W1, Laravel L1, Next.js N1 | `crates/zenith_{wordpress,laravel,nextjs}`, `assets/keymaps/zenith.json` | first version green, fixes not run | R1 FIX, fixes written | green run, red proof of all new tests, R2 |
| Close warning (chunk 2) | `crates/terminal_view/src/zenith_agent_tab*`, `crates/workspace/src/pane.rs`, `crates/settings_content/src/zenith.rs` | green, red proof seen | Opus R1 SHIP; its one SHOULD ("and N more" count) fixed | green run; commit after chunk 1, which it calls |
| cmd-shift-t (chunk 3) | `crates/terminal_view/src/{zenith_reopen,zenith_restore,zenith_restore_text,terminal_view,terminal_panel}.rs` | green, red proof seen | security SHIP with one SHOULD | the SHOULD, Opus code R1 |
| Updater picks the processor (A1) | `crates/zenith_about`, `Cargo.lock` | compiles, red proof seen, green run pending | security SHIP | Opus code R1 |

Red proof: run 52503509986 (`309f7d7147`), 46 of 46 targeted tests failed on their own assertion. Break script: `target/zenith-session-2026-12-29/break2.py` (this Mac only; run it on a copy, never on the repo).

**The SHOULD for cmd-shift-t:** a local shell closed in a remote project comes back as a shell on the server. Do not remember such a tab (about 6 lines in `remember`, plus a remote test row). Also drop kept text of workspaces that are gone (`keep`).

**Order of work**
1. Run 52513103226 green, or fix what it shows.
2. The cmd-shift-t SHOULD. A file row at the project root is spoken "a.txt, a.txt, 2 items": leave the path out when it equals the name.
3. Reviews from the table (Opus), then one commit per part, by path.
4. Break script for Problems, TODO and the three panels; push it to the red branch.
5. Chunk 4 (quit guard uses `running_program`), chunk 5 (docs), of `2026-12-29-terminal-close-reopen-plan.md`.
6. Intel Mac: A2 to A5 of `2026-12-29-intel-mac-and-windows-plan.md`. Switch starts at `beta`. Tester: a MacBook Pro 15" mid 2015 with macOS 12; send a checklist with the file. No Intel DMG to anyone without A1 in it.
7. Windows: only the plan so far. Show the owner before pushing the trial compile.
8. Ask for a production build, then look at it: side docks at 240 to 360 px, light theme, keyboard, VoiceOver, boards. Then ux-reviewer.

**Open, not fixed:** Copy Link on the nine settings whose key ends in `$` opens an empty page (`settings_ui.rs:796`, `:1585`; suggested for this batch); Laravel's route parser misses multi-line `->name()`, `Route::middleware(..)->get`, `resource`, `match`; Next.js reads only `app/` and `src/app/` at the folder root; TODO: saving during a full scan can bring old rows back; toolbars do not wrap in a side dock.

### Start With

none. Then `git status --short`, `git log --oneline -5`, `gh run view 52513103226 -R wp-sigmadevs/zenith`.

### Done

- Settings and search chunk: `69557e7c05` + `f6ab04a3eb`. Reviewed (Opus: SHIP), pushed.
- Shared panel parts: `cee91ff5d3` + `0303eb7279` (Tab moves the row again in Problems, WordPress, Laravel, Next.js). Reviewed (round 1 FIX, round 2 SHIP), pushed.
- Branch pushed up to `dd345ef9e2`; remote hash compared.
- Build `52291590410` (`2155ee8bf5`) checked on screen, dark and light: trust, switcher, Open dialog, Welcome, Search Everywhere, Problems, Settings and the Next.js panel work. WordPress, Laravel and TODO panels work with the old design.

### In Flight

- See the table above.
- Number field saves: local branch `wip/number-field-saves` (`18549e49fd`) on the home Mac, NOT pushed, NOT for merge, on hold. See "Rejected".
- Later: Local History, Scratches, Agent review, dialog chunk C. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 on hold.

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
