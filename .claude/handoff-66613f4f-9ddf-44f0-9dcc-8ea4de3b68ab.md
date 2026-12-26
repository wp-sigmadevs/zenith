## Handoff — Zenith — 2026-12-26, home

The only brief. It replaces `handoff-bd6e13d8-…` (`git show ff8f4c5888:.claude/handoff-bd6e13d8-49d6-4c56-8a6d-4b866d3eb9d9.md`).

### Resume With

> Read this file and the private memory `next-steps-2026-12-26`. We are on `ui/00-design-tokens` at home. Start with In Flight.

### Start With

`/sc-status`, then `git status -sb`, `git log --oneline -8` and `df -h ~` (never build under 30 GiB).

### In Flight

1. Terminal start is in (`91af4d27a3`): the shown tab's shell starts at launch, other tabs wait, and so do all tabs of a project with an untrusted folder. 259 passed, 0 failed (`terminal_view`, `settings_content`); clippy and `cargo check -p zenith -p zed` rc 0. Not seen in the app.
2. Terminal step 2, the old text after a restart (mockup 36b, approved 2026-12-26), is in (`81e417031f`). 530 passed, 0 failed (`terminal`, `terminal_view`, `settings_ui`, `settings_content`, `zed_actions`); clippy and `cargo check -p zenith -p zed` rc 0. Seen in the app with sample text; a real type, quit, start round and the "Clear" row are for the owner.
3. The active terminal tab comes back after a restart (`229f9cc621`). Seen in the app. "Resume Session" for Claude Code tabs (mockup 36c, approved 2026-12-26) is in (`e5d9ab3e86`): 538 passed, 0 failed (same crates as item 2), clippy and `cargo check -p zenith -p zed` rc 0; the owner resumed a real session in the app. No bar after `/exit`: seen in the app. `f24dac72ab` adds the command "dismiss session" and shows no bar for a session in which nothing was asked. Then: only the newest "Restored" line is kept, and a tab without a new command is not saved again. Not seen: the narrow split, the dismiss command. Tab does not reach the bar's buttons; the commands do.
4. The owner has a dev build of 2026-12-26 to try. Still to check in it: message after a failed stage (`8bcd7d8252`), terminal start, first prompt in a narrow split.
5. One manual CI run with `release-dmg-test` (cold, about 2 hours): ask the owner first.
6. Beta.5 is on hold (owner, 2026-12-25). After items 1 to 4, go on with section 4.

### Done: reviews (step 3)

Four round 1 reviews (Opus code, Opus security, Sonnet code, Sonnet accessibility), then Opus rounds 2 and 3 on the fixes and one extra narrow round the owner allowed. No open MUST; conflict resolutions reported clean. Then one Sonnet pass, two rounds, on the last three commits below: no MUST.

| Commit | Fix |
|---|---|
| `0224956512`, `4e1138b34c` | Zenith's own settings, their backups and the keymap stay out of edit predictions |
| `d39ecf9ec6`, `f2c88f8da7` | Deploy holds the upload slot until the old session closed; a re-save of the same file waits too |
| `cad4969c71`, `56eeea5741`, `6f1215755d` | Trust dialog fits a short window, scrolls by keyboard, fixed scrollbar |
| `e414518d64` | First window on a fresh profile opens at the normal size, not the splash card's 640x400 |
| `5d8990cf84`, `cb437b2d71` | Trust dialog: long parent folder wraps, scrolls after about 4 lines, buttons stay in view |
| `ebd2a46db8`, `7df5792782`, `c4d5af4ca3` | Format, comments, one doc row |

Gates after the fixes: `zenith_deploy` + `zenith_trust` 446 passed, then `zenith_trust` 75 of 75 at `6f1215755d`; `language`, `settings`, `settings_ui`, `edit_prediction` 451 passed; clippy on the touched crates and `cargo check --locked -p zenith -p zed` rc 0.

### Done: app check (step 4)

Dev binary (`cargo build --locked -p zed`), throwaway `--user-data-dir`, at `6f1215755d`. Fine on screen: start with the default and the JetBrains keymap, rails, Bangla, terminal prompt icons, Search Everywhere heading, Recent Files, Find in Files, right-click, bulb and ⋮ menus, ⇧⌘I, trust dialog at 640x400, About, Software Update. ⌘E starts on the **first** file; only the Switcher (⌃Tab) picks the previous one. Not seen: dragging the trust scrollbar, the trust dialog at 360 px width. Rebuilt at `5d8990cf84` with a fresh profile: first window 1536x1096, whole parent folder path readable. `cb437b2d71` itself was not opened in the app.

### What Failed

- The first test for the Deploy overlap passed on the broken code: the fake server closed instantly. It needed a fake that hangs (`disconnect_hang`).
- The first scrollbar on the trust dialog sat on the scrolling element and moved away with the text. It now sits on a wrapper that does not scroll.
- The first test for the window size called the helper only, so removing the real hook line left it green. It now opens a window through `Workspace::new_local`.
- Expecting ⌘E to start on the second file: wrong. Only the Switcher (⌃Tab) does.

### Blockers

- None.

### Worktrees

none (main checkout only).

### Files Touched

See the commit table; `git diff --stat 311cb9d88a..HEAD` has the rest.

### The Zed merge

Plan, decisions, reasons: `project-docs/plan/ui/feedback/2026-12-24-upstream-merge-plan.md`. Office notes (conflicts, tests edited): `2026-12-24-upstream-merge-status.md` beside it. One merge of upstream `61d40031a8` (100 commits, base `9c4be0217f`). Merge commit, never squash or rebase. Rollback: drop the sync branch; the work branch is untouched. No build for colleagues and no PR to `develop` from the sync branch.

| Commit | What |
|---|---|
| `04bed2117f` | The merge itself (conflict resolutions only) |
| `cb6d9cc236` | Compile fixes S1-S4, rails, font and deeplink tests |
| `311cb9d88a` | Inline Assist entries now "Add to Agent Thread" (S5, S6) |
| `c4d46f514f` | Sandbox keeps `.zed` read-only as well as `.zenith` (S7) |
| `f823b75f37` | Restricted Mode dialog: dev containers do not start |
| `0ff7772fd1`, `581a0140a6` | Font test fix; menu-shortcut audit rows updated |
| newest `test(terminal): …` | Two terminal tests adapted to the new gpui types |

**Still true for users**
- Line for the beta.5 notes (no file yet): "The Inline Assistant is gone. If your keymap binds `assistant::InlineAssist`, change it to `agent::AddSelectionToThread`."
- "Uploaded" can show up to 5 s late (Deploy waits for the server to close).

**Step 5 docs, done:** plan 02 (gpui hooks gone, `sandboxing.rs` line in, one new hook line in `workspace.rs`: `zenith_first_window`), plan 13, `sync-log.md`, HANDOFF §2 (merge state, app check; its "~2000 lines" of gpui changes is really about 160), UI-07b Q5, UI-51. Already done: DOCS router, agent files, fork-findings, HANDOFF's font test line.

### 2. Finished today (on `ui/00-design-tokens`)

| What | Commit | Seen in the app? |
|---|---|---|
| Beta.4 released (tag `zenith-v0.2.0-beta.4`) | `7317626055` on `main` | not opened by hand (owner's choice) |
| Settings > General > Software Update: Automatic Updates and Beta Updates switches | `cbd0b2f3a2` | no |
| Update check says when GitHub's limit ends, and names a request blocked by a proxy | `9851980b23` | no |
| Run menu: Rerun Last before Stop. Close Tab shows ⌘W and leaves pinned tabs open | `59b1c65873` | no |
| Release notes: `Released:` date and `### New`; new `script/zenith-whats-new-check` and a workflow step that stops a tag with unreadable notes | `ed9a0e79c3`, `4b0aac1d52`, `7ea3268d15` | not run on GitHub yet |

Reviews: rate limit T1 two rounds, menus T1 one round, release check T2 two Opus rounds. All ended without open MUST or SHOULD, except nested code fences (section 13).

### 4. After the merge, in order

Plans are in `project-docs/plan/ui/feedback/`. All are approved. Their line numbers are from before the merge: re-check each one.

0. The items in In Flight, then the **small beta.5 fixes**, done 2026-12-26: "Connect a model provider" (mockup 70) in place of the "Welcome to Zed AI" card, colour for the README, GitHub and justfile icons, gpui in the licence list. The bulb row needed nothing: Zed merges a project's `disable_ai` into the global value (`settings_store.rs`). The Opus read of `dev_container`, the remote code and dependency advisories is done.
1. **What's New**: done 2026-12-26 (`70b5a4f72a`, `1faa7aeacb`, `ba17f2f194`; facts and what was not seen: end of `UI-13-about-updates.md`). Board 61b was drawn from the approved plan; the owner has not seen it yet. Left: W5 pictures (later).
2. **Shared look** S1, S3, S4 (`2026-12-24-shared-look-plan.md`): done 2026-12-26. Still to look at in the app: menus, toggles, tooltips, hover card, One Light, narrow split.
3. **One test app for the owner**, then ux-reviewer (Opus) on screenshots. It also shows everything marked "no" in section 2; check Close Tab on a pinned tab, and that one ⌘W closes only one tab.
4. **Update fallback**: done 2026-12-26 (`2884bfe7be`, `efc2edd64f`). Reviews: Opus security and Opus code, SHIP. Not tried against a real GitHub limit: owner check in section G of `2026-12-24-updater-rate-limit-plan.md`. Beta.5 release notes: a manual check that is limited contacts github.com and its download host before the user agrees to install.
5. **Settings restyle**: done 2026-12-26 (`33565b0516`, `9433771ede`, `c6130e0320`, `d237d8937c` and the dropdown commit after it). What is left is in the "As built" notes of `2026-12-24-settings-restyle-plan.md`. Seen in the app in Driftwood only. **Next: item 3.**
6. Then P1-P5 and the panels (`2026-12-24-mockup-gap-audit.md`).
7. Beta.5: **on hold**, the owner says when.

### 5. Owner decisions, 2026-12-24

- Beta.5 waits until more work and features are in.
- Use upstream's gpui with no patches of ours. The Inline Assistant is gone upstream: ⇧⌘I and the bulb row become "Add to Agent Thread", the other rows go. No own fix for wrong menu shortcuts; wait for gpui's.
- Settings restyle: 24 upstream lines approved, and a 1 px `#538af9` border on "on" switches in dark themes.
- What's New: notice once per version plus a page; only New, Improved and Fixed in the app; old notes stay under New; the release check; Zed's own "updated" notice off with one upstream line; no repeat if the notice was not closed.
- Mockups: keep Driftwood and code size 17; the rest is in the gap audit.
- Three Settings texts that name Zed's own server and prediction service (`page_data.rs`: Server URL, Zeta, data collection) stay as they are. `docs/src/ai/sandboxing.md` stays upstream's text.

### 6. Working rules

- Agents never push. Push, PR and merge only on the owner's word. Never a Fable model. Sonnet builds; Opus plans and reviews T2 and security. Name the model in every brief.
- Never sign out or set up again in the owner's real install.
- One cargo run at a time, 30 GiB free or more. If space is short and nothing builds (`pgrep -lx 'cargo|rustc|cargo-nextest|cargo-clippy|clippy-driver'` is empty): `rm -r target/debug/incremental`, then old hash folders in `target/debug/build/<crate>/` beyond the 4 newest. `cargo sweep` frees nothing with this layout.
- Home: do NOT set `DEVELOPER_DIR`; it poisons sccache (`sccache --stop-server` repairs it). Office: it is required.
- Close the Zenith project in the Zed editor during builds: its rust-analyzer runs a whole-workspace check of its own.
- Tests stop at 60 s. On a busy Mac rerun a timed-out test alone before calling it broken. Known slow: `test_random_columnar_selections` (51 s), `test_draft_made_in_a_window_that_is_still_restoring_is_kept_without_another_save` (56 s).
- `git commit` as its own shell call; a hook rejects long combined commands.
- In zsh, `echo "$(cmd) $?"` prints the wrong exit code: store `$?` first.
- After proving a test by breaking the code, restore the file and `touch` it, or cargo tests the old build.

### 7. Decisions tonight

- Agent sandbox work goes first after the merge (owner).
- The two old faults found in the app check were fixed on this branch, not later (owner).
- Fix the deploy order in the product, not in the test: an overlap could be refused by a server that allows one connection.
- The small beta.5 fixes go after the sandbox work and ahead of What's New (owner). List: section 4, item 0.

### 9. Measurements

| What | Result | Where |
|---|---|---|
| `cargo check --locked -p zenith -p zed` | rc 0 | at `ec2fdd58e1`, about 6 min |
| gpui / async-process | one gpui `ae352876`; zed-industries fork `38a7dba2` | `cargo tree --locked -i` |
| Suite 1 (33 `zenith*`, zed, editor, workspace, settings_ui) | 5467 run, 5466 passed, 1 failed, 3 skipped, 171.336 s | before `db69bf0f18` |
| `zenith_deploy` after the fix | 368 run, 368 passed, 1 skipped | the one failure above |
| Suite 2 (agent, project, terminal and the rest) | 3644 run, 3643 passed, 1 failed, 17 skipped, 59.823 s | failure is load: 6.125 s in the run, 5 of 5 pass alone in 0.91-1.29 s |
| `./script/clippy --locked` | rc 0 twice | zenith, zed; then zenith_{about,look,menus,rails,search,trust,ui,deploy}, picker, agent |
| `./script/generate-licenses` | rc 0, 30870 lines, "gpui" 0 times | output to a temporary file |
| Disk | test builds took 49 GiB free down to 17 | clearing build folders beyond the 4 newest: 752 folders, 22.4 GiB |

Suite 1 as a whole was not rerun after `db69bf0f18`; only `zenith_deploy` was.
| After the review fixes, at `c4d5af4ca3` | 446 passed, 1 skipped | `zenith_deploy` + `zenith_trust` |
| Settings and predictions | 451 passed, rc 0 | `language`, `settings`, `settings_ui`, `edit_prediction` |
| Last code change, `cb437b2d71` | 456 of 456, 9.997 s; clippy rc 0; `cargo check` rc 0 | `workspace` + `zenith_trust` |
| First window, fresh profile | 640x400 before, 1536x1096 after | window list of the dev binary |
| Trust buttons at 360x400, long folder | 69 px outside the dialog before, inside after | `test_a_long_parent_folder_wraps_before_its_badge` |
| Old build folders beyond the 4 newest | 957 folders, 17.2 GiB; later 922 folders, disk 29 to 54 GiB free | twice in one night |

| Full suite 1 at `6515cd8b95` | 5477 run, 5476 passed, 1 failed, 3 skipped, 143.567 s | the failure was the naming check on a line in `assets/settings/default.json`; fixed, its 11 tests rerun green |
| Full suite 2 with that fix | 4314 run, 4314 passed, 15 skipped, 83.498 s | 23 crates; not the same list as the earlier suite 2 |

Suite 1 as a whole was not rerun after the settings line fix.

### 10. Rejected and dead ends

- Taking the picker fix from upstream: their current `picker.rs` is the same as at `61d40031a8`.
- Calling the deploy failure flaky: it failed 40 of 40 runs and at seed 0.
- A test that the rail icon is painted in the selected colour: needs gpui's `bench-support`, and `HeadlessAppContext` does not work with `Project::test`.

### 11. Open questions

- Does "Stay restricted" on a link from outside the project block tasks for the whole window? From code reading only (`trusted_worktrees.rs`, `run_gate.rs`). One test settles it.
- On a small laptop the first window asks for the full display height. macOS should keep it under the menu bar: not checked.
- Not seen in the app: dragging the trust scrollbar, the trust dialog at 360 px width, the scrolling folder path.
- The release check on GitHub's own macOS and Linux runners: never run.

### 12. Reproduce

```sh
unset DEVELOPER_DIR; export CARGO_INCREMENTAL=0     # home only; the office needs DEVELOPER_DIR
cargo nextest run --locked --no-fail-fast -p workspace -p zenith_trust    # 456 passed
cargo nextest run --locked --no-fail-fast -p zenith_deploy                # 370 passed, 1 skipped
P=(); for d in crates/zenith*; do P+=(-p $(basename $d)); done
cargo nextest run --locked --no-fail-fast $P -p zed -p editor -p workspace -p settings_ui
cargo build --locked -p zed && target/debug/zed --user-data-dir <empty folder> <project>   # app check, never the owner's profile
```

gpui source: `~/.cargo/git/checkouts/gpui-*/ae35287/`.

### 13. Issues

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
