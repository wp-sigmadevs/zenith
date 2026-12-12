## Handoff — Zenith — 2026-12-12 (home, `~/GithubProjects/zenith`, branch `ui/00-design-tokens`)
Standing rules: push only on the owner's word; agents never push; commit named paths (`git commit --only`, `git add` untracked first); Sonnet builds, Opus plans and reviews every round, never Fable; main session runs gates unpiped; sabotage every new test (must FAIL at runtime); T2 review cap 3 rounds; `df -h ~` >= 30 GiB before builds; work only on this branch; Supercharger blocks edits to settings.json/settings.local.json (owner edits those).

### Done
- Pushed (owner's word): head `7b8075dca6`. Includes Trust 9.3 (9.3a/9.3b), HANDOFF.md trimmed to 12 KB (`151067ecfe`, stale rows in `project-docs/HANDOFF-archive.md`), 9.4 R1+R2 fixes (`7b8075dca6`).
- 9.4 (Run/Debug/Rerun gated in `crates/zenith_title_bar/src/run.rs`, built `3e015e3380`, fail-closed `is_restricted`): gates exit 0 after last edit (nextest `-p zenith_title_bar` 115 pass; clippy `--tests -D warnings`; `cargo check -p zenith`). Opus code review R1 + R2: no MUST. Opus security review: no bypass inside 9.4.

### In Flight
- none.

### Found (security review, Opus): 9.4 gates only Zenith's own buttons
Upstream routes still run project code while restricted: `task::Spawn`/`Rerun`, gutter/code-action runnables, `debugger::Start` (F4)/`RerunSession`; no trust check in `crates/workspace/src/tasks.rs:107` (`schedule_resolved_task_internal`) or `crates/debugger_ui/src/debugger_panel.rs:184` (`start_session`). Repro: fresh repo with package.json script, cmd-shift-r runs it. Banner text is false until fixed.

### Plan 9.4b (lead-engineer, Opus; NOT built, owner approved planning 7th+8th upstream sites)
- Fork gate fn pointer in global `workspace::security_modal::ZenithRunGate` (appended block of `security_modal.rs`, already a counted site), registered by `zenith_trust::init`; new `crates/zenith_trust/src/run_gate.rs` `refuse(project, workspace, window, cx) -> bool` (restricted = no store OR `has_restricted_worktrees`; modal shown via `window.defer`, must not update workspace re-entrantly).
- Site 7: one line after `tasks.rs:137` `workspace.zenith_run_gate(window, cx)?;` (after save step, so a revoke during save is caught; `None` falls to existing `on_complete(Cancelled)`).
- Site 8: top of `start_session`: `if workspace::security_modal::zenith_refuse_run(&self.project, &self.workspace, window, cx) { return; }`.
- No gate registered (upstream tests, `trust` feature off) = upstream behaviour. Keep `run.rs` and scratches gates (they refuse before refresh, drive tooltip). No per-task cwd exemption (tasks.json can set cwd outside project).
- Steps (one Sonnet builder): 1 task gate + tests; 2 debug gate + tests; 3 copy fix (`modal.rs:12` "Tasks and debug sessions do not start", `banner.rs:23` "Restricted Mode: tasks, debugging and project language servers are off until you trust this project.", plan line 46); 4 docs-editor (UI-09 §6 +2 rows = 8 sites, header line 10, D10, 9.4b section).
- 15 fail-first tests in `zenith_trust/src/run_gate_tests.rs` (schedule_task, Spawn::ByName, Rerun after restrict, runnable Cancelled, restrict-during-save, debug start, debugger Rerun no panic, start confirm, RerunSession with build, trusted control, no store fails closed, no gate = upstream, invisible worktree, init registers gate, loose-file window). Sabotage: remove hook lines; move tasks line to fn top (row 5 must fail); drop registration (row 14).
- Gates: `cargo nextest run -p zenith_trust -p workspace -p tasks_ui -p debugger_ui -p zenith_title_bar -p zenith_scratches`; `./script/clippy -p zenith_trust -p workspace -p debugger_ui`; `cargo check -p zenith`; numstat of tasks.rs/debugger_panel.rs vs upstream = `1 0` and `3 0`. Reviewers: Opus code-reviewer + security-engineer. T2.

### Owner decisions 2026-12-12: Q1-Q4 ALL ACCEPTED ("go with your recommendation"); build 9.4b as planned. Popover copy confirm (9.3) still open.
(Questions, for the record:)
1. Scratch file run outside project folder now refused while restricted: accept.
2. Restart of an already-running debug session (`running.rs:1877`) and child sessions not gated: accept (started while trusted).
3. `trust` feature off = tasks ungated (upstream behaviour): accept.
4. Collab guest and vim `:!` (`spawn_in_terminal`) not gated (person typed it): accept.
Also: confirm popover copy "other project-local tools" (9.3).

### Rejected — do not rebuild
- Per-task source/cwd exemption (bypass). Dedupe of three `is_restricted` copies (only if a 4th appears). Removing `run.rs`/scratches gates. Gating by narrowing banner wording only (stopgap, not a fix).

### Open / UNVERIFIED
- 9.2, 9.3, 9.4 never seen in the running app; installed bundle predates 9.2. Tooltip/aria tests assert recorded text, not pixels or a11y tree (test platform has neither). VoiceOver announcements of Role/aria unverified. Real SSH remote and collab behaviour untested.
- Owner checks: `script/bundle-mac -i`, UI-09 §7, VoiceOver, UI-14.3, UI-16.1-16.3, UI-15.1-15.4.
- Owner-side context trim: this repo's `.claude/settings.local.json` (owner added enabledPlugins false for paddle/shopify/typesafe/media-pipeline/ui-ux-pro-max); owner may also disable `magic-ui`, `webstorm` MCP via `/mcp`.

### Reproduce
`export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`; `cargo check -p zenith`; `cargo nextest run -p zenith_title_bar`; `cargo clippy -p zenith_title_bar --tests -- -D warnings`.

### Resume With
Resume Zenith on `ui/00-design-tokens`. Read CLAUDE.md, this brief, and the 9.4 status section at the end of `project-docs/plan/ui/UI-09-trust-restricted.md`. Check `git status`, `git log origin/ui/00-design-tokens..HEAD`, `df -h ~`. Owner accepted Q1-Q4; build 9.4b per the plan above (Sonnet builder, Opus reviews).

### Start With
Spawn one Sonnet gpui/rust builder for 9.4b step 1.
