<!-- Written by the lead-engineer agent (Opus), 2026-12-27. Owner decisions: 2026-12-27-board-batch-decisions.md -->
DONE: build-ready plan for N1 (Problems) and N2 (TODO). I read code and boards only. Nothing was built, run or rendered.
Lines are the working tree on `ca8ef09b72`, including the uncommitted row/header edits. Root: `/Users/radiustheme/GithubRepos/zenith`.
Short names: PROB = `crates/zenith_problems/src/zenith_problems.rs`, TODO = `crates/zenith_todo/src/zenith_todo.rs`, INSP = `crates/zenith_inspections/src/zenith_inspections.rs`, KIT = `crates/zenith_ui/src/`.

## DECISION
Five chunks: K0 (shared kit and keymap), then P-A → P-B in parallel with T-A → T-B. One chunk per panel would put all the visual work under T2 review, because Run/Stop and blame are process and concurrency work.
- **Already done:** 24 px rows, 34 px header, expand/collapse, scope data, author and age filter logic, blame data (loaded, never drawn).
- **Not built, no function or data behind it:** ESLint, tsc, Psalm, Rector, "Fix all <sniff> in project", "Preview changes…", "Add to phpstan-baseline.neon", "Retry with --memory-limit", "41 ignored patterns", the TODO scan's "61 %".
- **Other plans own:** commit-panel card (UI-36), status bar (UI-05), dock tab row (UI-03).

**BUCKETS:** all fork crates. These are panel UI over diagnostics and project search that already exist; no language server or extension can draw them.
**UPSTREAM OVERLAP:** Zed has a diagnostics multibuffer, but no scope, run or suppress panel. I did not check zed.dev for anything newer.
**UPSTREAM TOUCHES:** none, total 0/5 for every chunk. The board's wrench has no `IconName`: add `assets/icons/zenith_wrench.svg` and use `Icon::from_path` (precedent `crates/zenith_search/src/popup.rs:378`).
**CRATES:** no new crate. One new feature-to-feature dependency, `zenith_problems` → `zenith_inspections` (planned in UI-31).

## STEPS

### K0: `zenith_ui`, `assets/keymaps/zenith.json`, Cargo files. T1, blocks both panels
Start after the other agent's edits to `badge.rs`, `button.rs` and `field.rs` are committed.

| Board | Now | Add |
|---|---|---|
| Toolbar dropdown: 24 h, px 8, r 6, 1 px border, transparent, 12 px/500, chevron 12 | `Select` (field.rs) 26 h, filled, 13 px, min 150 | `Select::toolbar()` with optional bold value |
| Switch: 24 h, r 6, icon 14 or swatch 8 (r 2), count; on = selection fill, no border | none (`Pill` is 20 h, r 999: wrong part) | `ToolSwitch`: `Role::Switch`, `aria_toggled`, handles Confirm |
| Banner strip: py 8 px 12, gap 10, icon 16, 3 px left bar, bold title inline, 12 px second line | `ZBanner` card only (surface.rs:427) | `.strip()`, `.icon()`, `.detail()` |
| Count chip: 16 h, min-w 16, px 6, field fill, 11 px/600 | `Count` is error/accent only | `Count::neutral()` |
| 12 px accent ✓ on the selected segment | `Segmented` has none (choice.rs) | opt-in ✓ |
| Filter: 26 h, funnel 13 | `TextField::search` uses a magnifier | funnel option (`IconName::FilterFunnel`), `on_edit` callback |

- **Keymap:** the base file binds bare `tab` to `menu::SelectNext` (`assets/keymaps/default-macos.json:15`), so `tab_index` alone never works. Add Tab/Shift-Tab blocks using `zenith_ui::FocusNextControl` / `FocusPreviousControl` for `ProblemsPanel`, `ProblemsPanel > Editor`, `TodoPanel`, `TodoPanel > Editor`. Add left/right for `TodoPanel` (`ProblemsPanel` has them at `:150`).
- **Cargo:** pre-add every new dependency and `Cargo.lock`, so the parallel builders never share a file. `zenith_todo`: `time`, `time_format`. `zenith_problems`: `fs`, `zenith_inspections`.
- **Tests:** heights 24/24/16, swatch 8, chevron 12, bar width 3, ✓ 12; `ToolSwitch` toggles once on Enter.
- **Check:** `cargo test -p zenith_ui -p zenith_search -p settings`. The `zenith_search` keymap test needs stub `actions!` for any action its crate does not link.

### P-A: `crates/zenith_problems` only. T1 + accessibility

| Board 32 | Code |
|---|---|
| Toolbar px 10, gap 6: `Scope:`, `Group by: File`, spacer, 3 switches, filter 200 wide "Filter problems" | `render_header` :637, `tab_chip` :573. Remove the chips and the strip (:688, `STRIP_WIDTH` :45) |
| File row: 45 % ring tint, chevron 12, icon 14, name 600, full path 12 px muted, count chip | `render_row` :507 has none of the last three |
| Problem row: indent 44, gap 8, icon 15, message, wrench slot 13, rule mono 12 (w 400), tag (w 62, h 18, r 5, 11/600), `line:col` mono 12 (w 48, right) | `Problem` has no rule, source or column: extend `collect` :167 |
| Info icon: circle-i in accent text | green Check, `Severity::icon` :107 |

- **Data:** rule = `diagnostic.code`, tag = `diagnostic.source`. Draw nothing when either is absent.
- **Scope:** only Current File and Project here. Keep `ShowFileProblems` and `ShowProjectErrors`; `zenith_menus` uses them.
- **Severity state is per scope:** File = all on, Project = errors only. The file count is the visible count. This keeps `project_errors_tree_drops_warnings` green unedited. Load warning-only files only when that switch is on. Project has no source for an Info count, so draw no number.
- **Group by:** File, Severity, Analyzer, Rule.
- **Filter:** case-insensitive substring over message, rule and path. No regex.
- **Focus (both panels):** the root keeps `focus_handle`; a second `list_focus` on the list is the last Tab stop and holds the row handlers; focusing the root forwards to it. Enter on a toolbar control then cannot open the selected row. Fallback, and tests to copy: `crates/zenith_deploy/src/panel.rs:255`, `:2208`, `load_keymaps` :5475, `enter_on_a_focused_toolbar_button_runs_the_button_not_the_row`.
- **Tab order:** Scope → Group by → switches → filter → list. P-B inserts Analyzers, Run, Stop, Fix All after Scope.
- **Screen reader:** toolbar "Problems toolbar"; switches "Errors: 4", "Warnings: 5", "Weak warnings: 1"; rows need a role, a label with severity, message, rule and line, and a selected state. `Label` is not in the accessibility tree.
- **Performance:** cache lowercase text and counts in `rebuild_rows` :342, nothing in render. Keep `MAX_FILES` 200.
- **Tests (literals):**
  - File, warnings off: `["a.rs (2)","error: bad x:2","info: hint z:4"]`
  - Project, warnings on: `["a.rs (2)","error: bad x:2","warning: unused y:3","b.rs (1)","error: bad b:1"]`
  - Filter "hint": `["a.rs (1)","info: hint z:4"]`; "nomatch": `[]`
  - By severity: `["Errors (1)","error: bad x:2 a.rs","Warnings (1)","warning: unused y:3 a.rs","Info (1)","info: hint z:4 a.rs"]`
  - `collect` returns rule `Squiz.Foo` and source `phpcs` when set, None otherwise
  - With the real keymaps: Tab walks the order and the selection stays; Enter on Scope opens its menu
- **Check:** `cargo test -p zenith_problems`, then `cargo check -p zenith`.

### P-B: `zenith_inspections`, `zenith_problems`, `crates/zenith/Cargo.toml:27`, one `zenith.json` line. T2 (processes, concurrency, timer, file writes) + security + accessibility
**Replaced** by [2026-12-30-problems-part-two-plan.md](2026-12-30-problems-part-two-plan.md). The text below is history.

- **Run state:** a new `InspectionRun` entity per project owns the `Task`. Today the runs are detached (INSP :830, :972, :1035, :1105), so nothing can stop them. Stop = drop the task; that kills the tool's process group (`crates/zenith_php_tools/src/sandboxed.rs:68`).
- **Toolbar:** Analyzers dropdown (PHPStan, PHPCS; writes settings), Run (primary, play 13), Stop and "Fix All (this scope)" (both **bordered**, 50 % when disabled). Run is disabled when remote, already running, or `inspections.enabled` is false.
- **Scopes added:** Since branch, Changed files; list capped at 200 files. Menu footnote: "Since branch hides findings on lines unchanged since the merge base."
- **Banner:** "**New since branch:** 10 problems on lines changed since `main` (merge base `4c91f0a`). 23 older problems hidden." + Show all problems + ×. The hidden count needs a per-file number where `mark_hidden` (`new_since_branch.rs:76`) stores a bool. The sha has no source yet: add a `merge-base` call through the hardened `git()` in `since_branch.rs`. Show the baseline line only if the file exists and the config includes it.
- **Trust:** all since-branch git goes through `base_branch` (`new_since_branch.rs:102`). Untrusted text: "Showing all problems. This project is not trusted, so git is not run and branch comparison is off." + "Trust project…" (`workspace::ToggleWorktreeSecurity`).
- **Running:** a row per analyzer (py 8 px 12, spinner 14 or ✓, name 600, "148 / 240 files", 4 px bar), footer "7 problems so far". Analyzers run one after another per file (`inspect_path_with` :1555), so their counters move together.
- **Empty / failed:** "No problems since main" + Run again. "PHPStan failed (exit 255)" + Show output: `failure_text` :183 drops the exit code, so carry it.
- **Quick-fix menu** (w 432; ⌥⏎ or right-click; problem rows only): Fix this file with PHPCBF, Add `// phpcs:ignore <rule>` (`suppress.rs:15`), Jump to source. `fix_current_file` :1268 handles only the active item, so add `fix_path`. Skip and count files with unsaved edits.
- **Wrench icon:** needs PHPCS `fixable`, which is not parsed (:246). Carry it in `Diagnostic.data` (path confirmed at `crates/project/src/lsp_store.rs:13960`).
- **Performance:** `diagnostics_changed` (PROB :264) reopens up to 200 buffers on every event. Coalesce to one refresh per 250 ms during a run.
- **Tests:** progress `done 2 / total 2`; Stop on a sleeping stub → not running and its marker file is absent; hidden 3 + 2, then the 3 cleared → 2; suppress → `"<?php\n// phpcs:ignore Generic.Foo\n$a = 1;\n"`; untrusted → no git started (`GIT_RAN`) and the trust button shows; menu absent on a file row; 50 diagnostics events → at most 2 refreshes.
- **Check:** `cargo test -p zenith_inspections -p zenith_problems -p zenith_search`, then `cargo check -p zenith`.

### T-A: `crates/zenith_todo` only. T1 + accessibility

| Board 33 | Code |
|---|---|
| Toolbar: Segmented Current File/Project/Changed Files, Segmented File/Pattern, `Author: Anyone`, `Age: Any`, spacer, "Updated 12:41 on save", bordered Refresh 13 | `render_filters` :1136, `render_strip` :1200 |
| Pattern row **36 h**: switch per pattern (swatch 8, name, count; zero = off, 65 % opacity), filter **220** wide "Filter text" | none |
| Item row: indent 44, gap 8, tag (w 62), text without comment syntax or marker, author (w 150, 18 px round avatar), age (w 104), `L111` mono (w 56, right) | `render_row` :1255 draws the whole line in the marker colour |
| Stale age: clock 12 + bold `143 d` + `stale` in warning text | none |
| Colours: TODO accent, FIXME error, HACK warning, XXX grey, shortcut green, @todo teal (`T::LANG_HTTP`); tag wash 16 % | `colour_class` :202 has 4 classes |
| Author menu: Anyone, names, Not committed yet. Age menu: Any, Last 7 days, Last 30 days, Older than 90 days, Older than 1 year | `Age::CHIPS` :452 lacks both "Older than" values |
| Tab count "TODO 15" | no `icon_label` |

- **Colours:** XXX → class 4, @TODO → class 5. `colour_per_marker` does not pin either, so no test edit.
- **Keyboard:** the panel has no Up/Down/Enter/Left/Right handlers today; add them. Tab order: Scope → Group by → Author → Age → Refresh → pattern switches → filter → list.
- **Filtered empty:** removable chips "Author: Nadia Karim ×" and "Age: > 90 days ×", "No TODO items match", "15 items in 5 files are hidden by the active filters.", Clear filters.
- **Keep** `row_text` :984 unchanged; add a separate display text. Put `#[cfg(test)]` on `Age::Year`, since an existing test uses it.
- **Performance:** `render_row` recomputes `visible()` :860 each frame; cache it in `rebuild_rows` :893.
- **Tests (literals; the first two change if question 1 is yes):**
  - FIXME off: `["Found 2 TODO items in 2 files","project - 2 items","a.txt 1 item","1 // TODO: one","b.txt 1 item","1 // TODO: three"]`
  - Filter "three": `["Found 1 TODO item in 1 file","project - 1 item","b.txt 1 item","1 // TODO: three"]`
  - Display: `"// TODO: one"` → `"one"`, `"/* FIXME two */"` → `"two"`
  - Age: 2 → `2 d`; 90 not stale; 143 → `143 d` stale. "Older than 90 days": 100 passes, 40 does not. "Older than 1 year": 400 passes
  - `colour_class("XXX") == 4`, `colour_class("@TODO") == 5`; `"3 items in 2 files are hidden by the active filters."`
- **Check:** `cargo test -p zenith_todo`, then `cargo check -p zenith`.

### T-B: `crates/zenith_todo` only. T2 (streaming, cancellation, git processes) + performance
**Replaced** by [2026-12-30-todo-part-two-plan.md](2026-12-30-todo-part-two-plan.md). The text below is history.

- **Scan:** `search` :637 collects everything before `finish` :767. Stream it in batches with a Stop button; dropping `scan_task` ends the search. Show "Scanning 1,204 files" (`visible_file_count`) with an indeterminate bar.
- **Blame:** `refresh_blame` :799 is unbounded and rebuilds all rows after every file. New limits: 200 files, skip buffers over 1 MB, one at a time, update only that file's items, batch the rebuilds. Drop the task on rescan, scope change and panel hide; that kills git (`crates/git/src/blame.rs:111`). Past the cap show "Author and age are known for the first 200 files."
- **"You":** `git::repository::get_git_committer` (`repository.rs:1359`) reads global config only, so there is no trust problem. Hide the entry when it returns None.
- **Commit banner:** "**This commit adds 2 TODO items** (1 FIXME, 1 TODO) in 2 changed files." + "Review them before committing. Existing items are not counted." + Review, ×. Source: `Repository::diff` + `new_todo_lines` :1440, on rescan or save only, parsed in the background with a size cap. Do not change `hold_commit` :1481 (called at `crates/git_ui/src/git_panel.rs:4469`).
- **Tests:** Stop → `scanning == false`, rows kept; 201 files → 200 blamed; hiding the panel ends blame; breakdown `"1 FIXME, 1 TODO"`; singular "1 TODO item". `FakeGitRepository::diff` always returns an empty string (`crates/fs/src/fake_git_repo.rs:1414`), so test the banner from diff text, not end to end.
- **Check:** as T-A.

**BUILD ORDER:** K0 → (P-A ∥ T-A) → (P-B ∥ T-B). Screenshots go to `ux-reviewer` after each A and B chunk.

## OWNER QUESTIONS
1. **Blocks one T-A step only.** Remove TODO's summary row, project row and left strip, as on the board? Expected values change in about 4 existing tests. Rec: yes, as its own commit.
2. Not blocking. With the strips gone, where do Expand All / Collapse All go? Rec: file-row right-click menu and the command palette.
3. Not blocking. Default Problems scope? Rec: Current File, the only one with live data before a run.
4. Not blocking. The board's PHPStan tag is orange, which your rule keeps for agents. Rec: amber.
5. Not blocking. Leave out menu entries that have no function yet? Rec: yes.
6. Not blocking. File rows are 26 px on the board; the token and tests say 24. Rec: 24.
7. Blocks only the wrench icon in P-B. Allow a mechanical `fixable: false` in 8 existing test literals? Rec: yes. **Closed:** no literals were needed (decision 4 of [the P-B plan](2026-12-30-problems-part-two-plan.md)).
8. Not blocking. Cap blame at 200 files? Rec: yes.

## RISKS
- P-B: file writes and git in untrusted folders. Keep one trust gate and re-check for unsaved edits just before writing.
- `Diagnostic.data` is also sent to other language servers in code-action requests (`crates/project/src/lsp_command.rs:3727`). Keep it to one small flag.
- Editing `zenith.json` recompiles `settings` and most crates above it, so batch it in K0.

## PLAN DOC FIXES (docs-editor)
- **UI-31:** old repo path and line numbers; row/header chunks are done; `Pill` → `ToolSwitch`; Stop and Fix All are bordered, not ghost; severity icon 15, not 14.
- **UI-32:** the same path and `Pill` fixes; pattern row 36, not 34; filter 220, not 200; Refresh is bordered; XXX/@todo colours are not pinned by a test; "You" needs no per-project git call.

## Issues
- RISK: K0 overlaps uncommitted edits in three `zenith_ui` files. Fix: commit those first.
- RISK: TODO blame is unbounded today. Fix: T-B.
- RISK: Problems refreshes up to 200 files on every diagnostics event today. Fix: P-B.
- UNKNOWN: whether focusing the panel root forwards to the list in existing tests. Fix: try it first in P-A; otherwise use the `zenith_deploy` pattern.
- UNKNOWN: whether blame on non-UTF-8 files is also killed on drop. Fix: T-B builder checks `blame_at_head` (`crates/project/src/git_store.rs:11945`).
- UNKNOWN: board look in the real app, and VoiceOver. Fix: screenshots per chunk; the owner runs VoiceOver.
- NOT DONE: plan docs 02, 15, 16, 21 and 27 were not read in full. Fix: the P-B plan review checks 21, T-B checks 27.