## Handoff (deep) — Zenith — 2026-12-14 (branch `ui/00-design-tokens`)

Supersedes `handoff-435eb305…`. Standing rules: push only on the owner's explicit word as its own command ("push", "push and go"); agents never push; commit named paths (`git commit --only`, `git add` new files first); Sonnet builds, Opus plans/reviews T2, never Fable; I rerun gates unpiped and check rc (zsh: `${pipestatus[1]}`, not `PIPESTATUS`); every fix test-first with a sabotage run (backup to scratchpad, break, red, restore, `cmp`); UI "done" needs a render else UNKNOWN; `df -h ~` >= 30 GiB before cargo; never `cargo clean`; `gh -R wp-sigmadevs/zenith` (`gh api repos/wp-sigmadevs/zenith/...`, no `-R`). Env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`. Autopilot (full) ends 17:22 2026-12-14.

### Done (all pushed; `origin/develop` fast-forwarded to `90508f0bc3` = `origin/ui/00-design-tokens` on 2026-12-14 on the owner's word "merge develop now", before any rendered check; `main` untouched, releases only)
- UI-07b B5 R2-R6, B6 (`91fb1fa296`, `1b32a75ca1`, F3/ctrl-shift keys, `crates/zed/src/zed/zenith_glyph_audit.rs` KNOWN 81), B7 Open Recent (`2bd9a7e7b1`..`4cde5cea94`, `recent.rs`, `recents.rs`, `zenith::wire_menus`), a11y labels `168af9625b`.
- Bangla terminal R0 test `2c73e494fd` (`terminal_element.rs`).
- UI-06 06.10 Send to Claude Code: 06.10a `da6e53834b` + `711d86e3a8` + `01931ce730`; 06.10b `29259687cc` (editor row after AI Actions, Code menu last row, key `secondary-alt-k` in `!AcpThread > Editor && mode == full`); 06.10c `ca1e8b1c27` (AI-off gate, success toast, palette route "zenith ide server: approve connection", long notices stay) + `f7da4d798d` (stay notices own toast id). Docs `d3ae860b0a`; glyph audit label fix `ec704821a7`. Engineering notes in `project-docs/docs/guides/fork-findings.md` ("2026-12-14 (late)").
- Final gates on `f7da4d798d` (all rc=0): `zenith_ide_server` nextest 259/259, `zenith_menus` 123/123, `cargo check -p zenith`, clippy `--tests -D warnings`, fmt; `zed zenith_glyph_audit` 3/3 (after `ec704821a7`).

### In Flight
- CI DMG run `49277188999` (head `f7da4d798d`, queued 2026-12-14T11:36Z, ~80 min). `gh -R wp-sigmadevs/zenith run list --workflow build-mac-dmg.yml --limit 1`. If "job was not acquired by Runner", capacity: re-trigger `gh -R wp-sigmadevs/zenith workflow run build-mac-dmg.yml --ref ui/00-design-tokens`.
- Owner probe of the Claude Code wire format (script + README in the session scratchpad `/private/tmp/claude-501/s/867278810756/scratchpad/ide_probe.py`; may be cleared by a reboot, copy it into the repo if the owner wants it kept).

### Decisions Made
- `develop` fast-forwarded to `90508f0bc3` (146 commits, no `develop`-only commits existed) at the owner's word, ahead of the DMG check; `main` not touched (release only).
- Option A (06.10b): `send_mention` refuses when global `disable_ai` is on, matching the menu rows (owner "go"). Per-project `disable_ai` not honoured.
- 06.10 T1 round cap waived once by the owner ("waive") for the stale-timer MUST; fixed and tested by me, no new reviewer.
- Glyph audit: rename the KNOWN label, KNOWN stays 81 (not a new mismatch).
- Earlier: B7 8 decisions (incl. `util` dependency in `zenith_menus`), Bangla plan "go with your recommendation" (R0 now, R1-R3 after beta.4 sync + DMG check, shrink-to-fit, click-to-move own plan).

### What Failed
- B7 left `zed::zenith_glyph_audit` red (menu path rename) because only `zenith_menus`/`zenith` gates ran. Fixed `ec704821a7`.
- Builder slips: a sabotage in `ws.rs` without backup (reversed, diff empty); subagents hit turn limits (resume via SendMessage "deliver report now").
- First 06.10b fix: success toast and stay notice shared one id, a stale 5 s timer dismissed the notice (found by Opus-grade reviewer, fixed `f7da4d798d`).

### Blockers
- Owner probe + DMG check (rendered checks nobody has done for B1-B7, Bangla fix, Send to Claude Code, VoiceOver steps in plan 06 chunk 06.10 and UI-07b).
- Decision made: `develop` was fast-forwarded before the DMG check (owner accepted the risk that unseen UI sits on the integration branch). If the DMG check finds a regression, fix on the branch and fast-forward `develop` again; do not rewrite it.
- Owner decisions: 81 glyph mismatches (per row relabel/rebind/drop), per-project `disable_ai`, beta.4 merge timing.

### Worktrees
- none besides main. Local branch `worktree-agent-a8caac8c51a6ef136` (3 commits not patch-equivalent, incl. `0354290047`) not deleted; compare diffs before deleting, needs the owner's word.

### Files Touched (this session stretch; commits above hold the diffs)
- `crates/zenith_ide_server/src/{mention.rs,mention_tests.rs,selection.rs,server.rs,zenith_ide_server.rs}`, `crates/zenith_menus/src/{bar_items,editor_menu,tests,recent}.rs`, `crates/zenith/src/{zenith,recents}.rs`, `crates/zed/src/zed/zenith_glyph_audit.rs`, `crates/zed/src/zed.rs` (+3 test lines, +test helper fix), `assets/keymaps/zenith.json`, docs (plan 06, 43, UI-07b, HANDOFF §2, fork-findings).
- Left uncommitted on purpose: `.claude/agent-memory/rust-core-engineer/MEMORY.md` (modified), `menus-b5-r3/r4/r5-facts.md` (untracked). Never commit them.

### Measurements
- CI DMG green run `49252265985` (head `c0a9184816`, profile `release-dmg-test`): 1h18m30s. Run `49247858132` failed at 15 m with "job was not acquired by Runner of type hosted" (capacity).
- Test counts after the last edit: `zenith_ide_server` 259, `zenith_menus` 123, `zenith_search` 209 (ran before 06.10b's last edit, unaffected), `terminal_view` 191 (Bangla R0), `zed` full nextest at B6: 151 passed, 1 timed out (`test_draft_made_in_a_window_that_is_still_restoring_is_kept_without_another_save`, passes alone in 45.6 s; load-sensitive).
- Disk during work 41-49 GiB free (floor 30).
- Toast autohide default 5000 ms (`crates/workspace/src/notifications.rs:177-187`).

### Rejected — do not rebuild
- Typing the mention into the terminal as a fallback: a newline in a filename could run a command through `Terminal::paste`. Rejected, no fallback.
- Gating the Code menu row at build time on handler presence: the bar is built without focus; needs an upstream `zed_actions` marker. Left as RISK.
- Reusing one toast id for success and stay notices: stale timer bug (above).

### Dead ends
- "Diagnosis" via stale IDE diagnostics (inactive code, unlinked file, dead-code on test-only items): stale, cargo/clippy clean. Ignore.
- Hook "destructive intent"/"credential file access" flags from backticks or example filenames in subagent text: false positives.

### Open questions
- UNVERIFIED: `at_mentioned` line base (code 0), whole-file form, filename with whitespace then `@` (3/10 security risk, fix = refuse Cc/Cf chars, U+2028/2029, whitespace followed by `@`). Settled by the probe cases (a)-(f) in the README.
- UNVERIFIED: Bangla `.` after a Bangla word (likely overlap, 3 cells painted ~3.6); settled by the red-dot probe `printf 'আমার\e[31m.\e[0mtxt\n'`.
- UNVERIFIED: whether `observe_new::<Workspace>` fires for windows restored at startup (Open Recent); whether macOS adds its own Open Recent; Linux/Windows menu refresh after `set_menus`.
- Known RISKs: "Sent" toast can show when `broadcast` dropped the note for a stalled client; `selection_changed` still sends lossy paths (`selection.rs:130`, reuse `utf8_path`); missing tests for the `picked.deleted` post-guard branch and `MENTION_OFF` re-check; `disable_ai` gates only `send_mention`.

### Reproduce
- `cd ~/GithubRepos/zenith && export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer && cargo nextest run -p zenith_ide_server` (259), `-p zenith_menus` (123), `-p zed zenith_glyph_audit` (3), `cargo check -p zenith`, `cargo clippy -p zenith_ide_server --tests -- -D warnings`.
- Probe: `mkdir -p ~/zprobe; python3 <scratchpad>/ide_probe.py ~/zprobe`, then in another terminal `cd ~/zprobe && claude`, `/ide`, pick "Probe".
- CI: `gh -R wp-sigmadevs/zenith run list --workflow build-mac-dmg.yml --limit 1`.

### Resume With
Read this file, ask the owner for the probe results and DMG-check notes, then apply them (`LINE_BASE`, `EMPTY_SELECTION`, filename refusal, Bangla findings). Then: `selection_changed` -> `utf8_path`, the two missing branch tests, the beta.4 merge (`sync/upstream-9c4be02` + 33 newer commits), Bangla R1-R3. Do not push without the owner's word.

### Start With
none (no mid-flight guard or rebase). If a hook block surprises you, `/sc-why`.
