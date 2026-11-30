# UI-38 — Interactive rebase

| | |
|---|---|
| Boards | v3 `g6-vcs/39-interactive-rebase.html` (+ `.png`), `g6-vcs/NOTES.md` |
| Feature plan | project-docs/plan/10-git-merge-rebase.md (milestone 5: rebase editor) |
| Depends on | UI-00 0.1, UI-01 1.1-1.6 (`DialogFrame`, `ZButton`, `Badge`, `TextField`, `ZCheckbox`, `KeyCaps`), **UI-36 36.4** (`zenith_git::runner`), **UI-37 37.2** (merge view for "Resolve Conflicts…") |
| Tier | T2 (rewrites history; runs `git rebase` with a generated todo and `exec` lines; parses git state files) |
| Size | L, 5 chunks, about 16 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_git`: modules `rebase_model`, `rebase_run`, `rebase_dialog`, `rebase_status` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Colours per UI-00. ERRATA-UI-00-01.md patterns apply.

## 1. Target (what the board shows)

- **Modal** over a dimmed window (`--scrim`), about 1260 × 742, radius 12, `T::shadow_dialog_lg()`. Header 56 px: git icon, "Interactive Rebase" (14 px semibold), sub "feat/checkout-v2 onto origin/main · 9 commits" (12 px `--text-3`), ✕.
- **Toolbar** 44 px: "Onto" + select "origin/main f03d9b2 ▾"; ↑ ↓ move buttons; action buttons with key caps "✓ Pick P", "✎ Reword R", "○ Edit E", "Squash S", "Fixup F", "Drop D"; checkbox "Autosquash fixup!" (on).
- **Todo table** (left, ≈ 800 px): caps header 30 px "ACTION · COMMIT · MESSAGE · AUTHOR · AGE". Rows 40 px (`.todo`, radius 6, margin 0 8): grip ⠿, action select 92 × 24 (`.act`; colours: pick `--text`, reword `--accent-text` + border `rgba(83,138,249,.5)`, edit `--warn-soft` + amber border, squash / fixup `--ok` + green border, drop `--err-soft` + red border), short hash mono `--text-3`, message, author, age. Selected row `--sel`. Reword row opens an inline field below: label "New message · ⌘↩ to confirm", 32 px input with focus ring. Dragged row floats with badge "Move to position 5" and a 2 px `--accent` drop line. Dropped row: struck-through message + pill "dropped" (red). Edit row: pill "stops" (amber).
- **Keyboard legend card**: "Keyboard · ↑↓ select · ⌥↑ ⌥↓ move · P R E S F D set action · Space cycles pick/drop · ⌘↩ start · ⎋ cancel. Oldest commit is first, as in git."
- **Preview** (right, ≈ 450 px): caps "RESULTING COMMITS · 6" + "preview, nothing rewritten yet"; timeline nodes (12 px `--accent` dot, 2 px line); each: subject, sub line "b13e67a · unchanged" / "7be02d1 + fixup 0d93be8" / "e51b7c4 + squash 5fa0c21 · message reworded"; badges "reworded" (info), "edit stop" (warn). Bottom card "Dropped · 1  3c18a90 debug: dump cart totals".
- **Footer** 52 px: "9 commits → 6 · 1 dropped · 1 stop for edit · rewrites history of feat/checkout-v2 (not pushed)", "Cancel ⎋", primary "Start Rebasing ⌘↩".
- State cards: (1) **Stopped on a conflict**, badge "REBASING 4/9 · paused": warning banner "Rebase stopped at step 4 of 9. Applying e51b7c4 … conflicts in 2 files."; step list ✓ 1/9 … ⚠ 4/9 (this commit), ◷ 5/9; conflicted file row "OrderTest.php tests/Feature 2 hunks"; buttons primary "Resolve Conflicts…", "Continue ⌘↩" (disabled look), "Skip Commit", danger "Abort Rebase". (2) **Invalid todo**, badge "cannot start": first row "fixup b13e67a" outlined red; error "The first commit cannot be squash or fixup: there is nothing before it to fold into."; "Start Rebasing" disabled with lock. (3) **Stopped for edit**, badge "REBASING 9/9 · edit": text "Stopped after applying a41c9e0 "Round totals per line…". Amend the commit, stage files, then continue."; "Amend commit… ⌘K" field; primary "Continue ⌘↩", danger "Abort Rebase"; "Status bar and title bar keep a REBASING n/9 chip while paused."

NOTES.md assumptions (§10): oldest-first order (as git); Autosquash toggle and keys P R E S F D are assumed; modal chosen over a center Item.

## 2. Today (verified in code)

| Board element | Status | Where | Gap |
|---|---|---|---|
| Interactive rebase anything | MISSING | `GitRepository` trait has no rebase (`crates/git/src/repository.rs:800-1120`); only `pull --rebase` (`repository.rs:2918-2940`, `git_store.rs:9140`) | All new. |
| Rebase state detection | PARTIAL | constants `REBASE_MERGE_DIR` / `REBASE_APPLY_DIR` (`crates/git/src/git.rs:29-30`); `REBASE_HEAD` read per conflicted path (`crates/project/src/git_store.rs:6565`) | Zenith reads `rebase-merge/msgnum`, `end`, `done`, `git-rebase-todo` itself (D4). |
| Commit list data | PARTIAL | git graph loads history (`crates/git_ui/src/git_graph.rs`) but not for a range; `Repository::show` per commit (`git_store.rs:7354`) | One `git log` through the runner (D3). |
| Merge view for conflicts during rebase | depends | UI-37 `zenith_git::OpenMergeView` | reused |
| Status-bar chip "REBASING n/m" | MISSING | status item API `StatusBar::add_left_item` (`crates/workspace/src/status_bar.rs:355`), fork precedent `crates/zenith_agent_review/src/status.rs:20-40` | New item (38.5). Title-bar chip: OUT (UI-02 owns the title bar; §10 Q4). |
| Drag to reorder | MISSING | GPUI `on_drag` (`crates/gpui/src/elements/div.rs:639`), `on_drop` (`:592`), `drag_over`; fork precedent `crates/zenith_rails/src/zenith_rails.rs:137-157` | New (38.4). |

## 3. Decisions

- **D1. Zenith writes the whole todo; git only executes it.** Start runs `git rebase -i --end-of-options <onto-sha>` with `GIT_SEQUENCE_EDITOR` = `cp <quoted todo file>` (git runs the editor through the shell with the todo path appended) and `GIT_EDITOR=true` (squash messages are accepted as git combines them). No helper binary, no socket, no IDE server. Rejected: plan 10's `GIT_SEQUENCE_EDITOR` helper that calls back into Zenith (needs plan 06's server; far more moving parts).
- **D2. Reword = `pick` + `exec`.** A reworded commit becomes `pick <sha>` then `exec git commit --amend --only -F <quoted message file>`. Message files live in the same temp dir as the todo. Rejected: `reword` with a scripted `GIT_EDITOR` (one editor command for many rewords needs a script that matches commits; fragile).
- **D3. Commits come from one `git log`** through the runner: `["log", "--reverse", "--format=%H%x00%h%x00%an%x00%at%x00%s", "--end-of-options", "<onto>..HEAD"]`. Merge commits in the range: refuse before opening ("This range has merge commits. Interactive rebase of merges is not supported yet.") using `["rev-list", "--merges", "--count", "<onto>..HEAD"]`. Rejected: `--rebase-merges` todo (labels/resets; much more UI).
- **D4. Paused state comes from files in `<git dir>/rebase-merge/`**: `msgnum` (current step), `end` (total), `done` (applied lines), `git-rebase-todo` (remaining), `stopped-sha` (when present). Git dir = `RepositorySnapshot.repository_dir_abs_path` (`git_store.rs:773`). Read with the project `Fs` on the background executor. The status item polls only on `RepositoryEvent::HeadChanged` / `StatusesChanged` (`git_store.rs:1022-1031`), never on a timer.
- **D5. Autosquash is done by Zenith when building the list** (move `fixup! X` / `squash! X` rows after the newest earlier row whose subject is X and set their action). The checkbox re-runs it on the original order. Git's `--autosquash` is not passed (the todo is already final).
- **D6. Validation blocks Start**: first non-drop row is squash or fixup ⇒ error (board card 2); all rows dropped ⇒ "Nothing left to rebase."; reword with an empty message ⇒ "The new message is empty." Each error outlines the row with `s.error_border`.
- **D7. Entry point:** action `zenith_git::InteractiveRebase` (palette, Git menu "Interactive Rebase…"). Onto default = the branch's upstream (`Branch.upstream`, `crates/git/src/repository.rs:238`), else `snapshot().remote_default_branch` (`git_store.rs:785`); the "Onto" select lists `branch_list` names (UI-36's `BranchList` modal).
- **D8. Modal, not an Item** (NOTES). Hosted by `ModalView` with `fade_out_background` (`crates/workspace/src/modal_layer.rs:58`) for the scrim. Width: `min(1260 px, viewport − 32)`.
- **D9. Warn when history was pushed:** `["merge-base", "--is-ancestor", "<oldest sha>", "@{upstream}"]` exit 0 ⇒ footer says "(already pushed: you will need Force Push with lease)" in `s.warning`; else "(not pushed)".

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Dialog | `zenith_ui::DialogFrame::new("rebase-dialog", "Interactive Rebase", &focus)` + subtitle row; `.w(px(1260.))` clamped by `zenith_ui::surface::dialog_width` | UI-01 `.modal`, `T::shadow_dialog_lg()` | radius `T::R_MODAL` 12 |
| Onto select | `zenith_ui::Select::new("onto", "Onto", "origin/main f03d9b2")` opening `BranchList` (UI-36 36.5) | UI-01 | `T::H_INPUT` 26 |
| Action buttons with keys | `ZButton::secondary("set-pick", "Pick").icon(IconName::Check).key_hint(KeyCaps::new(vec![KeyCap::new("P")]))` × 6 | UI-01 | 24 px |
| Autosquash | `ZCheckbox::new("autosquash", state).label("Autosquash fixup!")` | UI-01 | 16 px box |
| Table header | `h_flex().h(px(30.)).border_b_1()`, caps labels `T::FS_CAPS` semibold | `c.text_placeholder`, border `c.border_variant` | 30 px |
| Todo row | `h_flex().id(("todo", ix)).h(px(40.)).mx_2().px_2().rounded(T::R_CTL)`; selected `bg(c.element_selected)`; grip `Label::new("⠿")` (no drag-handle icon exists in `crates/icons/src/icons.rs`) | `c.text_placeholder` grip | 40 px |
| Action select | `div().w(px(92.)).h(T::H_BTN).rounded(T::R_CTL).border_1()` + `ui::PopoverMenu` with `ContextMenu` of 6 actions | pick `c.text`/`c.border_variant`; reword `c.text_accent`/`T::rgba(0x538af980)`; edit `s.warning`/`T::rgba(0xff8c0080)`; squash, fixup `s.success`/`T::rgba(0x6db08380)`; drop `s.error`/`T::rgba(0xf4474780)` | 92 × 24 |
| Hash, author, age | `Label` mono (`.buffer_font(cx)`) `c.text_placeholder`; author `c.text_muted`; age `c.text_muted` right-aligned | | `T::FS_SMALL` |
| Dropped | message `Label::new(..).strikethrough()` + `Badge::new("dropped", Tone::Error)` | `c.text_placeholder` | |
| Inline reword | `zenith_ui::TextField` entity under the row, label "New message · ⌘↩ to confirm" | UI-01 | `T::H_INPUT` |
| Drop indicator | `div().h(px(2.)).bg(c.border_focused)` rendered above the hovered row while dragging (`drag_over`) | `--accent` | 2 px |
| Preview list | `v_flex()`; node = `div().size(px(12.)).rounded_full().bg(c.border_focused)`, line `div().w(px(2.)).bg(c.border_focused)` | `--accent` | rows ≥ 52 px |
| Preview badges | `Badge::new("reworded", Tone::Info)`, `Badge::new("edit stop", Tone::Warn)` | UI-01 | |
| Dropped card | `div().rounded(T::R_CARD).bg(c.border).p_2()` | | |
| Footer summary | `Label` `T::FS_SMALL` `c.text_muted`; pushed warning `s.warning` | | 52 px footer |
| Paused status item | `ButtonLike` with `Badge::new("REBASING 4/9", Tone::Warn)`; click opens `RebaseStatusModal` | UI-01 | status bar height |
| Paused modal | `DialogFrame` + `ZBanner::new(Tone::Warn, ..)` + step rows + buttons | UI-01 | 560 |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```

### Chunk 38.1 — rebase model (pure)

- Goal: the todo list, its rules and its file format, fully unit-tested.
- Files: NEW `crates/zenith_git/src/rebase_model.rs`; EDIT `zenith_git.rs` (`mod rebase_model;`).
- Steps:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum TodoAction { Pick, Reword, Edit, Squash, Fixup, Drop }

  #[derive(Clone, Debug, PartialEq)]
  pub struct TodoRow { pub sha: String, pub short: String, pub author: String, pub time: i64, pub subject: String, pub action: TodoAction, pub new_message: Option<String> }

  /// Parses `git log --format=%H%x00%h%x00%an%x00%at%x00%s` output (one commit per line).
  pub fn parse_log(output: &str) -> Vec<TodoRow>          // malformed lines are skipped
  pub fn autosquash(rows: &[TodoRow]) -> Vec<TodoRow>      // D5
  pub fn move_row(rows: &mut Vec<TodoRow>, from: usize, to: usize)
  pub fn cycle_pick_drop(action: TodoAction) -> TodoAction // Space: Drop ↔ Pick, others → Drop
  pub enum TodoError { FirstIsFold(usize), NothingLeft, EmptyMessage(usize) }
  pub fn validate(rows: &[TodoRow]) -> Result<(), TodoError>
  pub struct PreviewCommit { pub subject: String, pub detail: String, pub reworded: bool, pub edit_stop: bool }
  pub fn preview(rows: &[TodoRow]) -> (Vec<PreviewCommit>, Vec<TodoRow /* dropped */>)
  /// The todo text and the message files it needs: (file name, contents).
  pub fn todo_file(rows: &[TodoRow], message_dir: &std::path::Path) -> (String, Vec<(String, String)>)
  pub fn summary(rows: &[TodoRow]) -> String  // "9 commits → 6 · 1 dropped · 1 stop for edit"

  pub struct Progress { pub step: u32, pub total: u32, pub done: Vec<String>, pub remaining: Vec<String> }
  pub fn parse_progress(msgnum: &str, end: &str, done: &str, todo: &str) -> Option<Progress>
  ```
  - `todo_file`: one line per row, oldest first: `pick <sha>`, `edit <sha>`, `squash <sha>`, `fixup <sha>`, `drop <sha>`; Reword ⇒ `pick <sha>` + newline + `exec git commit --amend --only -F <q>` where `<q>` = `shlex::try_quote(message_dir.join(format!("msg-{i}.txt")))`. Use full SHAs. No subjects in the file (subjects can hold any text; git ignores what follows the SHA, but leaving it out removes a whole class of quoting bugs).
  - `parse_progress`: `msgnum` and `end` trimmed to `u32`; lines of `done` / `todo` that start with `#` or are empty are skipped. Return `None` when either number fails to parse.
- Tests (literal values):
  - `parse_log_two_commits`: `"aaaa\0aa\0Sam\01700000000\0Bump\nbbbb\0bb\0Dev\01700000100\0Fix\n"` → 2 rows, second subject `"Fix"`, action `Pick`.
  - `parse_log_skips_malformed`: `"x\0y\n"` → 0 rows.
  - `autosquash_moves_fixup_after_target`: subjects `["A","B","fixup! A"]` → order `["A","fixup! A","B"]`, row 1 action `Fixup`.
  - `autosquash_squash_prefix`: `"squash! B"` → action `Squash` after `B`.
  - `validate_first_fold`: `[Fixup, Pick]` → `Err(FirstIsFold(0))`; `[Drop, Fixup]` → `Err(FirstIsFold(1))`; `[Pick, Fixup]` → `Ok`.
  - `validate_all_dropped`: `[Drop, Drop]` → `Err(NothingLeft)`.
  - `preview_folds_and_drops`: `[Pick A, Fixup B, Drop C, Edit D]` → 2 commits (`A` with detail containing `"+ fixup"`, `D` with `edit_stop`), dropped `[C]`.
  - `todo_file_reword_uses_exec`: one Reword row sha `"abc"` with message `"New"`, dir `/tmp/z` → text `"pick abc\nexec git commit --amend --only -F /tmp/z/msg-0.txt\n"`, files `[("msg-0.txt","New")]`.
  - `todo_file_quotes_paths_with_spaces`: dir `/tmp/a b` → exec line contains `'/tmp/a b/msg-0.txt'`.
  - `summary_counts`: 9 rows with 2 fixups, 1 squash, 1 drop, 1 edit → `"9 commits → 5 · 1 dropped · 1 stop for edit"`.
  - `parse_progress_reads_numbers`: `("4\n","9\n","pick a x\n# c\n","pick b y\n")` → step 4, total 9, done 1 line, remaining 1 line.
  - `move_row_up_and_down`: `move_row(rows, 3, 1)` order check.
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: security (exec line construction, quoting).
- Commit: `feat(zenith_git): interactive rebase todo model`
- Done when: tests pass.

### Chunk 38.2 — running a rebase (start, continue, skip, abort, state)

- Goal: drive git from the model; no UI.
- Files: NEW `crates/zenith_git/src/rebase_run.rs`; EDIT `crates/zenith_git/Cargo.toml` (+ `tempfile.workspace = true`, `shlex.workspace = true` in `[dependencies]`).
- Steps:
  1. `pub fn load_rows(repo: &Entity<Repository>, onto: String, cx: &mut App) -> Task<Result<Vec<TodoRow>>>`: merges check (D3) then `git log` (D3) through `runner::run_git`; non-zero exit ⇒ `Err` with stderr's first line.
  2. `pub fn start(repo, onto_sha: String, rows: Vec<TodoRow>, cx) -> Task<Result<Outcome>>`: `validate` first; `let dir = tempfile::Builder::new().prefix("zenith-rebase").tempdir()?` (keep the `TempDir` alive until the task ends); write `git-rebase-todo` and the message files (`std::fs::write` inside `background_spawn`); `run_git(repo, vec!["rebase".into(), "-i".into(), "--end-of-options".into(), onto_sha], vec![("GIT_SEQUENCE_EDITOR".into(), format!("cp {}", shlex::try_quote(todo_path)?)), ("GIT_EDITOR".into(), "true".into())], cx)`.
     `pub enum Outcome { Done, StoppedForEdit(Progress), StoppedOnConflict(Progress), Failed(String) }`: after the command, read the state (step 4); state present + exit 0 ⇒ `StoppedForEdit`; state present + non-zero ⇒ `StoppedOnConflict`; no state + exit 0 ⇒ `Done`; else `Failed(stderr)`.
     Message files must outlive the `exec` lines: a rebase that stops keeps running later `exec` lines on Continue. So the message dir must NOT be a `TempDir` that is dropped: create it under `<git dir>/zenith-rebase/` instead (git dir from `repository_dir_abs_path`), and delete it in `continue_`/`abort` once no state remains. Update step 2 accordingly (this replaces `tempfile` for the message dir; the todo file may still use `tempfile`).
  3. `continue_`, `skip`, `abort`: `["rebase","--continue"]` with `GIT_EDITOR=true`, `["rebase","--skip"]`, `["rebase","--abort"]`; same `Outcome` mapping.
  4. `pub fn read_state(fs: Arc<dyn Fs>, git_dir: PathBuf) -> Task<Option<Progress>>` on the background executor: if `<git_dir>/rebase-merge` is a dir, load `msgnum`, `end`, `done`, `git-rebase-todo` (missing file ⇒ empty string) and call `parse_progress`. `rebase-apply` (non-interactive) ⇒ `Some(Progress { step, total from "next"/"last" files, .. })`.
- Tests (real git in a temp dir, `std::process::Command` to set up; project on `RealFs` as UI-36 36.4):
  - `start_drop_removes_commit`: 3 commits after `base`; drop the middle → `git log --format=%s base..HEAD` = 2 subjects; `Outcome::Done`.
  - `start_reword_changes_message`: reword newest to `"New subject"` → HEAD subject `"New subject"`.
  - `start_fixup_folds`: `[Pick A, Fixup B]` → one commit, subject `A`, tree contains B's change.
  - `edit_stops_then_continue`: `[Pick A, Edit B, Pick C]` → `StoppedForEdit` with `step == 2, total == 3`; `continue_` → `Done`, 3 commits.
  - `conflict_stops_then_abort`: reorder two commits that touch the same line → `StoppedOnConflict`; `abort` → HEAD equals the original HEAD sha.
  - `untrusted_rebase_skips_hooks`: `.git/hooks/post-rewrite` writes a marker; untrusted → no marker.
  - `merge_range_is_refused`: range with a merge commit → `load_rows` is `Err` containing `"merge commits"`.
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: security, code-reviewer.
- Commit: `feat(zenith_git): run interactive rebases from a generated todo`
- Done when: tests pass.

### Chunk 38.3 — rebase dialog (static layout, actions, validation, preview)

- Goal: board main view without drag.
- Files: NEW `crates/zenith_git/src/rebase_dialog.rs`; EDIT `zenith_git.rs`, `assets/keymaps/zenith.json`, `crates/zenith_menus/src/bar_items.rs`.
- Steps:
  1. Actions:
     ```rust
     actions!(zenith_git, [
         /// Opens the interactive rebase editor for the current branch.
         InteractiveRebase,
         /// Sets the selected todo row to pick.
         SetPick, SetReword, SetEdit, SetSquash, SetFixup, SetDrop,
         /// Toggles the selected row between pick and drop.
         CyclePickDrop,
         /// Moves the selected todo row up / down.
         MoveRowUp, MoveRowDown,
         /// Starts the rebase.
         StartRebase,
     ]);
     ```
     (Give each action its own `///` line in the real file.)
  2. `pub struct RebaseDialog { repo, onto: (String /*name*/, String /*sha*/), original: Vec<TodoRow>, rows: Vec<TodoRow>, selected: usize, autosquash: bool, reword_field: Option<Entity<TextField>>, error: Option<TodoError>, starting: Option<Task<()>>, focus_handle }`. `impl ModalView` with `fn fade_out_background(&self) -> bool { true }` (`modal_layer.rs:58`).
  3. Open: `InteractiveRebase` handler resolves onto (D7) to a sha with `run_git(["rev-parse","--verify","--end-of-options","<onto>^{commit}"])`, then `load_rows`, applies `autosquash` when on, then `workspace.toggle_modal`. Errors ⇒ error toast.
  4. Render per §4. Row click selects. Action select menu sets `rows[i].action`. Setting Reword opens `reword_field` under the row prefilled with the subject; ⌘↩ in the field stores `new_message`; Esc closes the field only.
  5. After every change: `self.error = validate(&rows).err()`; preview from `preview(&rows)`; Start disabled when `error.is_some()` or `starting.is_some()`.
  6. Start: `self.starting = Some(cx.spawn_in(window, ..))` running `rebase_run::start`; on `Done` dismiss + toast "Rebase finished"; on stop dismiss + open `RebaseStatusModal` (38.5); on `Failed(msg)` keep the dialog, show `ZBanner::new(Tone::Error, msg)`.
  7. Keys (`zenith.json`, new block): context `"ZenithRebaseDialog"`: `"p": "zenith_git::SetPick"`, `"r": "zenith_git::SetReword"`, `"e": "zenith_git::SetEdit"`, `"s": "zenith_git::SetSquash"`, `"f": "zenith_git::SetFixup"`, `"d": "zenith_git::SetDrop"`, `"space": "zenith_git::CyclePickDrop"`, `"alt-up": "zenith_git::MoveRowUp"`, `"alt-down": "zenith_git::MoveRowDown"`, `"up": "menu::SelectPrevious"`, `"down": "menu::SelectNext"`, `"cmd-enter": "zenith_git::StartRebase"`, `"escape": "menu::Cancel"`. Second block context `"ZenithRebaseDialog > Editor"` binds only `"cmd-enter"` (confirm reword) and `"escape"` so letters type into the reword field. The dialog root has `.key_context("ZenithRebaseDialog")`.
  8. Menu: `bar_items.rs` `fn git()` `Menu("Branches", ..)` add `("Interactive Rebase…", "zenith_git::InteractiveRebase"),`.
- Tests (`#[gpui::test]`, rows injected with a `#[cfg(test)] fn new_for_test(rows)`; ERRATA 3 for key-up):
  - `keys_set_actions`: select row 1, `simulate_keystrokes("f")` → `rows[1].action == Fixup`; `"d"` → `Drop`; `"space"` → `Pick`.
  - `first_fixup_disables_start`: row 0 `"f"` → `error == Some(FirstIsFold(0))`, Start button disabled (assert via the `can_start()` helper the render uses).
  - `alt_down_moves_row`: `"alt-down"` on row 0 → original row 0 is now row 1.
  - `reword_field_keeps_letters`: Reword opens the field; typing `"pe"` in it leaves `rows[i].action == Reword` (letters did not trigger SetPick / SetEdit).
  - `summary_line_matches`: footer text equals `summary(&rows)`.
- Gate: preamble; `cargo nextest run -p zenith_git -p zenith_menus` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: accessibility (keyboard model, roles: table rows `Role::Row`, select `Role::ComboBox` or button with label "Action: pick"), code-reviewer.
- Commit: `feat(zenith_git): interactive rebase dialog with actions, preview and validation`
- Done when: board main view (minus drag) reproduces on a 9-commit branch; Start rebases.

### Chunk 38.4 — drag to reorder

- Goal: board's drag state.
- Files: EDIT `rebase_dialog.rs`.
- Steps:
  1. `#[derive(Clone)] struct DraggedTodo { from: usize, short: SharedString, subject: SharedString }` and a small preview view `DraggedTodoView` rendering the row (grip, action, hash, subject) with `T::shadow_pop()` and a `Badge::new(format!("Move to position {}", to + 1), Tone::Info)` (the view reads a shared `Rc<Cell<usize>>` target updated by `drag_over`).
  2. Row: `.on_drag(DraggedTodo { .. }, |dragged, _offset, _window, cx| cx.new(|_| DraggedTodoView::new(dragged.clone())))` (`div.rs:639`; fork precedent `crates/zenith_search/src/popup.rs:305`), `.drag_over::<DraggedTodo>(|style, _, _, cx| style.border_t_2().border_color(cx.theme().colors().border_focused))`, `.on_drop(cx.listener(move |this, dragged: &DraggedTodo, _, cx| { move_row(&mut this.rows, dragged.from, ix); this.selected = ix; this.revalidate(cx); }))` (`div.rs:592`; pattern `crates/zenith_rails/src/zenith_rails.rs:150-156`).
- Tests: `drop_moves_row` (call the drop listener logic through `move_row` + `revalidate` via a test helper `drop_at(from, to)`); `drag_does_not_change_actions`.
- Gate: preamble; `cargo nextest run -p zenith_git` ; clippy as above.
- Commit: `feat(zenith_git): drag todo rows to reorder`
- Done when: dragging a row shows the drop line and reorders on release; ⌥↑/⌥↓ still work (keyboard alternative).

### Chunk 38.5 — paused rebase: status item and status modal

- Goal: board cards 1 and 3.
- Files: NEW `crates/zenith_git/src/rebase_status.rs`; EDIT `zenith_git.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Actions: `RebaseStatus` (open the modal), `ContinueRebase`, `SkipRebaseCommit`, `AbortRebase` (each with `///`).
  2. `RebaseChip` status item: `impl StatusItemView` (`crates/workspace/src/status_bar.rs:42`), added with `workspace.status_bar().update(cx, |bar, cx| bar.add_left_item(item, window, cx))` (pattern `crates/zenith_agent_review/src/status.rs:20-40`). It subscribes to the project's `GitStore` events (`GitStoreEvent::RepositoryUpdated(_, RepositoryEvent::HeadChanged | RepositoryEvent::StatusesChanged, true)`, `git_store.rs:1037-1041`) and re-reads `read_state`. Renders nothing when no rebase; else `Badge::new(format!("REBASING {}/{}", step, total), Tone::Warn)` (+ " · edit" when no conflicted files). Click / Enter ⇒ `RebaseStatus`. Tooltip "Rebase in progress. Click for options."
  3. `RebaseStatusModal` (`DialogFrame`, 560): conflict case = `ZBanner::new(Tone::Warn, "Rebase stopped at step 4 of 9. …")`, step list from `Progress.done` (✓, `s.success`) + current (⚠, `s.warning`) + next 2 of `remaining` (◷, `c.text_placeholder`), conflicted files with "N hunks" unknown ⇒ show file names only; buttons primary "Resolve Conflicts…" (dispatch `OpenMergeView`), "Continue" (disabled while conflicted files exist), "Skip Commit", danger "Abort Rebase" (prompt first: "Abort the rebase? Your branch goes back to where it was." `["Keep Rebasing","Abort Rebase"]`). Edit case = text "Stopped after applying <short> "<subject>". Amend the commit, stage files, then continue.", button "Amend commit…" (dispatch `git::Amend` then `git_panel::FocusEditor` by name), primary "Continue", danger "Abort Rebase".
  4. Keys: context `"ZenithRebaseStatus"`: `"cmd-enter": "zenith_git::ContinueRebase"`, `"escape": "menu::Cancel"`.
- Tests (real git, as 38.2):
  - `chip_shows_step`: stop for edit at 2/3 → chip label `"REBASING 2/3 · edit"`.
  - `chip_hidden_without_rebase`: label `None`.
  - `continue_from_modal_finishes`: `ContinueRebase` → state gone, chip hidden.
  - `abort_needs_confirm`: `AbortRebase` + `simulate_prompt_answer("Keep Rebasing")` → state still present.
- Gate: preamble; `cargo nextest run -p zenith_git` ; clippy as above.
- Reviewers: accessibility (status item reachable by keyboard: also via palette `RebaseStatus`), code-reviewer.
- Commit: `feat(zenith_git): rebase status chip and paused-rebase dialog`
- Done when: cards 1 and 3 reproduce on a scratch repo.

## 6. Upstream hooks

None.

## 7. Visual acceptance

Against board 39, on a scratch branch with 9 commits (one `fixup!`, one debug commit):
- [ ] Dialog over a dimmed window, radius 12, header title + "<branch> onto <onto> · 9 commits".
- [ ] Toolbar: Onto select, ↑ ↓, six action buttons with key caps P R E S F D, Autosquash checkbox on and the fixup row already placed and set.
- [ ] Rows 40 px; action selects 92 × 24 with the right colour and border per action; dropped row struck through with red "dropped"; edit row amber "stops".
- [ ] Reword opens the inline field with the ring; ⌘↩ stores the message; preview shows "reworded".
- [ ] Drag shows the 2 px blue line and "Move to position N".
- [ ] Preview count and footer summary match; pushed branch shows the amber force-push warning.
- [ ] First row set to fixup: red outline, error text, Start disabled.
- [ ] Stop for edit and on conflict: status-bar chip "REBASING n/m", modal with the right buttons; "Resolve Conflicts…" opens the merge view.
- [ ] Keyboard only: open from the palette, ↑↓, letters, Space, ⌥↑⌥↓, ⌘↩ start, Esc cancels; focus ring visible throughout.

## 8. Risks and pitfalls

- **History rewrite is destructive.** Abort must restore HEAD (test `conflict_stops_then_abort`). Never run `git reset` anywhere in this plan.
- **Temp files deleted too early.** `exec` lines run after a stop; message files must live under `<git dir>/zenith-rebase/` until the rebase ends (38.2 step 2). A weak model will use `tempfile::tempdir()` for everything: forbidden for message files.
- **Shell quoting.** `GIT_SEQUENCE_EDITOR` and `exec` lines are shell strings. Only `shlex::try_quote` output may be interpolated; tests cover a path with a space.
- **Single-letter keys typing into the reword field.** Bind letters only in `ZenithRebaseDialog`, not in `ZenithRebaseDialog > Editor` (test `reword_field_keeps_letters`).
- **Blocking.** All git and file reads on the background executor; the chip re-reads state only on repository events.
- **Dropped Task.** `starting` holds the start task; dismissing the dialog while it runs must NOT cancel a running rebase midway: implement `ModalView::on_before_dismiss` (`crates/workspace/src/modal_layer.rs:50-56`) to return `DismissDecision::Dismiss(false)` while `starting.is_some()`, and disable Cancel.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop after UI-36 36.4 and UI-37 37.2 are merged; create branch ui/38-interactive-rebase.
Follow ONLY this plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-38-interactive-rebase.md
and ERRATA-UI-00-01.md in the same folder. Do chunk 38.1 now; repeat for 38.2 … 38.5, one commit each.
Fork rules:
- All code in crates/zenith_git (GPL-3.0-or-later). No upstream file changes in this plan.
- Keys only in assets/keymaps/zenith.json.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Every git command goes through zenith_git::runner::run_git. Only shlex::try_quote output goes into shell strings.
- Conventional commits only.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  the chunk's cargo nextest and cargo clippy lines
If an API in the plan does not compile, STOP and report it with file:line.
Never push. Never edit upstream files. Never delete, skip or weaken a test. A hanging test is a failed test.
Report: files changed, gate commands with exit codes, screenshots the owner must take (plan §7).
```

## 10. Open questions for the owner

1. Keys P R E S F D, Space, ⌥↑ ⌥↓ (NOTES: assumed). Keep? Recommendation: yes; they only act inside the dialog.
2. Autosquash checkbox on by default? Recommendation: on (JetBrains and `rebase.autoSquash` users expect it).
3. Merge commits in the range: refuse (D3) or support `--rebase-merges` later? Recommendation: refuse now.
4. Title-bar "REBASING n/9" chip (board card 3 note): UI-02 would need a slot. Status-bar chip only for now? Recommendation: status bar only.
5. Entry points: also from the Git Graph's commit context menu ("Interactively Rebase from Here")? Needs an upstream hook in `crates/git_ui/src/commit_context_menu.rs`. Recommendation: not now.
