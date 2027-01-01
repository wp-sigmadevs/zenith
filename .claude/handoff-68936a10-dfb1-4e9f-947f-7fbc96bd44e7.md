## Handoff — Zenith — 2026-12-31, late evening (home)

The only brief. The one before it, with the measurements and history of the office sessions: `git show cc2ad3823b:.claude/handoff-bf548551-d92e-45da-a3f1-db63b1f4b295.md`. The state before today: `git show e56670054d:.claude/handoff-68936a10-dfb1-4e9f-947f-7fbc96bd44e7.md`.

### Resume With

> Continue Zenith from the one `.claude/handoff-*.md`, branch `ui/boards-batch-1`. Pushed up to `0c580acc11`; the commits after it are local and wait for the owner's word. Look at the list under "To see in the installed build", then go on with the task list.

### Start With

`git status`, `git log --oneline origin/ui/boards-batch-1..`, `df -g ~`. On the office Mac no Rust runs (`.claude/no-cargo.local`). At home builds stop under 30 GiB free.

### Done at home, 2026-12-31 evening

- Build 93553af (run 52945146344) is in `/Applications`; the app before it is in `target/app-backup-2026-12-24/`. `target/debug` was deleted once. The GitHub branch `test/batch-2026-12-29` is deleted.
- Screen check of the three panels, dark and light, about 268 to 620 px, bottom dock, empty, error and WordPress loading. Samples, profile and `start.sh <sample>`: `target/panels-home/` (untracked), pictures in `shots/`. The `crop/` folder is wrong for 15 of 17 pictures: do not use it.
- Item 7 and the ux-reviewer's findings are built (Sonnet) and reviewed (Opus, three rounds, the last without MUST or SHOULD). Local gates, rc=0: Laravel 152, Next.js 131, zenith_ui 144, WordPress 146 tests; clippy; `cargo check -p zenith`; fmt.
- Correction: "Every new test fails without its fix" (below) was wrong. `a_list_arriving_takes_the_focus_from_the_empty_card` cannot fail, because the workspace rescues the focus; `the_frame_that_drops_the_empty_card_has_the_focus_on_the_list` guards it now.

### Done at home, 2027-01-01

- Production build 53034796812 (`b3a4fc6319`) is in `/Applications` as `0.0.0-dev.gb3a4fc6`, hash and signature checked; the app before it is in `target/app-backup-2027-01-01/`. Looked at, see below. `target/debug` was deleted again.
- Production build 53140447543 (`2724d01dcb`, with the badge fix) is in `/Applications` as `0.0.0-dev.g2724d01`, hash and signature checked; the app before it is in `target/app-backup-2027-01-01-b3a4fc6/`. Badge fix seen in it at four more widths, narrow to wide, dark: PAGE stays on `/about` and `/blog`, all badges at the right edge. A handler's methods go together by design when they do not all fit.
- Four fixes after it, pushed, in no build: `b9c61a3f3f` Laravel says what it leaves out (limits, files that cannot be opened, no false "No API routes"); the commit after it, WordPress nested folders with `.gitignore` and folders that left WordPress. Opus: two rounds each, the last without MUST or SHOULD. Gates rc=0: Laravel 175, WordPress 178 tests, clippy, fmt, `cargo check -p zenith`; every new part has a red proof. Not seen in a running app.
- Agents must not use the LSP tool: rust-analyzer filled `target/debug` with 7 GiB and stopped the builds at 24 GiB free.
- PAGE badge fix: pushed, in that build. Name, group label and badges share the box with the 35 % floor; the badges' `flex_shrink` is 1e9, because 1000 cuts `/shop` with an ellipsis. Opus: one round, no MUST; its one SHOULD (a test for the right edge) is added and fails without the fix. Gates rc=0: Next.js 148 tests, clippy, fmt; `cargo check -p zenith` ran before that last test was added.

### WordPress tabs REST, Blocks, Enqueue (WP-C), from 2027-01-01 night
- Plan, approved with five yes: `project-docs/plan/ui/feedback/2027-01-01-wordpress-tabs-plan.md`. Seven code commits (C1 to C7), then docs (C8). Sonnet builds, Opus reviews, at most 3 rounds, local commits only.
- Done: C1 `64d91733d6` (tokenizer shared), C2 `005b56f336` (REST reader, 228 WordPress tests). Nothing shows in the panel before C5.
- C3 (`block.json`): built but not finished or reviewed, uncommitted in `crates/zenith_wordpress/`, same files in `target/zc-logs/wp-tabs/c3-stop/`. The builder was stopped for a shutdown on 2027-01-02 at 02:05, without a report. Its break-on-purpose run stopped at case 18 (under 30 GiB free) and restored the sources (`c3-red.txt`). One test run of its hook failed, most likely because it met a broken file: run the whole crate again first. Then the rest of the proofs, Opus review, gates, commit.
- Disk: 26 GiB free. rust-analyzer came back (child of Claude Code) and wrote 7.2 GiB in `target/debug/incremental`; a video render of the owner also fills the swap. Ask the owner before deleting `target/debug`.
- Then C4 (scripts and styles; measure 10,000 entries under 50 ms), C5 tab row and REST list, C6, C7.
- C5: every text through `visible_text`; an empty `permission_callback` has the warning too, so check its words.

### To see in the installed build

The four Laravel and WordPress fixes need the next build.

Seen in build `f83fefd` on 2027-01-01, dark only, all right: Next.js narrow and wide, unread file with the warning footer, empty card; WordPress narrow and wide, `wp-big` says "Limit reached"; Laravel at about 268 px with `/about` from `Route::view`.

Seen in build `b3a4fc6` on 2027-01-01, all right: the tab names WordPress, Laravel and Next.js in the bottom dock; badges on selected Next.js rows, dark and light; the three panels in the light theme, left and bottom; Laravel's ACTION cut at its start; a route file over 1 MiB ("2 routes · 1 file not read", sample `laravel-big`).

Not seen yet: tooltips, "Move to" in Laravel and Next.js (menus do not open in background control), the centred WordPress empty card (`wp-empty` lists 18 core hooks now), VoiceOver.

### Second batch, 2026-12-31 night (owner's yes)

- Laravel and Next.js warn about files left out by a limit; WordPress keeps the hooks of a nested folder that cannot be read; badge text has 4.5:1 on selected, hovered and plain rows; Laravel's ACTION is cut at its start and its footer names the problem before the place (five strings of `the_footer_counts_the_routes_it_cannot_list` changed with the owner's yes).
- Opus review: two rounds, no MUST. Gates rc=0: Laravel 160, Next.js 140, zenith_ui 145, WordPress 150 tests; clippy; `cargo check -p zenith`; fmt.
- The first batch is pushed (`f83fefdadb`). Production build of it: run 52993261843 (Apple Silicon, profile `release`; pass `-f profile=release -f arch=aarch64`, the default profile is the test one). It does not hold the second batch.

### Third batch, 2027-01-01 night (owner's yes)

- Bottom tabs say "WordPress", "Laravel", "Next.js" (`dock.rs`: three names and one filter). With rail labels on, the WordPress icon says "WordPress" instead of "Hooks"; accepted, cut from UI font size 17.
- WordPress: closing one of two nested folders keeps the hooks of files the other lists. Opus: two rounds, the last without MUST or SHOULD.
- Gates rc=0: Laravel 160, Next.js 140, zenith_ui 145, WordPress 165, workspace 385 tests; clippy; `cargo check -p zenith`.
- Not in: the PAGE badge fix (see "Done at home, 2027-01-01"). The owner agreed that `a_badge_is_whole_or_absent_and_the_last_ones_stay` no longer has to hide LOADING at 390 px.
- WP-C on Saturday: yes (owner, 2026-12-31). Opus plan and test table first.

### Left open

- WordPress (older): a git-ignored file that `file_scan_inclusions` includes is indexed by the first scan but dropped when it is saved; if the outer folder ignores a theme first and the theme leaves WordPress afterwards, its hooks stay until one of the two closes.
- Next.js, large projects only: "not all files read" can stay while a file with cut actions is remembered (`roots_to_relist`); a re-scan shows the ok mark until the cut file is read again (`set_left_out`), and past 20,000 files in a folder the actions note can go for good; saves during a relist queue extra listings (`setup.rs` ~633, use Laravel's `unlisted` filter); a batch that ends after the last app or the folder went can leave an old warning (`next_batch`).
- Laravel: "not all views read" stays after the extra views are deleted, until Refresh; a file fixed by `chmod` alone stays "not read" until it is saved. Older: a `bootstrap/app.php` that cannot be opened lists API routes without `/api`; with nested Laravel folders the files of the inner one can be missed; `Route::resource('a.a')` keeps a parameter that Laravel drops.
- Next.js, older, found by reading only: in a very deep route (six levels at 240 px) SERVER or CLIENT loses about 8 px at the right, because a long name keeps 35 % of the row. Both cannot hold there: the owner decides.
- Screen readers get the short footer texts, not the explanations. Tooltips can cut an escape in the middle (looks only).
- `cargo fmt --check -p workspace` fails at `workspace.rs:10306` (older).

### Task List: the rest of the weekend

6. [ ] With the owner, about 10 minutes: scratches with the real Claude Code (`claude`, `/ide`, select two lines, leave the scratch). Does it forget them?

**Saturday: round 3, first chunk (each chunk needs the owner's yes)**

9. [ ] WP-C, the WordPress tabs REST, Blocks and Enqueue. T2: Opus plan with a test table first, then Sonnet builds, gates, Opus review (at most 3 rounds). Data and expected results: `project-docs/plan/ui/feedback/2026-12-30-framework-panels-part-two-plan.md`, section 5.
10. [ ] Only if time is left: the Opus plan for LA-C (`php artisan route:list --json`). It runs a project's code, so plan and security review come before any building.
11. [ ] End of the day: one production build on the owner's yes, handoff, push on the owner's word.

**Questions for the owner, Friday morning**

- Start WP-C on Saturday? Recommended: yes, it is the largest gap to board 27.
- Trademark: keep the N icon, which resembles the Next.js logo? Recommended: keep it for now, decide before a release.

**Not at home:** the private items, unless the owner brings them. Do not push, merge or describe them. Beta.5 stays on hold.

**Later:** the rest of round 3 (WP-D, LA-D, LA-E, LA-F, NX-C, NX-D, P2), Local History, Scratches, Agent review, dialog chunk C.

Needs the owner's word: every push of a work branch, production builds, merges, round 3, changes to existing tests or upstream lines.

### Done on 2026-12-31

- Rounds 1 and 2 of the framework panels: built, reviewed, tested on GitHub, one commit per part: `cd12f42da5` UI, TODO, Problems; `becd5e06bb` PHPantom; `8dc9ef48fc` scratches with Claude Code; `9f23410422` Next.js and the `dock` settings; `a2ad6dc426` WordPress; `917f338bef` and `79f475ba19` Laravel; `e56670054d` Next.js test.
- The panels were compared with boards 27, 28 and 29 in build `917f338bef`, dark and light, wide and narrow. Eight differences, all fixed: `1bd3443d9d` (whole badges in narrow WordPress and Next.js rows, one backslash in callbacks, Laravel's magnifier, CLIENT on `error.tsx`) and `cbaa9236af` (Laravel NAME hides before ACTION is cut, footer tooltip, Next.js icon with one line in upstream's `icons.rs`).
- Tests: runs 52935349048 and 52943200699. Every new test fails without its fix: 52913121551, 52926735913, 52928369976, 52936357244, 52943200674. Only `test_groups_left_open_end_quickly` cannot be proven.
- Samples and a separate profile for screen checks: `target/panels-1231/` on the office Mac (untracked). Start: `open -g -n -a /Applications/Zenith.app --args --user-data-dir <profile> <project>`; quit before opening the next one.

### Decided on 2026-12-31

- A Markdown preview of a scratch counts as the scratch.
- The saved position of the three panels: `zenith.<name>.dock`.
- Laravel NAME hides when narrow; Rust on the office Mac stays forbidden, the one agreed exception is over.

### In Flight

- Nothing runs.
- `ui/00-design-tokens` was fast-forwarded to `6a70b450c4` and pushed on the owner's word; only docs commits came after it on `ui/boards-batch-1`.
- Held: `wip/number-field-saves` (`18549e49fd`, home Mac), not for push or merge.

### What Failed today

- The first red-proof workflow found no test names: cargo prints `target/debug/build/<crate>/...` now. Its parsing is fixed in the workflow of the `-red` snapshots.
- Four scratches tests failed only in parallel, because app notices are process-wide. They take turns now.
- I called the Laravel `total > 0` focus rescue redundant. It is needed after "Refresh"; the review found it.
- A second `open -n` with the same profile showed nothing: the project does not reach the running app.

### Blockers

- None. Disk at home was at 30 GiB on 2026-12-30: check it first.

### Worktrees

- None besides the main checkout. Deleted today: three merged local branches and the `-red` test branch. Local only: the private branches (office Mac), `wip/number-field-saves` and `ui-07b-b4-r3` (home Mac).

### Measurements (2026-12-31)

- Run 52935349048 (`b6a80d296d`): Laravel 143, Next.js 116, WordPress 125 tests passed; lint and app check green.
- Run 52943200699 (`93553afea8`, same code as `cbaa9236af`): test and lint jobs green. In its proof run 52943200674: expected 3, failed 3, nothing else failed. Proof run 52936357244: expected 6, failed 6.
- Production build 52912199692: Apple Silicon 2h19m30s, Intel 1h21m30s.
- At a panel of about 268 px Laravel's NAME column was about one letter wide; NAME needs about 520 px to show 64 px (arithmetic from the fixed widths, not measured).

### Rejected on 2026-12-31

- **Two separate shrinking wrappers for the WordPress badge and source.** Both would be cut, and so both hidden, on a small shortfall. One wrapping container drops the source first.
- **SERVER on an `error.tsx` without `'use client'`.** Next.js refuses such a file, so the badge would be false. It shows nothing.
- **Changing the shared `ToolFooter` for the tooltip.** Only Laravel's text gets long; the tooltip is on a wrapper there.

### Dead Ends (2026-12-31)

- Dragging a dock edge in the background a pixel outside the panel does nothing, without an error. Start on the panel's own first pixel.
- The first click on a background window only activates it.

### Reproduce (2026-12-31)

- Test snapshot: a commit with the working tree and a changed `CRATES:` line in `.github/workflows/zenith-tests.yml`, pushed to a `test/<name>` branch. Red proof: the same plus `.red/A/crates/...` and `.red/expected-A.txt`, pushed to `<name>-red` (example `d063fe31df`, may be gone from GitHub). The two old branches are deleted or about to be: ask before making new ones.
- At home: `CARGO_INCREMENTAL=0 cargo test --locked -p zenith_laravel -p zenith_nextjs -p zenith_wordpress -p icons`.

# Still valid from 2026-12-30 (decisions, rejected ideas, open questions, issues)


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

- **RISK:** Laravel shows wrong API addresses while `bootstrap/app.php` has an unpaired bracket (`route_scan.rs:142-167`, older); `Route::controller(X)->get()` shows `show`; files loaded inside a group with a prefix show a wrong address; an unclosed comment or string drops the routes after it until a good save.
- **RISK, rare:** a Next.js page deleted during a listing can stay (`setup.rs:260`, needs a change to an existing test); revoking trust while more than 20,000 files wait can lose a page; an app known only from `next.config` stays while its `package.json` is broken.
- **RISK, rare:** WordPress: a `/*` in a multi-line string hides class names up to the next `*/`; `new class {` right after a closing `*/` is missed; a normal hook with thousands of listeners has no row limit.
- **RISK:** `Installing` can stay set when the installing window closes (`zenith_php_tools.rs:1358`).
- **UNKNOWN:** in TODO and Problems: menus, focus rings, keyboard, VoiceOver, warning rows, empty and failed states; TODO at 300 px, dark at 360, light at 240. The new WordPress rows and counts were not seen on screen.
- **NOT DONE:** accessibility review of the shared parts.
- **RISK:** WordPress functions fix works only where Zenith's WordPress tools are installed; a `wordpress/` folder below the project root is not noticed.
- **RISK:** Laravel's singular rule is wrong for words such as movies, sizes, statuses, people.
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
