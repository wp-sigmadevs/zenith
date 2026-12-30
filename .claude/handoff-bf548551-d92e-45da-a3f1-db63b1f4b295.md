## Handoff — Zenith — 2026-12-30, 18:35 (office, going home)

The only brief. The one before it, with the full history of steps 1 to 5: `git show 2781dd9125:.claude/handoff-724b80b2-cfbf-43ce-b435-a35f30841c86.md`.

### Resume With

> Continue Zenith from the one `.claude/handoff-*.md`, branch `ui/boards-batch-1` (pull first). Framework panels part two, round 1 (data), and scratch sharing with Claude Code are pushed; they compile and lint clean, but are NOT reviewed and have no red proof. Read the test run, fix what is red, review (T2, Opus), then build round 2 (the panels).

### Start With

`git pull --ff-only`; `gh run view 52747781253 -R wp-sigmadevs/zenith` (tests of the same code; the test job was restarted at 18:35) or run them at home, see Reproduce; `gh run view 52725669043 -R wp-sigmadevs/zenith` (production build of `92b3311db4`). A leg "cancelled" with 0 steps: `gh run rerun <id> --failed -R wp-sigmadevs/zenith`.

### Progress at home (2026-12-30, night) — read this before the task list

Not pushed: `git log origin/ui/boards-batch-1..`. Way of working: Sonnet builder per crate, one at a time (failing test first), main session retests and commits, Opus reviews the fix diff, at most 3 rounds.
- Tasks 1 and 2 done: only `test_no_dangling_icons` was red (two icon files never listed), fixed in `cb4203396c`. All nine crates pass at home.
- Task 4, reviews: shared UI, icons, Welcome SHIP. Scratch sharing SHIP, plus `1858eb981c` (settings sync asks before a new scratches folder). Next.js SHIP after round 3. Laravel SHIP after round 3 (last). WordPress: round 2 fixes committed (90 tests pass), round 3 (last) NOT run.
- PAUSED by the owner, 2026-12-30 night. Nothing is running. Resume only on the owner's word, in this order: WordPress round 3 review, PHPantom fix and its review, red proof, then the owner's answers.
- Small fixes left by the reviews: Laravel `zenith_laravel.rs:203-210` must also check `!held.unpaired` (a second broken save keeps the first partial list; one line plus a test with two broken saves); Laravel `route_scan.rs:142-167` gives wrong API addresses while `bootstrap/app.php` has an unpaired bracket (older); WordPress `wp_hooks_panel.rs:302-318`: past 200 rows a pattern's own listeners are hidden first, put the own name first in the sort key.
- PHPantom: "stub path lost after a settings change" is refuted (`server.rs:319-334` at `b759b41da6`). LEFT: `wordpress_stubs.rs:23` sends the stubs for a parent folder that also holds a Laravel project or a child with its own stubs package; `zenith_php_tools.rs:1358` leaves `Installing` true when the installing window closes.
- Task 5, red proof: done for every fix of tonight; NOT done for the original round 1 tests, `1858eb981c` and `495976942a`.
- Task 6: build `92b3311db4` seen on screen. ux-reviewer: NEEDS CHANGES. Seven fixes wait for the owner: wrap TODO's rows in a side dock (also `Segmented`, `choice.rs:355`), Problems badge = current scope, light chip mark contrast, muted text on grey, source names "PHPantom"/"TypeScript", tooltips for severity buttons and for cut TODO texts.
- Open questions: the seven UX fixes and their test changes; the Laravel "Closure" test (needed for round 2 of the panels); keep route names in completion when the address is unknown; refuse a scratches folder at `/`, home or a parent of the data folder; stop sharing a scratch selection after leaving it; WordPress patterns with a start under four letters say "0 listeners" (a test pins it); delete `target/debug` (32 GiB; disk at 30 GiB, exactly the stop line, no approval yet).
- Known, not fixed: a Next.js page deleted during a listing can stay; Laravel `Route::controller(X)->get()` shows `show`; files loaded by a group with a prefix show a wrong address.

### Task List (home session)

Do them in order. Skip 3.

1. [ ] `git pull --ff-only` on `ui/boards-batch-1`. Check that `.claude/no-cargo.local` does NOT exist at home.
2. [ ] Test round 1 (commands under Reproduce), or read run 52747781253. Fix what is red.
3. SKIP at home. Private item: it stays on the office Mac and is tested there, at a time agreed with the owner. Never push or describe it.
4. [ ] Opus security review, round 1, per part: `a97ed705f8` (scratch sharing: second review), `fa5cb5523c` (Laravel), `2155f53b6d` (Next.js), `a628ba8624` (WordPress), `ca7ce59da6` (PHPantom), `d6dcd6c060` (Welcome). One normal review for `20d46d69f2` and `34da8d0f01`.
5. [ ] Red proof: every new test fails without its fix.
6. [ ] Production build 52725669043: download, install, look at TODO and Problems on screen (light, dark, 240 to 360 px), then ux-reviewer. It does not hold round 1.
7. [ ] Round 2, one commit each: WP-B, LA-B, NX-B (plan, section 5). Ask the owner first about the closure test named under In Flight.
8. [ ] Boards check, accessibility and ux-reviewer on the three panels. This needs a new production build: ask the owner.
9. [ ] Docs of the plan's last step: plans 19, 25, 40, 41, 42, UI-26, UI-27, UI-28.

Needs the owner's word: every push, production builds, merges, round 3 of the plan, the list of private file names for outside files, and the questions below.

### Done

- 2026-12-30 evening, `8714003177..a97ed705f8`, "(not compiled yet)" in the titles is out of date: lint of run 52747781253 (clippy on the nine crates, `cargo check -p zenith -p zed`, release script tests) is green on the same code. Not reviewed. One commit per part: K1 `20d46d69f2`, K2 `34da8d0f01`, P `ca7ce59da6`, D `d6dcd6c060`, LA-A `fa5cb5523c`, NX-A `2155f53b6d`, WP-A `a628ba8624`, scratch sharing `a97ed705f8`.
- 2026-12-30 afternoon, pushed `63fb66695e..92b3311db4`: Laravel route parser `263de2bf4f`; sidebar recent list asks which window `c2fd1acdf9`; TODO part two `14a8f21bdb`; Problems engine `2bbeb99487`, screen `4ee1e98b84`, last fixes `git log 763f36da41..92b3311db4`; empty editor page kept out of the terminal panel `67938b98f0`; plans `763f36da41`. Opus reviews: SHIP on all. File > Open Recent asks which window: `264e85e372`.
- Intel build works: run 52683201091 (`422eced97b`), both DMGs; the Intel app started on the runner. One colleague has the link.
- 2026-12-30 morning: `02e2e4e384` Intel Mac build (plan A2, A3, script tests of A4; switch `.github/publish-intel` = `beta`), Opus round 1 SHIP with one SHOULD, fixed, round 2 SHIP. `daa9138af8` Claude started with npx, Opus SHIP. GitHub run 52678566439 on the same tree: 1,755 passed, 0 failed, clippy, app check and release script tests green.
- Step 4, red proof of the first-round review fixes: 26 removals, 25 caught by a test. The 26th was the Laravel focus code, see "Rejected".
- Step 5: quit, restart and closing a window or project use the check of closing a tab (`2b1ebb3383`). Docs: `349c3cb00c`.
- Opus review, two rounds, over `e46fd80480`, `5a8fc12897`, `596e937e8a`, `2b1ebb3383`: round 1 gave 2 MUST and 2 SHOULD, all reproduced and fixed in `853f255532`, `8d9eb8f442`, `f0c08ba071`. Round 2 over the fixes: SHIP.
- Pushed on the owner's word: `6564a5cadc..2781dd9125`.

### In Flight

- Framework panels part two, plan `project-docs/plan/ui/feedback/2026-12-30-framework-panels-part-two-plan.md`. The owner said yes to rounds 1 and 2, questions 2, 3, 4, 6 and 10, the eight test changes and the three upstream lines of K2. Round 3 still needs a yes per chunk.
  - Round 1 is pushed: P (WordPress functions), D (Welcome label), K1, K2, LA-A, NX-A, WP-A. K2's test sits in `crates/zenith_rails`. Left: tests, Opus review per part, red proof. Then WP-B, LA-B, NX-B.
  - For round 2: Laravel `all_routes()` (`also_patch` = "PUT or PATCH"); Next.js `pages_routes_sorted`, `server_actions_sorted`, `boundary`, `unread_count`, `first_unread`, `apps`, `next_version`; WordPress `HookSummary.pattern`, `core_version()`, `unread_count()`, `first_unread()`, and `Wiring.progress`, which still has to be handed to the panel.
  - LA-B must also change `test_an_array_action_is_shown_and_found_as_controller_at_method` (expects "–" for a closure): ask the owner first.
- Claude Code sees the active scratch (`crates/zenith_ide_server`, `a97ed705f8`). The owner limited it to scratches; other outside files stay refused until a list of private file names exists, which the owner adds or allows. The first version passed run 52739490409; the pushed version needs its test result and a second security review (Opus; also: can a project's settings change `zenith.scratches.directory`?).
- Production build 52725669043 (`92b3311db4`, profile `release`): Intel done, Apple Silicon started again at 18:05. Then download, look at TODO and Problems on screen, ux-reviewer.
- A second private item: local branch on the office Mac, papers in `.git/zenith-private/`. It is tested on the office Mac (owner, 2026-12-30), not at home. Do not push, merge or describe it; ask the owner.
- `wip/number-field-saves` (`18549e49fd`): local on the home Mac, NOT for push or merge, on hold. See "Rejected".
- The office Mac runs no Rust: the untracked file `.claude/no-cargo.local` makes `writer-gate.sh` skip cargo there (`4ad2b37ee3`). Do not create it on the home Mac.
- Later: Local History, Scratches, Agent review, dialog chunk C. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 on hold.

### Order of work

1 to 5. Done.
6. Intel Mac, plan `project-docs/plan/ui/feedback/2026-12-29-intel-mac-and-windows-plan.md`: builds. With the switch on `beta` a failed Intel leg holds the release. Left: README lines 24, 100 and 142 with the first release that has an Intel file. Tester: a MacBook Pro 15" mid 2015 with macOS 12; send a checklist with the file. No Intel DMG to anyone without A1 (`562b73e94e`) in it.
7. Windows: only the plan so far. Show the owner before pushing the trial compile.
8. Look at the production build: side docks at 240 to 360 px, light theme, keyboard, VoiceOver, boards, and the quit question. Then ux-reviewer.

**Rules**
- No Rust on the office Mac (only `rustfmt`), except essential tests of the private item at a time agreed with the owner. The home Mac runs tests locally.
- Pushes to `test/batch-2026-12-29` and its `-red` branch are allowed without asking (they start `zenith-tests.yml`). `ui/boards-batch-1`, production builds and merges need a yes each time; the yes of 2026-12-30 is used.
- Red proof: `-red` now goes green when every test in `.red/expected-*.txt` fails with its fix taken out (workflow in `161757cfa7`).
- `recent_projects` or `title_bar` in the same clippy run as `workspace` fails with "Mock not covered": only the crate selection, not the code.
- A GitHub job that finds no free Mac in 15 minutes is "cancelled" with 0 steps: `gh run rerun <id> --failed -R wp-sigmadevs/zenith`.
- The commit hook reads the message literally: use `-F <file>`, not a shell variable in `-m`.

### Decisions Made (owner)

- 2026-12-30 evening: Claude Code gets the selection in scratches only, not in other outside files; consent line "See your current selection, also in scratches, and open project files"; earlier "Always allow" answers stay.
- 2026-12-30 evening: Laravel lists unnamed routes, in file order, with `/api` where `bootstrap/app.php` says so; WordPress says "Could not read N files"; the Next.js icon stays.
- 2026-12-30: the older command "PHPCBF: fix the whole file" uses the safe path of Fix All; it leaves files with mixed line endings or not in UTF-8 alone. With no editor open Problems says "No file is open.". The empty editor page is for centre panes only (`pane.rs`).
- 2026-12-30: opening a recent project asks which window from every list; "Don't ask again" is undone in Tools > Confirm Window to Open Project In.
- 2026-12-30: remove the Laravel focus code (yes, then put back after the review); start step 5; run the review; push once it passed.
- 2026-12-29: quit uses the tab's check (all four terminal questions yes). An idle Claude or Codex does not ask at quit; Enter stays Quit there.
- 2026-12-29: Intel Mac build in the next update; a failed Intel build holds the release while Intel is on the page. Windows is its own project: no release without a tester, no certificate yet.
- 2026-12-29: number field redesign: **no**. Ask before starting it.
- 2026-12-29: the `rust-analyzer-lsp` plugin is off on the office Mac only; no global settings changes.
- 2026-12-28: test builds are production builds, never debug.
- Older: `project-docs/plan/ui/feedback/2026-12-27-board-batch-decisions.md`.

### Questions for the owner

1. Sub-page heading "AI › Edit Prediction" as on board 102? Rec: yes.
2. Problems and TODO without a repeated title, ⋮ and hide under the dock tabs? Rec: keep.
3. File group rows 24 px (token), not 26 (board)? Rec: 24.
4. With the system file panel off, cmd-O opens one folder only. Decide before a release.
5. Copy Link on the nine settings whose key ends in `$` opens an empty page (`settings_ui.rs:796`, `:1585`). Fix in this batch? No answer yet.
6. The open point of the private item. Its branch stays local: do not push, merge or describe it.

### What Failed

- Starting five writer agents on the office Mac: `writer-gate.sh` ran `cargo check` when one reported back. Now off there by `.claude/no-cargo.local`.
- Adding a fixed list of credential file names for outside files: a Supercharger guard refused the edit. Not worked around; hence scratches only.
- Calling the Laravel focus code redundant because its removal kept 61 tests green. The missing thing was a test for the command palette.
- Patching the number field four times: every Opus round found a new blocker in the previous fix, with green tests and clippy.
- Running `Contents/MacOS/*` of a downloaded app: it opened the owner's REAL profile. Four junk tabs (`--help`, `phpantom_lsp`, `git`, `zed`) may come back in the `zenith` window.

### Blockers

none.

### Worktrees

- None besides the main checkout (the private one was removed on the owner's word; its local branch stays on the office Mac).
- Local branches without a remote: the private ones (office Mac), `wip/number-field-saves` and `ui-07b-b4-r3` (home Mac).

### Files Touched

`git log --stat 92b3311db4..`: the nine crates above, three approved upstream lines (`icons.rs`, two in `dock.rs`), `writer-gate.sh`, plan 06.
`git log --stat 6564a5cadc..`. Notes of this session: `project-docs/docs/guides/fork-findings.md` (last section), `.claude/agent-memory/rust-core-engineer/terminal-program-and-tab-close-facts.md`, `.claude/agent-memory/gpui-ui-engineer/gpui-list-panel-a11y-facts.md`. Untracked and not ours: `.claude/settings.local.json.bak`.

### Measurements

- Run 52747781253 (`14314c5212`, same crates as `a97ed705f8`): lint green; test job had 0 steps (no free Mac), restarted 18:35. Result unknown.
- Run 52739490409 (first version of the outside-file sharing, before the review fixes): zenith_ide_server 349, zenith_scratches 30 passed, lint green.
- GitHub run 52722842298 (code of `92b3311db4`), passed: inspections 153, Problems 73, TODO 102; clippy and app check green. Run 52718751098: workspace 383. Run 52713110929: Laravel 74, recent_projects 53.
- Red proof 52713842528: 70 tests of TODO, Laravel, recent projects and `pane.rs` failed as listed. Red proof 52723447154 (Problems): all but one listed test proven; `a_stopped_git_run_keeps_its_reason_after_another_run` did not fail because the wrong line was taken out (`inspect.rs:571` is the one).
- Home Mac, code of `f0c08ba071` (only docs after it), passed/failed: terminal_view 260/0, zenith_laravel 62/0, zenith_todo 48/0; clippy on the three with `--all-targets -- -D warnings` rc=0; `cargo check -p zenith` rc=0.
- workspace 382/0 at `2b1ebb3383`; that crate was not touched after it. Problems 41/0, WordPress 61/0, Next.js 56/0 in step 4; not touched since.
- Red before the review fixes: terminal_view 2 failed, zenith_laravel 1, zenith_todo 1 (old condition put back), each on its own assertion.
- Red proof of step 5, `zenith_agent_tab` tests: 4, 3 and 2 failed in three rounds, 86 passed after restoring.
- GitHub run 52678566439 (`791946f9e0`, same tree as `daa9138af8`), passed: settings_ui 144, terminal 180, Problems 41, title bar 148, TODO 48, terminal_view 261, workspace 382, about 245, Laravel 62, Next.js 56, zenith_ui 127, WordPress 61; 0 failed.

### Rejected — do not rebuild

- **Sharing every active outside file with Claude Code.** The review showed that text selected in files with keys would be sent, because the default private names do not cover them. Scratches only until such a list exists.
- **Removing `switch_tab` and `chips_focus` from the Laravel panel.** From the command palette the workspace does not catch the lost focus: the keyboard went to the editor (`focus_is` gave `(false, false)`). `show_views_from_the_palette_leaves_a_chip_for_the_list` guards it now.
- **"Any `claude-code` path segment means Claude."** Quit was silent for `/work/claude-code/bin/server`. Only the npm package counts.
- **Number field: telling the field's own saves from outside changes by value** (`sent_values`, `same_on_file`). Killed by four review rounds: a limit of 72 left 100 on screen; 0.8 plus a step is 0.90000004 and comes back as 0.9; a typed 60 became 660; 0.75 over 0.8 is dropped where one decimal is shown. Proposed instead, not approved: remember the exact text at focus-in, save on leaving only if it changed, never replace text during unsaved typing, reject `NaN`.

### Dead Ends

- Sorting the step 4 findings by severity: the first-round review reports are not on the home Mac. The fix diffs came from the snapshots `470abf46ad..da19759ed8` and `da19759ed8..c4f776a381`.
- Computer use on a bare `target/debug/zed`: no bundle id. Use the DMG.
- The office break script `break2.py` is not in git; its result is the red commit `309f7d7147`, base `da19759ed8`.

### Open Questions

- Do open files lose their "not found" marks without a restart once PHPantom is told where the WordPress functions are, and what does the 6 MB file cost in memory? Look in the app.
- Does real Claude Code show a scratch outside its folder? In a Zenith terminal: `claude`, `/ide`, open a scratch, select two lines.
- Does `bunx @anthropic-ai/claude-code@latest` stay in front, so that quit would ask about "bunx"? Settle it by running it and reading the front process.
- Do in-app menus that refocus before they dispatch (`context_menu.rs:825-827`) lose the focus like the palette? Suspected by the reviewer, only partly traced.
- Is the new quit question right in the running app, for `sudo` too? `sudo` has no quit test of its own.
- Why the first unpacked app would not relaunch ("Code Signature Invalid") although `codesign --verify` passed. A stale signature cache is a guess.
- Unverified: whether macOS Find fires on cmd-F in the three framework panels.

### Reproduce

- Round 1 at home: `CARGO_INCREMENTAL=0 cargo test --locked --no-fail-fast -p zenith_ui -p icons -p zenith_rails -p zenith_ide_server -p zenith_php_tools -p zenith_welcome -p zenith_laravel -p zenith_nextjs -p zenith_wordpress`; clippy on the same list with `--all-targets -- -D warnings`; `cargo check --locked -p zenith -p zed`.
- `CARGO_INCREMENTAL=0 cargo test --locked --offline -p terminal_view -p zenith_laravel -p zenith_todo --lib`; clippy on the same list with `--all-targets -- -D warnings`; `cargo check --locked --offline -p zenith`.
- Start a downloaded build: `open -g -n -a <copy>/Zenith.app --args --user-data-dir <empty folder> <project>`. A macOS password prompt may cover it: the owner answers it.
- Free disk below 30 GiB: with no cargo running and the owner's OK, delete `target/debug`.

### Issues

- **NOT DONE:** no review and no red proof for `20d46d69f2..a97ed705f8`; their tests have not finished anywhere.
- **RISK:** WordPress functions fix works only where Zenith's WordPress tools are installed; a `wordpress/` folder below the project root is not noticed.
- **RISK:** Laravel's singular rule is wrong for words such as movies, sizes, statuses, people. `Route::view`, `redirect` and `singleton` are not listed.
- **RISK:** WordPress pattern counting can run on the main thread; cost not measured. A `class` after other code on its line is not seen.
- **RISK:** a scratches folder set to a broad path (home, `/`) shares what lies under it.
- **UNKNOWN:** TODO and Problems part two have not been seen on screen. In the older build `422eced97b` start, trust, project tree, both panels and restore after a restart looked right; terminal use, the framework panels, Settings, the light theme and narrow docks were not reached because the office Mac was overloaded.
- **RISK:** tests `run_fix` (7 of them) still use the old in-place code, which only tests compile now. Fix: rewrite them, owner's word.
- **RISK:** in Problems the hidden count of a git scope comes from its run, not from later saves.
- **UNKNOWN:** whether the release job's token lists drafts ("Refuse to keep a withdrawn Intel file").
- **RISK, minor:** `node --require x …/claude-code/cli.js` and `bun run` are not seen as Claude, so quit asks once too often.
- **RISK:** quit says nothing about Codex or Gemini without a known tab title, also while they work, nor about terminals in the agent panel. Fix: not done.
- **UNKNOWN:** nothing of this batch has been seen on screen; nothing ran on Linux or Windows. "Forked without exec" on Linux has never run.
- **NOT DONE:** tests for the focus rings, the Next.js sort, the age column in a narrow TODO panel and `this.#n`.
- **NOT DONE:** ux-reviewer; accessibility review of the shared parts.
- **RISK, macOS:** expect silence from VoiceOver on Up and Down in a panel's filter field (from reading, not heard). Needs a gpui addition.
- **RISK, rare:** a closed tab's last folder can be old or another tab's (`pty_info.rs`, `load`); `zenith_foreground_program` can read old arguments after `exec` (autosaved text only); with equal hook lines or problems the selection can land on the wrong twin.
- **BROKEN (older):** a click in and out of a number field on a project page writes the value to the project file; decimal fields accept `NaN`; a number typed right after an arrow-key step can be lost. Fix: on hold.
- **Open, older:** toolbars of the three framework panels do not wrap in a side dock; `mcp_servers_page.rs:91` has no file in its row id; `key_hint_text` shows only the first keystroke; a `ToolSwitch` without a label has an empty accessible name; `cargo fmt --all -- --check` fails in `agent_ui`, `go_to_line` and `ui`.
