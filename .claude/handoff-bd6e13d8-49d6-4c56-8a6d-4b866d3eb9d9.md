## Handoff — Zenith — 2026-12-24 night, home

The only brief. It replaces the office one (`git show e7f4a1aa3e:.claude/handoff-2026-12-24-evening.md`).

### Resume With

> Read this file. We are on `sync/upstream-61d4003` at home. Gates, reviews and the app check are done. Continue at "Now" below. Do not merge into `ui/00-design-tokens` or push without my word.

### Start With

`/sc-status`, then `git status -sb`, `git log --oneline -8` and `df -h ~` (never build under 30 GiB).

### Now (2026-12-24, late night)

1. Two small fixes the owner approved for this branch, both older than the merge. Check `git log` for whether they are in:
   - **First window is 640x400 on a fresh profile.** With no saved size, gpui's `default_bounds` copies the active window, which is the splash card (`crates/zenith_splash/src/zenith_splash.rs`).
   - **Trust dialog:** a long parent folder path runs under the "Parent folder" badge (`scope_row`, `crates/zenith_trust/src/modal.rs`).
   Then one Sonnet review of that diff.
2. Step 5 docs (list under "Left to do").
3. Report, the owner's "go", merge into `ui/00-design-tokens`, push on the owner's word, delete the sync branch.
4. First job after the merge, before What's New: the agent sandbox hardening the owner approved. Details are in Claude's private memory on the home Mac (`sandbox-nested-settings-gap`), not here.

### Done: reviews (step 3)

Four round 1 reviews (Opus code, Opus security, Sonnet code, Sonnet accessibility), then Opus rounds 2 and 3 on the fixes and one extra narrow round the owner allowed. No open MUST; conflict resolutions reported clean. Pushed up to `6f1215755d`.

| Commit | Fix |
|---|---|
| `0224956512`, `4e1138b34c` | Zenith's own settings, their backups and the keymap stay out of edit predictions |
| `d39ecf9ec6`, `f2c88f8da7` | Deploy holds the upload slot until the old session closed; a re-save of the same file waits too |
| `cad4969c71`, `56eeea5741`, `6f1215755d` | Trust dialog fits a short window, scrolls by keyboard, fixed scrollbar |
| `ebd2a46db8`, `7df5792782`, `c4d5af4ca3` | Format, comments, one doc row |

Gates after the fixes: `zenith_deploy` + `zenith_trust` 446 passed, then `zenith_trust` 75 of 75 at `6f1215755d`; `language`, `settings`, `settings_ui`, `edit_prediction` 451 passed; clippy on the touched crates and `cargo check --locked -p zenith -p zed` rc 0.

### Done: app check (step 4)

Dev binary (`cargo build --locked -p zed`), throwaway `--user-data-dir`, at `6f1215755d`. Fine on screen: start with the default and the JetBrains keymap, rails, Bangla, terminal prompt icons, Search Everywhere heading, Recent Files, Find in Files, right-click, bulb and ⋮ menus, ⇧⌘I, trust dialog at 640x400, About, Software Update. ⌘E starts on the **first** file; only the Switcher (⌃Tab) picks the previous one. Not seen: dragging the trust scrollbar, the trust dialog at 360 px width.

### Blockers

- Merge: needs the two fixes, the docs, then the owner's "go". Push needs its own word.

### Worktrees

none (main checkout only).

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

**Open points**
- Three rails tests lost their check that the item paints the selected icon, because gpui's test helpers are gone. The reviewer should judge whether the unit test of the colour function is enough.
- The right-click "AI Actions" submenu now has one row and disappears when nothing is selected. Look at it in the app.
- Users who bound `assistant::InlineAssist` themselves will probably see a keymap error. Line for the beta.5 notes (no file yet): "The Inline Assistant is gone. If your keymap binds `assistant::InlineAssist`, change it to `agent::AddSelectionToThread`."
- ⇧⌘I is also upstream's Format key on macOS; our binding wins, as it did before the merge.
- `459f243c2f` puts 4 lines plus a comment in an upstream file, over the one-line hook rule. The reviewer judges it.
- `db69bf0f18` waits up to 5 s for a server to close, so "Uploaded" can show late.

**Left to do, in order** (steps 1 to 4 are done)
3. Reviews: Opus code-reviewer and Opus security-engineer on the full diff, then the fix diff only, cap 3. `git show --remerge-diff <merge commit>` shows only our conflict resolutions. Points to press on: `util/src/command.rs` and `command/darwin.rs` (no `derive(Debug)` on `Command`: it would print environment secrets), the trust dialog text, the sandbox protecting both `.zenith` and `.zed`, `http_proxy`. One Sonnet review for the compile fixes and the Inline Assistant removal. Accessibility for the new trust bullet.
4. On screen, in a dev build with a throwaway `--user-data-dir`, never the owner's signed-in install: starts with the macOS default and JetBrains keymaps; terminal prompt glyphs and Bangla text; menu bar, bulb menu, right-click and ⋮ menus; ⇧⌘I adds to the agent thread; trust dialog; Search Everywhere and Find in Files; rails; splash, About, Software Update. Quit any running Zenith first, or the new build hands over to it.
5. Docs: plan 02 (gpui hooks gone, `sandboxing.rs` line in), plan 13, `sync-log.md`, fork-findings font entry, HANDOFF, UI-07b Q5, UI-51.
6. Report to the owner, wait for "go", merge into `ui/00-design-tokens`, push on the owner's word, delete the sync branch.
7. After that, one manual CI run with `release-dmg-test` (cold, about 2 hours).

   Step 5 note: the DOCS router, the agent files, the fork-findings font entry and HANDOFF's font test line are already done. HANDOFF's "~2000 lines" of gpui changes is still wrong (about 160). Record the app check (above).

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

1. **What's New** (`2026-12-24-whats-new-plan.md`): Rust half of W1 (`notes.rs`), then W2 page, W3 notice, W4 menu and About links. `notes.rs` must accept exactly what `script/zenith-whats-new-check` accepts: one `Released: YYYY-MM-DD` outside code fences above `## Release body`; headings with no leading space.
2. **Shared look** S1 → S3 → S4 (`2026-12-24-shared-look-plan.md`), one at a time.
3. **One test app for the owner**, then ux-reviewer (Opus) on screenshots. It also shows everything marked "no" in section 2; check Close Tab on a pinned tab, and that one ⌘W closes only one tab.
4. **Update fallback** B5-2, then B5-3 (`2026-12-24-updater-rate-limit-plan.md`), T2 with Opus security reviews. The B5-3 review re-reads `refusal()` in `crates/zenith_about/src/check.rs`.
5. **Settings restyle** ST2a, ST2b, ST1a, ST1b, ST2c (`2026-12-24-settings-restyle-plan.md`).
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

- Three Settings texts about Zed's own services, and upstream's `docs/src/ai/sandboxing.md`, stay as they are (owner: "go with your picks").
- Gmail, NoorJar, Plinth, Magic UI, `example-skills` and 20 design skills are off for this project on the home Mac (`.claude/settings.local.json`, git-ignored). The office Mac is unchanged.
- Fix the deploy order in the product, not in the test: an overlap could be refused by a server that allows one connection.

### 8. What Failed

- First full suite run: stopped by our own disk guard at under 20 GiB, 123 of 5467 tests started. Its 12 "failures" were SIGINT.
- Editing `.claude/settings.local.json` from Claude: Supercharger blocks it. The owner ran a script with `!`.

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

### 10. Rejected and dead ends

- Taking the picker fix from upstream: their current `picker.rs` is the same as at `61d40031a8`, so there is none.
- Calling the deploy failure flaky: it failed 40 of 40 runs and at seed 0.
- A project CLAUDE.md diet: it is 4,575 bytes, under its 8 KB budget. Session-start size comes from connected servers, skills and hooks.

### 11. Open questions

- Is Magic UI really off? Gmail, NoorJar and Plinth were confirmed blocked; Magic UI was not. `/mcp` settles it.
- Why the detached disconnect now runs after the next connect: inferred to be the new gpui's task order, not traced. The fix does not depend on it.
- Does upstream's font fix cover our Nerd Font on screen? Tests pass; the app check decides.
- The release check on GitHub's own macOS and Linux runners: never run.

### 12. Reproduce

```sh
unset DEVELOPER_DIR; export CARGO_INCREMENTAL=0     # home only; the office needs DEVELOPER_DIR
cargo nextest run --locked --no-fail-fast -p zenith_search -p picker      # 217 passed
cargo nextest run --locked --no-fail-fast -p zenith_deploy                # 368 passed
P=(); for d in crates/zenith*; do P+=(-p $(basename $d)); done
cargo nextest run --locked --no-fail-fast $P -p zed -p editor -p workspace -p settings_ui
```

gpui source: `~/.cargo/git/checkouts/gpui-*/ae35287/`. The picker cause is `scroll_to_reveal_item` in `crates/gpui/src/elements/list.rs`: with unmeasured rows it sets `PendingScroll::Reveal { space_above: 0 }`.

### 13. Issues

- **NOT DONE:** step 5 docs, merge.
- **BROKEN:** the "Welcome to Zed AI" card (`crates/ai_onboarding`) breaks the naming rule. After the merge.
- **RISK:** README file icon nearly black on dark themes (icon pack). After the merge.
- **RISK:** trust dialog buttons fall outside a window under about 320 px high with 4 or more folders.
- **RISK:** the bulb row ignores a project's own `disable_ai` (`crates/zenith_look/src/bulb.rs`); the right-click menu checks it.
- **RISK:** no "Uploading…" text for mapped project files (`is_uploading` in `crates/zenith_deploy/src/panel.rs`).
- **RISK:** with a custom data folder, settings files are not excluded from edit predictions (upstream too).
- **RISK:** the font weight test can pass through an installed JetBrains Mono.
- **UNKNOWN:** whether "Stay restricted" on a link from outside the project blocks tasks for the whole window.
- **UNKNOWN:** reviewers did not read all upstream changes (`dev_container`, the remote command socket, dependency advisories).
- **RISK:** `.claude/settings.local.json.bak` is untracked, not git-ignored, and the repo is public. Never `git add` it; the owner deletes it.
- **RISK:** the licence list does not name gpui (Apache-2.0): `private = { ignore = true }` skips unpublished crates. Add a credit before the next release.
- **RISK:** Codex loads only `AGENTS.md`, upstream's Rust guide, so it never sees the Zenith rules.
- **RISK:** three rails tests no longer check the selected icon's colour in the painted item.
- **RISK:** `a_huge_stash_log_without_newlines_does_not_hang_the_prompt` can fail on a busy Mac.
- **BROKEN:** some menu rows show a key that runs something else (`KNOWN` in `crates/zed/src/zed/zenith_glyph_audit.rs`). Waits for gpui's fix.
- **RISK:** the release check misreads code fences nested in longer fences. Neither notes file has any. Fix with `notes.rs`: remember the opening character and length, in both scripts too.
- **RISK:** the `Released:` date in the beta.4 notes is fixed text; write beta.5's when tagging.
- **RISK:** a limit time 24 hours away shows only the time of day. Needs a junk header from the server.
- **NOT DONE:** the menu boards are out of date in places: `2026-12-24-menu-board-diff.md`.
