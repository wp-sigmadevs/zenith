## Handoff — Zenith — 2026-12-24 evening, office → home (two days)

Read first. This is the only brief. The older one: `git show 517855b04f:.claude/handoff-fccd28d7-55a3-4d1e-83b4-783a044002f0.md`.

### 0. Start here (home)

```sh
cd ~/GithubProjects/zenith && git status -sb   # office: ~/GithubRepos/zenith. Must be clean: commit or stash first
git fetch origin
git switch ui/00-design-tokens && git pull --ff-only
git switch sync/upstream-61d4003              # first time: created from origin
df -k ~ | awk 'NR==2{print $4/1048576}'       # aim for 90 GiB; never build under 30
unset DEVELOPER_DIR; export CARGO_INCREMENTAL=0
xcrun metal --version                         # must work before any build
```

Then paste this to Claude:

> Read `.claude/handoff-2026-12-24-evening.md` fully, then `project-docs/plan/ui/feedback/2026-12-24-upstream-merge-plan.md`. We are on `sync/upstream-61d4003`. Continue at section 3: "Fix first", then "Left to do". Do not merge into `ui/00-design-tokens` until every item there has passed and I say go. Do not push without my word.

### 1. Branches

| Branch | On GitHub | State |
|---|---|---|
| `ui/00-design-tokens` | `b4dae60174` + this brief | Work branch. Everything finished today, What's New groundwork included. **Does not contain the Zed merge** |
| `sync/upstream-61d4003` | `test(terminal): adapt two tests…` + the work branch merged in | The Zed merge, unfinished, plus everything on the work branch |

- No extra worktrees anywhere. `feat/whats-new-notes` is already merged; `pre-sync-61d4003` (= `517855b04f`) is a local bookmark on the office Mac. Both can go.
- **Owner's rule for the merge (2026-12-24):** `sync/upstream-61d4003` goes into `ui/00-design-tokens` only after tests, reviews and a look at the app have all passed, and on the owner's word. Merge commit, never squash or rebase.
- Rollback: delete the sync branch; the work branch is untouched.
- Do not build an app for colleagues or open a PR to `develop` from the sync branch.

### 2. Finished today (on `ui/00-design-tokens`)

| What | Commit | Seen in the app? |
|---|---|---|
| Beta.4 released (tag `zenith-v0.2.0-beta.4`) | `7317626055` on `main` | not opened by hand (owner's choice) |
| Settings > General > Software Update: Automatic Updates and Beta Updates switches | `cbd0b2f3a2` | no |
| Update check says when GitHub's limit ends, and names a request blocked by a proxy | `9851980b23` | no |
| Run menu: Rerun Last before Stop. Close Tab shows ⌘W and leaves pinned tabs open | `59b1c65873` | no |
| Release notes: `Released:` date and `### New`; new `script/zenith-whats-new-check` and a workflow step that stops a tag with unreadable notes | `ed9a0e79c3`, `4b0aac1d52`, `7ea3268d15` | not run on GitHub yet |

Reviews: rate limit T1 two rounds, menus T1 one round, release check T2 two Opus rounds. All ended without open MUST or SHOULD, except nested code fences (section 7).

### 3. The Zed merge

Plan, decisions and reasons: `project-docs/plan/ui/feedback/2026-12-24-upstream-merge-plan.md`. One merge of upstream `61d40031a8` (100 commits, base `9c4be0217f`).

**State when work stopped**

All conflicts are resolved, and steps 2-4 of the plan are committed. **Not ready to merge:** one regression, and several gates have not run.

| Commit | What |
|---|---|
| `04bed2117f` | The merge itself (conflict resolutions only) |
| `cb6d9cc236` | Compile fixes S1-S4, rails, font and deeplink tests |
| `311cb9d88a` | Inline Assist entries now "Add to Agent Thread" (S5, S6) |
| `c4d46f514f` | Sandbox keeps `.zed` read-only as well as `.zenith` (S7) |
| `f823b75f37` | Restricted Mode dialog: dev containers do not start |
| `0ff7772fd1`, `581a0140a6` | Font test fix; menu-shortcut audit rows updated |
| newest `test(terminal): …` | Two terminal tests adapted to the new gpui types |

Full notes of the merge agent (conflicts, every test edited, every gate): `project-docs/plan/ui/feedback/2026-12-24-upstream-merge-status.md`, on the sync branch.

- `cargo check --locked -p zenith -p zed` on the final code: rc 0 (17:50). `cargo check --locked --tests -p terminal -p terminal_view`: rc 0 (17:53); those tests compile but **have not run**.
- fmt on the 8 touched `zenith_*` crates rc 0; one gpui (`ae352876`); `async-process` is the zed-industries fork.
- Tests on zed, agent, util, workspace, settings_content and zenith_{menus,rails,search,look,trust,about,ui}: 2336 run, 2329 passed, 4 failed, 3 timed out (rc 100). Three of the failures are fixed and pass now (two font tests, the shortcut audit). The three timeouts pass alone (load about 300).
- **Not run:** clippy; tests of zenith, zenith_title_bar, title_bar, terminal, terminal_view, editor, agent_ui and everything else; the licence generator.

**Fix first**
1. ✅ **Search Everywhere header** (home, `459f243c2f`): after a reset no row is measured, and the new gpui then puts a revealed row at the very top. `picker.rs` now leaves the list at the top when the selected row is one of the first 8. Fails without the fix, passes with it. Still to be seen in the app, with Recent Files (row 2 preselected).
2. ✅ Home, 2026-12-24: terminal + terminal_view 353 passed; zenith + zenith_title_bar + title_bar 150 passed (rc 0 both).

**Open from these steps**
- Three rails tests lost their check that the item paints the selected icon, because gpui's test helpers are gone. The reviewer should judge whether the unit test of the colour function is enough.
- The right-click "AI Actions" submenu now has one row and disappears when nothing is selected. Look at it in the app.
- Users who bound `assistant::InlineAssist` themselves will probably see a keymap error. Line for the beta.5 notes (no file yet): "The Inline Assistant is gone. If your keymap binds `assistant::InlineAssist`, change it to `agent::AddSelectionToThread`."
- ⇧⌘I is also upstream's Format key on macOS; our binding wins, as it did before the merge.

**Home, 2026-12-24 night: gates done, continue at step 3**
- `cargo check --locked -p zenith -p zed` rc 0; one gpui; `async-process` is the zed-industries fork.
- Full suite: 5467 run, 1 failed (`zenith_deploy` connection order, fixed in `db69bf0f18`, then 368 of 368 pass); second group 3644 run, 1 failed (`a_huge_stash_log_without_newlines_does_not_hang_the_prompt`, load only: passes alone 5 of 5).
- `./script/clippy` on zenith, zed, picker, agent and the changed `zenith_*` crates rc 0. `./script/generate-licenses` rc 0, but gpui is not named in the list (`private = { ignore = true }` skips unpublished crates): add a credit before the next release.
- Local commits, not pushed: `459f243c2f` picker, `60708d62ab`, `c3321e462f`, `ec2fdd58e1`, `bf6db28120`, `db69bf0f18`. Reviewers: look hard at `459f243c2f` (4 lines in an upstream file) and `db69bf0f18` (up to 5 s wait on close).
- Docs done: DOCS router, agent files, fork-findings font entry, HANDOFF font test line. Step 5 has the rest.

**Left to do, in order**
1. ✅ "Fix first" above, then the open points.
2. ✅ Gates, one cargo run at a time, unpiped, exit code noted. Office only: also `export DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`.
   ```sh
   cargo check --locked -p zenith -p zed
   cargo tree --locked -i async-process      # must show the zed-industries git fork
   cargo tree --locked -i gpui               # exactly one gpui
   # full suite: all 33 zenith* crates plus zed, editor, workspace, settings_ui
   P=(); for d in crates/zenith*; do P+=(-p $(basename $d)); done
   cargo nextest run --locked --no-fail-fast $P -p zed -p editor -p workspace -p settings_ui
   cargo nextest run --locked --no-fail-fast -p agent -p agent_ui -p acp_thread -p http_proxy -p util -p project -p project_panel -p settings -p settings_content -p title_bar -p terminal -p terminal_view -p ui -p markdown -p markdown_preview -p client -p auto_update -p fuzzy_nucleo
   ./script/clippy -p zenith -p zed          # then each changed zenith_* crate
   ./script/generate-licenses
   ```
   Baseline before the merge: 5425 run, 5423 passed, 3 skipped at `7e80705f97`. A hang in the agent path tests counts as a failure.
3. Reviews: Opus code-reviewer and Opus security-engineer on the full diff, then the fix diff only, cap 3. `git show --remerge-diff <merge commit>` shows only our conflict resolutions. Points to press on: `util/src/command.rs` and `command/darwin.rs` (no `derive(Debug)` on `Command`: it would print environment secrets), the trust dialog text, the sandbox protecting both `.zenith` and `.zed`, `http_proxy`. One Sonnet review for the compile fixes and the Inline Assistant removal. Accessibility for the new trust bullet.
4. On screen, in a dev build with a throwaway `--user-data-dir`, never the owner's signed-in install: starts with the macOS default and JetBrains keymaps; terminal prompt glyphs and Bangla text; menu bar, bulb menu, right-click and ⋮ menus; ⇧⌘I adds to the agent thread; trust dialog; Search Everywhere and Find in Files; rails; splash, About, Software Update. Quit any running Zenith first, or the new build hands over to it.
5. Docs: plan 02 (gpui hooks gone, `sandboxing.rs` line in), plan 13, `sync-log.md`, fork-findings font entry, HANDOFF, UI-07b Q5, UI-51.
6. Report to the owner, wait for "go", merge into `ui/00-design-tokens`, push on the owner's word, delete the sync branch.
7. After that, one manual CI run with `release-dmg-test` (cold, about 2 hours).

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

### 7. Issues

- **NOT DONE:** the Zed merge's full suite, reviews and look at the app (section 3).
- **BROKEN:** some menu rows show a key that runs something else (`KNOWN` in `crates/zed/src/zed/zenith_glyph_audit.rs`). Waits for gpui's fix.
- **RISK:** the release check misreads code fences nested in longer fences. Neither notes file has any. Fix with `notes.rs`: remember the opening character and length, in both scripts too.
- **RISK:** the `Released:` date in the beta.4 notes is fixed text; write beta.5's when tagging.
- **RISK:** a limit time 24 hours away shows only the time of day. Needs a junk header from the server.
- **UNKNOWN:** whether upstream's font fix covers our Nerd Font; the moved font tests and the terminal prompt decide.
- **UNKNOWN:** the release check on GitHub's own macOS and Linux runners.
- **NOT DONE:** `project-docs/docs/map/DOCS.md` release-notes row does not mention the new check.
- **NOT DONE:** the menu boards are out of date in places: `2026-12-24-menu-board-diff.md`.
- **BROKEN** (sync branch only): the Search Everywhere header regression, section 3.
- **RISK** (sync branch only): rails tests no longer check the selected icon's colour in the painted item.
