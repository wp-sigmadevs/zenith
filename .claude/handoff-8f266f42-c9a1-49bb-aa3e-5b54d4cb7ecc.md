## Handoff — Zenith — 2026-12-27, home, night, for the office session

The only brief. The task list is `.claude/office-tasks-2026-12-27.md`. The version before this one (Settings restyle, its measurements): `git show c5b923d41a:.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md`.

### Resume With

> Read `.claude/office-tasks-2026-12-27.md`, then this file. We are on `ui/00-design-tokens`; the code is at `29bd34c8cd`, pushed, tree clean. Nothing is half-built. Do section 1 of the task list, then ask the owner which tasks of section 2 to start.

### Start With

`git pull --ff-only origin ui/00-design-tokens`, `/sc-status`, then section 1 of the task list. Never build under 30 GiB free.

### Done

Six commits, pushed on the owner's word (`c5b923d41a..29bd34c8cd`); the messages say what each does:

- `a28104b7bf`, `29bd34c8cd`: remote projects. Opus reviews ended in SHIP.
- `651b176eb2`: library updates, lock file only.
- `2f5a8e5fa4`, `1125c3d4fc`: dropdowns open on key release; the font, theme and icon theme pickers close after a choice.
- `15902b3523`: the accent bar ends with its row.
- The private report is sent (2026-12-26).

### In Flight

Nothing half-built. No uncommitted code.

### Next

In `.claude/office-tasks-2026-12-27.md`, in order. Beta.5 stays **on hold** until the owner says when.

### Only the owner can do

- VoiceOver on the Settings rows and dropdowns (Expand and Collapse), What's New and the breadcrumb row.
- Still to try by hand: the message after a failed stage (`8bcd7d8252`), the first terminal prompt in a narrow split, the "Clear" row and switch colour in Settings, a manual update check under a real GitHub limit (section G of `2026-12-24-updater-rate-limit-plan.md`).
- One manual CI run with `release-dmg-test` (cold, about 2 hours): ask first.
- Answer questions about the private report (GitHub notification or email). Keep its content out of this repo.

### Decisions Made

- 2026-12-26: Settings colours and layout follow the boards exactly. 24 upstream places were approved; the build has 25, because of a second page title for sub-pages.
- 2026-12-26: the owner accepted 11 lines in Zed's files for Resume Session.
- Beta.5 waits until more work and features are in.
- Use upstream's gpui with no patches of ours. The Inline Assistant is gone upstream: ⇧⌘I and the bulb row become "Add to Agent Thread", the other rows go. No own fix for wrong menu shortcuts; wait for gpui's.
- Settings restyle: 24 upstream lines approved, and a 1 px `#538af9` border on "on" switches in dark themes.
- What's New: notice once per version plus a page; only New, Improved and Fixed in the app; old notes stay under New; the release check; Zed's own "updated" notice off with one upstream line; no repeat if the notice was not closed.
- Mockups: keep Driftwood and code size 17; the rest is in the gap audit.
- Three Settings texts that name Zed's own server and prediction service (`page_data.rs`: Server URL, Zeta, data collection) stay as they are. `docs/src/ai/sandboxing.md` stays upstream's text.
- 2026-12-26: two more upstream places for the accent bar and one line in each of three pickers: approved.
- 2026-12-26: the pickers close after a choice. The cost, accepted by the reviewer and told to the owner: comparing several fonts or themes means opening the picker again each time.

### What Failed

- `element.pb(11).mb(29)` in place of `pb_10()` for the accent bar: rows with sub-fields got a 29 px gap, because their later `pb_4` replaces the padding but not the margin.
- `footer.hidden()` in the sidebar: the footer coming back covered the last row in a short window. It now keeps its space and fades.
- A dropdown test that sent keys right after the click: a popover takes focus two frames later. Click `MENU_ITEM-<label>` instead.
- The test step of a gate was skipped for lack of disk while the last line still said "no-failures". Read the `test rc=` line.
- Reading `border_focused` as a focus colour: too weak in Gruvbox Dark and One Dark. Use `focus::ring_accent`.
- A gate that skipped every step still ended with exit code 0 (disk at 29 GiB). Read the `rc=` line of every step, and count the test lines.
- `grep -E` on a cargo test log found nothing, because the log holds bytes that make it binary: use `grep -a`.

### Blockers

- Section 2 of the task list needs the owner's yes. Nothing else blocks.

### Worktrees

none (main checkout only).

### Files Touched

`git diff --stat c5b923d41a..29bd34c8cd`. Settings look: `crates/settings_ui/src/zenith_pages/`. Remote project tests: `crates/remote_server/src/zenith_client_state_tests.rs`.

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
- After a pull that changes `Cargo.lock`, run `cargo fetch --locked` once online; `--offline` builds fail before that.
- Private notes stay on the Mac where they were written (`~/.claude/projects/…/memory/`). The office has no copy of the home ones. The owner has the private items on GitHub.

### Measurements

| What | Result | How |
|---|---|---|
| Final gate on the code of `29bd34c8cd` | clippy, check, app build rc 0; tests rc 101 | `cargo clippy --locked -p remote_server -p project -p settings_ui -p collab --all-targets -- -D warnings`; `cargo check --locked -p zenith -p zed`; `cargo build --locked -p zed`; `cargo test --locked --no-fail-fast` with the same four crates |
| Tests by crate | remote_server 104 + 17, project 126 (1 ignored) and 473 (3 ignored), settings_ui 120: 0 failed. collab 205 passed, 19 failed | all 19 are `*_postgres`: `Connection refused`, no Postgres on the home Mac |
| Tests proven by removal | remote: 3 tests failed without the fix, then 2 more assertions failed before the second fix; pickers: 1 test failed | fix taken out or not yet written, test run, fix put back |
| Disk use | 35 GiB free at the end; one gate run took about 8 GiB at its lowest | `df -g ~` |

### Rejected — do not rebuild

- One-place fix for the accent bar: see What Failed.
- Taking the picker fix from upstream: their `picker.rs` was the same as at `61d40031a8`.
- A test that the rail icon is painted in the selected colour: needs gpui's `bench-support`, and `HeadlessAppContext` does not work with `Project::test`.
- A trust prompt for hidden remote folders: it could bring up the banner for a folder the user never sees.

### Dead ends

- Sending Expand or Collapse from a test: `handle_a11y_action` is private to gpui. Tests can only check that the actions are offered.

### Open questions

- Is a 320 px dropdown value cut or pushed into the gutter at 650 px width? A screenshot settles it.
- Where does "Edit in settings.json" sit at 650 px with a long folder name and "+N"? Estimated to fit, not measured.
- Do the provider page's dividers now stop 8 px short of the edge? A screenshot settles it.
- Does "Stay restricted" on a link from outside the project block tasks for the whole window? From code reading only (`trusted_worktrees.rs`, `run_gate.rs`). One test settles it.
- The release check on GitHub's own macOS and Linux runners: never run.
- Do the remote changes behave on a real SSH, WSL or dev container host? Open, close and reopen a remote folder with its own settings.
- Does a held Enter on a theme leave the picker closed in the running app? Covered by tests in two halves, not end to end.

### Reproduce

```sh
export CARGO_INCREMENTAL=0
export DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer   # OFFICE only; check the path. At home: unset it
cargo test --locked --offline -p remote_server zenith_client_state
cargo test --locked --offline -p settings_ui select::
cargo test --locked --offline -p settings_ui -p zenith_ui -p zenith_welcome
cargo build --locked -p zed
target/debug/zed --user-data-dir <empty folder> <project> zenith://settings/theme   # opens Settings without keystrokes; start it twice, the first start may show no window
```

gpui source: `~/.cargo/git/checkouts/gpui-*/ae35287/`.

### Issues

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
- **RISK:** the tool permission menus in Settings probably open again once after a held Enter (`tool_permissions_setup.rs:1093`, `:1147`; from reading the code). They use `ui::Button`, not `Select`.
- **RISK:** no test holds Enter on a font or theme picker inside its real menu.
- **RISK:** `ZButton` (`crates/zenith_ui/src/button.rs:500`) and the Welcome list act on Enter at key down, so a held Enter repeats the action.
- **RISK:** on Linux X11 gpui never reports a held key, so the held-Enter guards do nothing there.
- **UNKNOWN:** the remote changes on a real remote host.
- **NOT DONE:** the private item: section 2, task 1 of the task list.
- **RISK:** library advisories without a small update: h2 0.3, libsqlite3-sys, quick-xml, rsa, zstd. Not judged one by one.
