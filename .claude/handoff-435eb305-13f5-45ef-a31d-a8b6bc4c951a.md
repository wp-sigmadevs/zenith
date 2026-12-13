## Handoff (deep) — Zenith — 2026-12-14 (home, `~/GithubProjects/zenith`, branch `ui/00-design-tokens`)

Supersedes `handoff-ae9f32b2…` and `handoff-366b8d4c…` (in git history). Standing rules: push only on the owner's explicit word as its own command, only this branch; agents never push; commit named paths (`git commit --only`, `git add` untracked first); Sonnet builds, Opus reviews every round (never Fable), I rerun the gates unpiped and check rc; every new test is sabotaged (cp backup to scratchpad, trap restore, `cmp`); UI "done" needs a render, else UNKNOWN; `df -h ~` >= 30 GiB before cargo; never `cargo clean`; conventional commits. `gh api repos/wp-sigmadevs/zenith/...` (no `-R`).

### Done
- UI-07b B4 R3 (View rest + Active Editor), R4 (Navigate claims/search/reveal), R5 (edit locations + Bookmarks), R6 (a11y fixes) built, Opus-reviewed (no MUST), on the branch: `3d61c1f363`..`74ec00655b` area, spec lines marked built in `project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md`. R4 used `pane::GoBack/GoForward` (spec said `workspace::`; spec fixed). R6: `bar_items::disable/gate`, `NavbarAtStartup`, "(restart)" labels, "Implementations".
- B5 R1 `bea28ba491`: `full_upstream()` fixture (mirror of `crates/zed/src/zed/app_menus.rs`) + `each_action_appears_once_outside_tools` (8 combos). No real duplicate found.
- Home-machine items done earlier: Bangla terminal fix `47d3486fee`, B1-B4 R2, UI-16, UI-15, Trust 9.2-9.4b, 55.5.
- origin `ui/00-design-tokens` = `bea28ba491`; local is 1 ahead (handoff docs commit, unpushed).

### In Flight
- **B5 R2..R6 not started.** Read-only plan (6 rounds) was produced this session; the plan is NOT in the repo, so the summary is here: R2 Run (8 new rows, 11 claims; `run()` rows: Run/Debug selected, Run…/Debug… claim `task::Spawn`/`debugger::Start`, Stop/Rerun Last, Edit Configurations ›, Debugging Actions ›, Breakpoints ›, scratch/HTTP rows); R3 Window (Minimize/Zoom claim, Editor Tabs ›, Active Tool Window ›, Close Window claim; takes docks/splits/Close items from View/File); R4 app menu (Settings… claim, Settings Files ›, Extensions…, Install CLI; 9 claims); R5 Help (Find Action…, Welcome, Keyboard Shortcuts, Diagnostic Tools ›, Licenses) + dev-only `dev::ToggleInspector` (needs `release_channel` dep in `zenith_menus`) + test `view_keeps_no_upstream_leftovers`; R6 docs, a11y review, owner bundle check. New fixtures/tests needed per round; UNLINKED/`linked()` additions (`BINARY_ONLY` const for debugger_ui and zed-binary names). Verified action names: `task::Spawn`, `debugger::*` (not `zed::`), `pane::CloseActiveItem`, `pane::Split*`, `zed::ShowWelcome`, `zed::OpenLog`, `cli::InstallCliBinary`.
- Owner answers pending (planner defaults): OpenKeymap in Help only; Enable/Disable Breakpoint (`editor::`) instead of `debugger::ToggleEnableBreakpoint` (grey outside the breakpoint list); Enter Full Screen deferred; add `release_channel` to `zenith_menus`; keep Run "Stop, Rerun Last". Owner call: `debugger_ui` dev-dependency of `crates/zenith` to test 16-19 grep-only action names.
- Plan-doc name fixes still to apply in the B5 R6 docs commit: `task::Spawn`, `debugger::*` (RunToCursor, EvaluateSelectedText, OpenProjectDebugTasks, ToggleEnableBreakpoint), `pane::CloseActiveItem`, `pane::Split*`, `zed::ShowWelcome`; §2 Help double-lists `OpenKeymap` (breaks D6).
- B6 must add keymap bindings for `editor::ToggleBookmark`/`ToggleBookmarkWithLabel`/`ViewBookmarks` (none exist; §7 expects "Toggle Bookmark F3") and fix the "Replace…" glyph (⌘R is `Deploy{replace_enabled:true}`).

### Decisions Made
- B5 R1 doc says AI-only and Dev-only upstream rows are always in `full_upstream()` (superset, safe for a duplicate test).
- R6 gate: macOS greys handler-less rows natively (`is_action_available`); Linux/Windows only use the stored `disabled` flag, so `gate()` sets it. Navbar greying uses startup state (`NavbarAtStartup`) because `JumpToNavigationBar` is registered only if the navbar was on at startup.
- Owner declined a debug bundle on 2026-12-14; bundle check stays pending (release `target/release` is only 4.6 GiB, `target/debug` 53 GiB warm).
- Dependabot: `rsa` (Marvin) and `qs` (script/danger dev tooling) are not exploitable (reachability review, evidence under Dead ends/Measurements). Recommended dismiss; not done, account action needs the owner's word.

### What Failed
- Opus review of R1-style fixtures: the `count_of==1` rows for the six claimed Appearance names were vacuous because the fake `upstream()` View lacked them; fixed by adding the six items (sabotage then failed at the View shape assert, not the loop).
- R5 builder's sabotage did not cover its edit to `navigate_falls_back_to_upstream_finders_without_search` (row-index filter skips `[` rows); the reviewer judged it still a real label↔action check.
- Builder BLOCKED report on the `workspace::GoBack` spec conflict was refused by the writer-gate hook while the tree was red; it applied the minimal rename.
- An unexplained push: `bea28ba491` (B5 R1) reached origin without a push from me (receipts show only my 01:01 push). Same pattern as 2026-11-25/27. Not investigated.

### Blockers
- Owner app check never done: Bangla, Search Everywhere, Recent Files, Find in Files, menu bar B1-B6 (R3-R6 and B5 R1 never rendered), and the VoiceOver steps from the a11y review.
- Owner calls: B5 defaults above, `debugger_ui` dev-dep, alert dismissals, branch deletions, upstream Bangla issue, remove-from-recent persistence, feature-off panel rows, chunk 4.4 breadcrumb Q1, soft wrap, gutter menu UI-57, shared dialog styling, beta.4.

### Worktrees
- none (main checkout only). Stale branches on origin: `wip/ui-07b-b4-r3-unverified` (`d301194767`, superseded by the rebased R3 on the branch) and `wip/ui-11-3-settings-rows` (`265a166ea8`, verified merged into the branch). Local: `ui-07b-b4-r3` (merged, fast-forward). Deleting any needs the owner's word.

### Files Touched
- `crates/zenith_menus/src/{bar_items,zenith_menus,editor_menu,tests}.rs`: B4 R3-R6, B5 R1 (all committed).
- `crates/zenith/src/zenith.rs`: `linked()` arm `zenith::JumpToNavigationBar => cfg!(feature="navbar")` (R4).
- `project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md`: R4/R5/R6 status lines, label and name fixes.
- `.claude/handoff-435eb305…md`: this brief; two older handoffs removed.

### Resume With
Resume Zenith at home (`~/GithubProjects/zenith`, branch `ui/00-design-tokens`). Read CLAUDE.md, this brief and `project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md` §5; `git fetch`, check head and `df -h ~`, ask me for the five B5 defaults and the `debugger_ui` dev-dep call, then build B5 R2 (Run) with a Sonnet builder and an Opus review, one round at a time, waiting for my "go".

### Start With
none. (`/sc-autopilot` is session-scoped and is off; re-enable only if wanted.)

### Measurements
- Gates after B4 R6 (me, unpiped): `cargo check -p zenith` rc=0; `cargo nextest run -p zenith_menus` 75/75 rc=0; `cargo clippy -p zenith_menus --tests -- -D warnings` rc=0; `every_menu_action_name_resolves` 1/1; `cargo fmt -p zenith_menus -p zenith -- --check` rc=0. After B5 R1: 76/76. Test counts by round: R3 70, R4 71, R5 71, R6 75, B5 R1 76.
- Sabotage per round (builder-reported, 8-9 cases each, all failed on assertions, `cmp` restored); I re-did: R3 `RecentLocations` UNLINKED removal fails `linked_bar_item_actions_exist` with `no such action: ["zenith_search::RecentLocations"]`; six claimed Appearance names (targeted claim sabotage) fail at View shape `tests.rs:1114`; R4 fallback label swap fails `File… vs file_finder::Toggle`.
- Disk: 72 GiB free at start, 52-56 GiB during builds; `target/debug` 53 GiB, `target/release` 4.6 GiB. Gate cycle ≈ 1 min (check 8.5 s warm, nextest 0.7 s, clippy 30-50 s).
- Dependabot: 2 open medium alerts: `rsa` 0.9.10 (RUSTSEC-2023-0071), `qs` 6.15.3 (fixed 6.16.1 per `fork-findings.md`; not re-fetched, reviewer's `gh api` was hook-blocked).

### Rejected — do not rebuild
- Cluster-aware `force_width` in gpui, a `zenith_*` crate for the Bangla helper, combining-mark detection, plain option A (see git history of the earlier brief and `fork-findings.md`).
- Bumping `rsa` to 0.10: does not clear the alert (`sqlx-mysql 0.8.6` pins 0.9) and needs an upstream `rpc/src/auth.rs` API port beyond the one-line-hook rule.
- A live `NavbarAtStartup` test through `menu_bar`: needs `zenith_navbar` as a dev-dependency; left as a documented gap.
- `count_of==1` rows as a claim guard when the fake upstream lacks the item.

### Dead ends
- `rsa`: only private-key decrypt is `crates/rpc/src/auth.rs:75` (sign-in callback, one decrypt per fresh 2048-bit key, `client.rs:1444,1526,1538`); `sqlx-mysql` only encrypts. Not exploitable. `qs`: only via `script/danger/pnpm-lock.yaml` (`danger@13` → `@gitbeaker`), nothing in `.github/` runs it.
- Upstream Zed issue search for Bangla/terminal complex-script: `gh search issues` found nothing matching; nearest #46028 (backspace on combining chars, open) and #62901 (Telugu fonts, Linux). WebSearch gave only unrelated old bugs.
- Reading the `zenith-build-env` memory: file does not exist; home needs no `DEVELOPER_DIR` (Xcode 27.2 default) — facts live in `fork-findings.md` "Build env" lines.
- IDE diagnostics stale after edits ("full_upstream never used"): trust cargo (clippy `--tests -D warnings` rc=0).

### Open questions
- Does the menu bar (B1-B6) look and behave right rendered, including keymap glyphs, greyed rows on macOS and "Enter Full Screen"? Verified: nothing. Needs the owner's bundle check.
- Does `application_menu.rs` on Linux/Windows really need the `disabled` flag only? Verified by reading (no `is_action_available`); not run on Linux.
- Whether AppKit appends window-list rows next to "Merge All Project Windows" in the Window menu: unverified.
- Who pushed `bea28ba491`? Unknown; `git reflog` shows local commit only.
- Does the Bangla fix read correctly on screen (hook-1 `terminal_element.rs:169` unproven by tests)? Unverified; test string: `printf 'আমার নাম\nক্ষ ত্র জ্ঞ শ্রী কি কী কু র্ক\nabc আমার.txt def\nनमस्ते\nกี้ 中文 😀 ─│┌\n'`.

### Reproduce
- `export CARGO_INCREMENTAL=0; unset DEVELOPER_DIR` (home), then the five gates: `cargo check -p zenith`; `cargo nextest run -p zenith_menus`; `cargo clippy -p zenith_menus --tests -- -D warnings`; `cargo nextest run -p zenith every_menu_action_name_resolves`; `cargo fmt -p zenith_menus -p zenith -- --check` (do not reflow `zenith_about/src/window.rs`).
- Sabotage pattern: `cp f $TMPDIR/x.bak; trap 'cp $TMPDIR/x.bak f' EXIT; <edit>; cargo nextest run …; cp back; cmp`.
- Alerts: `gh api repos/wp-sigmadevs/zenith/dependabot/alerts --jq '.[]|select(.state=="open")|{n:.number,pkg:.dependency.package.name,fixed:.security_vulnerability.first_patched_version}'`.
- Recent pushes: `python3 -I ~/.claude/supercharger/tools/receipts.py`; remote head `git ls-remote origin refs/heads/ui/00-design-tokens`.
- Glyph gate (never run): `cargo nextest run -p gpui_apple --features font-kit bundled_`.

### Next queue
B5 R2..R6, B6 glyph audit (+ bookmark bindings, Replace… glyph), owner bundle check, B7 Open Recent. Chunk 4.4 breadcrumb gated on owner Q1. Beta.4: merge `sync/upstream-9c4be02`, then newer upstream commits; re-check both `terminal_element.rs` hooks at that merge.
