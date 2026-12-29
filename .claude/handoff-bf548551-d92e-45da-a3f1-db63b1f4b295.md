## Handoff — Zenith — 2026-12-30, night (home)

The only brief. The one before it, with the full history of steps 1 to 5: `git show 2781dd9125:.claude/handoff-724b80b2-cfbf-43ce-b435-a35f30841c86.md`.

### Resume With

> Continue Zenith from the one `.claude/handoff-*.md`, branch `ui/boards-batch-1` (`git fetch`, then compare with `origin/ui/boards-batch-1`). Steps 1 to 5 of "Order of work" are done, reviewed and pushed. Ask the owner: first the two small `AgentKind::detect` points, or straight to step 6 (Intel Mac)?

### Start With

`git status --short`, `git log --oneline origin/ui/boards-batch-1..HEAD` (this brief and the notes are a local commit unless pushed since), `df -h ~` (39 GiB free on 2026-12-30; runs need 30).

### Done

- Step 4, red proof of the first-round review fixes: 26 removals, 25 caught by a test. The 26th was the Laravel focus code, see "Rejected".
- Step 5: quit, restart and closing a window or project use the check of closing a tab (`2b1ebb3383`). Docs: `349c3cb00c`.
- Opus review, two rounds, over `e46fd80480`, `5a8fc12897`, `596e937e8a`, `2b1ebb3383`: round 1 gave 2 MUST and 2 SHOULD, all reproduced and fixed in `853f255532`, `8d9eb8f442`, `f0c08ba071`. Round 2 over the fixes: SHIP.
- Pushed on the owner's word: `6564a5cadc..2781dd9125`.

### In Flight

- Nothing running: no builds, tests, agents or GitHub runs started by this session.
- `wip/number-field-saves` (`18549e49fd`): local on the home Mac, NOT for push or merge, on hold. See "Rejected".
- Later: Local History, Scratches, Agent review, dialog chunk C. Merge into `ui/00-design-tokens` on the owner's word. Beta.5 on hold.

### Order of work

1 to 5. Done.
- **Small, before step 6 if the owner says yes** (both from round 2, found by reading, not reproduced), `AgentKind::detect` in `crates/terminal_view/src/zenith_agent_tab.rs`:
  - Claude started with `npx @anthropic-ai/claude-code` shows as "npm", so quit asks about it even when idle. Fix: also accept an argument that starts with `npm exec @anthropic-ai/claude-code`, with an optional `@version`; `npm install …` must stay npm. Test `detect` directly: `TestForeground` takes the text after the last `/` as the name and would pass without the fix.
  - A program opened on a file inside that npm package counts as Claude, so quit does not ask. Fix: use the path rule only when the program is node or bun. The `cli.js` row of `programs_ask_by_what_they_are` then needs another form.
6. Intel Mac: A2 to A5 of `project-docs/plan/ui/feedback/2026-12-29-intel-mac-and-windows-plan.md`. Switch starts at `beta`. Tester: a MacBook Pro 15" mid 2015 with macOS 12; send a checklist with the file. No Intel DMG to anyone without A1 (`562b73e94e`) in it. `script/verify-zenith-dmg:64` must require the program name `zed` before the next release.
7. Windows: only the plan so far. Show the owner before pushing the trial compile.
8. Ask for a production build, then look at it: side docks at 240 to 360 px, light theme, keyboard, VoiceOver, boards, and the quit question. Then ux-reviewer.

**Rules**
- No Rust on the office Mac (only `rustfmt`). The home Mac runs tests locally.
- Pushes to `test/batch-2026-12-29` and its `-red` branch are allowed without asking (they start `zenith-tests.yml`). `ui/boards-batch-1`, production builds and merges need a yes each time; the yes of 2026-12-30 is used.
- A GitHub job that finds no free Mac in 15 minutes is "cancelled" with 0 steps: `gh run rerun <id> --failed -R wp-sigmadevs/zenith`.
- The commit hook reads the message literally: use `-F <file>`, not a shell variable in `-m`.

### Decisions Made (owner)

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

- Calling the Laravel focus code redundant because its removal kept 61 tests green. The missing thing was a test for the command palette.
- Patching the number field four times: every Opus round found a new blocker in the previous fix, with green tests and clippy.
- Running `Contents/MacOS/*` of a downloaded app: it opened the owner's REAL profile. Four junk tabs (`--help`, `phpantom_lsp`, `git`, `zed`) may come back in the `zenith` window.

### Blockers

none. The on-screen check waits for a production build.

### Worktrees

none (main checkout only, `git worktree list` on 2026-12-30). Local branches without a remote: `wip/number-field-saves` (above) and `ui-07b-b4-r3` (`e7498a8635`, not looked at).

### Files Touched

`git log --stat 6564a5cadc..`. Notes of this session: `project-docs/docs/guides/fork-findings.md` (last section), `.claude/agent-memory/rust-core-engineer/terminal-program-and-tab-close-facts.md`, `.claude/agent-memory/gpui-ui-engineer/gpui-list-panel-a11y-facts.md`. Untracked and not ours: `.claude/settings.local.json.bak`.

### Measurements

- Home Mac, code of `f0c08ba071` (only docs after it), passed/failed: terminal_view 260/0, zenith_laravel 62/0, zenith_todo 48/0; clippy on the three with `--all-targets -- -D warnings` rc=0; `cargo check -p zenith` rc=0.
- workspace 382/0 at `2b1ebb3383`; that crate was not touched after it. Problems 41/0, WordPress 61/0, Next.js 56/0 in step 4; not touched since.
- Red before the review fixes: terminal_view 2 failed, zenith_laravel 1, zenith_todo 1 (old condition put back), each on its own assertion.
- Red proof of step 5, `zenith_agent_tab` tests: 4, 3 and 2 failed in three rounds, 86 passed after restoring.
- No GitHub run on any code after `f8214608d4`. The last one, 52583726112: 1,749 passed, 0 failed.

### Rejected — do not rebuild

- **Removing `switch_tab` and `chips_focus` from the Laravel panel.** From the command palette the workspace does not catch the lost focus: the keyboard went to the editor (`focus_is` gave `(false, false)`). `show_views_from_the_palette_leaves_a_chip_for_the_list` guards it now.
- **"Any `claude-code` path segment means Claude."** Quit was silent for `/work/claude-code/bin/server`. Only the npm package counts.
- **Number field: telling the field's own saves from outside changes by value** (`sent_values`, `same_on_file`). Killed by four review rounds: a limit of 72 left 100 on screen; 0.8 plus a step is 0.90000004 and comes back as 0.9; a typed 60 became 660; 0.75 over 0.8 is dropped where one decimal is shown. Proposed instead, not approved: remember the exact text at focus-in, save on leaving only if it changed, never replace text during unsaved typing, reject `NaN`.

### Dead Ends

- Sorting the step 4 findings by severity: the first-round review reports are not on the home Mac. The fix diffs came from the snapshots `470abf46ad..da19759ed8` and `da19759ed8..c4f776a381`.
- Computer use on a bare `target/debug/zed`: no bundle id. Use the DMG.
- The office break script `break2.py` is not in git; its result is the red commit `309f7d7147`, base `da19759ed8`.

### Open Questions

- Does `bunx @anthropic-ai/claude-code@latest` stay in front, so that quit would ask about "bunx"? Settle it by running it and reading the front process.
- Do in-app menus that refocus before they dispatch (`context_menu.rs:825-827`) lose the focus like the palette? Suspected by the reviewer, only partly traced.
- Is the new quit question right in the running app, for `sudo` too? `sudo` has no quit test of its own.
- Why the first unpacked app would not relaunch ("Code Signature Invalid") although `codesign --verify` passed. A stale signature cache is a guess.
- Unverified: whether macOS Find fires on cmd-F in the three framework panels.

### Reproduce

- `CARGO_INCREMENTAL=0 cargo test --locked --offline -p terminal_view -p zenith_laravel -p zenith_todo --lib`; clippy on the same list with `--all-targets -- -D warnings`; `cargo check --locked --offline -p zenith`.
- Start a downloaded build: `open -g -n -a <copy>/Zenith.app --args --user-data-dir <empty folder> <project>`. A macOS password prompt may cover it: the owner answers it.
- Free disk below 30 GiB: with no cargo running and the owner's OK, delete `target/debug`.

### Issues

- **BROKEN (minor):** quit asks about an idle Claude started with npx. Fix: not done, see "Order of work".
- **RISK:** quit says nothing about Codex or Gemini without a known tab title, also while they work, nor about terminals in the agent panel. Fix: not done.
- **UNKNOWN:** nothing of this batch has been seen on screen; nothing ran on Linux or Windows. "Forked without exec" on Linux has never run.
- **NOT DONE:** tests for the focus rings, the Next.js sort, the age column in a narrow TODO panel and `this.#n`.
- **NOT DONE:** ux-reviewer; accessibility review of the shared parts.
- **RISK, macOS:** expect silence from VoiceOver on Up and Down in a panel's filter field (from reading, not heard). Needs a gpui addition.
- **RISK, rare:** a closed tab's last folder can be old or another tab's (`pty_info.rs`, `load`); `zenith_foreground_program` can read old arguments after `exec` (autosaved text only); with equal hook lines or problems the selection can land on the wrong twin.
- **BROKEN (older):** a click in and out of a number field on a project page writes the value to the project file; decimal fields accept `NaN`; a number typed right after an arrow-key step can be lost. Fix: on hold.
- **BROKEN (minor):** "1 routes" in the Laravel and Next.js panels; Welcome says "Node" for a Next.js project without `next.config.js`. Fix: next batch.
- **Open, older:** Laravel's route parser misses multi-line `->name()`, `Route::middleware(..)->get`, `resource`, `match`; Next.js reads only `app/` and `src/app/` at the folder root; TODO: saving during a full scan can bring old rows back; toolbars do not wrap in a side dock; `mcp_servers_page.rs:91` has no file in its row id; `key_hint_text` shows only the first keystroke; a `ToolSwitch` without a label has an empty accessible name; `cargo fmt --all -- --check` fails in `agent_ui`, `go_to_line` and `ui`.
