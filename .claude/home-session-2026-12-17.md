# Home session — Zenith Settings Sync (UI-56) — 2026-12-17

Read with `.claude/handoff-settings-sync-2026-12-17.md` (rules, e5 plan, owner decisions). Branch `ui/00-design-tokens`.

## State when you left
- Pushed head `a72cf2579b` (SG-2 shrink guard dialog, e4a exec-confirm model, plan fixes). Everything before this is green and reviewed.
- e4b (exec confirm LIST VIEW) was being built by a Sonnet `gpui-ui-engineer` and was STOPPED mid-edit at your request. Its tree is committed as ONE WIP commit (message starts `chore: WIP e4b`). **It may not compile and has had no gates or reviews.** Do not push it onward as done; do not ship.
- WIP files: `dialog/exec_step.rs` (new), edits in `dialog.rs`, `dialog/conflicts.rs`, `dialog/exec.rs`, `dialog/tests.rs` (+642 lines of new tests, unverified, no sabotage done).
- Last known-good gates: HEAD `a72cf2579b` (nextest 795/795 rc 0, clippy rc 0, `cargo check -p zenith` rc 0). The WIP commit after it is unverified.

## First steps at home (in order)
1. `git log --oneline -3`, `git status`. Disk: `df -k ~` >= 30 GiB (was ~30.5; if low, ask before deleting anything).
2. `export CARGO_INCREMENTAL=0; unset DEVELOPER_DIR`; `cargo check -p zenith`. If it fails, either (a) resume the e4b work (fresh Sonnet `gpui-ui-engineer` with the brief below, reading the WIP files first) or (b) `git revert` the WIP commit and rebuild e4b clean. Prefer (a): resume, don't restore.
3. e4b requirements (brief): list view of the e4a `ExecModel` (20 rows/page, cut badge from `Row.cut` only, rows WRAP never clip, Previous/Next + "Page N of M", Show full value button per cut row only marks the row opened — the full-value view is e4c), Apply (danger) disabled until `can_apply()`, first-click only, calls `approve_exec(model.approve()?)` then `sync_now` once; Not now = default (Enter and Esc) calling `decline_exec` for each of `files()`; stale check compares `pending_exec()` with what was approved (lists, not counts) and shows "The changes on GitHub changed while this was open. Nothing was applied; check them and choose again."; buttons disabled while Syncing; remove the `expect(dead_code)` block in `dialog/exec.rs` (gate `rg -n 'expect\(dead_code' crates/zenith_settings_sync/src/dialog/exec.rs` rc 1). Tests: exec_enter_is_not_now, apply_needs_cut_values_opened, apply_approves_then_writes, Esc, double click, paging (45 changes), stale note, wrapping 185-char value, disabled while syncing, per-page element ids, tab order. Sabotage each test (copy+touch restore).
4. Gates (unpiped, rc each): `cargo fmt -p zenith_settings_sync -p zenith_ui -- --check`; `cargo nextest run -p zenith_ui -p zenith_settings_sync`; `./script/clippy -p zenith_settings_sync -p zenith_ui`; `cargo check -p zenith`; `cargo test -p zenith_settings_sync --lib`; grep gate `rg -nF -e 'rgb(' -e 'hsla(' -e Zed crates/zenith_settings_sync/src/dialog.rs crates/zenith_settings_sync/src/dialog/ crates/zenith_settings_sync/src/status_item.rs` rc 1.
5. Then Opus reviews (security, accessibility, performance) on e4b; fix round; commit; then e4c (Show full value view, 64-byte rows via `open_row`, Esc/Enter = Back). Do not ship between e4b and e4c.
6. Then e5a/e5b/e5c (plan in the handoff file; owner answers recorded), e5d (Keep this Mac's copy, plan first), e6a/e6b.

## Needs you (owner)
- Say "push" to push anything new (only `a72cf2579b` and older are pushed).
- Owner check in the real app: VoiceOver, light/dark screenshots, toasts, real Keychain + GitHub (never run so far). Bundle build is ON HOLD until you lift it. Beta.4 only after that, by PR into `main` on your word.
- Open decisions: O1 (Enter on a snippet/theme deleted here = Keep local vs Use remote), Decide-later button, checkbox label wrap fix in `zenith_ui` `choice.rs`, T10 shrink-guard wording.

## Known open risks (details in UI-56 plan §7)
C1 Not now does not cancel a recorded answer (runtime); Merge.../Apply merge no click filter; classify C1/C4; PBKDF2 test flakes ~50 s vs 60 s limit under load (`envelope::tests::every_space_separator_derives_the_ascii_space_key`); S1 timing test bound 1 s may flake; nothing from 56.5/56.6 run in the real app.

## Notes
- Scanner false positives: exec/ExecChange vocabulary trips "hidden eval/exec"; reports quoting attack examples trip "reverse shell"/"curl pipe"; plan doc lines ~14 and ~274 hold placeholder credential-shaped URLs (`host`, `h.io`).
- Leave `.claude/agent-memory/*` out of commits. Hook rejects non-conventional commit messages; commit in its own command.
