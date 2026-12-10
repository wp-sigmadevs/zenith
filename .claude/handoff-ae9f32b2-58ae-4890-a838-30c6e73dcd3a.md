## Handoff (deep) — Zenith — 2026-12-10 (work machine, `~/GithubRepos/zenith`, branch `ui/00-design-tokens`)
Supersedes `.claude/handoff-e17051ea-…md`. Standing rules unchanged: push only on the owner's explicit word as its own command; agents never push; commit named paths only (`git commit --only`); never commit `crates/workspace/src/security_modal.rs` or `.claude/agent-memory`; Sonnet builds, Opus plans/reviews T2, never Fable; I run gates unpiped; `gh -R wp-sigmadevs/zenith`.

### Done (all LOCAL, nothing pushed this session; remote head is still `705c594cae`)
- `ccc83b1f79` docs: font-kit glyph test cmd in fork-findings + HANDOFF §5. `760279b687` docs: Bangla terminal fix queued as HANDOFF §4 item `0e`.
- `2de0b6ab24` UI-14 14.3: group headers, recent header, empty/indexing states, include-non-project, 6+ tests (Opus R1/R2/R3 done, waivers by owner).
- `11bb8ebcbb` UI-16 16.1: Recent Files header, Opened/Edited switch, tool windows as list rows, 32 px rows with tags, a11y descriptions, `ToggleEditedOnly` action, `RecentFilesSwitch` keymap block in `assets/keymaps/zenith.json` (Opus R1/R2/final done).
- UI-07b B1 `c9cf09e094` (claim pool) and B2 `0354290047` (submenu separators, ALTERNATES) on worktree branch `worktree-agent-a8caac8c51a6ef136` (merged `ui/00-design-tokens` at 2de0b6ab24; NOT merged back). Sonnet reviews clean.
- CI check build 48491491746 (head 705c594cae): SUCCESS (checked 2026-12-10).

### In Flight
- Nothing running. Tree: only owner's `security_modal.rs` + agent-memory + untracked handoffs.

### Decisions Made
- 14.3 pending Enter on All while the LS answers: option A (owner "A"): `confirm` is a no-op while `searching`, plus a 2 s `SYMBOL_WAIT_CAP` timer (owner "go"); a stored "waiting Enter" had 3 MUSTs, removed.
- 16.1 test edits accepted by owner direction: `zenith-tool-windows` check replaced with positive row assertions (D1: tool windows are list rows).
- CODE const kept in `zenith_menus::app_menu` as fallback (two pinned tests need it); delete only with the owner's OK to edit those tests.
- Bangla terminal fix = option A (skip `force_width` for complex-script runs), queued, not planned.
- Beta.4 stays on hold. Owner-gated, not started: gutter menu UI-57, soft wrap, shared dialog styling pass.

### What Failed
- Round caps: 14.3 took 3 fix rounds, 16.1 took 3; each fix introduced the next MUST (waiting Enter; `track_focus` focus steal). Lesson: prefer deleting the mechanism over patching it.
- Builder reported plan names as correct; two ALTERNATES twin names were wrong (`workspace::ToggleFileFinder` is `file_finder::Toggle`, `workspace::DeploySearch` is `pane::DeploySearch`); caught only by the new name-resolve test.
- 16.1 Tab test passed with an empty keymap while the real base `tab: menu::SelectNext` beat the capture listener.
- Opus R2 reviewers hit 50-turn caps with no report (2 runs); `SendMessage` "≤10 calls, deliver now" recovered both.

### Blockers (owner words / checks)
- Pushes (separate commands): 14.3, 16.1, 3 docs commits; UI-07b branch merge.
- Owner real-app checks (nothing from 14.3/16.1 seen rendered): ⇧⇧ headers/empty state/banner; ⌘E header, ⌘E again, Tab/←/→ on the switch, click title/footer then type (left+right click), ⌃Tab with 0/1/2 files; Bangla: does the EDITOR render Bangla fine?
- Next-lane choice (see Resume With).

### Worktrees
- `.claude/worktrees/agent-a8caac8c51a6ef136` (`worktree-agent-a8caac8c51a6ef136` 0354290047): active, clean, unpushed, holds UI-07b B1+B2.
- `.worktrees/prod-build` (99a80dfa86 detached): stale (old bundle commit, target deleted). `.worktrees/sync` (`sync/upstream-9c4be02` d036891299): parked for beta.4, unpushed. None removed.

### Files Touched (committed unless noted)
- `crates/zenith_search/src/{zenith_search.rs,se_view.rs,find_in_files.rs}`: 14.3 + 16.1 (`FindInFilesModal::set_query` is no longer `#[cfg(test)]`).
- `assets/keymaps/zenith.json`: `RecentFilesSwitch` tab/shift-tab block.
- `project-docs/{HANDOFF.md,docs/guides/fork-findings.md}`: glyph cmd, Bangla queue, 2026-12-10 notes.
- Worktree only: `crates/zenith_menus/src/{app_menu,bar_items,editor_menu,tests,zenith_menus}.rs`, `crates/zenith/src/zenith.rs` (+1 chain line in `every_menu_action_name_resolves`).
- Uncommitted, owner's: `crates/workspace/src/security_modal.rs`.

### Resume With
Read CLAUDE.md, this file and the memory index. Serialized queue: 16.2 (preview, footer lift, 70/48 rem widths, 372 px column), 16.3 (agent tag), UI-15, then UI-07b B3-B8 in its worktree in parallel (disjoint crate), then Bangla `0e`, 9.2/9.3a, 4.4, 55.5 last. Ask which lane to start.

### Start With
none.

### Measurements
- Gate counts at each commit: `cargo nextest run -p zenith_search --no-fail-fast` 124 → 129 → 133 (14.3), 142 → 148 → 150 (16.1); `zenith_menus` 61 (B1) → 65 (B2). All rc=0 with clippy `--tests -D warnings` and `cargo check -p zenith` rc=0.
- Disk: 24 GiB (95%) before prune; `rm -r target/debug/incremental` (17 GiB) → 40 GiB. `target/` 84 GiB. `cargo sweep --time 2 --dry-run` cleans nothing.
- Round counts: 14.3 = R1 (2 MUST+1 SHOULD), R2 (3 MUST), R3 narrow (0 MUST); 16.1 = R1 (2 MUST, a11y 2 gaps), R2 (1 MUST), final (1 SHOULD).

### Rejected — do not rebuild
- Stored "waiting Enter" (`pending_confirm`) on All: 3 MUSTs (fires on another tab/filter toggle; opens a different row after the list reorders; double confirm via the picker's own `confirm_on_update`).
- Capture-key listener for Tab on the switch: base context-less `tab: menu::SelectNext` runs before listeners.
- `track_focus` on the popup root without `prevent_default`: any-button mouse-down steals focus from the filter.
- Deleting `CODE` in B1: breaks two pinned tests.

### Dead ends
- `cargo sweep`: no `deps/` layout, frees nothing. "Include non-project items" cannot reach `vendor/`/`node_modules/` (worktree does not read ignored folders; plan example impossible).

### Open questions
- Bangla: UNVERIFIED that `force_width` (`terminal_element.rs:168`, `line_layout.rs:737`) is the whole cause; settle by a rendered run with the skip. Editor Bangla rendering unknown.
- Does a file+action match >2 s on a huge tree re-block Enter (reviewer 55/100)? Unmeasured.
- Plan names marked *verify* (`project_symbols::Toggle`, `zed_actions::OpenKeymap`) are probably wrong like the two fixed ones; B3-B5 must run each through `every_menu_action_name_resolves`.

### Reproduce
- Gates: `export CARGO_INCREMENTAL=0; cargo nextest run -p zenith_search --no-fail-fast; cargo clippy -p zenith_search --tests -- -D warnings; cargo check -p zenith` (menus: `-p zenith_menus` in the worktree with `CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target`, plus `cargo nextest run -p zenith every_menu_action_name_resolves`).
- Glyph gate: `cargo nextest run -p gpui_apple --features font-kit bundled_` (not run this session).
- CI: `gh run view 48491491746 -R wp-sigmadevs/zenith --json status,conclusion`.
- Pending issues (unfixed): RISK file+action match >2 s re-blocks Enter; RISK late symbol answer moves selection by index; RISK Picker `confirm_on_update` and click-by-index unguarded; RISK 100-result cap before in-project filter; RISK `ToggleEditedOnly` has no keybinding; RISK B1/B2: `tidy` keeps empty submenus, claim reaches top-level only, twin drop top-level only, `CODE` dead weight.
