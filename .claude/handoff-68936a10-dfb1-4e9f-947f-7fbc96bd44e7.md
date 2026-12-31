## Handoff — Zenith — 2026-12-30, night (home, paused by the owner)

## Update — 2026-12-31, office (read this first; the older text below is history where it differs)

### Done today (all on `ui/boards-batch-1`, pushed up to `e56670054d`)
- Rounds 1 and 2 of the framework panels: built, reviewed (three rounds), tested on GitHub, one commit per part: `cd12f42da5` UI/TODO/Problems, `becd5e06bb` PHPantom, `8dc9ef48fc` scratches with Claude Code, `9f23410422` Next.js and the `dock` settings, `a2ad6dc426` WordPress, `917f338bef` Laravel, `79f475ba19` Laravel footer and focus, `e56670054d` Next.js test.
- Proof that the new tests fail without their fixes: runs 52913121551, 52926735913, 52928369976. One speed test (`test_groups_left_open_end_quickly`) is a guard and cannot be proven.
- Production build 52912199692 (`917f338bef`, both Macs) succeeded; the Apple Silicon one is installed on the office Mac. It lacks `79f475ba19`.
- Task 1 to 4 of the list below are finished.

### In flight: screen check of the new build
- Samples and a separate profile: `target/panels-1231/` (untracked). Start: `open -g -n -a /Applications/Zenith.app --args --user-data-dir <profile> <project>`; a second start does not hand over, quit first.
- WordPress seen in dark, light and narrow; Laravel routes seen in dark. Both match the boards except the findings below.
- All three panels were seen in dark, light, wide and narrow (2026-12-31). Not seen: bottom dock, "Move to", empty, loading and error states. A scratch with the real Claude Code is still to be tried (`claude`, `/ide`, select two lines, leave the scratch: does it forget them?).

### Findings to fix in one batch
1. WordPress: a callback written `'Acme\\Admin'` is shown with two backslashes; PHP reads one.
2. WordPress, narrow: the "pattern" badge is cut to "patt" and the source to "."; hide the badge instead.
3. Laravel: the filter field has a funnel icon; the board and the WordPress panel have a magnifier.
4. Laravel footer is cut at 240 px: tooltip with the full text (recommended, waits for the owner's yes).

5. Next.js: a `/` row with four badges is cut at the default width and PAGE disappears; whole badges only, PAGE last to go.
6. Next.js: `error.tsx` lacks the CLIENT badge of the board.
7. Laravel, narrow: NAME and ACTION shrink to "a…" and "Pro…"; hide NAME (waits for the owner's yes, the board is silent).
8. Next.js rail icon is `</>`, the board shows the Next.js mark; needs a new icon file and lines in upstream's `icons.rs` (owner's yes).

1, 2, 3, 5 and 6 are fixed in `1bd3443d9d` (run 52935349048 green, reviewed; proof run 52936357244). Not yet seen on screen: needs a new production build. Two review notes left open: a hidden badge leaves its room blank, and a WordPress pattern name may lose its last letter beside free room (`.flex_1()` instead of grow and shrink, `wp_hooks_panel.rs:1169`).

### Decided today
- A Markdown preview of a scratch counts as the scratch.
- The saved position of the three panels: `zenith.<name>.dock`.
- Rust on the office Mac stays forbidden; the one agreed exception was used and is over.


The only brief. The one before it, with the measurements and history of the office sessions: `git show cc2ad3823b:.claude/handoff-bf548551-d92e-45da-a3f1-db63b1f4b295.md`.

### Resume With

> Continue Zenith from the one `.claude/handoff-*.md`, branch `ui/boards-batch-1` (pull first). Round 1 of the framework panels is reviewed except WordPress round 3 and one PHPantom fix. Ask me the open questions first, then go on with the task list in order.

### Start With

`git pull --ff-only`, then `df -g ~`: builds stop under 30 GiB and the home Mac is exactly there. At home ask first whether `target/debug` (32 GiB) may be deleted. On the office Mac no Rust runs (`.claude/no-cargo.local`): only the reviews, the plan and the docs can go on there.

### Task List

In this order, on the owner's "go". Way of working: one Sonnet builder at a time (failing test first), the main session retests and commits, Opus reviews the fix diff, at most 3 rounds.

1. [ ] WordPress round 3, the last (Opus, only the diff of `0fa7df7a2a`).
2. [ ] Small fixes, each with a test that fails first: Laravel `zenith_laravel.rs:203-210` must also check `!held.unpaired` (test: two broken saves in a row); WordPress `wp_hooks_panel.rs:302-318` must put the pattern's own name first in the sort key.
3. [ ] PHPantom, `wordpress_stubs.rs:23`: a parent folder with a WordPress plugin next to a Laravel project, or next to a child with its own `vendor/php-stubs/wordpress-stubs`, must send nothing. Test: `stubs_for(work, &[], home)` is `None`. Then an Opus review.
4. [ ] Red proof of the original round 1 tests, `1858eb981c` and `495976942a`.
5. [ ] The seven UX fixes (question 1), one batch, then ux-reviewer again on a new build.
6. [ ] Round 2 panels, one commit each: WP-B, LA-B (needs question 2), NX-B. Plan section 5; what they can use is listed under In Flight.
7. [ ] Boards check, accessibility and ux-reviewer on the three panels: needs a production build, ask the owner.
8. [ ] Docs of the plan's last step: plans 19, 25, 40, 41, 42, UI-26, UI-27, UI-28.

Needs the owner's word: every push, production builds, merges, round 3 of the plan, changes to existing tests beyond the eight approved, deleting `target/debug`.

### Done

- Pushed on the owner's word: `86c33451bc..cc2ad3823b` and the docs commit with this brief.
- The only red test of run 52747781253 was `test_no_dangling_icons`: two icon files were never listed (`cb4203396c`, two lines in upstream's `icons.rs`).
- Reviews of round 1 (Opus). SHIP: shared UI, icons, Welcome, scratch sharing, Next.js (after 3 rounds), Laravel (after 3 rounds). WordPress: round 2 had no MUST, its fixes are in `0fa7df7a2a`.
- `1858eb981c`: settings sync asks before a new scratches folder is applied.
- Production build `92b3311db4` seen on screen: TODO and Problems, dark and light. ux-reviewer: NEEDS CHANGES, see question 1.

### In Flight

- Nothing is running and nothing is uncommitted.
- Framework panels part two, plan `project-docs/plan/ui/feedback/2026-12-30-framework-panels-part-two-plan.md`. The owner approved rounds 1 and 2; round 3 needs a yes per chunk. For round 2: Laravel `all_routes()` (`also_patch` = "PUT or PATCH"); Next.js `pages_routes_sorted`, `server_actions_sorted`, `boundary`, `unread_count`, `first_unread`, `apps`, `next_version`; WordPress `HookSummary.pattern` and `.uncounted`, `core_version()`, `unread_count()`, `first_unread()`, and `Wiring.progress`, which still has to be handed to the panel. Do not call `tool_skeleton` with an empty list; wrap `EmptyState` in a named `Role::Status`; two `ZBanner`s with the same text share an id.
- A second private item: local branch on the office Mac. It is tested on the office Mac, not at home. Do not push, merge or describe it; ask the owner.
- `wip/number-field-saves` (`18549e49fd`): local on the home Mac, NOT for push or merge, on hold. See "Rejected".
- Later: Local History, Scratches, Agent review, dialog chunk C. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 on hold.

### Questions for the owner (new, all recommended yes)

1. The seven UX fixes, with the test changes for a and e? (a) TODO's toolbar rows wrap in a side dock, also `Segmented` (`choice.rs:355`); (b) the Problems badge counts the current scope; (c) contrast of chip marks in the light theme; (d) muted text on grey; (e) sources read "PHPantom" and "TypeScript"; (f) tooltips for the severity buttons; (g) tooltips for cut TODO texts.
2. Change `test_an_array_action_is_shown_and_found_as_controller_at_method` to expect "Closure"? LA-B needs it.
3. Keep Laravel route names in completion when the address is unknown?
4. Refuse a scratches folder at `/`, home, or a parent of Zenith's data folder?
5. Stop sharing an old scratch selection once the user leaves the scratch?
6. WordPress patterns with a start under four letters: "not counted" instead of "0 listeners"? One test pins the 0.
7. Delete `target/debug` at home when no cargo is running? The next build is then cold.

### Questions for the owner (older)

1. Sub-page heading "AI › Edit Prediction" as on board 102? Rec: yes.
2. Problems and TODO without a repeated title, ⋮ and hide under the dock tabs? Rec: keep.
3. File group rows 24 px (token), not 26 (board)? Rec: 24.
4. With the system file panel off, cmd-O opens one folder only. Decide before a release.
5. Copy Link on the nine settings whose key ends in `$` opens an empty page (`settings_ui.rs:796`, `:1585`). Fix in this batch? No answer yet.
6. The open point of the private item. Its branch stays local: do not push, merge or describe it.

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

- 2026-12-30, night: pause after the running tasks; push; notes and handoff.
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

### What Failed

- Our own review fixes caused new faults three times, all with green tests: Next.js dropped routes in very large projects, a half-typed Laravel save emptied the route list, and WordPress took comment text for a class name. The next Opus round found each.
- Listing 200 pattern rows before sorting them: a saved file moved to the end and its row disappeared.
- Starting five writer agents on the office Mac: `writer-gate.sh` ran `cargo check` when one reported back. Now off there by `.claude/no-cargo.local`.
- Adding a fixed list of credential file names for outside files: a Supercharger guard refused the edit. Not worked around; hence scratches only.
- Calling the Laravel focus code redundant because its removal kept 61 tests green. The missing thing was a test for the command palette.
- Patching the number field four times: every Opus round found a new blocker in the previous fix, with green tests and clippy.
- Running `Contents/MacOS/*` of a downloaded app: it opened the owner's REAL profile. Four junk tabs (`--help`, `phpantom_lsp`, `git`, `zed`) may come back in the `zenith` window.

### Blockers

- Disk at home: 30 GiB free, exactly the stop line (question 7).

### Worktrees

- None besides the main checkout. Local branches without a remote: the private ones (office Mac), `wip/number-field-saves` and `ui-07b-b4-r3` (home Mac).

### Files Touched

`git log --stat 86c33451bc..`. Notes: last section of `project-docs/docs/guides/fork-findings.md`; `.claude/agent-memory/` (`framework-index-facts.md`, `overlapping-worktree-test-trap.md`, `phpantom-config-facts.md`, `gpui-side-dock-and-chip-facts.md`). Untracked and not ours: `.claude/settings.local.json.bak`.

### Measurements

- Home, `cargo test --locked -p <crate>`, rc=0: zenith_wordpress 90 (`0fa7df7a2a`), zenith_laravel 106 (`7764cb548e`), zenith_nextjs 92 (`896e74269d`), zenith_settings_sync 1088 and zenith_ui 139 (`495976942a`). Clippy with `-D warnings` and `cargo check -p zenith` rc=0 for the first three. Clippy was not run for `cb4203396c`, `1858eb981c`, `495976942a`.
- Round 1 code at `86c33451bc` plus the icon fix: ide_server 356, php_tools 131, rails 36, welcome 126, icons 2, all passed.
- Hostile input before the fixes: WordPress kept 40,812,640 bytes of callback text from a 622,290 byte file; Laravel's nested arrays took 18.67 s against a 3 s limit (debug build).
- Contrast in the light theme, computed from the theme's colours, not measured on screen: FIXME dot on a pressed chip 1.07, warning 2.10, error 2.29 (needs 3).
- Production build 52725669043: Apple Silicon 2h15m26s, Intel 1h56m37s.

### Rejected — do not rebuild

- **"PHPantom forgets the stub folder after a settings change."** Its source at `b759b41da6` (`server.rs:319-334`) keeps the folder when a message carries none.
- **WordPress: accept `Class X` only when the next line starts a body.** It breaks `test_this_in_a_class_or_trait_is_named_after_it`. Block comments are tracked across lines instead.
- **Sharing every active outside file with Claude Code.** The review showed that text selected in files with keys would be sent, because the default private names do not cover them. Scratches only until such a list exists.
- **Removing `switch_tab` and `chips_focus` from the Laravel panel.** From the command palette the workspace does not catch the lost focus: the keyboard went to the editor (`focus_is` gave `(false, false)`). `show_views_from_the_palette_leaves_a_chip_for_the_list` guards it now.
- **"Any `claude-code` path segment means Claude."** Quit was silent for `/work/claude-code/bin/server`. Only the npm package counts.
- **Number field: telling the field's own saves from outside changes by value** (`sent_values`, `same_on_file`). Killed by four review rounds: a limit of 72 left 100 on screen; 0.8 plus a step is 0.90000004 and comes back as 0.9; a typed 60 became 660; 0.75 over 0.8 is dropped where one decimal is shown. Proposed instead, not approved: remember the exact text at focus-in, save on leaving only if it changed, never replace text during unsaved typing, reject `NaN`.

### Dead Ends

- Computer use in the background: in-app menus and the Restricted Mode dialog did not open from clicks. Settings of the test profile were used instead.
- Sorting the step 4 findings by severity: the first-round review reports are not on the home Mac. The fix diffs came from the snapshots `470abf46ad..da19759ed8` and `da19759ed8..c4f776a381`.
- Computer use on a bare `target/debug/zed`: no bundle id. Use the DMG.
- The office break script `break2.py` is not in git; its result is the red commit `309f7d7147`, base `da19759ed8`.

### Open Questions

- "Failed to run package-version-server" stood in the status bar of the demo project. Not looked into.
- Does revoking trust ask for a restart? Until one, Next.js still reads changed files of an indexed folder.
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

- **BROKEN:** PHPantom's WordPress functions also reach a Laravel project when both sit in one parent folder. Fix: task 3.
- **BROKEN:** TODO's toolbar is cut off in a side dock; the Problems badge counts the project while the list shows one file. Fix: question 1.
- **RISK:** WordPress `0fa7df7a2a` has no review. Fix: task 1.
- **RISK:** a Laravel file that is broken at its first read keeps its partial list until a good save. Fix: task 2.
- **RISK:** past 200 rows a WordPress pattern hides its own listeners first. Fix: task 2.
- **RISK:** Laravel shows wrong API addresses while `bootstrap/app.php` has an unpaired bracket (`route_scan.rs:142-167`, older); `Route::controller(X)->get()` shows `show`; files loaded inside a group with a prefix show a wrong address; an unclosed comment or string drops the routes after it until a good save.
- **RISK, rare:** a Next.js page deleted during a listing can stay (`setup.rs:260`, needs a change to an existing test); revoking trust while more than 20,000 files wait can lose a page; an app known only from `next.config` stays while its `package.json` is broken.
- **RISK, rare:** WordPress: a `/*` in a multi-line string hides class names up to the next `*/`; `new class {` right after a closing `*/` is missed; a normal hook with thousands of listeners has no row limit.
- **RISK:** `Installing` can stay set when the installing window closes (`zenith_php_tools.rs:1358`).
- **UNKNOWN:** in TODO and Problems: menus, focus rings, keyboard, VoiceOver, warning rows, empty and failed states; TODO at 300 px, dark at 360, light at 240. The new WordPress rows and counts were not seen on screen.
- **NOT DONE:** accessibility review of the shared parts.
- **RISK:** WordPress functions fix works only where Zenith's WordPress tools are installed; a `wordpress/` folder below the project root is not noticed.
- **RISK:** Laravel's singular rule is wrong for words such as movies, sizes, statuses, people. `Route::view`, `redirect` and `singleton` are not listed.
- **RISK:** WordPress pattern counting can run on the main thread; cost not measured. A `class` after other code on its line is not seen.
- **RISK:** a scratches folder set to a broad path (home, `/`) shares what lies under it.
- **RISK:** tests `run_fix` (7 of them) still use the old in-place code, which only tests compile now. Fix: rewrite them, owner's word.
- **RISK:** in Problems the hidden count of a git scope comes from its run, not from later saves.
- **UNKNOWN:** whether the release job's token lists drafts ("Refuse to keep a withdrawn Intel file").
- **RISK, minor:** `node --require x …/claude-code/cli.js` and `bun run` are not seen as Claude, so quit asks once too often.
- **RISK:** quit says nothing about Codex or Gemini without a known tab title, also while they work, nor about terminals in the agent panel. Fix: not done.
- **UNKNOWN:** of this batch only TODO and Problems have been seen on screen; nothing ran on Linux or Windows. "Forked without exec" on Linux has never run.
- **NOT DONE:** tests for the focus rings, the Next.js sort, the age column in a narrow TODO panel and `this.#n`.
- **RISK, macOS:** expect silence from VoiceOver on Up and Down in a panel's filter field (from reading, not heard). Needs a gpui addition.
- **RISK, rare:** a closed tab's last folder can be old or another tab's (`pty_info.rs`, `load`); `zenith_foreground_program` can read old arguments after `exec` (autosaved text only); with equal hook lines or problems the selection can land on the wrong twin.
- **BROKEN (older):** a click in and out of a number field on a project page writes the value to the project file; decimal fields accept `NaN`; a number typed right after an arrow-key step can be lost. Fix: on hold.
- **Open, older:** toolbars of the three framework panels do not wrap in a side dock; `mcp_servers_page.rs:91` has no file in its row id; `key_hint_text` shows only the first keystroke; a `ToolSwitch` without a label has an empty accessible name; `cargo fmt --all -- --check` fails in `agent_ui`, `go_to_line` and `ui`.
