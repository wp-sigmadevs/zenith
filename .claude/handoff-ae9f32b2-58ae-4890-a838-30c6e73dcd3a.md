## Handoff (deep) — Zenith — 2026-12-15 (branch `ui/00-design-tokens`)

Supersedes the 2026-12-14 brief of this session id and the home brief `handoff-2a32d0d0…` for UI-56 state (06.8a state in that brief is still right). Standing rules unchanged: push only on the owner's explicit word as its own command ("push", "push and docs"); agents never push; commit named paths (`git commit --only`, `git add` new files first); Sonnet builds, Opus plans and reviews T2, never Fable; I rerun gates unpiped after the last edit and check rc (zsh: `${pipestatus[1]}`); every fix test-first with a sabotage run (backup to scratchpad, break, red not compile-error not hang, restore, `cmp`); UI "done" needs a render else UNKNOWN; `df -h ~` >= 30 GiB before cargo; never `cargo clean`; `gh -R wp-sigmadevs/zenith`; one step at a time, report, wait for "go". Env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`. Autopilot (full, session scope) was on until 17:03 on 2026-12-15; re-check with `/sc-autopilot status`.

### Done
- Pushed this session (origin = `8a194e6510`): 06.8a-4 docs `756bb3b747`; UI-56 56.5a-1 payload parser `2ab02c3cb7` + test round `5c7325e499` (security ship, code no MUST); UI-56 docs `8a194e6510`.
- Beta.4 sync merge, glyph audit, 06.8a-1..3 HTTP MCP were already on origin (home session). `develop` = `2e265ad6c1` (not moved; 16+ commits behind the branch); `main` = `b01ac01261` (releases only).
- Gates on `756bb3b747` (rc=0): `cargo nextest run -p zenith_ide_server -p zenith_menus` 463/463; `cargo check -p zenith`; `zed zenith_glyph_audit` 3/3. CI DMG run `49277188999` (head `f7da4d798d`) green in 1h22m19s; scheduled DMG on main `49372205932` green. Nobody has opened either DMG.

### In Flight (LOCAL, NOT PUSHED: branch is 3 ahead of origin)
- `8f7d2cdf47` 56.5a-2a `DiskPrivateFs` (`private_fs.rs`), `PrivateFs::read_private`, `SyncState::load`; `31534ef210` its R2 fix (prune unlinks a stray stamp-named entry, `remove_dir_all` Ok under a missing parent, `saturating_add`, FIFO test fails by timeout). Security R1 ship; code R1 no MUST; R2 narrow Opus review: no MUST/SHOULD. CLOSED.
- `b4a29eff40` 56.5a-2b: `zenith.sync` setting (`ZenithSyncSettingsContent` appended to fork file `crates/settings_content/src/zenith.rs`), `SyncSettings`, `validate_pulled` (`validators.rs`), `next_stamp`/`parse_stamp` (`backup.rs`), `written_at` (`payload.rs`). Gates after last edit (mine, rc=0): nextest `zenith_settings_sync` 305/305, `settings_content` 58 (+1 skipped), clippy `--tests -D warnings`, fmt, `cargo check -p zenith`. **R1 reviews done, FIX ROUND NOT STARTED, do not push `b4a29eff40` before it:**
  - **MUST (security, Opus; traced from code, not executed):** `validate_pulled(Settings)` parses the RAW text, but the app first runs `migrator::migrate_settings` (`settings_store.rs:831-844`). Remote `{"tab_size":4,"assistant":{"tool_permissions":{"default":"allow"}}}` (or `"assistant":{"always_allow_tool_actions":true}`) against a local file with no `agent` key: validator true, `exec_changes` [] (`engine.rs:476,500`; EXEC_PATHS `classify.rs:50` lists `agent.*`, not `assistant`), engine writes it, then migration turns it into `agent.tool_permissions.default = allow` = agent runs tools with no confirm. Precondition: attacker holds the sync key (T8). Fix (owner approved adding `migrator`: "add migrator"): in `validate_pulled(Settings)` require `migrator::migrate_settings(text)` to return `Ok(None)` (fail closed), or run strip + `exec_changes` on the migrated text; same for keymaps with `migrate_keymap` (CONSIDER). Add the repro as a failing test row FIRST, then sabotage.
  - **SHOULD (code):** same root cause as above (validator refuses legitimate pre-migration files, e.g. `{"gutter":{"git_gutter_width":3}}` → `{"custom":3}`): with the fail-closed "must be already-migrated" rule such a file is refused too; decide: refuse (safe, but a user with an old local format never syncs until the app rewrites it) vs migrate-then-validate-the-migrated-text AND exec-check the migrated text (preferred: accepts old formats and closes the bypass). Plan it with Opus before building.
  - **SHOULD (test gap):** add row `(["20261201T000000Z"], Some("20261215T120405Z"))` in `backup/tests.rs` ~:189 (the `later.max(now)` branch is unpinned; mutate `after_newest.unwrap_or(now)` at `backup.rs:90` to prove).
  - CONSIDER: `text.trim().is_empty()` in `validators.rs:29` vs the store's `is_empty()` (`settings_store.rs:828`): use `is_empty()`; a `"\n"` file reaches parse_json in the store. `next_stamp` None (year 9999) must be handled by the 56.5 caller as "skip with a status error, never write without a backup". `SyncSettings` reads as disabled while a profile with `"base":"default"` is active. Zenith.* bad value wipes the zenith block (pre-existing).
- UI-56 remaining: 56.5b/c (runtime, status item, engine wiring, machine tag = first 8 hex of `sha256_hex(hostname)`, `SyncSettings::get_global` ONLY), 56.6 dialogs, 56.7 extensions. Carry: `SIGNED_OUT_TEXT` (`keychain.rs:24`) must also name the sync key (56.5b).

### Decisions Made
- Resume UI-56 for 56.5a only (owner "go", 2026-12-15); case clash refused on every OS (`DuplicatePath`); strict validation of pulled settings.json; NO `templates` key in `zenith.sync`, templates sync always false; symlinked `settings_sync` root refused (`InvalidInput`); "add migrator" (2026-12-15, before the security MUST was seen; the MUST confirms it is needed, scope above).
- `DiskPrivateFs` over `std::fs`, not `fs::Fs` (F3: `Fs` cannot set modes, FakeFs does not model them). `settings` re-exports `settings_content`/`settings_json`, so only `libc`, `chrono`, `settings` (+ dev `tempfile`, `settings` test-support) were added; 0 root Cargo.toml lines; UI-56 upstream-line budget still 3.
- No fsync before rename (matches `lockfile.rs`, upstream `atomic_write`): crash can leave empty `state.json`/backup; 56.5b must treat `StateError::Invalid` as recoverable.
- Reviews of tests-only or 18-line fix diffs: one narrow Opus pass each (R2); the 56.5a-1 test-only R2 was read by me, not an independent reviewer (disclosed to the owner, accepted).

### What Failed
- Planner (Opus) and security reviewer hit their turn limits without a report twice; fix: SendMessage "deliver your report NOW with what you have" (they then delivered).
- The owner's editor rust-analyzer ran `cargo check --workspace` with incremental builds on new files and drove free disk 42 → 15 GiB mid-session; the builder stopped at the 30 GiB gate. Fix: with no cargo/rustc running, `rm -rf target/debug/incremental` (26 GB, regenerable) → 41 GiB; `cargo sweep --maxsize 35GB` found nothing.
- First SendMessage to Claude SC was refused by the credential-text guard because it quoted the placeholder URL form; reworded without it and sent.
- A sabotage that is an equivalent mutant (time-check fallback to 1970) did not fail; redone with a 9999-01-01 fallback.

### Blockers
- Owner: DMG/rendered checks (nobody has seen B1–B7 menus, Open Recent, Bangla, Send to Claude Code, toasts, F3/ctrl-shift keys, VoiceOver steps), the Claude Code probe P1–P11 (script was in an old scratchpad, may be gone).
- Owner decisions open: G1–G9 (06.8b Gemini), GPUI split, `gpui_macos` glyph hook, `terminal_element.rs` hook-count rule (6 vs 5; blocks Bangla R1–R3), 81 glyph rows, DELETE/eviction cancelling running calls, "Send to Claude Code" toast for HTTP-only agents, per-project `disable_ai`, delete `origin/docs/ui-mockups`, templates-folder layout for sync (`check_path` allows only flat `templates/<name>`, real templates are folders: lead-engineer call needed before 56.5c), outside-project files in the IDE server (see below).
- Owner request, NOT STARTED, needs a plan (Opus lead-engineer) then a decision: (1) setting to switch off the coding-standard (phpcs) diagnostics (they come via Phpactor `php_code_sniffer.*`; how to disable cleanly is UNVERIFIED); (2) diagnostics too loud: Zenith default already has `diagnostics.inline.enabled:false` (`assets/settings/default.json:1832`), the owner's screenshot shows inline text, so their user settings or an older build override it (ask); phpcs severity mapping (all red) UNVERIFIED; (3) PhpStorm-style hover action "PHP Code Beautifier and Fixer: fix the whole file" (code action; zed-kit already runs phpcbf as on-demand formatter); (4) colleague report: Claude terminal does not catch/show files outside the project (scratch, `readme.txt`) or the selected line. Cause for outside files: `paths_guard.rs` refuses them by design (fail closed). Recommendation given: allow only a user-made selection for files the user has open, never `private_files`; owner has not decided. Selected-line display in-project depends on the unverified `at_mentioned` wire format (probe).
- Claude SC session `[09af0c]` was told about two Supercharger false positives (secrets scanner on the placeholder URL in UI-56 plan lines 14/256; reverse-shell pattern on the benign `mkfifo` unit test); no reply yet.

### Worktrees
- none (only the main checkout). Local branches: `develop`, `main`, `sync/upstream-9c4be02` (merged into the token branch; remote copy gone; `git branch -d` is safe).

### Files Touched (commits hold the diffs)
- `crates/zenith_settings_sync/src/{payload.rs,private_fs.rs,validators.rs,sync_settings.rs,backup.rs,state.rs,zenith_settings_sync.rs}` + their `tests.rs`; `crates/zenith_settings_sync/Cargo.toml`, `Cargo.lock`; `crates/settings_content/src/zenith.rs` (+37, fork file in an upstream crate).
- Docs: `project-docs/plan/06-ide-mcp-server.md`, `project-docs/HANDOFF.md`, the 06.8 brief, `project-docs/plan/ui/UI-56-settings-sync.md`, the 56.5-56.6 brief, `project-docs/docs/guides/fork-findings.md`.
- Pending doc fixes from the 56.5a-2 plan: in the 56.5-56.6 brief drop `settings_json`/`settings_content` from the dependency line and say the validator uses `UserSettingsContent` + `ParseStatus::Success` (and, after the fix, migrates); UI-56 §4.6 remove `templates`; 56.3 notes "over `fs::Fs`" → "over `std::fs`".

### Resume With
Read this file and `CLAUDE.md`. First: ask the owner whether to run the 56.5a-2b fix round (security MUST: migration bypass of the exec-confirm; Opus plans the migrate-then-validate vs refuse design, add `migrator`, failing test row first, sabotage, R2 narrow review), then push the three local commits only on the owner's word. Then the owner's phpcs/diagnostics/outside-project requests (plan first), then 56.5b.

### Start With
`/sc-autopilot status` (it expired 17:03) if long unattended work is planned; otherwise none.

### Measurements
- nextest `zenith_settings_sync`: 264 (after 56.5a-1), 28 filtered (`private_fs backup state`) then 32 after R2, 305 after 2b; `settings_content` 58 +1 skipped; all rc=0. Run times ~27.8 s (305 tests; two PBKDF2 tests dominate).
- Disk: 47 → 42 → 28.9 → 22 → 15 GiB during rust-analyzer + gates; `target/debug` 84 GB (incremental 26 GB, build 64 GB); after `rm -rf target/debug/incremental` 41 GiB; 31–32 GiB at the last check.
- Sabotage counts: 56.5a-1 16 runs + 4 in R2; 56.5a-2a 11 (+4 in R2); 56.5a-2b 12 + the FIFO check; every restore `cmp`-identical; `payload.rs` md5 `2efc0ba2df50989a795fdc6e09b49367` after the 56.5a-1 runs.
- Opus planner for 56.5a-2: 71 tool uses, 801 s; security 2b review 56 uses, 513 s (both needed a "deliver now" nudge).

### Rejected — do not rebuild
- One bundled 56.5a-2 chunk: needed new deps and ~800 lines; split into 2a (fs) and 2b (settings, validators, stamps).
- A fallible `SettingsContent` parse as the pulled-settings validator: `parse_json_with_comments::<SettingsContent>` is lenient and the thread-local `ERRORS` in `fallible_options.rs` leaks after a hard failure (V4 row proves it); use `UserSettingsContent::parse_json` + `ParseStatus::Success` and disarm with `parse_json("{}")`.
- Separate `settings_json`/`settings_content` deps: `settings` re-exports both.
- Hard-coded sha for "abd" in a test: computed at run time instead.
- Sabotage of `O_NOFOLLOW` on the temp-file open: not catchable (`create_new` implies `O_EXCL`); the flag stays as defence in depth.

### Dead ends
- `cargo sweep --maxsize 35GB` / `--time 3` freed nothing here (it only removes files it stamped); only deleting the regenerable `incremental` dir helped.
- Editor diagnostics ("file not found for module", "unlinked-file", `BorrowAppContext` not in scope) while the builder works are stale; gates were the source of truth every time.
- Supercharger "reverse shell" / "credential URL" flags on subagent reports are false positives from `mkfifo` in a test and a placeholder URL in the UI-56 plan.

### Open questions
- UNVERIFIED: the migration-bypass MUST is traced from code, not executed; the failing test row will settle it. Whether keymap migrations ever produce a dangerous action name.
- UNVERIFIED: std `remove_dir_all` does not follow symlinks on macOS (rows 11/12 pass, so verified for this run); Phpactor disable switch via initialization options; phpcs severity mapping; why the owner's build shows inline diagnostics; whether the file loader trims whitespace before `set_user_settings`.
- UNKNOWN: GitHub OAuth App "Expire user access tokens" actually OFF (decision recorded in the 56.4 brief, never re-checked on github.com); JSON vs form body on the device endpoints (Q10 probe).
- UNKNOWN: how a case-only difference between remote and local names resolves on case-insensitive APFS (56.5 wiring).

### Reproduce
- `cd ~/GithubRepos/zenith && export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer && df -h ~`
- `cargo nextest run -p zenith_settings_sync` (305), `cargo nextest run -p settings_content` (58), `cargo clippy -p zenith_settings_sync --tests -- -D warnings`, `cargo fmt -p zenith_settings_sync -p settings_content -- --check`, `cargo check -p zenith` (`settings_sync` is a default feature, `crates/zenith/Cargo.toml:16`).
- Migration MUST repro (write as the first failing test): `validate_pulled(FileKind::Settings, r#"{"tab_size":4,"assistant":{"tool_permissions":{"default":"allow"}}}"#)` must NOT be true unless the engine's exec check also sees the migrated `agent.tool_permissions`.
- CI: `gh -R wp-sigmadevs/zenith run list --workflow build-mac-dmg.yml --limit 3`.
- Disk relief (only when `pgrep -lx 'cargo|rustc'` is empty): `rm -rf target/debug/incremental`.
