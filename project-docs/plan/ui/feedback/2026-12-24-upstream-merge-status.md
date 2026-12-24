<!-- Working notes of the merge agent (Sonnet), 2026-12-24. The summary and next steps are in .claude/handoff-66613f4f-9ddf-44f0-9dcc-8ea4de3b68ab.md. -->

# Upstream merge 61d40031a8: state (branch sync/upstream-61d4003)

Last updated 2026-12-24 17:51 (+06). Tree clean, no cargo process of this agent running. Nothing pushed. Rollback: branch `pre-sync-61d4003` (517855b04f).
Plan: `project-docs/plan/ui/feedback/2026-12-24-upstream-merge-plan.md`.

**This file is under /private/tmp, which a shutdown can clear. Copy it into the handoff.**

## (a) Commits

| Hash | Subject |
|---|---|
| 04bed2117f | chore: merge upstream/main (61d40031a8) into zenith (parents 517855b04f, 61d40031a8) |
| cb6d9cc236 | fix: adapt fork code and tests to merged upstream APIs (step 2) |
| 311cb9d88a | fix(zenith_menus): point Inline Assist entries at Add to Agent Thread (step 3) |
| c4d46f514f | fix(agent): keep .zed read-only in the sandbox as well as .zenith (step 4) |
| f823b75f37 | feat(zenith_trust): say that dev containers do not start in Restricted Mode |
| 0ff7772fd1 | test(zenith_ui): read the shaped font back by its PostScript name (step 2 fix) |
| 581a0140a6 | test(zed): update the glyph audit rows after the Inline Assistant removal (step 3 rest) |

The "Not verified" notes in the bodies of cb6d9cc236..f823b75f37 are superseded by (e2): both test runs compiled those commits.

The merge commit was amended once, before anything else was committed on top, to add the completed Cargo.lock.

## (b) Conflicts that differ from the plan

No resolution contradicts the plan. Details that the plan did not spell out:
- `.github`: the plan says 7 files remain; there are 6 (HEAD had 6, upstream added 4, all 4 deleted).
- security_modal.rs: our `settings_review_text` strings now name `.devcontainer` (both variants).
- util/command.rs: redacting `Debug` placed before upstream's Linux test module (test module last).
- command/darwin.rs: `SignalMask` added, `#[derive(Debug)]` on `Command` not restored.
- settings_content/agent.rs doc comment names `.zenith`, `.zed`, `.agents/skills`.
- explorer_command.rs: only the title string became "Open with Zenith". Registry keys and `Zed.exe` (Windows only) left.
- zed.rs: recursive `has_view_item` kept, on `MenuItem`.
- Cargo.lock: upstream's file plus our crates (only additions, no existing entry changed).
- rerere is on in this clone and recorded all 13 resolutions.

## (c) Other differences, S1-S7

- S1 done: zenith_search.rs:1520, 1530, 1621, 1677, 1757, 1771 (`Arc`), 1848 (owned sets), 1853 (owned cancel flag).
- S2 done: local `text_for_action` at zenith_search.rs:1499 (same body as the removed `ui` function).
- S3 done: zenith_about/src/window.rs:140.
- S4 done: title_bar/src/application_menu.rs:382, zenith_menus/src/tests.rs, zenith/src/zenith.rs. `OwnedMenu*` are deprecated aliases in the new gpui, so these were renamed.
- S5 done: zenith_look/src/bulb.rs:40 (row title), :58 (`zed_actions::agent::AddSelectionToThread`, handled on Workspace, agent_panel.rs:743).
- S6 done: assets/keymaps/zenith.json:272, editor_menu.rs:180, zed/src/zed/zenith_glyph_audit.rs (one KNOWN row dropped: JetBrains Split Right cmd-backslash; four comments now say editor::Newline).
  - Side effect: the right-click "AI Actions" submenu now has one item and disappears when there is no selection.
- S7 done: agent/src/sandboxing.rs:69 (extra push), :38-42 (constant), :1373 (test now loops .zenith, .zed, .git, skills); system_prompt.hbs:172,184,185,190; settings_content/agent.rs:1033.
  - The prompt keeps the upstream phrases "project `.zed` and `.agents/skills` folders" verbatim, because templates.rs tests assert them; `.zenith` is added around them.
  - NOT changed (not in the plan's list): tool doc comments at agent/src/tools/terminal_tool.rs:145,166,178 and docs/src/ai/sandboxing.md name `.zed` only.
- zenith_trust mirror: modal.rs:16, :248-253 (fourth bullet, icon `Box`, sub `.devcontainer`). Separate commit, not in the merge commit. No new test for the bullet.
- gpui: no patch, no `[patch]` added. `set_test_assets` has no replacement in the new `TestAppContext`, so the rails tests paint no SVG sprites.
  - The "rail item really uses zenith_rail_selected_icon" check is lost; the colour function keeps a unit test.
- Font tests moved to zenith_ui/src/font_fallback_tests.rs, macOS only, reading each shaped font back by PostScript name (as the old tests did; a symbols font has no `m`, so `font_id` by family name fails with "no font found"); dev-dependency `gpui_platform` with `text-system` (as mermaid_render).
- workspace.rs:~10301 (`secondary_message`) is not rustfmt-clean; it was already so on pre-sync-61d4003. Left alone.

## (d) Tests edited

| Test | Change | Why |
|---|---|---|
| zed open_listener (4 URLs) | `zed://` to `zenith://` | our scheme |
| zenith_rails open_window | dropped `set_test_assets` | gpui helper gone |
| zenith_rails `painted_item` -> `painted_wash` | returns wash only | no sprites |
| zenith_rails `..._paints_a_wash_and_icon` -> `..._paints_a_wash` | icon colour asserts removed | moved to colour test |
| zenith_rails `test_rail_wash_differs_...` | added One Light "darkened" assert | the moved check |
| zenith_rails `test_the_open_items_wash_contains_icon_and_label` | `debug_bounds("ICON-FileTree")` instead of sprite bounds | no sprites |
| gpui_apple `bundled_*` (3) -> zenith_ui | rewritten on the public API, same expected names | crate is external now |
| title_bar, zenith, zenith_menus tests | `OwnedMenu(Item)` to `Menu(Item)` | renamed types |
| zenith_menus editor_menu state test | `assistant::InlineAssist` AI-off case now uses `agent::AddSelectionToThread` | Inline Assistant removed |
| agent sandboxing protected_paths test | added `.zenith` | plan S7 |
| zed zenith_glyph_audit KNOWN | one row dropped, comments | plan glyph-audit rows |

## (e) Gates

| Command (all with DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_INCREMENTAL=0) | rc | When | Changed since? |
|---|---|---|---|
| `git diff --cached --check HEAD` (merge) | 0 | ~16:08 | merge only |
| no `derive(Debug)` above `Command` in command.rs, darwin.rs (grep) | ok | ~16:08 | no |
| `cargo check --keep-going -p zenith -p zed` (cold, 26m30s, no errors, no warnings) | 0 | 16:12-16:38 | **YES**: step 3, S7, trust edits and formatting were made while it ran or after. Not proof for the committed tree |
| `cargo fmt --check -p zenith -p zenith_about -p zenith_look -p zenith_menus -p zenith_rails -p zenith_search -p zenith_trust -p zenith_ui` | 0 | 17:23 | no |
| `cargo tree --locked -i async-process` (zed-industries fork, rev 38a7dba2) | 0 | 17:23 | no |
| `cargo tree --locked -i gpui --depth 0` (one gpui, ae352876) | 0 | 17:23 | no |
| `cargo nextest run --locked ...` (two runs) | 100 both | 16:41-17:38, 17:39-17:48 | see (e2) |
| `cargo check --locked -p zenith -p zed` | NOT RUN (the app build without test-support is unproven on the committed tree) | | |
| clippy on changed zenith_* crates | NOT RUN | | |

## (f) Open, in order

All commands from /Users/radiustheme/GithubRepos/zenith, one cargo at a time, `df -k ~` >= 30 GiB first:

```
export DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_INCREMENTAL=0
cargo check --locked -p zenith -p zed; echo rc=$?
cargo nextest run --locked --no-fail-fast -p zed -p agent -p util -p workspace -p settings_content -p zenith_menus -p zenith_rails -p zenith_search -p zenith_look -p zenith_trust -p zenith_about -p zenith_ui; echo rc=$?
cargo nextest run --locked --no-fail-fast -p zenith -p zenith_title_bar -p title_bar; echo rc=$?
./script/clippy -p zenith_about; ./script/clippy -p zenith_look; ./script/clippy -p zenith_menus; ./script/clippy -p zenith_rails; ./script/clippy -p zenith_search; ./script/clippy -p zenith_trust; ./script/clippy -p zenith_ui; ./script/clippy -p zenith
```
First fix or explain the failing test in (g). Then: full suite and `./script/generate-licenses` (main session); plan step 6 reviews (Opus + security on 04bed2117f via `git show --remerge-diff` and c4d46f514f; accessibility on the trust bullet); step 7 on screen; step 8 docs.
The second nextest group is separate because of the recorded `recent_projects` / `RemoteConnectionOptions::Mock` feature-unification break.

## (g) Known failures

One real failure, fails in the full group, in a filtered run and alone:

```
FAIL zenith_search tests::test_kind_cap_only_on_first_row_of_group
thread 'tests::test_kind_cap_only_on_first_row_of_group' panicked at crates/zenith_search/src/zenith_search.rs:3972:13:
header 0 of ["Header", "File", "File", "File", "Header", "Action", "Action", "Action", "Action", "Action", "Action", "Action", "Action"]
```

Meaning: `debug_bounds("zenith-se-header-0")` is None, so the first group header is not drawn after typing "re" on the All tab.
Cause NOT known. Possibly the list opens scrolled past the first header under the new gpui, which would be a visible bug in Search Everywhere. The test was not touched. No pre-merge baseline was run.
`crates/picker` is unchanged by the merge. Start at zenith_search.rs:617 (the `list` element) and the test at :3950.

Timeouts that are load, not failures (60 s nextest limit, load average about 300):
- `workspace pane::tests::property_test::single_pane_navigation`: passed alone in 42 s.
- `zed` `test_draft_made_in_a_window_that_is_still_restoring_is_kept_without_another_save` and `test_file_requested_in_a_window_that_is_still_restoring_leaves_pinned_tabs_in_place`: passed when the test binary ran the 8 `still_restoring` tests directly (8 passed, 104 s).

## (h) Surprises

- **rust-analyzer ran `cargo check --workspace --all-targets` in this repo's target/ around 17:38-17:45** (from the owner's editor, not this agent) and held the build lock. Close the editor, or expect waits.
- Load average stayed above 250; the cold check took 26 min, the first test build 52 min.
- Disk: 82 GiB free before the test build, 52 GiB at 17:45.
- The new gpui handles bundled font fallbacks itself (`AddedFace`): the three font tests pass against it, so the Nerd Font fallback works in tests. On screen still unchecked. The tests were not sabotage-run.
- Cmd+Shift+I is also `editor::Format` in upstream's macOS default keymap; ours loads later, as before.
- User keymaps binding `assistant::InlineAssist` will likely show an error: needs a release note.
- The stricter `-D warnings` clippy has not run on any crate.

## (e2) Test results

Run 1 (rc 100), 16:41-17:38:
`cargo nextest run --locked --no-fail-fast -p zed -p agent -p util -p workspace -p settings_content -p zenith_menus -p zenith_rails -p zenith_search -p zenith_look -p zenith_trust -p zenith_about -p zenith_ui`
`Summary [ 210.679s] 2336 tests run: 2329 passed, 4 failed, 3 timed out, 13 skipped`
Failed: 2 font tests (fixed in 0ff7772fd1), glyph audit (fixed in 581a0140a6), the search test in (g).

Run 2 (rc 100), 17:39-17:48: same packages, `-j 4 -E 'test(/bundled_/) or test(/test_kind_cap_only/) or test(/bar_shortcuts_run/) or test(/still_restoring/) or test(/single_pane_navigation/)'`, after the two fixes:
`19 tests run: 15 passed, 1 failed, 3 timed out, 2330 skipped`
The 3 font tests and the glyph audit PASS. The failure and the timeouts are in (g).

Not run at all: `-p zenith -p zenith_title_bar -p title_bar` tests (zenith.rs, zenith_title_bar, title_bar edits are untested), editor, terminal_view, language, agent_ui, and the rest of the plan's list.
