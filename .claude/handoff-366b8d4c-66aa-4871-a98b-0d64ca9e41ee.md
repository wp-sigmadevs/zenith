## Handoff — Zenith — 2026-12-13 (home, `~/GithubProjects/zenith`, branch `ui/00-design-tokens`)

Standing rules: push only on the owner's word per batch, only this branch; agents never push; commit named paths (`git commit --only`, `git add` untracked first); Sonnet builds, Opus reviews every round (never Fable); main session runs gates unpiped after the last edit; every new test sabotaged (must FAIL at runtime). Autopilot ON (full, session) until 01:10 2026-12-13. Disk floor 30 GiB (`df -h ~`); 61 GiB free now.

### Done (all pushed; origin = local = `fa65a97734`, tree clean)
- UI-55 55.5 toasts → `MessageNotification::zenith` (`43b541a6ca`, docs `437949be43`); Opus + a11y review, no MUST. Toasts not spoken on arrival (gpui has no live region) and toast buttons not Tab-reachable: recorded in UI-55 §8.
- UI-07b menu bar (`crates/zenith_menus`): B1 claim pool `61012dec2b`; B2 SEP + tidy `3ef2fbc79c`; B2b alternates live only when feature enabled `746ffb3a8a`; B3 Edit menu R1–R3 `1facf96c8a`, `fc73a7b1f3`, `e530db10de`; test-support manifest fix `4c24c131df`; B4 spec `95fabdd4ba`; B4 R1 View › Tool Windows `8f02925813`; docs `58ca657d09`.
- Agent notes committed `fa65a97734` (`.claude/agent-memory/rust-core-engineer/`).

### In Flight
- UI-07b B4 (View + Navigate), R1 of 5 built. R2–R5 spec in `project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md` §5 B4. No agents running.

### Decisions Made
- B2b (owner): alternate counts live only when its Zenith feature is enabled; problems pair has no switch, stays build_action-only.
- D6: each action appears once outside Tools. B3 excluded: New › Project, Permalink to Line, Find Next/Previous, Emoji & Symbols. B4 deferred: Enter Full Screen (`zed::ToggleFullScreen` lives in zed binary), Bookmarks tool-window row (stays under Navigate), Find All References (stays Edit › Find Usages).
- Terminal row uses `terminal_panel::Toggle` to match upstream.

### What Failed
- Disk fell below 30 GiB twice (21, 28 GiB); `rm -rf target/debug` on owner's word freed 72–81 GiB each time.
- E0004 on `RemoteConnectionOptions::Mock` — manifest forward missing since `26445c9642`; fixed `4c24c131df` (memory: test-support-feature-forward).
- My python replace mangled the UI-07b B3 R1 line; repaired `58ca657d09` (memory: doc-edits-use-edit-tool).
- `cargo fmt --check` fails on `crates/zenith_about/src/window.rs` (old drift, not ours; do not reflow).

### Blockers
- none. Owner-only: app check ON HOLD (`script/bundle-mac -i`; UI-09 §7, VoiceOver, 55.5 toasts, UI-07b B1–B4 menus); popover copy confirm in `crates/zenith_title_bar/src/restricted.rs` ("Tasks and debug configurations"); optional UI-09 9.5; gpui `aria_live` follow-up needs lead-engineer plan-02 hook decision.

### Worktrees
- none (main checkout only).

### Files Touched
- `crates/zenith_menus/src/{bar_items,app_menu,editor_menu,tests}.rs`; `crates/zenith/src/zenith.rs` (`linked()`); `crates/zenith_title_bar/Cargo.toml` + two dev-dep lines; `crates/workspace/src/notifications.rs` (appended block); plan docs UI-07b, UI-55, README.

### Measurements
- Gates at B4 R1: nextest `zenith_menus` 69/69; `every_menu_action_name_resolves` exit 0; clippy `-p zenith_menus -p zenith --tests -D warnings` exit 0; fmt exit 0; `cargo check -p zenith` exit 0. 55.5: nextest 828/828. Test-support fix: nextest `-p zenith -p zenith_menus` 81/81.
- Upstream hook budget UI-07b: 5 lines, used 0.

### Rejected — do not rebuild
- Per-task cwd exemption (trust bypass); dedupe of `is_restricted` copies; modal-already-open guard (no-op).
- Wiring an alternate on feature-off (owner B2b decision overrides).

### Dead ends
- IDE diagnostics stale after menu edits (`tidy_items`, tuple pattern, unused imports): cargo/clippy clean each time — trust cargo, not the IDE.
- Cause of E0004 was NOT recent_projects source, menu changes, or combined `-p` flags.

### Open questions
- Feature-off panel rows (Laravel, TODO) stay listed in Tool Windows with no handler: owner call (unverified UX).
- `"terminal_panel" => cfg!(feature="terminal_agent_tabs")` in `linked()` and `outline_panel::ToggleFocus` unproven by any test (not sabotage-able under default features).
- Fake upstream View in tests lacks Git/Outline/Debug/Agent/Diagnostics rows; those claims only generic-tested.
- Entries twin fallback also reaches the editor context menu: accepted, unverified.
- No evidence T2 55.2 had Opus+security review (UI-55 doc open item).
- None of the menu changes seen in the running app.

### Reproduce
- `CARGO_INCREMENTAL=0 cargo check -p zenith`; `cargo nextest run -p zenith_menus`; `cargo nextest run -p zenith every_menu_action_name_resolves`; `cargo clippy -p zenith_menus -p zenith --tests -- -D warnings`; `cargo fmt -p zenith_menus -p zenith -- --check`; `cargo check -p zenith_agent_review --tests`.

### Resume With
Resume Zenith (`~/GithubProjects/zenith`, `ui/00-design-tokens`). Read CLAUDE.md and this brief. Build UI-07b B4 R2 (View › Appearance + `bar_items::check` pass; delete `minimap::menu_item`, `sticky::menu_items`) with one Sonnet rust-core-engineer from plan §5 B4; run gates unpiped, Opus code-review, commit locally; push only on my word.

### Start With
none (check `df -h ~` ≥ 30 GiB before building). Later after R5: accessibility review + owner §7 bundle check, then B5 (Run/Window/Help/app menu; claim-About hazard, UI-48 `run()` merge conflict), B6 glyph audit, B7 Open Recent.
