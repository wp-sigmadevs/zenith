# UI-36 — Git panel and commit

| | |
|---|---|
| Boards | v3 `g6-vcs/37-git-panel-and-commit.html` (+ `.png`), `g6-vcs/NOTES.md` |
| Feature plan | project-docs/plan/10-git-merge-rebase.md (not started; "audit Zed first") |
| Depends on | UI-00 0.1 (`zenith_ui::tokens`), UI-01 1.1-1.6 (`ZButton`, `Badge`, `Spinner`, `DialogFrame`, `ZBanner`), UI-02 (title-bar branch button stays upstream's), UI-05 (status bar) |
| Tier | T2 for chunks 36.2, 36.3, 36.4 (runs commands from project config: tasks; runs `git merge` / `git rebase`, which run repo hooks). T1 for 36.1 and 36.5. |
| Size | L, 5 chunks, about 16 builder-hours |
| Upstream lines | 7 (root `Cargo.toml` +4, `crates/git_ui/Cargo.toml` 1 changed, `crates/git_ui/src/git_panel.rs` 1 changed, `assets/settings/default.json` 2 changed). List in §6. |
| Crates | NEW `zenith_git_checks` (commit hold: before-commit checks, then the TODO check), NEW `zenith_git` (git runner shared by UI-37..40, branch actions); `zenith` umbrella (feature `git`); upstream `git_ui` hooked |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Every `path:line` is in that checkout. Colours use the UI-00 mapping (`c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`). Patterns from `ERRATA-UI-00-01.md` apply to every test and focus step below.

## 1. Target (what the board shows)

Main window (1568 × 930), four regions:

1. **Commit tool window** (left island, 300 px wide). Header "Commit" 36 px (`--h-panel-head`). Icon row: refresh, rollback, stash, view options (24 px `--h-btn` icon buttons). Tree with section rows 24 px (`--h-row`): "Staged Changes 4", "Changes 8", "Unversioned Files 1", "Stashes 1"; each section and file has a 14 px checkbox (`.chk`, radius 4, on = `--primary`). File rows: file icon, name `--text`, dim directory `--text-3`, status letter right (A `--ok`, M `--accent-text`). Message box (card, radius 8): subject "Add coupon-aware tax calculation to checkout", body, counter "44/72" bottom right `--text-3` 12 px. Row: "Amend" checkbox, "Sign-off" checkbox (on), "Author dev@example.com". Section "BEFORE COMMIT CHECKS" (caps 11 px, `--text-3`) with "3 of 3 ran · 4.1 s"; rows: ✓ "PHPCS WordPress-Extra · 3 files passed" (`--ok`), ⚠ "PHPStan level 6 · TaxCalculator.php:41 2 warnings" (`--warn-soft`), ✓ "PHPUnit --filter OrderTest · 3 tests passed". Buttons: primary "Commit ⌘↩" (24 px, focus ring = UI-01 D3), secondary "Commit and Push… ⌥⌘↩". Blue numbered dots 1-4 = focus order (decoration only).
2. **Title-bar branch popup** (≈ 340 px, radius 10 `--r-popover`, `T::shadow_popup()`): search field "fix/", "New Branch… ⌘N", "Checkout Tag or Revision…", groups RECENT / LOCAL / REMOTE (caps), rows with ↑2 / ↓3 counts, footer hint "↑↓ navigate · ↩ checkout · → actions · ⎋ close". Row submenu for `fix/coupon-rounding`: Checkout ↩, New Branch from Selected…, Compare with 'feat/checkout-v2', Merge into 'feat/checkout-v2', Rebase 'feat/checkout-v2' onto Se…, Rename… F2, Delete ⌫ (danger text).
3. **Bottom "Git" window**: left "Search branches" + LOCAL / REMOTE · ORIGIN / TAGS lists; right "Filter commits", "Branch: feat/checkout-v2 ▾", Fetch, "Pull ⌘T", primary "Push 2 ⌘⇧K"; log table with graph lanes, hash, subject, author, age.
4. **Status bar**: "feat/checkout-v2 ↑2" left; right items belong to UI-05.

State cards: (1) empty message: Commit disabled (dashed outline + lock), helper "Subject is required…", tooltip "Enter a commit message". (2) checks running: spinner rows "running…" / "queued", 4 px progress bar, buttons "Committing after checks…" (disabled look) + "Cancel ⎋". (3) check failed: ✕ "PHPStan TaxCalculator.php:41 1 error", red code box with the message, "Show in Problems ⌘6", danger "Commit anyway…"; note "Commit anyway needs a second confirm and is recorded in the message trailer." (4) clean tree "No local changes / Working tree clean on feat/checkout-v2"; warning banner "Push rejected. origin/feat/checkout-v2 has 1 commit you do not have. Pull first." with primary "Pull (rebase) ⌘T" and "Force push with lease…"; "main is 3 commits behind origin/main."

NOTES.md assumptions (go to §10, not into build steps as facts): the checks list is not in plan 10; every shortcut follows the JetBrains macOS keymap and is unconfirmed.

## 2. Today (verified in code)

| Board element | Status | Where | Gap |
|---|---|---|---|
| Commit tool window docked left | BUILT | `GitPanel` `crates/git_ui/src/git_panel.rs:1301`; `"dock": "left"` `assets/settings/default.json:1123` | none |
| Sections Staged / Changes / Unversioned | PARTIAL | `Section` enum `git_panel.rs:687`; grouping chosen by `git_panel.group_by` (`git_panel.rs:2206-2220`); titles hard-coded "Staged", "Unstaged", "Untracked", "Tracked", "Conflicts" (`git_panel.rs:825-829`); default `"group_by": "status"` (`default.json:1157`) | Board grouping = `"staging"`. Untracked files then sit inside "Unstaged" (no separate "Unversioned" section in staging mode, `git_panel.rs:2206-2213`). Renaming titles is UPSTREAM-HEAVY (§10 Q2). |
| Stashes section | PARTIAL | stash list is a tab of the git picker (`crates/git_ui/src/git_picker.rs:21`), stash actions `git::StashAll` etc. (`crates/git/src/git.rs:85-93`) | Not a panel section. Keep upstream (§10 Q2). |
| Row checkbox stage/unstage, Space | BUILT | `space` → `git::ToggleStaged` (`assets/keymaps/default-macos.json:1149`) | none |
| Header icon row | BUILT (different icons) | panel header in `git_panel.rs` | accept |
| Message box, subject counter 72 | PARTIAL | `commit_title_max_length` setting, default 0 = off (`default.json:1193`, `git_panel_settings.rs:33`) | Set 72 (36.1). Upstream warns past the limit; no "44/72" counter text (accept). |
| Amend, Sign-off | BUILT | `git::Amend`, `git::Signoff` (`git.rs:119-121`), commit split-button menu (`git_panel.rs:7031`) | Board shows checkboxes; upstream shows them in the split-button menu. Accept. |
| Commit button, ⌘↩, disabled reasons | BUILT | `render_commit_button` `git_panel.rs:7597`; reasons `configure_commit_button` `:7109-7125` ("No commit message"); `cmd-enter` → `git::Commit` in `GitPanel && CommitEditor` (`default-macos.json:1175`); JetBrains base keymap `cmd-k` → `git_panel::FocusEditor` (`assets/keymaps/macos/jetbrains.json:136`), base keymap is JetBrains (`default.json:39`) | Board tooltip text "Enter a commit message" vs upstream "No commit message": accept. |
| Commit and Push | MISSING | no action (`rg -i "commit.and.push" crates/git_ui crates/git` is empty) | §10 Q3 (needs a "commit finished" signal from the panel). Not built here. |
| Before commit checks list + running / failed states | MISSING | commit hold hook exists: `zenith_todo::hold_commit` called at `git_panel.rs:4376-4384`, defined `crates/zenith_todo/src/zenith_todo.rs:1427` | New crate `zenith_git_checks` (36.2, 36.3). Shown in a dialog, not inside the panel (D2). |
| Push / Pull / Fetch, force with lease | BUILT | `git::Push`, `git::Pull`, `git::PullRebase`, `git::ForcePush`, `git::Fetch` (`git.rs:100-113`); `ForcePush` = `--force-with-lease` (`crates/git/src/repository.rs:2901`); JetBrains `cmd-shift-k` → `git::Push` (`jetbrains.json:169`) | none |
| Push rejected banner | PARTIAL | error toast via `show_error_toast` (`git_panel.rs`, `remote_output.rs`) | Toast, not an inline banner. Accept (§10 Q5). |
| Clean tree empty state | BUILT | `render_empty_state` `git_panel.rs:8519` | none |
| Branch popup: search, new branch, recent/local/remote, delete, rename | BUILT | git picker popover `crates/git_ui/src/git_ui.rs:69-80` (34 rem); `branch_picker::DeleteBranch` (`branch_picker.rs:32-50`); `git::RenameBranch` (`git.rs` after `actions!`); JetBrains `cmd-~` → `git::Branch` (`jetbrains.json:15`) | Look differs (UI-02 owns the title-bar button). |
| Row actions: Compare with | BUILT | `git::CompareWithBranch` (`crates/git_ui/src/project_diff.rs:57`) | Not in a row submenu; reachable from the command palette. |
| Row actions: Merge into, Rebase onto, Checkout Tag or Revision | MISSING | `GitRepository` has no merge / rebase / checkout-revision method (trait `crates/git/src/repository.rs:800-1120`) | New `zenith_git` actions with their own picker (36.4, 36.5). A row submenu inside upstream's picker is UPSTREAM-HEAVY (3506-line `branch_picker.rs`). |
| Bottom Git window (branches + log) | PARTIAL | `GitGraph` center Item with search, refs, details (`crates/git_ui/src/git_graph.rs:4816`, action `git_graph::Open` `:585`); panel History tab `git_panel.rs:648-651` | Center tab instead of a bottom tool window. Bind ⌘9 to it (36.1, §10 Q4). |
| Status-bar branch ↑2 | OUT here | UI-05 | n/a |

## 3. Decisions

- **D1. Configure the upstream panel; do not fork it.** `git_panel.rs` is 18 816 lines and changes weekly. Zenith changes two defaults (`group_by` → `"staging"`, `commit_title_max_length` → 72) and adds keys. Rejected: Zenith section titles or a Stashes section (needs edits inside `git_panel.rs`).
- **D2. Before-commit checks run in the existing commit hold, and show in a dialog.** The panel already hands every commit to a Zenith hook (`git_panel.rs:4382`). A new crate `zenith_git_checks` takes over that hook: it runs the checks, shows a `DialogFrame` with one row per check (running / passed / warnings / failed), then hands over to the TODO check (`zenith_todo::hold_commit`), then resumes the commit. Rejected: drawing the checks inside the panel under the message (needs a render hook inside `render_footer`, `git_panel.rs:7395`, many lines in hot upstream code).
- **D3. A check is a task tagged `"before-commit"`.** Users already write `tasks.json`; tags exist (`crates/task/src/task_template.rs:65`). Zenith resolves worktree and global tasks (`Inventory::list_tasks`, `crates/project/src/task_inventory.rs:450`), keeps those with the tag, and runs each as a child process with captured output and exit code (not in a terminal). Exit 0 = passed, else failed. No check configured = no dialog (old behaviour). Rejected: hard-coding PHPCS / PHPStan / PHPUnit (PHP only; `zenith_inspections` already runs PHPCS/PHPStan on save).
- **D4. Checks only run in a trusted repository.** `Repository::is_trusted` (`crates/project/src/git_store.rs:6604`). Untrusted: the dialog shows one warning row "Checks skipped: this project is in Restricted Mode" and the Commit button. Reason: tasks come from the project's `.zed/tasks.json`.
- **D5. "Commit anyway" after a failure asks a second time** (`window.prompt`, warning level). The board's "recorded in the message trailer" is NOT built: the panel builds the message inside `commit_changes` (`git_panel.rs:4369`), after the hold, so the hold cannot change it without another upstream line (§10 Q6). `with_skip_trailer` is written and tested now so the follow-up is one line.
- **D6. Two new crates, not one.** `git_ui` must call the hold (so `git_ui` depends on it), while UI-37..40 need `git_ui` types (`GitBlameRenderer`, `CommitView`). One crate would make a cycle. `zenith_git_checks` depends on `zenith_todo`, `project`, `task`, `zenith_ui`; `zenith_git` depends on `git_ui`. `git_ui`'s dependency on `zenith_todo` moves to `zenith_git_checks` (same line count).
- **D7. `zenith_git::runner` is the only place Zenith starts `git`.** It runs inside `Repository::send_job` (`git_store.rs:7028`) so it queues behind the panel's own git jobs, uses the repo's git binary (`GitRepository::git_binary_path`, `repository.rs:3514`) and environment (`LocalRepositoryState.environment`, `git_store.rs:939`), and copies upstream's safety flags (`repository.rs:3828-3844`): always `-c core.fsmonitor=false`, `--no-pager`; when untrusted also `-c core.hooksPath=/dev/null`, `-c core.sshCommand=ssh`, `-c credential.helper=`, `-c protocol.ext.allow=never`, `-c diff.external=`. Remote projects: return an error "Not available for remote projects".
- **D8. Merge into / Rebase onto get a Zenith picker.** Actions `zenith_git::MergeBranch` and `zenith_git::RebaseOntoBranch` open a searchable list of `snapshot().branch_list` (`git_store.rs:783`) and run `git merge --no-edit <branch>` / `git rebase <branch>` with the runner. On conflict the error toast says "Merge stopped with conflicts" and UI-37's merge view takes over. `zenith_git::CheckoutRevision` opens a one-line prompt and runs `git checkout --detach <rev>` (rev validated: no leading `-`, no whitespace).
- **D9. The bottom Git window stays the upstream `GitGraph` tab**, opened by ⌘9 (JetBrains' Git window key, unbound in `jetbrains.json:161`).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Checks dialog frame | `zenith_ui::DialogFrame::new("before-commit-checks", "Before Commit Checks", &focus)` inside a `ModalView` (`crates/workspace/src/modal_layer.rs:49`) | UI-01 §4 `.modal` | width `T::W_DIALOG` 560 |
| Caps header "BEFORE COMMIT CHECKS" + "3 of 3 ran · 4.1 s" | `Label::new(..).size(LabelSize::Custom(T::FS_CAPS)).color(Color::Muted)` | `c.text_placeholder` | 11 px |
| Check row | `h_flex().h(T::H_ROW).gap_2()` icon + name `Label` (`T::FS_SMALL`, `c.text`) + detail (`c.text_muted`) + result `Label` | passed `s.success`; warnings `s.warning`; failed `s.error`; running `c.text_accent` + `zenith_ui::Spinner::new("Running")`; queued `c.text_placeholder` | row 24 px, icons 12 px (`IconSize::XSmall`) |
| Failure output box | `div().p_2().rounded(T::R_CTL).bg(s.error_background).font_buffer(cx)` with first 12 lines of output | text `s.error` | `T::FS_SMALL` |
| Progress bar | `zenith_ui::Progress::new("checks-progress", done / total, "Checks")` | UI-01 | 4 px |
| Buttons | `ZButton::secondary("cancel","Cancel").key_hint(..)`, `ZButton::danger("commit-anyway","Commit anyway…")`, `ZButton::primary("commit","Commit")` (only when no failure), `ZButton::secondary("show-problems","Show in Problems")` | UI-01 | `.large()` 32 px in the footer |
| Branch picker modal (Merge / Rebase) | `picker::Picker::uniform_list` (`crates/picker/src/picker.rs`) in a `ModalView`, pattern `crates/zenith_http/src/choice_picker.rs:1-60` | upstream picker look | 24 rem wide |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line (fork `CLAUDE.md`); add it if missing, never remove it. New crates: `script/new-crate <name>` (GPL-3.0-or-later, `[lib] path = "src/<name>.rs"`, no `mod.rs`).

### Chunk 36.1 — defaults and keys

- Goal: the panel groups Staged / Unstaged, warns past 72 characters, ⌘9 opens the Git log.
- Files: EDIT `assets/settings/default.json`, `assets/keymaps/zenith.json`.
- Steps:
  1. `assets/settings/default.json`: anchor `"group_by": "status",` (line 1157). Replace with:
     ```
         // Zenith: staged and unstaged sections, as in PhpStorm's Commit window.
         "group_by": "staging",
     ```
     Anchor `"commit_title_max_length": 0,` (line 1193). Replace with:
     ```
         // Zenith: warn past 72 characters, as in PhpStorm.
         "commit_title_max_length": 72,
     ```
     (Comment lines do not count as upstream code lines; the two value changes do.)
  2. `assets/keymaps/zenith.json`: inside the first `"context": "Workspace"` block (line 4), after the `"secondary-shift-a"` line, add:
     ```
           // Git log (PhpStorm ⌘9 opens the Git tool window).
           "secondary-9": "git_graph::Open",
     ```
- Tests: no new test. Changed `default.json` ⇒ run the git_ui tests: `cargo nextest run -p git_ui`. If a test fails because it assumes `group_by: "status"`, STOP and report the test names (do not edit upstream tests; the owner decides, §10 Q1).
- Gate: preamble; `cargo nextest run -p git_ui -p settings`.
- Commit: `feat(zed-kit): git panel groups staged changes and warns past 72 characters`
- Done when: a repo with one staged and one modified file shows sections "Staged" and "Unstaged"; a 73-character subject shows upstream's warning; ⌘9 opens the "Git Graph" tab.

### Chunk 36.2 — `zenith_git_checks`: hold, task lookup, runner (no UI yet)

- Goal: commits pass through `zenith_git_checks::hold_commit`; checks run and a failure blocks the commit with a plain prompt (36.3 replaces the prompt with the dialog).
- Files: NEW `crates/zenith_git_checks/Cargo.toml`, `crates/zenith_git_checks/src/zenith_git_checks.rs`, `crates/zenith_git_checks/src/checks.rs`; EDIT root `Cargo.toml` (+2), `crates/git_ui/Cargo.toml` (1 changed), `crates/git_ui/src/git_panel.rs` (1 changed), `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`.
- Steps:
  1. `script/new-crate zenith_git_checks`. Root `Cargo.toml`: add `"crates/zenith_git_checks",` after `"crates/zenith_folds",` in `members` (sorted), and `zenith_git_checks = { path = "crates/zenith_git_checks" }` after the `zenith_folds = ...` line in `[workspace.dependencies]`.
  2. `crates/zenith_git_checks/Cargo.toml` `[dependencies]`: `anyhow`, `futures`, `gpui`, `log`, `project`, `settings`, `task`, `ui`, `util`, `workspace`, `zenith_todo`, `zenith_ui` (all `.workspace = true`). `[dev-dependencies]`: `gpui = { workspace = true, features = ["test-support"] }`, `project = { workspace = true, features = ["test-support"] }`, `settings = { workspace = true, features = ["test-support"] }`, `serde_json.workspace = true`, `fs = { workspace = true, features = ["test-support"] }`.
  3. `checks.rs` (pure parts, unit-tested):
     ```rust
     pub const TAG: &str = "before-commit";

     #[derive(Clone, Debug, PartialEq, Eq)]
     pub enum CheckState { Queued, Running, Passed, Warnings(u32), Failed { output: String }, Skipped(&'static str) }

     #[derive(Clone, Debug)]
     pub struct Check { pub label: String, pub command: String, pub args: Vec<String>, pub cwd: std::path::PathBuf, pub env: std::collections::HashMap<String, String>, pub state: CheckState }

     /// Exit code 0 = passed; a line starting with "warning" (any case) in stdout counts as a warning.
     pub fn state_from_output(code: Option<i32>, stdout: &str, stderr: &str) -> CheckState { /* … */ }

     /// "Checks-Skipped: PHPStan, PHPUnit" appended after one blank line.
     pub fn with_skip_trailer(message: &str, failed: &[&str]) -> String { /* … */ }
     ```
     Cap stored output at 64 KiB (keep the tail): a failing check can print megabytes.
  4. Task lookup in `zenith_git_checks.rs` (`fn checks_for(repo, workspace, cx) -> Task<Vec<Check>>`): get `project.task_store().read(cx).task_inventory()` (same call as `crates/git_ui/src/commit_context_menu.rs:241-244`); worktree = the project worktree whose `abs_path()` equals `repo.read(cx).work_directory_abs_path` (else `None`); `inventory.read(cx).list_tasks(None, None, worktree, cx)` (`task_inventory.rs:450`); keep templates with `template.tags.iter().any(|t| t == TAG)`; resolve each with `template.resolve_task("before-commit", &TaskContext { cwd: Some(repo_dir.clone()), ..Default::default() })` (`task_template.rs:162`); map `ResolvedTask.resolved` (`crates/task/src/task.rs:128`, fields `label`, `command`, `args`, `cwd`, `env` at `task.rs:41-58`) into `Check`.
  5. Runner: `async fn run_check(check: &Check) -> CheckState` on `cx.background_spawn`. Build `util::command::new_command("/bin/sh")` (`crates/util/src/command.rs:16`) with args `["-c", &line]`, where `line` = `command` followed by each arg quoted with `shlex::try_quote` (workspace dep `shlex`, root `Cargo.toml:977`; add `shlex.workspace = true`). `current_dir(cwd)`, `envs(env)`, `stdin(Stdio::null())`, `kill_on_drop(true)`, then `.output().await`. Wrap in a 10-minute timeout (`futures::select` with `cx.background_executor().timer(Duration::from_secs(600))`) ⇒ on timeout `Failed { output: "Timed out after 10 minutes" }`. Run checks one after another (board shows "queued").
  6. `hold_commit` (same signature as `zenith_todo::hold_commit`, `zenith_todo.rs:1427-1433`):
     ```rust
     thread_local! { static CONFIRMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

     pub fn hold_commit(
         repository: &Entity<Repository>,
         staged: bool,
         window: &mut Window,
         cx: &mut App,
         resume: impl FnOnce(&mut Window, &mut App) + 'static,
     ) -> bool {
         if CONFIRMED.get() || !cx.has_global::<Installed>() {
             return zenith_todo::hold_commit(repository, staged, window, cx, resume);
         }
         // spawn: collect checks; none ⇒ hand to the TODO hold; else run them,
         // all passed ⇒ hand to the TODO hold; any failed ⇒ prompt (36.3: dialog).
         // "Hand to the TODO hold" = call `continue_commit(repository, staged, window, cx, resume)`.
         true
     }

     type Resume = Box<dyn FnOnce(&mut Window, &mut App)>;

     /// Checks are done: let the TODO hold look at the commit, then commit.
     fn continue_commit(repository: &Entity<Repository>, staged: bool, window: &mut Window, cx: &mut App, resume: Resume) {
         let slot = std::rc::Rc::new(std::cell::RefCell::new(Some(resume)));
         let for_todo = slot.clone();
         let held = zenith_todo::hold_commit(repository, staged, window, cx, move |window, cx| {
             if let Some(resume) = for_todo.borrow_mut().take() {
                 CONFIRMED.set(true);
                 resume(window, cx);
                 CONFIRMED.set(false);
             }
         });
         if !held {
             // The TODO hold did not take the commit (feature off or nothing to check): commit now.
             if let Some(resume) = slot.borrow_mut().take() {
                 CONFIRMED.set(true);
                 resume(window, cx);
                 CONFIRMED.set(false);
             }
         }
     }
     ```
     When no checks are configured, `hold_commit` must return exactly what `zenith_todo::hold_commit` returns (no behaviour change): call it directly with the caller's `resume` and return its result, before spawning anything.
     `struct Installed; impl gpui::Global for Installed {}`; `pub fn init(cx: &mut App) { cx.set_global(Installed); }` (pattern `zenith_todo.rs:126-132`).
  7. Upstream hook: `crates/git_ui/src/git_panel.rs` anchor `if zenith_todo::hold_commit(&active_repository, staged, window, cx, resume) {` → replace `zenith_todo::hold_commit` with `zenith_git_checks::hold_commit` (one line changed). `crates/git_ui/Cargo.toml` line 79 `zenith_todo.workspace = true` → `zenith_git_checks.workspace = true` (check first: `rg "zenith_todo" crates/git_ui/src` must show only that call).
  8. Umbrella: `crates/zenith/Cargo.toml` add feature `git = ["dep:zenith_git_checks"]` to `[features]` and to `default`; dependency `zenith_git_checks = { workspace = true, optional = true }`. `crates/zenith/src/zenith.rs` after the `zenith_todo::init(cx);` block: `#[cfg(feature = "git")] zenith_git_checks::init(cx);`.
- Tests (`crates/zenith_git_checks/src/checks.rs` `#[cfg(test)]`, plain `#[test]`):
  - `state_from_output_zero_is_passed`: `(Some(0), "", "")` → `Passed`.
  - `state_from_output_nonzero_is_failed`: `(Some(1), "x", "boom")` → `Failed { output }` with `output.contains("boom")`.
  - `state_from_output_counts_warnings`: `(Some(0), "Warning: a\nwarning: b\n", "")` → `Warnings(2)`.
  - `skip_trailer_appends_after_blank_line`: `with_skip_trailer("Fix totals", &["PHPStan"])` == `"Fix totals\n\nChecks-Skipped: PHPStan"`.
  - `output_is_capped`: 100 000-byte stderr → output length ≤ 65 536 and ends with the last byte of the input.
  - `#[gpui::test] async fn checks_from_tagged_tasks(cx)`: FakeFs project with `.zed/tasks.json` containing two tasks, one with `"tags": ["before-commit"]`; `checks_for` returns exactly one `Check` with that label. Settings init per ERRATA 1: `let store = SettingsStore::test(cx); cx.set_global(store);`.
  - `#[gpui::test] async fn no_checks_keeps_old_behaviour(cx)`: without `Installed` global, `hold_commit` returns the same value as `zenith_todo::hold_commit` (false when TODO is not installed) and calls `resume` zero times.
- Gate: preamble; `cargo nextest run -p zenith_git_checks -p git_ui -p zenith_todo` ; `cargo clippy -p zenith_git_checks --tests -- -D warnings`.
- Commit: `feat(zenith_git_checks): run before-commit tasks in the git panel's commit hold`
- Done when: with a task `{"label":"fail","command":"false","tags":["before-commit"]}` in `.zed/tasks.json`, Commit shows a prompt "Before-commit check failed: fail" with "Commit Anyway" / "Cancel"; with `"command":"true"` the commit goes through.

### Chunk 36.3 — checks dialog

- Goal: the board's checks rows and states in a dialog.
- Files: NEW `crates/zenith_git_checks/src/dialog.rs`; EDIT `zenith_git_checks.rs` (replace the prompt from 36.2), `assets/keymaps/zenith.json`.
- Steps:
  1. `pub struct ChecksDialog { checks: Vec<Check>, started: Instant, focus_handle: FocusHandle, run: Option<Task<()>>, on_commit: Option<Box<dyn FnOnce(&mut Window, &mut App)>> }`. `impl ModalView for ChecksDialog {}` + `EventEmitter<DismissEvent>` + `Focusable` (pattern `crates/zenith_local_history/src/recover.rs:427`). Open with `workspace.toggle_modal(window, cx, |window, cx| ChecksDialog::new(..))` (`Workspace::for_window`, as `zenith_todo.rs:1498`).
  2. The dialog owns the run: `self.run = Some(cx.spawn_in(window, async move |this, cx| { for i in 0..n { set Running; let state = run_check(..).await; this.update(cx, |d, cx| { d.checks[i].state = state; cx.notify() }) } }))`. Dropping the dialog drops the Task and kills the child (`kill_on_drop`). Cancel (Esc, `menu::Cancel`) dismisses: the commit does not happen.
  3. Render with `DialogFrame` (UI-01 1.6): header title "Before Commit Checks", body = caps line `format!("{done} of {total} ran · {secs:.1} s")` + rows (§4) + `Progress` while running; failure box for the first failed check. Footer buttons:
     - while running: `ZButton::secondary("committing","Committing after checks…").disabled(true)` and `ZButton::secondary("cancel","Cancel")`;
     - all passed or warnings only: the dialog closes itself and calls `on_commit` (no click needed; board card 2 "Committing after checks…");
     - any failed: `ZButton::secondary("show-problems","Show in Problems")` (dispatches `zenith_problems::ToggleFocus` by name with `cx.build_action("zenith_problems::ToggleFocus", None)`; hide the button if that returns `Err`), `ZButton::danger("commit-anyway","Commit anyway…")`.
  4. "Commit anyway…": `window.prompt(PromptLevel::Warning, "Commit with failed checks?", Some("The commit message gets a Checks-Skipped trailer."), &["Commit Anyway", "Cancel"], cx)`; answer 0 ⇒ call `on_commit`.
  5. No trailer (D5): the prompt detail text is "The skipped checks are not recorded in the commit message." `on_commit` therefore takes no message: change its type to `Box<dyn FnOnce(&mut Window, &mut App)>` and pass `continue_commit(..)` from 36.2. Do not add an upstream line.
  6. Keys: `assets/keymaps/zenith.json` new block `{ "context": "ZenithChecksDialog", "bindings": { "escape": "menu::Cancel" } }`; dialog root `.key_context("ZenithChecksDialog")` and the `DialogFrame` focus cycling (UI-01 D6; ERRATA 4).
- Tests (`#[gpui::test]`, `VisualTestContext`):
  - `dialog_shows_running_then_passed`: one check `true` → after `cx.run_until_parked()`, `on_commit` called once, dialog dismissed.
  - `failed_check_blocks_commit`: one check `false` → `on_commit` not called; dialog still open; contains a row in state `Failed`.
  - `cancel_kills_run`: check `sleep 30`; dispatch `menu::Cancel` → dialog gone, `on_commit` not called, the run `Task` dropped (assert `dialog.run.is_none()` before drop via a test hook, or that `cx.run_until_parked()` returns).
  - `commit_anyway_needs_confirm`: failed check; click "commit-anyway"; `cx.simulate_prompt_answer("Cancel")` → no commit; again with `"Commit Anyway"` → `on_commit` called once.
  - `untrusted_repo_skips_checks`: repository not trusted → one row `Skipped(..)`, commit continues.
- Gate: preamble; `cargo nextest run -p zenith_git_checks` ; `cargo clippy -p zenith_git_checks --tests -- -D warnings`.
- Reviewers: security (process spawn from project config, trust gate), accessibility (dialog).
- Commit: `feat(zenith_git_checks): checks dialog with running, failed and commit-anyway states`
- Done when: board cards 2 and 3 are reproducible with tasks `sleep 3` and `false`.

### Chunk 36.4 — `zenith_git` crate and the git runner

- Goal: one safe way for Zenith to run `git` in a repository (used by 36.5, UI-37, UI-38, UI-40).
- Files: NEW `crates/zenith_git/Cargo.toml`, `crates/zenith_git/src/zenith_git.rs`, `crates/zenith_git/src/runner.rs`; EDIT root `Cargo.toml` (+2), `crates/zenith/Cargo.toml` (feature `git` gains `"dep:zenith_git"`), `crates/zenith/src/zenith.rs` (+1 line under the same `cfg`).
- Steps:
  1. `script/new-crate zenith_git`; root `Cargo.toml` `members` + `[workspace.dependencies]` lines as in 36.2. Deps: `anyhow`, `collections`, `editor`, `futures`, `git`, `git_ui`, `gpui`, `language`, `log`, `picker`, `project`, `settings`, `ui`, `util`, `workspace`, `zenith_ui`, `menu`. Dev-deps as 36.2 plus `git = { workspace = true, features = ["test-support"] }`, `tempfile.workspace = true`.
  2. `runner.rs`:
     ```rust
     pub struct GitOutput { pub status: Option<i32>, pub stdout: String, pub stderr: String }

     /// Builds the argument list: safety flags first, then `args`.
     pub fn git_args(trusted: bool, args: &[&str]) -> Vec<String> {
         let mut out: Vec<String> = ["-c", "core.fsmonitor=false", "--no-pager"].map(String::from).to_vec();
         if !trusted {
             for kv in ["core.hooksPath=/dev/null", "core.sshCommand=ssh", "credential.helper=", "protocol.ext.allow=never", "diff.external="] {
                 out.push("-c".into());
                 out.push(kv.into());
             }
         }
         out.extend(args.iter().map(|a| a.to_string()));
         out
     }

     /// Runs `git <args>` in the repository's work directory, queued with the panel's git jobs.
     pub fn run_git(
         repo: &Entity<Repository>,
         args: Vec<String>,
         extra_env: Vec<(String, String)>,
         cx: &mut App,
     ) -> Task<anyhow::Result<GitOutput>>
     ```
     Body: `let trusted = repo.read(cx).is_trusted(); let dir = repo.read(cx).work_directory_abs_path.to_path_buf();` then `let rx = repo.update(cx, |repo, _| repo.send_job("zenith git", None, move |state, _cx| async move { match state { RepositoryState::Local(LocalRepositoryState { backend, environment, .. }) => { let git = backend.git_binary_path().context("git binary not found")?; let out = util::command::new_command(git).current_dir(&dir).envs(environment.iter()).envs(extra_env).args(git_args(trusted, &args)).stdin(Stdio::null()).output().await?; Ok(GitOutput { .. }) } RepositoryState::Remote(..) => anyhow::bail!("Not available for remote projects"), } }));` and `cx.background_spawn(async move { rx.await? })`. APIs: `send_job` `git_store.rs:7028`, `RepositoryState` `:992`, `LocalRepositoryState` `:936-940`, `git_binary_path` `repository.rs:3514`, `is_trusted` `git_store.rs:6604`.
     Every caller passes user-chosen refs after a `--end-of-options` argument where git supports it (`merge`, `rebase`, `checkout`, `cherry-pick`, `revert`) so a ref starting with `-` is never read as an option.
  3. `zenith_git.rs`: `pub mod runner; pub fn init(cx: &mut App) {}` (actions come in 36.5).
- Tests (`runner.rs`):
  - `git_args_trusted_has_no_hook_override`: `git_args(true, &["status"])` == `["-c","core.fsmonitor=false","--no-pager","status"]`.
  - `git_args_untrusted_disables_hooks`: contains the pair `"-c","core.hooksPath=/dev/null"` before `"status"`.
  - `#[gpui::test] async fn runs_in_a_real_repo(cx)`: `tempfile::tempdir()`, `git init` via `std::process::Command` (tests may use std), open it as a project with `RealFs`, take the repository from `project.git_store()`, `run_git(.., vec!["rev-parse".into(), "--is-inside-work-tree".into()], ..)` → stdout `"true\n"`. If the RealFs project setup is not available in tests, use `Project::test(fs, [path], cx)` with `fs::RealFs` (pattern: `rg "RealFs::new" crates/git_ui/src` and copy its setup).
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: security (argument handling, untrusted repos).
- Commit: `feat(zenith_git): queued git runner with upstream's safety flags`
- Done when: tests pass; `rg "new_command\(" crates/zenith_git/src` shows only `runner.rs`.

### Chunk 36.5 — Merge into, Rebase onto, Checkout revision

- Goal: board row actions that upstream lacks.
- Files: NEW `crates/zenith_git/src/branch_actions.rs`, `crates/zenith_git/src/branch_list.rs`; EDIT `zenith_git.rs`, `crates/zenith_menus/src/bar_items.rs` (Git menu rows, fork file).
- Steps:
  1. Actions in `zenith_git.rs`:
     ```rust
     actions!(zenith_git, [
         /// Merges a branch you pick into the current branch.
         MergeBranch,
         /// Rebases the current branch onto a branch you pick.
         RebaseOntoBranch,
         /// Checks out a tag, commit or other revision (detached HEAD).
         CheckoutRevision,
     ]);
     ```
     Register in `init` with `cx.observe_new(|workspace: &mut Workspace, _, _| { workspace.register_action(..) }).detach()` (pattern `zenith_local_history/src/history_view.rs:45-52`).
  2. `branch_list.rs`: `BranchList` modal = copy of `crates/zenith_http/src/choice_picker.rs` (whole file) with `Picker::uniform_list` instead of `nonsearchable_uniform_list`, items = `repo.read(cx).snapshot().branch_list` names except the current branch (`Branch::name()` `repository.rs:250`, `is_head`), filter = case-insensitive `contains` on the query (`PickerDelegate::update_matches`). Placeholder "Merge into <current>…" / "Rebase <current> onto…".
  3. `branch_actions.rs`: on choose ⇒ `runner::run_git(&repo, vec!["merge".into(), "--no-edit".into(), "--end-of-options".into(), name], vec![], cx)` or `vec!["rebase", "--end-of-options", name]`. Result: status 0 ⇒ toast "Merged <name> into <current>" (`workspace.show_toast(Toast::new(NotificationId::unique::<MergeBranch>(), msg).autohide(), cx)`; `Workspace::show_toast` `crates/workspace/src/notifications.rs:163`, `Toast::new` / `.on_click` / `.autohide` `crates/workspace/src/workspace.rs:743-761`); non-zero and `stdout`/`stderr` contains "CONFLICT" ⇒ toast "Stopped with conflicts. Resolve them in the Git panel." (UI-37 adds an "Open Merge View" action button to this toast); other non-zero ⇒ error toast with the first 5 lines of stderr.
  4. `CheckoutRevision`: one-line prompt modal (copy `RenameModal` from `crates/zenith_scratches/src/zenith_scratches.rs:1242`) with placeholder "Tag, branch or commit". Validate: non-empty, no whitespace, does not start with `-`; else inline error "Not a revision". Run `["checkout", "--detach", "--end-of-options", rev]`. Uncommitted changes that would be overwritten make git fail: show its stderr.
  5. Menu: `crates/zenith_menus/src/bar_items.rs` `fn git()` (line 101), inside `Menu("Branches", vec![...])` after `("Compare with Default Branch", "git::DiffBranch"),` add:
     ```rust
                     ("Merge into Current…", "zenith_git::MergeBranch"),
                     ("Rebase Current onto…", "zenith_git::RebaseOntoBranch"),
                     ("Checkout Tag or Revision…", "zenith_git::CheckoutRevision"),
     ```
     Items resolve by name (`resolve`, `bar_items.rs:200-203`), so a build without the `git` feature drops them. Run the menus tests.
- Tests (`#[gpui::test]`, temp repo via `std::process::Command` git: `init`, commit on `main`, branch `feature` with one commit):
  - `merge_branch_fast_forwards`: from `main`, merge `feature` → `git rev-parse HEAD` equals feature's sha.
  - `merge_conflict_reports_conflict`: both branches edit line 1 of `a.txt` → result non-zero, the classifier returns `Outcome::Conflict`.
  - `rebase_onto_moves_branch`: from `feature`, rebase onto `main` (with a new commit on main) → `git merge-base --is-ancestor main HEAD` exit 0.
  - `checkout_revision_rejects_option_like_input`: `validate_rev("-x")` is `Err`, `validate_rev("v2.4.0-rc1")` is `Ok`.
  - `untrusted_merge_skips_hooks`: repo with `.git/hooks/pre-merge-commit` that writes a file; untrusted run → file absent.
- Gate: preamble; `cargo nextest run -p zenith_git -p zenith_menus` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: security, accessibility (modal), code-reviewer.
- Commit: `feat(zenith_git): merge, rebase onto and checkout revision actions`
- Done when: command palette "zenith git: merge branch" lists branches, merging works, a conflict shows the toast.

## 6. Upstream hooks

| File | Anchor line | Change | Why it cannot live in a zenith crate |
|---|---|---|---|
| `Cargo.toml` (root) | `"crates/zenith_folds",` | + `"crates/zenith_git",` + `"crates/zenith_git_checks",` | workspace `members` are explicit |
| `Cargo.toml` (root) | `zenith_folds = { path = "crates/zenith_folds" }` | + 2 `[workspace.dependencies]` lines | same |
| `crates/git_ui/Cargo.toml` | `zenith_todo.workspace = true` | → `zenith_git_checks.workspace = true` | the panel calls the hold |
| `crates/git_ui/src/git_panel.rs` | `if zenith_todo::hold_commit(&active_repository, staged, window, cx, resume) {` | `zenith_todo::` → `zenith_git_checks::` | existing hook, now chained |
| `assets/settings/default.json` | `"group_by": "status",` / `"commit_title_max_length": 0,` | values → `"staging"` / `72` | defaults live here |

Total: 7 lines (4 new, 3 changed).

## 7. Visual acceptance

Owner ticks on a screenshot of `cargo run` against board 37:
- [ ] Git panel docked left; sections "Staged" and "Unstaged" (board says "Staged Changes" / "Changes": known, Q2).
- [ ] Subject over 72 characters shows the warning.
- [ ] With 3 `before-commit` tasks, Commit opens the checks dialog: caps line "N of 3 ran · x.x s", rows 24 px, passed green (`s.success`), warnings amber (`s.warning`), failed red text (`s.error`) with a red-tinted output box, running rows with a 14 px blue spinner, queued rows grey.
- [ ] Failed: footer "Show in Problems", danger "Commit anyway…" (red 1 px border `s.error_border`); second confirm appears.
- [ ] Untrusted project: one warning row "Checks skipped…".
- [ ] ⌘9 opens the Git Graph tab.
- [ ] Command palette: "zenith git: merge branch", "rebase onto branch", "checkout revision" work; Git › Branches menu shows "Merge into Current…", "Rebase Current onto…", "Checkout Tag or Revision…".
- [ ] Keyboard walk in the checks dialog: Tab cycles buttons with a 2 px `--accent` ring; Esc cancels; focus returns to the commit editor.

## 8. Risks and pitfalls

- **Re-entrant hold loop.** `resume` calls `commit_changes`, which calls the hold again. Only the `CONFIRMED` flag around `resume` stops a second check run. Test `no_checks_keeps_old_behaviour` plus a test that a passing run calls `resume` exactly once.
- **Dropped Task = cancelled check.** Keep the run `Task` in the dialog field; never `let _ = cx.spawn(..)`.
- **Blocking the main thread.** Process output must be awaited on `background_spawn`, never with `std::process::Command::output()` on the main thread (tests may use std).
- **Shell injection.** The task command is trusted user config, but its args are quoted with `shlex::try_quote`; never `format!` args unquoted.
- **Untrusted repo hooks.** `git merge` / `git rebase` run hooks; `git_args(trusted=false, ..)` must be used. Test `untrusted_merge_skips_hooks` guards it.
- **Dependency cycle.** `zenith_git_checks` must never depend on `git_ui` or `zenith_git`.
- **default.json change breaks upstream tests** (36.1). Stop and report; do not edit upstream tests.
- **Weak-model trap:** putting checks UI inside `git_panel.rs`. Forbidden (D2).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/36-git-panel-and-commit.
Follow ONLY this plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-36-git-panel-and-commit.md
and the patterns in ERRATA-UI-00-01.md in the same folder. Do chunk 36.1 now; repeat for 36.2 … 36.5 in order, one commit each.
Fork rules:
- New code goes in crates/zenith_* (GPL-3.0-or-later). Upstream files: only the lines in §6 of the plan.
- Never edit upstream default keymaps; add keys to assets/keymaps/zenith.json.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Changing assets/settings/default.json means running the touched crates' tests.
- Conventional commits only (feat(zenith_git): …).
Gates (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  the chunk's cargo nextest and cargo clippy lines
If an API in the plan does not compile, STOP and report the error and the file:line; do not guess another API.
Never push. Never edit upstream files beyond §6. Never delete, skip or weaken a test. A test that hangs counts as failed.
Report: files changed, each gate command with its exit code, upstream lines touched (git diff --numstat develop...HEAD -- . ':!crates/zenith*' ':!assets/keymaps/zenith.json'), screenshots the owner must take (§7).
```

## 10. Open questions for the owner

1. If `group_by: "staging"` breaks upstream `git_ui` tests, may the builder set the value explicitly in those tests (upstream test edits), or keep `"status"`? Recommendation: keep `"status"` if more than 3 tests break.
2. Section titles "Staged Changes" / "Changes" / "Unversioned Files" and a Stashes section need edits inside `git_panel.rs` (titles `:825-829`, grouping `:2206-2220`). Accept upstream's "Staged" / "Unstaged" / "Untracked"? Recommendation: accept.
3. "Commit and Push…": build it (needs one upstream line in `commit_changes` to signal success, or a 60 s HEAD-change watcher) or use Commit then ⌘⇧K? Recommendation: use Commit then ⌘⇧K for now.
4. Bottom Git tool window vs the upstream Git Graph tab on ⌘9? Recommendation: tab; revisit after UI-03 (rails / tool windows).
5. Push rejected as an inline banner with "Pull (rebase)" / "Force push with lease…" (board card 4) or upstream's error toast? Recommendation: toast now.
6. Record "Commit anyway" as a `Checks-Skipped:` trailer? Needs one more upstream line in `commit_changes` (`git_panel.rs:4369`). Recommendation: yes, as a follow-up chunk with its own review.
7. Shortcuts: ⌘T for Pull clashes with JetBrains `workspace::NewTerminal` (`jetbrains.json:196`); ⌥⌘↩ for Commit and Push; ⌘N for New Branch in the popup. Recommendation: none bound until confirmed; ⌘9 bound (36.1).
8. Default check tasks for PHP projects (PHPCS, PHPStan, PHPUnit) shipped by Zenith, or user-written only? Recommendation: user-written; document three sample tasks in the Zenith docs.
