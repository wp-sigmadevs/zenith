# Zenith: next tasks (written 2026-12-10, work machine; resume at home)

Read first: `CLAUDE.md`, `.claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md` (state, rejected approaches, open questions) and the memory index. Standing rules: push only on the owner's explicit word as its own command; agents never push; commit named paths only (`git commit --only`); Sonnet builds, Opus plans and reviews T2, never Fable; the orchestrator runs gates unpiped and checks the exit code; `gh` always with `-R wp-sigmadevs/zenith`; every fix is test-first with a sabotage run; one step at a time, report evidence, wait for "go".

## 0. Setup at home, before any build

1. `git fetch origin && git checkout ui/00-design-tokens && git pull`. Origin head at the last push: `e1765cee68`. The work machine holds two unpushed commits (`5476380791` memory and handoff files, `e97457b138` format-only change to `security_modal.rs`) and two local-only branches: `worktree-agent-a8caac8c51a6ef136` (UI-07b B1 `c9cf09e094` and B2 `0354290047`) and `sync/upstream-9c4be02` (beta.4 sync, parked). None of it reaches home until the owner says "push" on the work machine.
2. Build env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer` (confirm the Xcode path on the home machine). `df -h ~` must show at least 30 GiB before any build. When no cargo runs, `rm -r target/debug/incremental` frees about 17 GiB; `cargo sweep` frees nothing. Build `-p` lists in bash scripts.
3. All extra worktrees were removed. For UI-07b make a new one: `git worktree add .worktrees/ui07b worktree-agent-a8caac8c51a6ef136` with the same `CARGO_TARGET_DIR` as the main checkout.

## 1. Owner checks (14.3 and 16.1 have never been seen rendered)

- Search Everywhere (double Shift): type a word on All, group headers (Classes, Files, Symbols, Actions) are skipped by the arrow keys. Nonsense query: "Nothing found" card with two buttons (Include non-project items, Find in Files); Enter opens Find in Files seeded with the query. Large project: indexing banner.
- Recent Files (⌘E): 52 px header with title, filter, Opened | Edited switch and ⌘E keycap. ⌘E again flips to Edited. Rows 32 px, "edited" tag, middle-ellipsis folder, Tool windows section with keycaps. Tab and Shift-Tab walk filter and switch, left/right change the mode. Click the title, footer or empty area with left AND right button, then type: the query must still take the keys. ⌃Tab with 0, 1 and 2 files never toggles a panel; with 2 files it picks the previous file.
- From the previous handoff: terminal prompt look and zsh history intact; `/*` Enter in php/js/css/scss; Cmd-Q with a Claude tab (Enter = Quit).
- Bangla in the EDITOR (not the terminal): does it render correctly? This decides item C.

## 2. Task list, serialized

Lanes: A is `zenith_search` (serial, one builder); B is the menu bar (`zenith_menus`). At most two builders at once, on disjoint crates.

### A1. UI-16 chunk 16.2: preview, remove from list, footer, empty state (T1, Opus review plus performance-engineer)

- Plan: `project-docs/plan/ui/UI-16-recent-files-locations.md` §5 chunk 16.2. Files: `crates/zenith_search/src/zenith_search.rs`, `se_view.rs`, `assets/keymaps/zenith.json`.
- Steps: action `RemoveFromRecent` (key `secondary-backspace` in the `SearchEverywhere > Editor` block; use `Pane::remove_navigation_history_paths`, `crates/workspace/src/pane.rs:2594`). Preview `Editor` for the selected File at its last position, debounce 50 ms with `cx.background_executor().timer`, replacing `_preview_load` so older loads cancel. Preview header "line N · last position". Footer hints: navigate, open, open in split (`menu::SecondaryConfirm`), remove from list, close. No-match card with "Clear filter" (`picker.set_query("")`).
- Also in 16.2 (left out of 16.1 on purpose): `crates/zenith_search/src/popup.rs` Recent width 70 rem and min 48 rem (currently 48 and 34); the 372 px list column plus empty preview slot. `test_list_and_footer_span_the_whole_popup` requires footer width equal to card width: lift the footer out of the picker, or relax that test only with the owner's OK (it counts as a test edit, flag it).
- Tests from the plan: `test_remove_from_recent_drops_the_file`, `test_recent_preview_shows_last_position`, `test_recent_no_match_clear_filter`. Add: the preview never loads a buffer for a heading or tool-window row; rapid selection changes cancel the earlier load.
- Traps learned in 16.1: keymap tests must load the base context-less `tab` and `shift-tab` bindings plus `zenith_keymap(cx)`, otherwise they pass while Tab is broken. A new focusable control in the Recent header changes the Tab walk (`cycle_tab` calls `move_focus` on the `scope` handle). The popup root has `.on_any_mouse_down(prevent_default)` so the tracked `scope` handle cannot steal focus; keep it, and any new tracked element needs the same care.
- Open question (plan §10 Q4): the keys for open in split and remove are board assumptions; use the plan's recommendation or ask the owner.

### A2. UI-16 chunk 16.3: agent tag source, Recent Locations restyle (T1)

- Files: new `crates/zenith_search/src/agent_files.rs` (a global holding a fn pointer `AgentBuffersSource`), edit `zenith_search.rs`, `crates/zenith_agent_review/src/zenith_agent_review.rs` (one pub fn exposing pending buffer ids from `ActionLog::changed_buffers`, `crates/action_log/src/action_log.rs:1023`), `crates/zenith/src/zenith.rs` (wire the source).
- 16.1 already renders the agent tag from `delegate.agent_buffers` (a `std::collections::HashSet<text::BufferId>`; nothing fills it yet) and the `aria_description`.
- Recent Locations: same frame, header row without the switch, two-line rows on `se_view::row`, footer hints (navigate, open, open in split, close).
- Decide or list: the mouse link "Recent Locations ⇧⌘E" was removed in 16.1 (still reachable by key and command palette); the unbound `ToggleEditedOnly` action needs a key only if the plan allows one.

### A3. UI-15 Find in Files restyle, chunks 15.1 to 15.4 (T1 each, one chunk per session)

- Plan: `project-docs/plan/ui/UI-15-find-in-files.md`. 15.1 header, Find row, Include row. 15.2 Scope dropdown (Project, Libraries, Changed Files). 15.3 grouped results, preview header, splitter grip. 15.4 footer, empty and error states, mask history edit. Crate `zenith_search` only, same files as A1 and A2, so strictly after them. `FindInFilesModal::set_query` is now non-test (the Search Everywhere hand-off uses it).

### B. UI-07b menu bar, chunks B3 to B8 (crates `zenith_menus` plus `zenith` tests; T1; B8 is T1 with a security note)

- Plan: `project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md` §5. B1 (claim pool) and B2 (submenu separators, ALTERNATES with checked names) are done on the branch above; the bar looks unchanged so far.
- B3 File and Edit specs. B4 View and Navigate specs (extend `bar_items_follow_phpstorm_order` in `tests.rs` with literal label lists; add new crate prefixes to `linked()` in `crates/zenith/src/zenith.rs`). B5 Run, Window, Help and the app menu (plus a test `each_action_appears_once_outside_tools`; touches `run()` in `bar_items.rs`, which UI-48 also changes). B6 glyph audit test in `crates/zenith`. B7 (gated on owner Q1) live Open Recent list. B8 (gated on owner Q4) dev app name: `crates/zenith/resources/dev-Info.plist` plus one line in `crates/zed/build.rs` (an upstream hook).
- Traps: every new action name goes through `every_menu_action_name_resolves`; two twin names in the plan were wrong (`file_finder::Toggle`, `pane::DeploySearch`), and the names marked *verify* (`project_symbols::Toggle`, `zed_actions::OpenKeymap`) are probably wrong too. `claim` reaches only top-level upstream items, so B3 to B5 must extend it to submenus (Settings, Editor Layout). `tidy` keeps empty submenus. The `CODE` const is dead weight kept for two pinned tests (`arrange_bar_order`, `arrange_moves_and_relabels`); deleting it needs the owner's OK to edit them. A spec naming `zed::About` would drop the "Zenith" extras (latent). B3 is the first chunk that changes the visible bar: it needs a rendered macOS check.

### C. Bangla and other complex-script text in the terminal (HANDOFF §4 item `0e`)

- Probable cause, not yet proven end to end: terminal text runs are shaped with `force_width = Some(cell_width)` (`crates/terminal_view/src/terminal_element.rs:168`, applied in `crates/gpui/src/text_system/line_layout.rs:737`), so Bengali vowel signs and conjuncts detach.
- Plan (option A): skip `force_width` for runs containing complex-script characters (Bengali, Devanagari and similar), place the run at its start cell, with an append-only hook in `gpui`. Needs a `lead-engineer` plan, then a Sonnet build, then the owner's rendered check with the screenshot text. Ask whether the editor renders Bangla fine.

### D. Trust chunks 9.2 and 9.3 (T2: Opus plan first, R1 full diff, R2 fix diff, cap 3)

- Plan: `project-docs/plan/ui/UI-09-trust-restricted.md`. 9.2 inline banner and status item (a banner that says "trusted" when it is not is a security bug). 9.3 title-bar badge, popover, trusted chip, "Trusted via" with Revoke (Revoke changes stored trust). Then 9.4 (Run and Debug open the trust modal when restricted) and the optional 9.5 (shrink the upstream diff in `security_modal.rs`). Crates `zenith_trust`, `zenith_title_bar`. Needs security-engineer.

### E. Chunk 4.4 breadcrumb row (gated on owner Q1 "board")

- `project-docs/plan/ui/UI-04-editor-chrome.md` chunk 4.4: breadcrumb row instead of the status-bar navbar. Do not start until the owner answers Q1.

### F. 55.5 Zenith notices use `MessageNotification::zenith` (last; many crates)

- `project-docs/plan/ui/UI-55-dialogs-toasts.md` §55.5. The plan's grep list is incomplete (its item 4 lists `zenith_php_tools.rs` lines 1182, 1228, 1261, 1279 and more). Touches `zenith_menus` and others, so run it after lane B.

## 3. Owner-gated (do not start without the owner's word)

Gutter menu UI-57; soft wrap; shared dialog styling pass; beta.4 (upstream sync on `sync/upstream-9c4be02`; re-merge `upstream/main` first, with rerere); every push; deleting `CODE`; any test edit that contradicts a board.

## 4. Known issues carried (not fixed)

- 14.3: a file and action match slower than 2 s can re-block Enter on All (no timer after the cap fires). A late symbol answer moves the selection by index. The Picker's own `confirm_on_update` and click-by-index are unguarded. The 100-result cap is applied before the in-project symbol filter. "Include non-project items" cannot reach `vendor/` or `node_modules/`. The hint "press ⇥ for all" is wrong (Tab goes to the next tab). `ToggleNonProjectItems` has no key. Enter does nothing for up to 2 s on a slow language server and shows no cue.
- 16.1: the screen-reader review was static only; `role(Group)` names the filter wrapper, not the input.
- GitHub printed a Dependabot notice on the last push; it was not read. Open the repo's security tab and read it before the next release.
- No CI build exists for head `e1765cee68` or later. Start one only on the owner's word (manual `release-dmg-test`, artifact only, about 112 min cold). Run 48491491746 (head `705c594cae`) succeeded.

## 5. Resume prompt for the home session

Resume Zenith (repo ~/GithubRepos/zenith, branch ui/00-design-tokens). Read CLAUDE.md, project-docs/plan/ui/NEXT-TASKS-2026-12-10.md and .claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md, then the memory index. Standing rules as listed at the top of the first file. First check git status and log against origin and `df -h ~` (at least 30 GiB) and report. I will give my app-check results; then start lane A (UI-16 16.2), and lane B (UI-07b B3) in parallel only if I say go.

## 6. Status 2026-12-11 (home machine, autopilot session)

Done, all LOCAL (19 commits ahead of `origin/ui/00-design-tokens`, nothing pushed), gates after each: `cargo check -p zenith`, `cargo test -p zenith_search` (209 pass), clippy `--tests -D warnings`, rustfmt. Opus reviewed every chunk (T1 cap 2 rounds):
- A1 UI-16 16.2 `4525d37ef6` + R1 `bc9efc529c` + R2 `9cf5841385`. Not fixed: remove-from-list does not survive restart (needs a public `workspace.rs` method, owner call); Tab does not reach list/preview; `open_buffer`-failure clear untested.
- A2 UI-16 16.3 `ade5c87417`. Agent tag read once at popup creation (stale after switching tabs).
- A3 UI-15 15.1 `4e3021dffc` + R1 `f8271e529a` (Tab no longer enters the preview: Tab there indented the file and close auto-saved). Edited existing test `test_tab_leaves_the_splitter_and_moves_no_height` (plan D6 vs old order), owner-delegated, flag it.
- UI-15 15.2 `7eb5b9dae5` + R1 `58b291b4ff` + R2 `04b566f3ca` (R2 unreviewed: deleted the exact-glob hand-off; Open Files/Changed do not hand off). Scope cycle order differs from menu order (`Scope::CYCLE`).
- UI-15 15.3 `203329afc3` + R1 `c63b406d55`; 15.4 `891b5bddc1` + R1 `cc4fa5adb9` (footer stays 48 px, board says 34).
- Lane B (UI-07b B3-B8) BLOCKED: B1/B2 branch `worktree-agent-a8caac8c51a6ef136` exists only on the work machine; push it from there on the owner's word, or redo B1-B3 here.
- Never rendered: UI-14.3, 16.1-16.3, 15.1-15.4. Owner checks are in each chunk's report in the commit bodies/plan §7.
- Open (owner): push word (separate command); remove-from-list upstream method; kb access for mask-history ×; mask bad-glob error card; empty-state buttons Tab stops; accessibility review of 15.x rows; chunk 4.4 Q1; Trust 9.2-9.5 (T2, Opus plan first); item F 55.5; Bangla terminal (item C).
