## Handoff (deep) — Zenith — 2026-12-15, second stretch (branch `ui/00-design-tokens`)

Supersedes the earlier 2026-12-15 brief of this session id. Standing rules unchanged: push only on the owner's explicit word as its own command ("push", "push and docs", "PR to develop"); agents never push or merge; commit named paths (`git commit --only`, `git add` new files first); Sonnet builds, Opus plans and reviews T2, never Fable; I rerun gates unpiped after the last edit and check rc (zsh `${pipestatus[1]}`); every fix test-first with sabotage (backup to scratchpad, break, red not compile-error/hang, restore, `cmp`); UI "done" needs a render else UNKNOWN; `df -h ~` >= 30 GiB before cargo; never `cargo clean`; `gh -R wp-sigmadevs/zenith`; one step at a time. Env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`. NEW owner rule (2026-12-15): plain pushes to this work branch stay direct; merging INTO `develop`/`main` is by a PR (`gh pr create -R wp-sigmadevs/zenith`) opened only on the owner's word, owner merges (memory `zenith-push-rules.md`).

### Done (pushed; origin = `facace58c4`)
- 56.5a-2a `8f7d2cdf47` + R2 `31534ef210`; 56.5a-2b `b4a29eff40` + migration-bypass fix `facace58c4` (validate_pulled and the engine judge the migrated text via `effective_text`; `Skip::Hidden` + `strip::hidden_added`; `merge_remote` raw-first then migrated; `migrator` is a real dependency). Security R1 and code R1: no MUST.

### In Flight (LOCAL, NOT PUSHED: branch is 5 ahead of origin)
- `e503a4607f` push guard: `push()` -> `check_pushed_settings` (`Skip::LocalHidden`, `Skip::LocalMigration`); exec list += `agent.profiles.*.tool_permissions`, `copilot.enterprise_uri`, names `uri`/`uris`. Security R1 ship, code R1 no MUST. nextest 342/342.
- `0b7841b115` M1c phpcs underline covers the whole token (`Problem.end_column`, `token_end`). Opus review no MUST/SHOULD. nextest 77/77.
- `35e9190360`, `dd046e3cf9`: docs (UI-56 migrated-text rule, push guard, 56.5 chunk table b-1..f, owner decisions D11-D13, plan 21 rows M1c/M3c, plan 41 fix D, zed-kit README Phpactor note, fork-findings entries).
- `ab2d796e33` M3c Alt+Enter "PHPCBF: fix the whole file" (`phpcbf_action.rs`, active-file guard, singleton-only, dispatches existing `FixFileWithPhpcbf`). Security R1 ship (nothing >= 8/10), code R1 no MUST/SHOULD. nextest 90/90, clippy, fmt, `cargo check -p zenith` rc=0 (mine, after the last edit).
- Working tree clean (before this brief). Disk 31 GiB.

### Decisions Made (owner)
- Templates layout: option A now (keep deferred; later drop flat `templates/<name>` from `check_path`), option B (`templates/<id>/manifest.json` + `template.<ext>`) later as its own T2 chunk. Decide before sync ships in any DMG (afterwards a payload `format` bump is needed).
- Damaged `state.json`: NeedsYou "the sync state file is damaged" + manual "Set up again" (no auto-recover).
- Runtime wired into the app only at 56.5e (`zenith::init`, `status_order.rs`).
- `paths` workspace dependency approved for 56.5b-1.
- phpcs: Q1 per-folder switch (chunk A) deferred; Q2 fix on an unsaved buffer = refuse (today's handler).
- PR rule (above).

### What Failed
- Opus planner/reviewer agents hit turn limits without a report: SendMessage "deliver report NOW"; sometimes the report never arrives, re-ask for a compact version.
- Disk fell under 30 GiB repeatedly. Fix = `rm -rf target/debug/incremental` (cargo idle); this stretch also `rm -rf target/release` (1.6 GB). Remaining space: `target/debug/build` 74 GB (not touched), sccache 10 GB (`~/Library/Caches/Mozilla.sccache`, owner's call).
- A builder was blocked by an auto-mode denial plus the disk gate vs `writer-gate.sh` (it runs cargo test on every handback). Resolved after disk was freed.
- Reading the active item inside a code-action provider panics ("cannot read Editor while it is already being updated"): both trait methods defer via `window.spawn`.
- A heredoc command containing `git commit -m` was refused by the commit-format hook before running (nothing ran); write files with the Write tool and commit in a separate call.

### Blockers (owner)
- C0 step: delete line 30 (`"diagnostics": {"inline": {"enabled": true}}`) from the owner's `~/.config/zenith/settings.json` (Supercharger blocks me writing there) and test `"zenith": {"inspections": {"phpcs": false}}`; if findings remain, build chunk D (write PHPantom `[phpcs] command = ""`). That override is the cause of the inline text on this Mac.
- Rendered checks nobody has done: DMGs, B1-B7 menus, Bangla, Send to Claude Code toasts, new squiggle width, Alt+Enter PHPCBF entry/toast/file reload, Claude Code probe, VoiceOver.
- Open owner decisions: G1-G9 (06.8b), GPUI split, `terminal_element.rs` hook rule (6 vs 5; blocks Bangla R1-R3), 81 glyph rows, item 4 (outside-project files for the Claude terminal), `develop` catch-up and the beta.4 release steps, delete `origin/docs/ui-mockups`, sccache clear.

### Worktrees
- none (main checkout only).

### Files Touched (diffs are in the commits)
- `crates/zenith_settings_sync/src/{engine,validators,strip,classify}.rs` + tests; `Cargo.toml` (`migrator`), `Cargo.lock`.
- `crates/zenith_inspections/src/{zenith_inspections.rs,phpcbf_action.rs,tests.rs}`.
- `project-docs/{HANDOFF.md,plan/21-*,plan/41-*,plan/ui/UI-56-*,plan/ui/feedback/2026-12-07-ui56-56.5-56.6-brief.md,docs/guides/fork-findings.md,zed-kit/README.md}`.

### Resume With
"Continue Zenith on `ui/00-design-tokens`. Read `.claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md`. 5 local commits wait for the owner's 'push'. Next: 56.5b-1 session core (Sonnet builder, tests first, T2; plan summarised in UI-56 §7 and the 56.5b brief), unless the owner picks chunk D/A or the beta.4 release path."

### Start With
none (`/sc-autopilot status` to see whether autopilot, set until 17:03 on 2026-12-15, has lapsed).

### Measurements
- Gates after the last edit (rc=0): `zenith_settings_sync` nextest 342/342; `zenith_inspections` 90/90 (72 pre-existing + 5 for B + 13 for C); clippy `--all-targets -D warnings`, fmt `--check`, `cargo check -p zenith` rc=0 each.
- Disk: 29 GiB before cleaning, 31 GiB after `rm -rf target/release`; `target/debug/build` 74 GB; sccache 10 GB; Homebrew cache 3.3 GB.
- Migrator cost: up to 4 runs per file per sync (validate, effective(remote), effective(local), merge fallback), from code reading; not timed.
- Plan coverage: UI plan 71/281 chunks (25.3 %, audit 2026-12-14); ~74-76/281 (~26-27 %) after the then-current list, a rough estimate.

### Rejected — do not rebuild
- Fail-closed on any file that needs migration: blocks legitimate old-format files for every machine on a newer build and returns after each upstream sync.
- Push the migrated text (option a): breaks the 3-way base/hash (false conflicts, every old-shape user re-pushes) and still leaks the one-line command env shape when migration fails.
- A link inside the diagnostic hover popup, a new global phpcs setting, theme changes, Phpactor changes: `zenith.inspections.phpcs` and the severity colours already exist; the hover popup is hot upstream code; Phpactor is off in Zenith (`default.json:2666`).
- A network trait for the sync runtime: `CheckedGist` has private fields and `update_gist` consumes it; the fake sits at the HTTP layer (`FakeHttpClient`).

### Dead ends
- `cargo sweep` frees nothing here; rust-analyzer's `cargo check --workspace` with incremental refills the disk (clear `target/debug/incremental`).
- Row E7 (one-line `context_servers.*.command{path,args,env}`): the migrator itself errors ("key must be a string"), so the row expects `Skipped(Invalid)` and stays as a guard; E7b (pretty-printed) proves `Hidden`.

### Open questions
- UNVERIFIED: Phpactor/PHPantom phpcs duplicates (C0 step 3 answers it); phpcs severity mapping in a real run; whether serde ignores the unknown `agent.profiles.<p>.tool_permissions` field; user-settings load order vs `zenith::init`; FSEvents rename events under the canonical path; Q10 device-endpoint body format; GitHub "Expire user access tokens" state.
- Upstream hook budget: the planner counted 3 used (root `Cargo.toml` lines for `zenith_settings_sync`/`ring`); the plan said 3 left. Confirm how plan 02 counts `ring`.
- Known CONSIDERs not started: remote-side errors labelled `Skip::Local` (own T1 chunk); `is_local()` guard plus test row in the PHPCBF provider; a test for apply rejecting a non-PHPCBF action; `hidden_added` array positions; `profiles.<name>` see-through in `path_matches`; `catch_unwind` around `effective_text`; no recovery for a peer's old-shape `Skip::Hidden`; quadratic `char_column`/`token_end` on a huge single line; stale "pending" templates wording in a few UI-56 spots.

### Reproduce
- Gates: `cargo nextest run -p zenith_settings_sync` / `-p zenith_inspections` (unpiped, check rc), `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo fmt -p <crate> -- --check`, `cargo check -p zenith`.
- Branch state: `git rev-list --left-right --count ui/00-design-tokens...origin/ui/00-design-tokens` (expect `5 0`); `git log origin/ui/00-design-tokens..HEAD --oneline`.
- Sabotage scripts and gate logs: scratchpad `/private/tmp/claude-501/s/867278810756/scratchpad/` (`sab.py`, `sab2.py`, `*.log`; may be cleared).

## UPDATE (third stretch, 2026-12-15, end of day) — read this first
- Pushed to origin earlier: up to `961c5054dd` (56.5b-1). LOCAL, NOT PUSHED (ahead 3): `987e3c4d6a` docs (56.5b-2 plan), `3c67838f28` docs (D18-D22), `7b2b7b7818` feat 56.5b-2 (account identity by user id, one login rule, fingerprint 401 delete, sign_out). Also pushed: CLAUDE.md git-flow line, PHPCBF local-only guard `b8452aaff7`.
- 56.5b-2 gates (mine, after last edit): nextest 384/384, clippy -D warnings, fmt, cargo check -p zenith, no `log::` — all rc 0. Security R1 MUST (failed sign-out invisible while sync off, enable reloaded token) fixed + R2 review: closed; its SHOULD row added (`failed_sign_out_stays_visible_across_disable_and_enable`, sabotage red).
- Parked, owner-visible: CONSIDER sign_out_failed is in memory only (restart with sync on reloads the stored token; fix = pending marker in state.json or comment correction); StateError::Fs on sign-out not retryable; 56.6 sign-in must clear sign_out_failed through the task slot and save through it; gist.rs owner check compares logins not ids; 56.5c-2 run must check the session key, not just READY; two-process Keychain race.
- Next: owner says "push"; then 56.5c-1 (local IO: local_files.rs, apply.rs; Opus plan rows first, same pattern: planner is read-only, I paste rows into UI-56 §7, Sonnet builds, Opus security + code review). Untracked builder notes under `.claude/agent-memory/rust-core-engineer/` stay uncommitted. Disk ~30 GiB: `rm -rf target/debug/incremental` before cargo.
