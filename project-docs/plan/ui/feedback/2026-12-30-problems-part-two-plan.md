<!-- Written by the lead-engineer agent (Opus), 2026-12-30, from reading only. Replaces P-B of 2026-12-27-problems-todo-plan.md. -->

# P-B plan: Problems panel, part two (T2)

Planned by reading only, on `ui/boards-batch-1` @ `422eced97b`. Nothing was built, run or rendered. While I read, another session had uncommitted edits in `Cargo.lock`, `recent_projects`, `zenith_menus` and `zenith_welcome`. P-B needs none of those files.

Short names: INS = `crates/zenith_inspections/src/zenith_inspections.rs`, NSB = `new_since_branch.rs`, SB = `since_branch.rs`, TP = `tool_process.rs` (same folder), PROB = `crates/zenith_problems/src/zenith_problems.rs`, KIT = `crates/zenith_ui/src/`.

## 1. Decisions

1. **Two review chunks.** P-B1 = `zenith_inspections` (S0-S4: processes, writes). P-B2 = UI (S5-S9). Each gets its own rounds.
2. **Bucket: fork crates.** Run control and a panel cannot be a language server or an extension. Upstream lines: 0/5. I did not check zed.dev for something newer.
3. **No dependency cycle.** `zenith_problems` → `zenith_inspections` is already in `crates/zenith_problems/Cargo.toml:30`. Only the umbrella `zenith` depends on either crate. No new dependency and no `Cargo.lock` change. One line changes: `crates/zenith/Cargo.toml:27` becomes `problems = ["dep:zenith_problems", "inspections"]`.
4. **`fixable: false` in test literals is not needed.** It would be 10 literals today, not 8. Instead, parse the flag beside `Problem` (S2). No approval needed.
5. **No existing test changes.** The new controls and scopes show only when `zenith_inspections::available(cx)` is true: a global set in `init` after the `enabled` check (INS:1374). The existing panel fixture never calls that `init`, so its Tab-order and layout tests keep their literals.
6. **Fix All never lets PHPCBF touch the project file.**
   - PHPCBF fixes a copy in a folder the tools cannot write. Zenith then applies the difference to the buffer and saves it.
   - The old command (`fix_current_file` INS:1268, `run_fix` INS:160) stays as it is, because its tests read the real disk (question 3).
7. **Undo after a fix, three ways.**
   - ⌘Z in any open fixed file: one step per file.
   - "Undo" in the notice, also the action `UndoLastFix`. It works for closed files too, until the next fix or project close, because the run keeps the buffers. Files changed since are left alone.
   - Local History gets a revision before and after, within its own size and ignore rules, because it records buffer open and save (`zenith_local_history/src/capture.rs:138-142`).
8. **One run per project.** The palette actions also go through it, so Stop can end them.
9. **Analyzer counters move together,** because analyzers run one after another per file. So the board's "done · 1.9 s · 6 found" and "queued" rows cannot occur yet. Do not fake them.
10. **Left out, no function behind them:** ESLint, tsc, Psalm, Rector, "Fix all <sniff> in project", "Preview changes…", "Add to phpstan-baseline.neon", "Retry with --memory-limit", "41 ignored patterns".

## 2. State and lifecycle

New file `crates/zenith_inspections/src/run_state.rs`:

```rust
pub enum Scope { CurrentFile, Project, SinceBranch, ChangedFiles }
pub enum Job { Inspect, Fix, UndoFix }
pub enum Phase { Idle, Listing, Running, Finished(Duration), Stopped }
pub struct Failure { pub code: Option<i32>, pub text: String }
pub struct Base { pub name: String, pub merge_base: Option<String>, pub baseline: bool }
pub struct InspectionRun {
    pub scope: Option<Scope>, pub job: Job, pub phase: Phase,
    pub files: Vec<(WorktreeId, PathBuf)>, pub done: usize,
    pub analyzers: Vec<(Analyzer, Option<Failure>)>, // first failure of each
    pub base: Option<Result<Base, String>>,
    saving: HashSet<PathBuf>, fixed: Vec<FixedFile>, // buffer, transaction, version after
    task: Option<Task<()>>, _trust: Option<Subscription>,
}
pub fn run_state(project: &Entity<Project>, cx: &mut App) -> Entity<InspectionRun>; // global map by project id
```

`begin`, `file_done` and `finish` are `pub`, so panel tests can drive states without processes. `is_running()` = phase is `Listing` or `Running`. `finish` sets the phase and leaves `task` alone (a task must not drop itself).

**Stop** sets `task = None` and `Stopped`. The drop runs down to `KillOnDrop` in `crates/zenith_php_tools/src/sandboxed.rs`, which kills the process group with SIGKILL. The file listing runs inside the same task. Add `.kill_on_drop(true)` to the git helper in `git_changes` (INS:678), which lacks it.

| Race | Prevented by |
|---|---|
| Run while a run is active | Button disabled. Palette inspections are refused: "An inspection is already running. Stop it in the Problems panel first." `ToggleNewSinceBranch` replaces an inspect run (its existing test toggles twice quickly) but is refused, before it flips the switch, while a fix runs |
| Stop during a fix | Only the copy is lost. A save already started finishes: it runs in its own detached task, because a cancelled write can cut the file |
| User types or saves while PHPCBF runs | Checked in one main-thread update with the write: same `buffer.version()`, not dirty, no conflict. Else skip and count |
| File changed on disk meanwhile | Just before that update, `project.fs().load(path)` must equal the input. Else skip |
| On-save run and batch on one file | Existing generation counter: the newest wins |
| Fix saves trigger 200 on-save runs | `on_buffer_event` (INS:1431) returns early for paths in `saving`. The batch re-checks each file itself, `max_parallel` at a time |
| Trust taken away | Each run subscribes to `TrustedWorktreesEvent::Restricted` and stops if the event names one of its worktrees. Do not call the gate in that handler, it can emit again. Trust is also re-checked per file (INS:1571) and just before each write |
| Window or project closed | In `init`'s workspace observer: `cx.on_release` stops the run, removes the map entry and drops that project's `Running` tasks (INS:1523). Needed because the task holds the project |
| Settings changed mid-run | Analyzers dropdown is disabled while running |

Deploy's upload-on-save is not triggered: it listens to `workspace::Event::UserSavedItem` (`zenith_deploy/src/panel.rs:243`), which a project-level save does not send.

## 3. Threats

| Project-controlled input | Guard |
|---|---|
| `vendor/bin` tools, rulesets, neon files | The existing gate `zenith_php_tools::worktree_trust` and the existing sandbox. No second gate |
| PHPCBF output | Used as text for that one file only. Refuse: over `PHP_FILE_MAX`, not UTF-8, contains NUL, or empty for a non-empty input |
| Where the copy goes | `tools_dir(root)/fix-<random>/<relative path>`, outside `scratch_dir`, so no tool can swap a folder for a link. Relative path must be `Component::Normal` parts only |
| `a.php` is a link to another file | Reuse `unlinked` (TP:77, remove its macOS-only `cfg`) before the run and again before the save |
| Rule text written into PHP by Suppress | In the shared `suppression_edit` (`suppress.rs:15`), return `None` unless every character is ASCII alphanumeric or one of `. _ - \`. No regex |
| Branch name, merge-base output | `check_base`. The sha must be 40 or 64 hex characters; show 7 |
| `Diagnostic.data` flag forged by a language server | Only shows a wrench. The fix job repeats every check |
| Tool error text | Plain text, already capped at 1,000 characters per stream (INS:183) |
| A child that starts its own session | Stays in the sandbox |
| A tool that never ends | No timeout, since PHPStan can take minutes. Stop is the answer |

## 4. Steps (one commit each)

**S0. CI.** Add `-p zenith_inspections` to `CRATES` in `.github/workflows/zenith-tests.yml:26`. Run it once on today's code first: this crate is not in that workflow, so its sandbox and git tests may fail there for their own reasons.

**S1. Run state.**
- Add `run_state.rs` and `start(project, scope, job, replace, …) -> bool`.
- Route the four `.detach()`ed batches (`inspect_files` calls at INS:828, 961, 1024, 1094) and `toggle` (NSB:217) through it.
- Add `run_limited_each`, which calls back per finished file. Keep `run_limited` (INS:665), its test uses it.
- Add actions `StopInspection` and `UndoLastFix`, plus `available`, the trust subscription and the release hook.

**S2. Facts the UI needs.**
- `phpcs_fixable(stdout) -> HashSet<(u32, Option<String>, String)>` keyed by line, rule, message. These do not change when columns are mapped.
- Move `run`'s body (INS:547) to `run_findings`, which also returns that set. `run` stays as a wrapper with today's signature. Same for `push_diagnostics` (INS:499).
- Fixable findings carry `data: {"zenith_phpcbf": true}`. Add `pub fn is_fixable(&language::Diagnostic) -> bool`.
- Attach the exit code as a typed context whose `Display` is today's `failure_text`, so existing error strings stay.
- NSB `hidden` becomes `HashMap<PathBuf, usize>`. Keep `mark_hidden(path, bool, cx)` for the test; production calls a new `set_hidden(path, count, cx)`.
- SB: `merge_base(root, base)` through `git()` with `["merge-base", base, "HEAD"]`. `baseline` = `phpstan-baseline.neon` exists and the PHPStan config text contains that name (`read_regular`, 1 MiB).

**S3. `run_scope(workspace, scope, window, cx)`.**
- Current File keeps the checks and texts of `inspect_current_file` (INS:975).
- Project: take worktree snapshots on the main thread, list on the background executor. `project_php_files` (INS:1039) walks the tree on the main thread and can exceed 4 ms.
- Since branch turns the switch on, then lists branch files plus git changes. Changed files turns it off, then lists git changes.
- Both git scopes reach git only through `base_branch` or after `worktree_trusted`.
- Panel runs show no start toast and no failure toast; the panel shows both.

**S4. Safe fix and undo.** New `fix.rs`. TP gets `output_in(program, args, root, base, file)`, where `base` is the copy's folder; `output` calls it. Per file:

1. Trust check. Open the buffer through the project. Skip if dirty, in conflict or read-only. Keep `version`, rope and line ending.
2. Background: `unlinked`, write the copy with the buffer's line ending, run PHPCBF with `run_fix`'s arguments on the copy, check the exit with `fix_outcome`, read the copy back. Same text = nothing to fix.
3. Background: compare the disk text with the input. Then `buffer.diff(new_text, cx).await`.
4. One main-thread update: trust, `version` equal to both the saved one and `diff.base_version`, not dirty, no conflict. Then add to `saving`, `finalize_last_transaction`, `apply_diff`, `finalize_last_transaction`, `project.save_buffer`.
5. The detached save task removes the path from `saving`. If the save fails, it calls `undo_transaction` and reports the error.
6. Re-check with `inspect_path_with`, count the file as done, keep `FixedFile`.

`UndoFix` does the same per file with `undo_transaction`, only if the version is unchanged. Entry points: `fix_files(workspace, files, window, cx)` and `undo_last_fix(..)`.

**S5. Kit (opt-in, existing uses unchanged).**
- `ZButton::toolbar()`: sides 8 px, icon 13 px, transparent fill, disabled at 50 %. Plus `.icon_color(Color)`.
- `EmptyState::success()`: board values below.
- `assets/icons/zenith_wrench.svg` from the board path.

**S6. Refresh limits (PROB:485-552).**
- `diagnostics_changed` gets the event's `paths` and adds them to `pending`. `refresh_file` stays immediate (one buffer).
- If the visible tab is Current File, only mark the project list stale; `set_tab` then refreshes.
- Else the first event refreshes at once. Later ones wait for a 250 ms timer. Never start a refresh while one runs.
- A refresh opens only pending or not yet loaded files, one after another in the task (today all 200 in one tick). Keep the other `FileNode`s. `set_active` still reloads everything.
- The loader serves all three list tabs. Remember which tab the nodes belong to; `files()` is empty for another tab.

**S7. Toolbar, scopes, Fix All.**
- `Tab` gets `Since` and `Changed`; `shown` becomes `[[bool; 3]; 4]`, all on for the new two.
- Those two list only `phpcs` and `phpstan` findings, only in the last run's files, at most 200. Open only files with findings.
- Fix All takes the current list's files that have a fixable finding, ignoring switches and filter. In Project scope, warning-only files count only while the Warnings switch is on (they are not loaded otherwise).
- Analyzers writes user settings with `settings::update_settings_file`.
- **Focus:** Run, Stop and Fix All get tracked handles (`ZButton::track_focus`). When the focused one becomes disabled, move focus in the run observer, before the next draw: to Stop on start, to Run at the end, to the list if Run is disabled.
- Update the umbrella `Cargo.toml` line.

**S8. Running block, banners, empty and failed states, announcements.**

**S9. Wrench and quick-fix menu.**
- `ShowQuickFixes`, `"alt-enter"` in the `ProblemsPanel` block (`assets/keymaps/zenith.json:180`), and right-click. Problem rows only.
- Suppress opens the file, then `SuppressProvider::apply`. The edit stays unsaved and visible.
- By reading, no keymap test stub is needed: the loaders accept partly unknown files.

**S10. Docs** (list at the end).

Checks run on GitHub only: `cargo test --locked -p zenith_inspections -p zenith_problems -p zenith_ui -p zenith_search`, clippy with `-D warnings`, `cargo check --locked -p zenith -p zed`. Then a `-red` branch for the removal proofs.

## 5. UI (board 32)

| Element | Exact |
|---|---|
| Order | Scope, Analyzers, Run, Stop, Fix All (this scope), Group by, space, 3 switches, filter. Same Tab order; disabled controls are skipped |
| Analyzers | `Select…toolbar()`, `Analyzers: PHPStan, PHPCS`, not bold. None on: `Analyzers: none`, Run disabled |
| Run / Stop | 24 h, 12 px/500, sides 8, gap 6, icon 13. Run primary, `PlayFilled`. Stop bordered, `Stop` |
| Fix All (this scope) | Bordered, wrench 13 in success green |
| Scope menu | 186 w. `SCOPE`, Current File, Project, Since branch, Changed files (git), line, "Since branch hides findings on lines unchanged since the merge base." |
| Analyzers menu | 186 w. `ANALYZERS`, PHPStan, `PHPCS (WordPress)` |
| Banner | `ZBanner::strip()`, `GitBranch` 16. **New since branch:** "10 problems on lines changed since main (merge base 4c91f0a). 23 older problems hidden." Second line only with a baseline: "Baseline phpstan-baseline.neon applied · stale entries are not listed". Buttons: Show all problems, × 12 |
| Untrusted | Warn strip, shield 16. **Showing all problems.** "This project is not trusted, so git is not run and branch comparison is off." Button "Trust project…" → `workspace::ToggleWorktreeSecurity` |
| Failure | Error strip. **PHPStan failed** "(exit 255)", second line = first line of the tool's text. Button "Show output" |
| Running | Block py 6. Row: py 8 px 12, spinner 14, gap 8, name 13/600, right "148 / 240 files" 12 muted, 4 px below it a 4 px bar. Footer py 6 px 12, right: "7 problems so far" |
| Empty | Circle 44, success at 16 %, ✓ 24. Title 14/600 "No problems since main". Text max 280: "38 changed files checked in 6.2 s with PHPStan and PHPCS. 23 older problems are hidden." Buttons Show all problems, Run again (`PlayOutlined`). Gap 8, padding 20 |
| Fixable row | Wrench 13 success in the existing slot (PROB:966). Selected row: a `⌥⏎` key chip 18 h before it. Spoken label ends ", quick fix available" |
| Quick-fix menu | 432 w, icons 15. `QUICK FIX`: Fix this file with PHPCBF ⌥⏎. `SUPPRESS`: Add // phpcs:ignore <rule> (PHPStan: Add // @phpstan-ignore <id>). Jump to source ⏎ |

**Board silent, my defaults** (question 2):
- The running block replaces the list, except for Current File.
- Fix All shows one row, "PHPCBF 3 / 12 files".
- Before the first run in a git scope: "Run the analyzers to see the problems on this branch."
- Changed files, nothing found: "No problems in the changed files".
- After Stop, a muted bottom line: "Stopped after 148 of 240 files."
- PHPCS with a ruleset shows its file name; otherwise WordPress or PSR-12.
- Show all problems turns the switch off and re-checks the same files. The next Since-branch run turns it on again.
- The branch name is what git compares with, so it may read `origin/main`.
- Show output opens a read-only editor tab (API unverified).
- Narrow panel: Analyzers shortens first, then the filter down to 120 px, then the toolbar scrolls.

**Fix notices** (one count sentence per reason, singular and plural): "PHPCBF fixed 12 files." / "PHPCBF fixed no files." / "1 file with unsaved edits was left alone." / "1 file changed while PHPCBF ran and was left alone." / "1 file is a link and was left alone." / "Undid the fix in 12 files."

**Announcements.** One `Role::Status` node, only while the phase is not `Idle`. Its label changes at the start, at each quarter (20 files or more) and at the end: "Inspecting 240 files.", "Inspected 60 of 240 files.", "Inspection finished. 7 problems in 240 files." The visible counters are not in the accessibility tree; the bars expose their value.

## 6. Tests

Fix tests use `phpcbf_env` (`tests.rs:2172`): buffers live in the fake file system, the tools on the real disk. So the real `a.php` must stay `BROKEN_PHP` in every fix row.

| # | Setup | Action | Expected | Red if |
|---|---|---|---|---|
| 1 | `a.php`, `b.php`, empty reports | `run_scope(Project)` | `Finished`, done 2, 2 files | progress not wired |
| 2 | phpcs stub `sleep 60 & echo $$ > "$TMPDIR/pid"; wait; : > "$TMPDIR/late"` | Stop once `pid` exists | `Stopped`, group gone within 5 s, no `late` | task still detached |
| 3 | as 2 | close the window | group gone | no release hook |
| 4 | as 2, trust store on, folder trusted | `restrict` the worktree | `Stopped`, group gone | no subscription |
| 5 | as 2 | `InspectCurrentFile` | the "already running" notice; first group alive | no refusal |
| 6 | report with 2 messages, line 2 fixable | parse, publish | only line 2 has `{"zenith_phpcbf":true}` | flag lost |
| 7 | stub prints the memory error, exit 255 | run | `Failure { code: Some(255), .. }`, text starts "Allowed memory size" | code dropped |
| 8 | `set_hidden(a, 3)`, `(b, 2)`, then `(a, 0)` | sum for a and b | 5, then 2 | still a bool |
| 9 | repo with `main` and `feat` | `merge_base("main")`; `"-x"` | 40 hex characters; `Err` | no check |
| 10 | clean `a.php` | fix | fake file `"fixed\n"`, real file `BROKEN_PHP`, notice "PHPCBF fixed 1 file." | fixed in place |
| 11 | after 10 | `buffer.undo` | text `BROKEN_PHP` | not one transaction |
| 12 | dirty `a.php` | fix | tool not run, "PHPCBF fixed no files. 1 file with unsaved edits was left alone." | first check gone |
| 13 | stub waits for `$TMPDIR/go` | type `// x`, then create `go` | buffer keeps `// x`, fake file unchanged | check before write gone |
| 14 | as 13 | type, save, then `go` | fake file still has `// x`; "1 file changed while PHPCBF ran and was left alone." | version check gone |
| 15 | as 13 | Stop, then `go` | fake file unchanged, copy folder gone | stop does not reach the fix |
| 16 | 2 closed files fixed, one edited after | `UndoLastFix` | one restored, the edited one unchanged | version check gone |
| 17 | `a.php` links outside the root | fix | target unchanged, link notice | `unlinked` gone |
| 18 | `run_on_save` on | fix 1 file | phpcs log has 1 line | `saving` ignored |
| 19 | stub writes nothing, or byte 0xFF | fix | error, file unchanged | output checks gone |
| 20 | rule `"X\nsystem('x');"` | `suppression_edit` | `None` | rule check gone |
| 21 | Project tab open, `b.rs` | 50 events, then 250 ms | at most 2 opens of `b.rs`, 0 of `a.rs`, last message shown | limit gone |
| 22 | new fixture with inspections `init` | read bounds | board order, gaps 6, buttons 24 h, icon 13 | layout |
| 23 | as 22, real keymaps | Tab | Scope, Analyzers, Run, Fix All only if enabled, Group by, 3 switches, filter, list | order |
| 24 | focus on Run; also from the palette | run starts, then finishes | focus Stop, then Run | focus lost |
| 25 | 240 `file_done` calls | collect status labels | 5 distinct | flooding |
| 26 | run with base, 10 shown, 23 hidden | read banner label | "New since branch: 10 problems on lines changed since main (merge base 4c91f0a). 23 older problems hidden." | text |
| 27 | untrusted project, Since branch | open panel, Run | untrusted strip shown, `GIT_RAN` lacks the root | gate bypassed |
| 28 | PHPCS row, then a file row | `alt-enter` | 3 entries; no menu | wrong row |

`GIT_RAN` is private to the inspections tests, so row 27's git half goes there.

## 7. Review focus

- **Code (Opus):** no await between the last check and `apply_diff` plus `save_buffer`; the save survives Stop; existing notices unchanged; stale nodes in S6; self-drop in `finish`.
- **Security (Opus):** only the copy and scratch are writable; the copy's folder cannot be swapped; `unlinked` twice; the suppress rule check; every git call behind the gate.
- **Accessibility:** focus when a button disables itself, by key and from the palette; announcement count; disabled names; menu focus returns to the list. Then `ux-reviewer` on screenshots.

## 8. Owner questions

1. **Blocks testing P-B1.** Add `zenith_inspections` to the GitHub test workflow? Recommended: yes. Otherwise none of its tests run, as this Mac may not build.
2. Not blocking. Are the "board silent" defaults in section 5 fine? Recommended: yes.
3. Not blocking. After P-B, move the editor's "PHPCBF: fix the whole file" to the safe path too? Recommended: yes, as its own commit. Two tests would then read the project's file system instead of the disk: `test_applying_the_fix_rewrites_the_saved_file` and `test_applying_the_fix_after_another_file_became_active_runs_nothing`.
4. Not blocking. Should Fix All ask first? Recommended: no. The button names its scope, and Undo is in the notice.

## Doc fixes (docs-editor)

- `2026-12-27-problems-todo-plan.md`: P-B is replaced by this plan; question 7 is closed.
- UI-31: security review is needed; Stop and Fix All are bordered; 31.4 and 31.5 are superseded.
- Plan 21 "As built" and HANDOFF §2 after the build.

## Issues

- **RISK:** `zenith_inspections` tests have not run in this workflow; one is listed as flaky and one depends on the git version. Fix: S0 baseline.
- **RISK:** a ruleset that excludes `*/library/*` or `*/cache/*` may also match the copy's path under `~/Library/Caches`. PHPCBF then fixes nothing; no damage. Fix: not done, document it.
- **RISK:** Stop during an on-save run of the same file can leave its old findings until the next save. Fix: not done.
- **NOT DONE:** the board's monospace parts in banner text; `ZBanner` takes plain text only.
- **NOT DONE:** ending tools when the whole app quits. They finish alone and cannot write to the project.
- **UNKNOWN:** whether GPUI announces a changed status label, since its source is not on this Mac. Fix: owner's VoiceOver check.
- **UNKNOWN (from memory):** PHPCS 4 exit codes; the exact names for line-ending conversion. The row-menu example `zenith_scratches.rs:775` is from UI-31; my check of it was blocked.
- **UNKNOWN:** whether an undone buffer counts as clean after a failed save. Fix: S4 builder adds a test.

## As built (2026-12-30): built, not merged; tests on GitHub

Where the code differs from the plan above:

- **Narrow panel:** the toolbar wraps onto more lines; it does not scroll. Analyzers still shortens first.
- **New palette actions:** `zenith problems: run scope`, `fix all`, `show quick fixes`; `zenith inspections: stop inspection`, `undo last fix`. `alt-enter` in the open quick-fix menu runs the fix (`fix from quick fixes`).
- **"PHPCBF: fix the whole file"** and `fix file with phpcbf` use the same path as Fix All (question 3, decision 6). They leave alone a file with mixed line endings and refuse a file that is not UTF-8.
- **Older problems banner:** Current File and Project also say how many older problems are hidden, with Show all problems.
- **CI:** the committed `zenith-tests.yml` does not list `zenith_inspections` (step S0); its tests run from `test/**` branches.
- **Announcements:** the status node is there, but the pinned gpui has no live-region API, so whether VoiceOver speaks its changes is unverified.

