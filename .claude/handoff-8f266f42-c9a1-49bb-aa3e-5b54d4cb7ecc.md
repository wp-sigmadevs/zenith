## Handoff — Zenith — 2026-12-26, home, evening

The only brief. It replaces `handoff-66613f4f-…`. For the Zed merge, its reviews and its measurements: `git show 99f5fc9cd2:.claude/handoff-66613f4f-9ddf-44f0-9dcc-8ea4de3b68ab.md`.

### Resume With

> Read this file and the private memory `next-steps-2026-12-26`. We are on `ui/00-design-tokens` at home; `99f5fc9cd2` is pushed and the tree is clean. The recommendations below wait for the owner's yes: ask, then work down the list.

### Start With

`/sc-status`, then `git status -sb`, `git log --oneline -8` and `df -g ~` (never build under 30 GiB).

### Done

- **Settings restyle**, all five parts: `33565b0516` switches, `9433771ede` rows and titles, `c6130e0320` sidebar and search, `d237d8937c` file switch and page, `99f5fc9cd2` dropdowns and pickers. Each part had an Opus review that ended in SHIP. Facts and leftovers: "As built" notes in `project-docs/plan/ui/feedback/2026-12-24-settings-restyle-plan.md`.
- **Update fallback** when GitHub's limit is reached: `2884bfe7be`, `efc2edd64f`.
- **Shared look** S1, S3, S4: `dd75e2151b`, `e1233c3e52`, `0288de35cb`.
- **What's New** page and notice: `70b5a4f72a`, `1faa7aeacb`, `ba17f2f194`. Board 61b was drawn from the approved plan; the owner has not seen it.
- **Small beta.5 fixes**: `2956cfec2f` to `307f9a32e9`, icon fix `cb123e20c8`.
- **Terminal**: start `91af4d27a3`, old text `81e417031f`, active tab `229f9cc621`, Resume Session `e5d9ab3e86`, dismiss command `f24dac72ab`.
- 21 commits pushed on the owner's word: `f24dac72ab..99f5fc9cd2`.

### In Flight

Nothing half-built. No uncommitted code.

### Recommendations, in order (noted 2026-12-26; the owner has not said yes)

1. **Private item first:** see the private memories `next-steps-2026-12-26` and `remote-host-gap`. Keep its content out of this repo.
2. **Library updates** listed in the same memory. They download new code: owner's OK needed.
3. **Dropdown bugs** in `crates/zenith_ui/src/field.rs` (`Select`), small, one chunk:
   - Holding Enter opens, confirms and reopens the menu, because `Select` acts on `menu::Confirm` at key down. The font and theme pickers may then write the current value into settings. Removing the handler alone is not enough to check: Welcome uses `Select` too, and a parent dialog may take Enter.
   - The open border uses the raw `border_focused`, about invisible in Gruvbox Dark. Use `focus::ring_accent`.
4. **Long accent bar** on a section's last modified row (`apply_padding` in `settings_ui.rs`). Needs two more upstream places: owner's OK. See Rejected below for the one-place version.
5. **Old dropdown look** left in `pages/audio_input_output_setup.rs`, `pages/edit_prediction_provider_setup.rs`, `pages/llm_providers_page.rs`, the "+N" files menu and the sub-page scope picker.
6. **One test app for the owner**, then ux-reviewer (Opus) on screenshots: light themes, high contrast, an open menu, several project folders, 650 px width, tooltips, hover card, Find, diff, terminal colours, narrow split, What's New, and Close Tab on a pinned tab.
7. Then P1-P5 and the panels (`2026-12-24-mockup-gap-audit.md`).
8. Beta.5: **on hold**, the owner says when.

### Only the owner can do

- Send the private report (path in the private memory).
- VoiceOver on the Settings rows and dropdowns (Expand and Collapse), What's New and the breadcrumb row.
- Still to try by hand: the message after a failed stage (`8bcd7d8252`), the first terminal prompt in a narrow split, the "Clear" row and switch colour in Settings, a manual update check under a real GitHub limit (section G of `2026-12-24-updater-rate-limit-plan.md`).
- One manual CI run with `release-dmg-test` (cold, about 2 hours): ask first.

### Decisions Made

- 2026-12-26: Settings colours and layout follow the boards exactly. 24 upstream places were approved; the build has 25, because of a second page title for sub-pages.
- 2026-12-26: the owner accepted 11 lines in Zed's files for Resume Session.
- Beta.5 waits until more work and features are in.
- Use upstream's gpui with no patches of ours. The Inline Assistant is gone upstream: ⇧⌘I and the bulb row become "Add to Agent Thread", the other rows go. No own fix for wrong menu shortcuts; wait for gpui's.
- Settings restyle: 24 upstream lines approved, and a 1 px `#538af9` border on "on" switches in dark themes.
- What's New: notice once per version plus a page; only New, Improved and Fixed in the app; old notes stay under New; the release check; Zed's own "updated" notice off with one upstream line; no repeat if the notice was not closed.
- Mockups: keep Driftwood and code size 17; the rest is in the gap audit.
- Three Settings texts that name Zed's own server and prediction service (`page_data.rs`: Server URL, Zeta, data collection) stay as they are. `docs/src/ai/sandboxing.md` stays upstream's text.

### What Failed

- `element.pb(11).mb(29)` in place of `pb_10()` for the accent bar: rows with sub-fields got a 29 px gap, because their later `pb_4` replaces the padding but not the margin.
- `footer.hidden()` in the sidebar: the footer coming back covered the last row in a short window. It now keeps its space and fades.
- A dropdown test that sent keys right after the click: a popover takes focus two frames later. Click `MENU_ITEM-<label>` instead.
- The test step of a gate was skipped for lack of disk while the last line still said "no-failures". Read the `test rc=` line.
- Reading `border_focused` as a focus colour: too weak in Gruvbox Dark and One Dark. Use `focus::ring_accent`.

### Blockers

- Recommendations 1, 2 and 4 wait for the owner.

### Worktrees

none (main checkout only).

### Files Touched

`git diff --stat f24dac72ab..99f5fc9cd2`. The Settings look lives in `crates/settings_ui/src/zenith_pages/` (`row.rs`, `nav.rs`, `header.rs`, `select.rs`).

### Working rules

- Agents never push. Push, PR and merge only on the owner's word. Never a Fable model. Sonnet builds; Opus plans and reviews T2 and security. Name the model in every brief.
- Never sign out or set up again in the owner's real install.
- One cargo run at a time, 30 GiB free or more. If space is short and nothing builds (`pgrep -lx 'cargo|rustc|cargo-nextest|cargo-clippy|clippy-driver'` is empty): `rm -r target/debug/incremental`, then old hash folders in `target/debug/build/<crate>/` beyond the 4 newest. `cargo sweep` frees nothing with this layout.
- Home: do NOT set `DEVELOPER_DIR`; it poisons sccache (`sccache --stop-server` repairs it). Office: it is required.
- Close the Zenith project in the Zed editor during builds: its rust-analyzer runs a whole-workspace check of its own.
- Tests stop at 60 s. On a busy Mac rerun a timed-out test alone before calling it broken. Known slow: `test_random_columnar_selections` (51 s), `test_draft_made_in_a_window_that_is_still_restoring_is_kept_without_another_save` (56 s).
- `git commit` as its own shell call; a hook rejects long combined commands.
- In zsh, `echo "$(cmd) $?"` prints the wrong exit code: store `$?` first.
- After proving a test by breaking the code, restore the file and `touch` it, or cargo tests the old build.
- Test font is 14 px: set `ui_font_size` 16 in tests that compare board sizes.
- `cargo fmt -p ui` reformats upstream's `context_menu.rs`: use `rustfmt --edition 2024 --config skip_children=true <files>` there.

### Measurements

| What | Result | How |
|---|---|---|
| Final tests | 116 + 103 + 86 passed, then 157 passed and 1 ignored; 0 failed | `cargo test --locked --offline -p settings_ui -p zenith_ui -p zenith_welcome`, then `-p zed`, on the code of `99f5fc9cd2` |
| clippy, `cargo check -p zenith -p zed`, build | rc 0 | clippy on `settings_ui` again after the last test was added; check and build just before it |
| Tests proven by removal | sidebar 8 + 3, file switch 5, dropdowns 5; each failed a test | the rule was taken out, `settings_ui` tests run, file restored. `test_enter_opens_the_menu` itself was not proven this way |
| Dropdown and picker trigger | 170 x 26 px; 320 px for a long value | `test_triggers_have_the_boards_size` |
| Seen in the app | Driftwood only, 900 x 750 and full screen | dev binary with a throwaway profile |

### Rejected — do not rebuild

- One-place fix for the accent bar: see What Failed.
- Taking the picker fix from upstream: their `picker.rs` was the same as at `61d40031a8`.
- A test that the rail icon is painted in the selected colour: needs gpui's `bench-support`, and `HeadlessAppContext` does not work with `Project::test`.

### Dead ends

- Sending Expand or Collapse from a test: `handle_a11y_action` is private to gpui. Tests can only check that the actions are offered.

### Open questions

- Is a 320 px dropdown value cut or pushed into the gutter at 650 px width? A screenshot settles it.
- Where does "Edit in settings.json" sit at 650 px with a long folder name and "+N"? Estimated to fit, not measured.
- Do the provider page's dividers now stop 8 px short of the edge? A screenshot settles it.
- Does "Stay restricted" on a link from outside the project block tasks for the whole window? From code reading only (`trusted_worktrees.rs`, `run_gate.rs`). One test settles it.
- The release check on GitHub's own macOS and Linux runners: never run.

### Reproduce

```sh
unset DEVELOPER_DIR; export CARGO_INCREMENTAL=0     # home only; the office needs DEVELOPER_DIR
cargo test --locked --offline -p settings_ui -p zenith_ui -p zenith_welcome
cargo test --locked --offline -p zed
./script/clippy -p settings_ui -p zenith_ui
cargo build --locked -p zed
target/debug/zed --user-data-dir <empty folder> <project> zenith://settings/theme   # opens Settings without keystrokes; start it twice, the first start may show no window
```

gpui source: `~/.cargo/git/checkouts/gpui-*/ae35287/`.

### Issues

- **BROKEN:** holding Enter on a Settings dropdown (recommendation 3). Caused by `99f5fc9cd2`.
- **BROKEN:** long accent bar, cosmetic (recommendation 4). Caused by `9433771ede`.
- **RISK:** no test for the high-contrast border of the file switch.
- **RISK:** `code_lens` tests and one `extensions_ui` test fail for known reasons: end of `fork-findings.md`.
- **RISK:** our runs of that `extensions_ui` test left 5 empty `.tmp*` folders in the owner's real `Zenith/extensions/staging`. Safe to delete; ask first.
- **RISK:** shared-look leftovers (Debug Console boxes, toggle under 24 px at a small UI font, faint search match on the caret line): in `2026-12-24-shared-look-plan.md`.
- **RISK:** a parent folder path longer than about 4 lines scrolls only by mouse or trackpad (`scope_row`, `crates/zenith_trust/src/modal.rs`). Fix: the keyboard scrolling and scrollbar that `scrolling_body` has. After the merge.
- **RISK:** a fresh profile whose very first window is SSH (`crates/recent_projects/src/remote_connections.rs`) or a call (`join_in_room_project`) can still open at 640x400: both skip `zenith_first_window`.
- **RISK:** a profile that already saved the tiny size keeps it until the window is resized. Line for the beta.5 notes.
- **BROKEN:** the edit prediction dialog for Zed's own provider still says "Welcome to Zed AI" (`crates/edit_prediction/src/onboarding_modal.rs`). The agent panel's card is gone.
- **RISK:** renaming a new thread before its first message hides "Connect a model provider" (`zenith_needs_provider`). Fix: use `active_thread_is_draft`, plus a test with a title.
- **NOT DONE:** the three icon colours are fixed in this repo only, as theme version 0.1.3; the `archipelago` repo still has the old files.
- **RISK:** trust dialog buttons fall outside a window under about 320 px high with 4 or more folders.
- **RISK:** no "Uploading…" text for mapped project files (`is_uploading` in `crates/zenith_deploy/src/panel.rs`).
- **RISK:** with a custom data folder, settings files are not excluded from edit predictions (upstream too).
- **RISK:** the font weight test can pass through an installed JetBrains Mono.
- **UNKNOWN:** whether "Stay restricted" on a link from outside the project blocks tasks for the whole window.
- **RISK:** `.claude/settings.local.json.bak` is untracked, not git-ignored, and the repo is public. Never `git add` it; the owner deletes it.
- **RISK:** Codex loads only `AGENTS.md`, upstream's Rust guide, so it never sees the Zenith rules.
- **RISK:** three rails tests no longer check the selected icon's colour in the painted item.
- **RISK:** `a_huge_stash_log_without_newlines_does_not_hang_the_prompt` can fail on a busy Mac.
- **BROKEN:** some menu rows show a key that runs something else (`KNOWN` in `crates/zed/src/zed/zenith_glyph_audit.rs`). Waits for gpui's fix.
- **RISK:** the release check misreads code fences nested in longer fences. Neither notes file has any. Fix with `notes.rs`: remember the opening character and length, in both scripts too.
- **RISK:** the `Released:` date in the beta.4 notes is fixed text; write beta.5's when tagging.
- **RISK:** a limit time 24 hours away shows only the time of day. Needs a junk header from the server.
- **NOT DONE:** the menu boards are out of date in places: `2026-12-24-menu-board-diff.md`.
