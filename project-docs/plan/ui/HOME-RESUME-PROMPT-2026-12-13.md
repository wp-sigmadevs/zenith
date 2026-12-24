# Home resume prompt, 2026-12-13

Paste the block below into a new Claude Code session at home (`~/GithubProjects/zenith`).

```
Resume Zenith (repo ~/GithubProjects/zenith, branch ui/00-design-tokens). Read CLAUDE.md, then .claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md (rewritten 2026-12-13), then project-docs/plan/ui/NEXT-TASKS-2026-12-10.md section 6, then the memory index.

Standing rules: push only on my explicit word as its own command; agents never push; commit named paths with git commit --only (git add a new file first); Sonnet builds, Opus reviews every round, never Fable; you run the gates unpiped after the last edit and check the exit code; every new test gets a sabotage run; a UI change is "unknown" until I have seen it rendered; df -h ~ must show 30 GiB or more before any cargo run; never cargo clean; conventional commits. One step at a time: report evidence, wait for my "go".

Start:
1. git fetch origin. Check that ui/00-design-tokens is at b88f6fcff7 or later and the tree is clean. Check df -h ~.
2. B4 R3 (View rest + Active Editor) is on origin/wip/ui-07b-b4-r3-unverified (d301194767). It was committed with its gates NOT run (I cut the time box on the work machine). Create a branch from it, then run: cargo check -p zenith; cargo nextest run -p zenith_menus; cargo clippy -p zenith_menus --tests -- -D warnings; cargo nextest run -p zenith every_menu_action_name_resolves; cargo fmt -p zenith_menus -p zenith -- --check (zenith_about/src/window.rs has old fmt drift: do not reflow it). Export CARGO_INCREMENTAL=0 and the Xcode DEVELOPER_DIR from the memory file zenith-build-env.
3. If the gates are green, run an Opus code-reviewer on the diff (read-only, correctness only, MUST/SHOULD/CONSIDER with a reproduction each). Fix MUSTs test-first, then ask me before merging it into ui/00-design-tokens. Confirm the UNLINKED entry "zenith_search::RecentLocations" in crates/zenith_menus/src/tests.rs is needed (sabotage it).
4. Then B4 R4 (Navigate claims, search, reveal) and R5 (Navigate changes + Bookmarks) from project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md section 5 B4. After R5: accessibility review and my bundle check.

Do not do without my word: pushes, deleting target/, deleting the CODE const, beta.4 merge, chunk 4.4 (needs my answer to Q1), soft wrap, gutter menu UI-57, shared dialog styling.

Also pending, lower priority: Bangla terminal fix 47d3486fee has never been seen rendered (test string in the handoff); the upstream-Zed issue search for it; the 2 medium Dependabot alerts (gh api repos/wp-sigmadevs/zenith/dependabot/alerts); whether branch wip/ui-11-3-settings-rows is merged; the glyph gate cargo nextest run -p gpui_apple --features font-kit bundled_.

Report the starting state in 5 lines, then wait for my go.
```

Notes for the owner:
- `target/debug` was deleted on the work machine only; this does not affect home.
- If home is already mid-B4, compare with `git log origin/ui/00-design-tokens` first so the two machines do not redo R2.
