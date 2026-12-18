## Handoff — Zenith UI-56 Settings Sync — 2026-12-17 (branch `ui/00-design-tokens`)

Rules still hold: push only on the owner's explicit "push"; Sonnet builds, Opus plans/reviews T2, never Fable; gates unpiped + rc; sabotage every new test (copy+touch restore); `export CARGO_INCREMENTAL=0; unset DEVELOPER_DIR`; `df -k ~` >= 30 GiB; never change an existing test (stop and flag).

### Update 2026-12-19 (read this first; the blocks below are older)
- PUSHED on the owner's word: origin/ui/00-design-tokens = `c433244f89` (9fd0fd084e..c433244f89, 7 commits: e5d-1, e5d-2, docs, e6a-1, e6a-2, e6b `8e4461d50a`, docs `c433244f89`). Nothing local is unpushed. The "NOT pushed" wording in the block below is out of date.
- Owner said "we'll do those tomorrow". Tomorrow, in order: (1) owner's real-app check (list below); (2) owner's calls A8 (command-palette action for Change passphrase) and A9 (button order: it sits right of the primary); (3) optional S1+C1-C3 fix round (T2): S1 = the "change unclear" banner survives a sync that already opened the gist with the old key (`runtime.rs` `set_status` clears only on Off/Synced; fix = clear where a sync opens the gist, on rekey Done, on a Join success; do not match status variants), C1 caveat wording ("the GitHub sign-in Zenith saved on a Mac"; revoking signs out every Mac, own included), C2 sync-off clears the flag and an off/on during the write drops the notice, C3 a failed change with the form open closes silently; (4) lead-engineer plan for 56.7 (not built); (5) beta.4 PR into `develop`, only on the owner's word.
- Rejected, do not rebuild: a current-passphrase prompt before rekey (O1; the session already holds the key); retry on RemoteChanged (O5; refused, user re-syncs); a variable iteration count (O7; always MIN_ITERATIONS); a new `Status` variant for KeyNotSaved (out of scope; tooltip stays the generic Failed text); a caveat claiming "sign out revokes the old passphrase" (FALSE: `sign_out_steps` only removes this Mac's Keychain token and key; writing needs the token, not the passphrase). Revoke truth: remove Zenith at github.com/settings/applications, which invalidates every Mac's token.
- Open questions: UNVERIFIED whether GitHub lists the OAuth app as "Zenith Settings Sync" and whether that settings link opens the Authorized OAuth Apps tab (owner looks once in a browser). UNVERIFIED (low confidence) a replay of the pre-rekey revision after `KeyNotSaved`. KNOWN, unfixed: a 2xx PATCH response over 2 MiB gives `TooLarge` and ends `Stopped` (recovers via the passphrase prompt); no tests for the 5xx unclear path.
- Gates at the last edit (all rc 0): fmt, nextest 1009/1009 (`-p zenith_ui -p zenith_settings_sync`), `cargo test -p zenith_settings_sync --lib` 928, clippy `--all-targets` both crates, `cargo check -p zenith`. Reproduce: `export CARGO_INCREMENTAL=0; unset DEVELOPER_DIR; cargo nextest run -p zenith_ui -p zenith_settings_sync`. Slow test: `envelope::tests::every_space_separator_derives_the_ascii_space_key` 14-18 s (passes).
- Housekeeping: `stash@{0}` (fmt-only drift) still exists, stash drop is blocked by a hook. `.claude/agent-memory/*` changes are deliberately uncommitted. Other `.claude/handoff-<uuid>.md` files are from other sessions, not this stream. One worktree only (main checkout).
- Resume with: "Read `.claude/handoff-settings-sync-2026-12-17.md` and UI-56 §7/§9. Everything is pushed (head c433244f89). Start with the owner's A8/A9 answers and real-app check result, then the S1+C1-C3 fix round if asked."

### Update 2026-12-18 (late night) (older than the block above)
- e6 (change passphrase) is done and committed LOCALLY, NOT pushed (since pushed, see above). Head `8e4461d50a`, 6 commits ahead of origin: `d90a1ea4f9`, `c9dd29898c`, `84f58a485c`, `8e60695e10` (e6a-1 rekey core; Opus security 2 rounds, ship; nextest 959), `1da5fbcdbc` (e6a-2 rekey runtime; code review MUST fixed; nextest 975), `8e4461d50a` (e6b dialog `dialog/rekey_step.rs`; Opus security, accessibility, code round 1 + security delta round 2, no MUST; nextest 1009, lib 928). Run `git log origin/ui/00-design-tokens..HEAD` + `git show --stat` before any push.
- Real-app check owed by the owner: rekey form, caveat, 3-button footer wrap, VoiceOver, 2x text, unclear notice Warning icon, consent modal footer.
- Next: beta.4 after the owner's app check, via PR into `develop` on the owner's word.
- Open: see UI-56 §7 "56.6e-6 open" and §9.

### Update 2026-12-18 (night) (the blocks below are older)
- e5d (Keep this Mac's copy) is done and committed LOCALLY, NOT pushed (head `c9dd29898c`; run `git log --oneline origin/ui/00-design-tokens..HEAD` + `git show --stat` first): e5d-1 `d90a1ea4f9` runtime (`keep_local_copy`, `keep_blocked`/`keeps_older_copy`, Keep override over Write, DeleteLocal, NeedsExecConfirm, Conflict, Skipped; Opus security 3 rounds, no MUST; nextest 855) and e5d-2 `c9dd29898c` UI (`Button::KeepLocal`, order Not now / Keep this Mac's copy / Use it anyway, one answer per dialog, `KEEP_WARNING`, `zenith_ui` footer `flex_wrap` + `justify_end`; Opus security/a11y/code round 1 + delta round 2, no MUST; nextest 950).
- Next: e6a/e6b (not built). Real-app check owed by the owner: VoiceOver, 2x text, short window, wrapped 4-button footer at 440 px, IDE-server consent modal footer after the `flex_wrap` change.
- Open (e5d): Keep with a kind switched off keeps the older gist entry for that kind (warning says so); Keep is Secondary though it deletes snippets/themes remotely (O-d4 kept); a blocked Keep's description says "available when it ends" while a run goes (CONSIDER); snippet/theme deletions are not judged by the Keep guard; no end-to-end runtime test for the older-text-fails-strip refusal; body does not scroll at 2x text in a short window.

### Update 2026-12-18 (evening) (the sections below are older)
- Done, built, Opus-reviewed, committed AND pushed (origin head `47d1ea08d9`): e5a `a8fa67a3a0` rollback runtime and pure model (security ship, no MUST/SHOULD); e5b `9f19daf016` rollback step view (C1 fixed: accept bound to the copy shown via `CopyId`; security ship with 1 low SHOULD, accessibility round 1 fixed + delta ship; nextest 813); e5c `47d1ea08d9` four kind checkboxes + Open gist link (security ship, accessibility MUST fixed + delta pass; nextest 834). The e4b/e4c "NOT pushed" note below is out of date: they are pushed.
- Next: e5d (Keep this Mac's copy), then e6a/e6b. Plan rows: UI-56 §7 56.6e-5a/b/c.
- Open (new): a kind unchecked during a run is still synced by that run (no visible note); a checkbox write during a pull of settings.json can be overwritten by that pull (5/10); the Open gist link stays after GistGone; an accept survives a non-rollback failed run (documented in `RunAnswers`; owner decision pending); real-app check (VoiceOver, 2x text, short window) owed by the owner, bundle build ON HOLD; e5d and e6a/e6b not built. Open owner decisions below are unchanged.
- The "Plan-doc fixes still to apply" under the e5 plan are now applied.

### Update 2026-12-18 (earlier)
- e4b `6874f5178f` and e4c `2cab894c5d`, `60b420ba69`, `9c53831fcc` are built, Opus-reviewed (final review: no MUST/SHOULD) and committed LOCALLY. Last pushed head `238e1790e1`; NOT pushed (owner has not said "push"; run `git log --oneline origin/ui/00-design-tokens..HEAD` + `git show --stat` first). Gates after the last edit: fmt rc 0, nextest 860/860 rc 0, clippy rc 0, `cargo check -p zenith` rc 0, grep gates rc 1.
- Next: owner "push", then e5a rollback UI (plan below), e5b, e5c, e5d, e6a/e6b. Real-app check of e4b/e4c still owed (VoiceOver, 2x text, short window, "Widen the window" notice, 2 px focus ring).
- Open (owner): S1b collapse long space runs; appearance keys sync without a confirm; `exec_page` guard; `whole_rows` vs window bounds; C2 font test; cap on very long synced values.

### Done (all local commits through e4a; last PUSHED head `d169960be1`)
- SG-1 runtime shrink guard, SG-2 dialog shrink guard (`903b3311d0`, pushed), 56.6e-3/3b/3c all pushed.
- e4a exec-confirm pure model: `dfe41a0518` (code), `a72cf2579b` (docs, plan fixes + e4 split). NOT pushed (ahead 2).
- Gates after last edit: fmt rc 0, nextest 795/795 rc 0, clippy rc 0, `cargo check -p zenith` rc 0, grep gate rc 1.
- Reviews: security R1 2 SHOULDs fixed, R2 ship; code pass with notes.

### Next
1. Owner: "push" for the 2 local commits (run `git log --oneline origin/ui/00-design-tokens..HEAD` + `git show --stat` first).
2. e4b exec-confirm list view (gpui-ui-engineer, Sonnet, T2). Requirements: remove the `#![cfg_attr(not(test), expect(dead_code ...))]` block in `dialog/exec.rs` (gate `rg -n 'expect\(dead_code' crates/zenith_settings_sync/src/dialog/exec.rs` rc 1); wrap long rows, never clip (C3); cut badge and Show full value only from `Row.cut` (C2); compare `pending_exec()` with `approve()`, not counts (C5); Not now default (Enter/Esc) calling `decline_exec` per `files()`; Apply disabled until `can_apply()`; ignore click_count > 1 on Apply; disable while syncing; `sync_now` after approve. Reviews: security, accessibility, performance (all Opus). Do not ship between e4b and e4c.
3. e4c Show full value view (uniform_list of 64-byte rows, built once on click; Esc/Enter = Back).
4. e5 rollback UI: an Opus planner was launched (read-only); if its report is lost, re-run `lead-engineer` with the §7 e5 row. e6a rekey runtime, e6b rekey UI.
5. Owner check (VoiceOver, light/dark, toasts, real Keychain + GitHub), then bundle build (ON HOLD at owner's request), then beta.4 by PR into main only on the owner's word.

### Open owner decisions
- O1: Enter on a snippet/theme deleted here = Keep local (deletes remote for all machines); a11y reviewer recommends Use remote. Unchanged.
- Decide-later button not built. Checkbox label wrap fix in `zenith_ui` choice.rs undecided. T10 shrink-guard wording needs the owner's text.

### Open risks (all in UI-56 plan §7)
C1 Not now does not cancel an already-recorded answer (runtime); Merge.../Apply merge have no click filter; recreate note shows under a held file; classify cut-tail C1, shown-path cut C4; PBKDF2 test `envelope::tests::every_space_separator_derives_the_ascii_space_key` ~50 s vs 60 s limit under load; nothing from 56.5/56.6 has run in the real app, Keychain or GitHub.

### Notes
- Scanner false positives: subagent reports with exec/ExecChange vocabulary trip "hidden eval/exec"; plan doc lines 14 and 274 hold placeholder credential-shaped URLs (hosts `host`, `h.io`), not real.
- Leave `.claude/agent-memory/*` out of commits. Hook rejects non-conventional commit messages; run commit as its own command (a compound with a heredoc was rejected once).

### e5 plan (Opus planner, read at d169960be1; report otherwise lost)
- Chunks serial, all T2, after e4b/e4c: e5a rust-core-engineer (~140 lines: payload `written_at_text`, `RunError::Rollback(Rollback, Option<DateTime>)`, `rollback_saved_at()`, `gist_id()`, `gist_page(id)` with `is_gist_id` check, new `dialog/rollback.rs` model with `expect(dead_code)`); e5b gpui-ui-engineer (~140: rollback step, focus/landing/follow branches, `first_click` pub(super), remove dead_code); e5c gpui-ui-engineer (~80: four kind checkboxes `zenith.sync.<kind>`, settings observer, Open gist link, update `tab_cycles_the_section` (flag to reviewer), fix "private GitHub gist" doc comments in settings_content/src/zenith.rs:71,522). ~360 lines total vs plan ~170.
- Behaviour: step shows when status NeedsYou(Rollback); texts show only version numbers + decrypted `written_at` (printable ASCII, no remote strings); buttons Open gist (link), Not now (primary, default, Enter/Esc), Use it anyway (danger, first click only, calls `accept_rollback(model.shown)` then `sync_now` once; stale -> note + Not now focus); Enter on dialog = Not now.
- Test rows A1-A6 (runtime/model), B1-B11 (dialog), C1-C5 (section); literal text in the planner report is lost: re-run lead-engineer if needed.
- Owner questions (recommendation): 1 show saved date? yes. 2 link to gist page not /revisions: gist page. 3 disable kind checkboxes while syncing? no. 4 add "Keep this Mac's copy" repair as a separate T2 chunk: yes, plan it. 5 Not now closes the dialog: yes.
- Risks: accept bound to version numbers not content (consider SHA-256); accept survives a failed run; rollback step hides Sign out/Set up again/checkboxes; Use it anyway spreads the older copy to other Macs (O5).
- Plan-doc fixes still to apply: replace 56.6e-5 row with e5a/b/c; rename row `rollback_enter_does_nothing` -> `rollback_enter_sends_nothing`; add "Rollback prompt" subsection to §1.

### Owner decisions 2026-12-17 (e5 questions, "go with your recommendation")
Q1 show saved date: yes. Q2 link to gist page: yes. Q3 kind checkboxes stay enabled while syncing. Q4 plan "Keep this Mac's copy" as a separate T2 chunk (e5d, after e5c). Q5 Not now closes the dialog. "push" was NOT said: the 2 local commits (`dfe41a0518`, `a72cf2579b`) are still unpushed.
