## Handoff — Zenith — 2026-12-12 (home, `~/GithubProjects/zenith`, branch `ui/00-design-tokens`)
Standing rules: push only on the owner's word; agents never push; commit named paths (`git commit --only`, `git add` untracked first); Sonnet builds, Opus plans and reviews every round, never Fable; main session runs gates unpiped; sabotage every new test (must FAIL at runtime); T2 cap 3 rounds; `df -h ~` >= 30 GiB before builds (68 GiB at last check); work only on this branch; owner edits settings.json.

### Done
- Trust 9.4b built, reviewed, committed AND PUSHED (owner said "push"; origin head `175e60f908`): `5493c80423` (gate: global `workspace::security_modal::ZenithRunGate`, `zenith_trust/src/run_gate.rs`, 16 tests in `run_gate_tests.rs`, copy fixes in `modal.rs`/`banner.rs`), `1852364e6c` (site 9, `debugger_ui/src/session/running.rs` `rerun_session`: 3-line hook + appended `zenith_refuses_rerun` block, test extended), `175e60f908` (HANDOFF.md 12287 B). Upstream sites now 9 (tasks.rs +1, debugger_panel.rs +3, running.rs hook+block, security_modal.rs appended block).
- Gates after last code edit: nextest (zenith_trust, workspace, tasks_ui, debugger_ui, zenith_title_bar, zenith_scratches) 671 pass exit 0; `./script/clippy -p zenith_trust -p workspace -p debugger_ui` exit 0; `cargo check -p zenith` exit 0. Sabotage: every hook removal fails its tests at runtime.
- Opus code + security review R1 (no MUST, no exploitable bypass), R2 fix diff (no MUST), delta review of site 9 (no MUST; its SHOULD applied). Docs: UI-09 §6 and 9.4b sections, HANDOFF.md §2, fork-findings updated.

### In Flight
- Opus `lead-engineer` read-only review of UI-55 (dialogs + toasts) running in background (agent ad94a621c48b42813); output = MUST fixes, what is built, exact chunk 55.1 for one Sonnet builder, open owner Qs. Not edited anything. If its report is lost: re-run it (cap scope to 55.1; UI-55.2 is T2).

### Decisions Made
- 2026-12-12 owner: "go with your recommendation" on both open 9.4b items: (a) gate `rerun_session` before the scenario `take()` (built); (b) no re-check after the debug PID picker/save step (accepted; not exploitable, needs user to revoke trust mid-wait).
- Round-1 guard against toggle-closing the trust dialog removed: no-op (`SecurityModal::on_before_dismiss` returns `Dismiss(false)`), its test could not fail.
- Helper named `zenith_refuse` (not `zenith_refuse_run`): rustfmt would wrap the 3-line hook.
- Owner 2026-12-12: hold the app check; push done.

### What Failed
- Opus security-engineer hit its 50-turn limit with no report; recovered with SendMessage ("deliver your report now"). Brief it to report by turn ~35.
- First invisible-worktree test passed vacuously: project holds invisible worktrees weakly (keep the handle) and a single-file worktree is auto-trusted once any folder is trusted (use a directory worktree).

### Blockers
- none. Owner-only: app check (held), popover copy confirm in `crates/zenith_title_bar/src/restricted.rs` ("Tasks and debug configurations"), 9.5 optional (Q1, recommend yes later).

### Worktrees
- none (main checkout only).

### Files Touched
- Committed and pushed, see Done. Uncommitted: `.claude/agent-memory/rust-core-engineer/MEMORY.md` (M), `run-gate-facts.md` (untracked; may still call decision (a) open): agent notes, left alone. This brief replaces `.claude/handoff-9-4b-plan.md` (git rm).

### Measurements
- nextest 671 tests in ≈14 s warm; 9.4b numstat `tasks.rs` 1 0, `debugger_panel.rs` 3 0.

### Rejected — do not rebuild
- Per-task cwd/source exemption (bypass). Dedupe of three `is_restricted` copies (only if a 4th appears). Removing `run.rs`/scratches gates. Narrowing banner wording instead of gating.
- A modal-already-open guard in `run_gate.rs` (no-op, see above).

### Dead ends
- `Update Zed` in `crates/workspace/src/notifications.rs:1409` is a dev-only notification preview, not user-visible: leave. Feedback queue items 11/12 (Update label, ignored auto_update test) are already done in code (`#[ignore]` present).

### Open questions
- UNVERIFIED in the running app: 9.2, 9.3, 9.4, 9.4b; installed bundle predates 9.2. Unconfirmed upstream trust items (not 9.4b bugs): single-file auto-trust (`trusted_worktrees.rs` ~599-616) may let a file dropped into a trusted window offer its folder's package.json scripts/build.rs; task context (`cargo metadata`, `rust.rs` ~1230) builds before the gate. Both in UI-09 §9.4b and fork-findings. Refused tasks still enter task history (known, accepted).
- Owner checks: `script/bundle-mac -i`, UI-09 §7, VoiceOver, UI-14.3, UI-16.1-16.3, UI-15.1-15.4.

### Reproduce
`export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`; `cargo nextest run -p zenith_trust -p workspace -p tasks_ui -p debugger_ui -p zenith_title_bar -p zenith_scratches`; `./script/clippy -p zenith_trust -p workspace -p debugger_ui`; `cargo check -p zenith`; `git diff --numstat origin/main -- crates/workspace/src/tasks.rs crates/debugger_ui/src/debugger_panel.rs`.

### Resume With
Resume Zenith on `ui/00-design-tokens` (pushed at `175e60f908`). Read CLAUDE.md, this brief, `project-docs/HANDOFF.md` §2/§4. Collect the UI-55 lead-engineer review, apply its MUSTs to `project-docs/plan/ui/UI-55*.md`, then build 55.1 with one Sonnet builder (Opus reviews each round; push only on the owner's word).

### Start With
none (collect the UI-55 review first; `/sc-why` only if a guard blocks).
