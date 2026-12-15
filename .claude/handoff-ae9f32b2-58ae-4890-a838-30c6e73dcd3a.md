## Handoff (deep) — Zenith — 2026-12-15, third stretch (branch `ui/00-design-tokens`)

Supersedes earlier briefs of this session id. Standing rules unchanged: push only on the owner's explicit word as its own command ("push", "push and docs", "PR to develop"); plain pushes to this branch go direct, merging INTO `develop`/`main` is by PR (`gh pr create -R wp-sigmadevs/zenith`, owner merges; CLAUDE.md "Git flow" line, memory `zenith-push-rules.md`); agents never push/merge; commit named paths (`git commit --only`, `git add` new files first, never `.claude/agent-memory`); Sonnet builds, Opus plans/reviews T2, never Fable; I rerun gates unpiped after the last edit and check rc; every fix test-first with sabotage (backup, break, red not compile-error/hang, restore with `touch`, `cmp`); UI "done" needs a render else UNKNOWN; `df -k ~` >= 30 GiB before cargo (`rm -rf target/debug/incremental` when idle; never `cargo clean`); `gh -R wp-sigmadevs/zenith`; one step at a time. Env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`. Commit-format hook refuses a Bash call mixing a heredoc with `git commit -m`: write files in one call, commit in another.

### Done
- Pushed (origin = `961c5054dd`): 56.5b-1 session core (`status.rs`, `runtime.rs`, `test_support.rs`; Deps/global, startup load state->token->connect->key, Keychain timeout/retry, 401/network/rate-limit; new dep `paths`, chrono `clock` feature approved by owner "option 1"); PHPCBF `is_local` guard `b8452aaff7`; CLAUDE.md git-flow line; phpcs M1c/M3c; docs D11-D17.
- LOCAL, NOT PUSHED (ahead 4): `987e3c4d6a` docs 56.5b-2 plan (16 rows, 8 sabotage), `3c67838f28` docs D18-D22, `7b2b7b7818` feat 56.5b-2 (one login rule `valid_login` 1..=39 `[A-Za-z0-9-]`; identity by numeric `user_id` in `state.json`, rename keeps link, other account -> `NeedsYou::OtherAccount`; `TokenFingerprint` SHA-256 401 delete-if-same; `sign_out` token then key with busy Op slot, `notice()`), `16dc8191ca` handoff update (superseded by this file).
- 56.5b-2 gates (mine, after last edit): nextest 384/384, clippy -D warnings, fmt --check, `cargo check -p zenith`, no `log::` in runtime/status/keychain — all rc 0.

### In Flight
- Nothing uncommitted except builder notes `.claude/agent-memory/rust-core-engineer/{MEMORY.md (modified), settings-sync-chrono-clock.md}`: leave out of commits (owner rule).
- Next chunk 56.5c-1 local IO (`local_files.rs`, `apply.rs`: MAX_FILE_BYTES, refuse symlinks, ensure_within, case clashes, backup via `next_stamp`, atomic write). Needs an Opus plan first (planner is read-only: its report is pasted into UI-56 §7 by me), then Sonnet build, Opus security + code review.

### Decisions Made (owner)
- D11 templates A now (drop flat `templates/<name>` from `check_path` later; option B own T2 chunk before sync ships in a DMG); D12 damaged state.json = NeedsYou + manual "Set up again"; D13 runtime wired into the app only at 56.5e; D14 new tooltip strings; D15 rate-limit text "try again after 12:31"; D16 BadEntry token = "sign in with GitHub", entry kept; D17 retry restarts whole load; one login rule; D18 identity by user id; D19 damaged-state sign-out no notice; D20 no text while signing out; D21 OTHER wording; D22 rename saved to state.json at next run (56.5c-2).
- Git flow: direct pushes to work branch, PR only into develop/main.

### What Failed
- Opus planners are read-only (cannot edit docs): paste their blocks myself. Planner/reviewer agents sometimes hit turn limits: SendMessage "deliver report NOW". A planner's report is lost once its agent id is gone: ask it to paste the block, then commit it to the doc at once.
- Builder 56.5b-1 stopped: `chrono::Local` needs `clock` feature (per-crate builds lack it; full app unifies it). Owner approved the one-line feature.
- Builder sabotage script restored files with `shutil.copy2` (keeps old mtime): cargo reused the sabotaged build, false failures. Use `shutil.copy` then `touch`.
- Builder hand-back refused a second time (one report per result): after resuming a builder, verify by git status and my own gates, not the report.
- Stale rust-analyzer diagnostics (file not found / unresolved imports) appear mid-build: gates are truth.
- Disk fell to 28.8 GiB after builder runs: `rm -rf target/debug/incremental`.

### Blockers (owner)
- Owner decisions still open: beta.4 path (rendered DMG check, GPUI split, `terminal_element.rs` hook rule, 81 glyph rows, etc.); phpcs item 4 (outside-project files for Claude terminal); phpcs chunk A (per-folder switch), chunk D (needs owner C0 result: delete `~/.config/zenith/settings.json` line 30 and test `"zenith": {"inspections": {"phpcs": false}}`; Supercharger blocks me writing there); the blocked owner prompt (prompt-secret-guard) never received; sccache 10 GB clear is the owner's call.
- `develop` gap counts disagree (218 vs ~16+): recount before the develop PR.

### Worktrees
- none (main checkout only).

### Files Touched (diffs are in the commits)
- `crates/zenith_settings_sync/src/{runtime,status,test_support,github,state,keychain,gist}.rs` + tests, `Cargo.toml` (`paths`, chrono `clock`), `Cargo.lock`; `crates/zenith_inspections/src/phpcbf_action.rs` + tests; `project-docs/plan/ui/UI-56-settings-sync.md` (§6 D11-D22, §7 56.5b-1/b-2 rows); `CLAUDE.md` (git-flow line); `project-docs/HANDOFF.md` row.

### Resume With
"Continue Zenith on `ui/00-design-tokens`. Read `.claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md`. Wait for the owner's 'push' (4 local commits). Then 56.5c-1: Opus plan with literal rows into UI-56 §7, Sonnet build tests-first, T2 reviews. Clear `target/debug/incremental`, check `df -k ~` >= 30 GiB first."

### Start With
none (no Supercharger conflict or guard unclear). Check `/sc-autopilot status` if prompts reappear.

### Measurements
- Disk free: 31 GiB at start, 28.8 GiB after a builder run (`df -k ~`), 30.3-30.4 after `rm -rf target/debug/incremental`; 30 GiB is the gate. sccache 10 GB at `~/Library/Caches/Mozilla.sccache`.
- nextest `-p zenith_settings_sync`: 342 (before 56.5b-1) -> 356 (b-1) -> 363 (+R15-R21) -> 380 (b-2 rows) -> 383 -> 384 (+ disable-guard row). `-p zenith_inspections`: 90 -> 92.
- Sabotage counts: 56.5b-1 7 cases (+7 for R15-R21); 56.5b-2 8 cases + 1 mine (`valid_login` accept-all-but-`_` red on `test_connect_rejects_bad_logins`; disable-guard `if true` red on `failed_sign_out_stays_visible_across_disable_and_enable`).
- Commit sizes: 56.5b-1 8 files +1261/-1; 56.5b-2 10 files +923/-69.

### Rejected — do not rebuild
- Detecting rename by login (a freed login can be reclaimed by another account): rejected for numeric `user_id` (D18).
- `libc::localtime_r` for local time: rejected (unsafe, hand-rolled conversion); chrono `clock` chosen.
- Fail-closed on migration errors (2b): rejected earlier; migrate-then-judge chosen.
- Auto-recovering a damaged state.json: rejected (D12).

### Dead ends
- Recovering the 56.5b-1 planner's rows from subagent logs/jsonl: failed (report only existed in the hand-back message). Nothing to retry.
- `df`-rounded "30Gi" can hide 29.x: use `df -k ~ | awk` for the real figure.

### Open questions
- Whether `sign_out_failed` (memory only) should persist a "sign-out pending" marker in state.json (restart with sync on reloads the stored token): UNVERIFIED design choice, owner/plan.
- `StateError::Fs` during sign-out not retryable (key step skipped).
- Any real GitHub login > 39 chars? UNKNOWN (docs say 39).
- Nothing in 56.5 has run in the app or against a real Keychain/GitHub: UNKNOWN.

### Reproduce
- Gates: `cargo nextest run -p zenith_settings_sync` (384), `cargo clippy -p zenith_settings_sync --all-targets -- -D warnings`, `cargo fmt -p zenith_settings_sync -- --check`, `cargo check -p zenith`, `rg -n 'log::' crates/zenith_settings_sync/src/{runtime,status,keychain}.rs` prints nothing.
- Scratchpad `/private/tmp/claude-501/s/867278810756/scratchpad` (sab2/ backups, gate logs n*.log).
