## Handoff (deep) — Zenith — 2026-12-13 (work machine `~/GithubRepos/zenith`, for the home machine)

Supersedes the 2026-12-10 brief of this session id (in git history). Standing rules: push only on the owner's explicit word as its own command; agents never push; commit named paths (`git commit --only`, `git add` an untracked file first); Sonnet builds, Opus reviews, never Fable; I run gates unpiped and check rc; `gh` through `gh api repos/wp-sigmadevs/zenith/...` (the `-R` flag is not accepted by `gh api`); every new test is sabotaged; UI "done" needs a render, else UNKNOWN; `df -h ~` >= 30 GiB before any cargo run; never `cargo clean`.

### Done (pushed to origin `ui/00-design-tokens` = `cb8ac1c1e7`, tree clean)
- Bangla terminal fix `47d3486fee`: `terminal_element.rs` skips gpui `force_width` for runs starting with a complex-script char (U+0900-0DFF, 1000-109F, 1780-17FF) and splits batches at the script change (2 hooks + appended block, 3 tests). Docs `e0a6434d46` (HANDOFF §4 item 5, fork-findings 2026-12-13, plan 16 A2 row). Sonnet review no MUST.
- UI-07b B4 R2 `9d75a55e47` View > Appearance + `bar_items::check` marks, spec line marked built `cb8ac1c1e7`. Opus review no MUST.
- Earlier (home, already pushed): UI-16 16.2/16.3, UI-15 15.1-15.4, Trust 9.2-9.4b, 55.5 toasts, UI-07b B1-B3, B4 R1.
- `sync/upstream-9c4be02` (`d036891299`, beta.4 merge of upstream up to `9c4be0217f`) pushed as a new branch.

### In Flight
- **UPDATE 2026-12-14 (end of day, home):** B4 R3, R4, R5, R6 all built, Opus-reviewed (no MUST), gated and on `ui/00-design-tokens`; B5 R1 (`full_upstream()` fixture + `each_action_appears_once_outside_tools`) committed `bea28ba491`. origin = `bea28ba491` (R1 reached origin without a push from me: receipts show only my 01:01 push; check reflog/ls-remote). `wip/ui-07b-b4-r3-unverified` and merged `wip/ui-11-3-settings-rows` on origin are redundant, delete only on the owner's word.
- **B5 plan** (read-only planner, 6 rounds): R2 Run (8 new, 11 claims), R3 Window (10 new, 12 claims), R4 app menu (9 claims), R5 Help + dev-only GPUI Inspector row (needs `release_channel` dep in `zenith_menus`, owner Q4 default yes) + `view_keeps_no_upstream_leftovers`, R6 docs/a11y/bundle. Defaults pending owner OK: OpenKeymap in Help only; Enable/Disable Breakpoint instead of ToggleEnableBreakpoint; Enter Full Screen deferred; keep Run "Stop, Rerun Last". Plan-doc name fixes wanted: `task::Spawn`, `debugger::*`, `pane::CloseActiveItem`, `pane::Split*`, `zed::ShowWelcome`. 16-19 action names are grep-verified only; owner call: `debugger_ui` dev-dependency of `crates/zenith`.
- Open: R3-R6 and B5 R1 never seen rendered; VoiceOver steps from the a11y review owed; owner declined a debug bundle on 2026-12-14; B6 must add bindings for ToggleBookmark/ViewBookmarks (F3) and the Replace... glyph. Dependabot `rsa` (Marvin, not exploitable: one decrypt per fresh key) and `qs` (script/danger dev tooling): recommend dismiss, not done.
- Bangla upstream issue search found nothing matching (nearest #46028, #62901); filing needs the owner's word.

### Decisions Made
- Bangla: Option 2 (skip force_width for complex-script runs AND split batches), not the plain option A, because a mixed run like `আমার.txt` would otherwise lose grid correction for `.txt`. Kept the two `// zenith:` comments: 6 upstream lines against a budget of 5 (code is 4).
- R3 parked on a `wip/` branch instead of `ui/00-design-tokens` so uncompiled code never sits on the shared branch (owner said push + skip tests; the wip branch honors both).
- Owner deferred the bundle check (`script/bundle-mac -i`) to "tomorrow".
- Disk: owner chose option 1: `rm -r target/debug` (76 GiB) when disk hit 27 GiB; first cargo run after is a cold rebuild.

### What Failed
- B4 R3 first dispatch stopped at disk 27 GiB (floor 30). `target/debug/incremental` was only 2.3 GiB; real room needed `target/debug`.
- The R3 builder restarted `cargo test` twice after the stop order (it ran inside a blocking tool call); I killed pids 43648 and 80079 by id. Lesson: stop-orders only reach an agent between tool calls.

### Blockers
- Owner app check never done: Bangla, Search Everywhere 14.3, Recent Files 16.1-16.3, Find in Files 15.1-15.4, menu bar B1-B4. Nothing from this list was ever seen rendered.
- Owner calls: remove-from-recent persistence (needs a public `workspace.rs` method), feature-off panel rows in Tool Windows (Laravel, TODO), chunk 4.4 breadcrumb Q1, soft wrap, gutter menu UI-57, shared dialog styling, beta.4.

### Worktrees
- none (main checkout only). Local-only branches: `worktree-agent-a8caac8c51a6ef136` (superseded by home's B1/B2; safe to delete), `wip/ui-11-3-settings-rows` (`fb9cbc6cad`, not checked whether merged).

### Files Touched
- `crates/terminal_view/src/terminal_element.rs`: Bangla fix (pushed).
- `crates/zenith_menus/src/{bar_items,minimap,sticky,tests,zenith_menus}.rs`: R2 (pushed). `bar_items.rs`, `tests.rs`: R3 (wip branch only; `tests.rs` also gets `"zenith_search::RecentLocations"` in the `UNLINKED` const).
- `project-docs/{HANDOFF.md,docs/guides/fork-findings.md,plan/16-upstream-and-extensions.md,plan/ui/UI-07b-menu-bar-phpstorm.md}`: docs.

### Resume With
Resume Zenith at home (`ui/00-design-tokens`, head `cb8ac1c1e7`). Read CLAUDE.md and this brief; `git fetch`, check `df -h ~` >= 30 GiB, then `git checkout -b r3 origin/wip/ui-07b-b4-r3-unverified`, run the R3 gates unpiped (`cargo check -p zenith`; `cargo nextest run -p zenith_menus`; clippy; `every_menu_action_name_resolves`; fmt), get an Opus code-reviewer, fix, then merge into `ui/00-design-tokens` with the owner's word and continue B4 R4.

### Start With
none. (`/sc-autopilot` is session-scoped; re-enable at home if wanted.)

### Measurements
- Bangla gates (me, after last edit): `cargo nextest run -p terminal_view` 190/190 rc=0; clippy `-p terminal_view --tests -D warnings` rc=0; `cargo check -p zenith` rc=0; `cargo fmt -p terminal_view -- --check` rc=0. Builder sabotage: removing the batch-split hook made `layout_grid_splits_batches_at_complex_script_boundary` fail with `[("abক\u{9cd}ষc", 0, 5)]` (rc=100), restored rc=0.
- R2 gates (me): check, nextest `zenith_menus` (70 tests), `every_menu_action_name_resolves`, clippy, fmt all rc=0. 7 sabotage variants all red.
- Upstream drift: `sync/upstream-9c4be02` is 33 commits behind `upstream/main` (`e67381a803`, 2026-12-13); `ui/00-design-tokens` is 222 behind. Method: `git rev-list --count 9c4be0217f..upstream/main` and merge-base count.
- Disk: 27 GiB before, 30 GiB after pruning `incremental` (2.3 GiB), 106 GiB after `rm -r target/debug` (was 76 GiB); `df -h ~` at brief time 93 GiB.
- Dependabot: 2 open alerts, both medium (`gh api repos/wp-sigmadevs/zenith/dependabot/alerts`), not read.
- Last CI DMG run `48491491746` (head `705c594cae`) success, 1h35m26s. No CI for any later head.

### Rejected — do not rebuild
- Cluster-aware `force_width` in gpui: needs a byte-to-cell map gpui lacks; new API in hot upstream code. Only as an upstream PR.
- A `zenith_*` crate for the Bangla helper: 2 root Cargo.toml lines + 1 in `terminal_view`, upstream crate would depend on a fork crate.
- Combining-mark/grapheme detection for complex scripts: misses words like আমার without a mark and wrongly catches emoji VS16 and Thai.
- Plain option A without the batch split: `.txt` after a Bengali name loses grid correction.
- Treating the Appearance `count_of==1` rows as a duplicate guard: `upstream()` in `tests.rs` has none of those names so the rows only catch a missing extras entry.

### Dead ends
- IDE diagnostics stale after edits: trust cargo.
- `gh -R ...` on `gh api` fails ("unknown shorthand flag"); use the full path `repos/wp-sigmadevs/zenith/...`.
- Upstream Zed issue search for Bangla/Devanagari terminal fix: not done (planner out of calls).

### Open questions
- Does Bangla now read correctly on screen, and how bad is cursor/selection drift and the block cursor over Bangla? Settle by rendered check (printf test string in the plan: `printf 'আমার নাম\nক্ষ ত্র জ্ঞ শ্রী কি কী কু র্ক\nabc আমার.txt def\nनमस्ते\nกี้ 中文 😀 ─│┌\n'`).
- Hook-1 call at `terminal_element.rs:169` is unproven by any test (test text system is a no-op): revert it and tests stay green. Only a render checks it. Unverified.
- alacritty width of Bengali vowel signs (width 0 vs 1) and which `unicode-width` it uses: the fixture assumed virama zero-width and passed, so likely right; source not read.
- Do `zenith_search::RecentFiles`, `RecentLocations`, `editor::DiffClipboardWithSelection` resolve in the real `zenith` build (R3)? Only `every_menu_action_name_resolves` answers.
- Is the `UNLINKED` entry for `RecentLocations` needed? Builder: `linked_bar_item_actions_exist` was green with it present; not sabotage-tested.
- Is `wip/ui-11-3-settings-rows` merged anywhere?
- Is the home session mid-B4? I saw no home push after `8a4700028f` before mine.

### Reproduce
- `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`
- `cargo nextest run -p terminal_view`; `cargo check -p zenith`; `cargo clippy -p terminal_view --tests -- -D warnings`
- R3 gates: `cargo check -p zenith`; `cargo nextest run -p zenith_menus`; `cargo clippy -p zenith_menus --tests -- -D warnings`; `cargo nextest run -p zenith every_menu_action_name_resolves`; `cargo fmt -p zenith_menus -p zenith -- --check` (`zenith_about/src/window.rs` has old fmt drift, do not reflow).
- Upstream drift: `git fetch upstream` (slow: run in background), `git rev-list --count 9c4be0217f..upstream/main`.
- Glyph gate (still not run): `cargo nextest run -p gpui_apple --features font-kit bundled_`.

### Next queue
B5 R2..R6, B6 glyph audit, owner bundle check, B7 Open Recent. E 4.4 breadcrumb is gated on owner Q1. Beta.4: merge `sync/upstream-9c4be02`, then the 33 newer upstream commits; re-check both `terminal_element.rs` hooks at that merge.
