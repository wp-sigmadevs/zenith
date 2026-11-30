# UI-37 — Merge conflicts

| | |
|---|---|
| Boards | v3 `g6-vcs/38-merge-conflicts.html` (+ `.png`), `g6-vcs/NOTES.md` |
| Feature plan | project-docs/plan/10-git-merge-rebase.md (milestones 2-3: conflicts list, 3-way view) |
| Depends on | UI-00 0.1, UI-01 1.1-1.6, **UI-36 chunk 36.4** (`zenith_git` crate + `runner::run_git`) |
| Tier | T2 (runs `git checkout --ours/--theirs`, `git rm`, `git merge --abort`: data loss if wrong; repo hooks) |
| Size | L, 3 chunks, about 14 builder-hours |
| Upstream lines | 0 (all code in `crates/zenith_git`; menu row in fork crate `zenith_menus`; keys in `zenith.json`) |
| Crates | `zenith_git` (existing after 36.4): modules `merge_model`, `merge_view`, `merge_files` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Colours per UI-00 (`c.`, `s.`, `T::`). ERRATA-UI-00-01.md patterns apply.

## 1. Target (what the board shows)

- **Merge Conflicts tool window** (left, 290 px): header "Merge Conflicts" (36 px, `--fs-head`), "Merging [origin/main] into [feat/checkout-v2]" (ref chips: `--client-bg` bg, `--accent-text` text, radius 5). Caps "CONFLICTS · 3 FILES"; rows 40 px: ⚠ icon (`--warn`), file name `--text`, dir `--text-3` 12 px, pill "2 left" (`--warn-bg` / `--warn-soft`); selected row `--sel`. "RESOLVED · 1 FILE": ✓ `composer.lock` "auto-merged, no conflicts", pill "done" (`--ok-bg-2` / `--ok`). "INCOMING · ORIGIN/MAIN · 3 COMMITS" list, "MERGE OPTIONS" checkboxes (NOTES: invented extras). Footer "SELECTED FILE": "Accept Yours", "Accept Theirs", primary "Merge…", help text, progress bar, "1 of 4 files resolved · 5 conflicts left".
- **Center Item tab** "Merge: OrderController.php". Toolbar 40 px: ↑ ↓ (prev/next conflict), "Conflict 3 of 4", pills "✓ 1 resolved" (ok), "⚠ 2 left" (warn), "~ 1 auto-merged" (info); right: "« Accept Left ⌥⌘←", "Accept Right » ⌥⌘→", "Apply ⌘↩" (disabled until all resolved), danger "Abort ⎋".
- **Pane header** 30 px: "Yours · feat/checkout-v2 a41c9e0 read-only" | "Result editable" | "Theirs · origin/main f03d9b2 read-only" (badges `--bg-hint`).
- **Three panes**, rows 24 px, mono 12 px, line numbers 40 px. Conflict hunks `--conflict-bg` with word tint `--conflict-word`; resolved hunk in Result `--diff-add-bg` with an undo ↶ button; auto-merged hunk `--diff-mod-bg` with "~" mark; hatched filler where a side has no lines. Per-hunk arrow buttons 22 × 20 (`.ab`, radius 5): "»" (take left), "«" (take right), "×" (ignore); active hunk: primary-filled arrow + 1 px `--accent` top/bottom lines + focus ring.
- **Footer legend**: "! conflict", "✓ resolved", "~ auto-merged"; "Tab order: toolbar · hunk arrows · Result editor".
- **Status bar**: "Merging origin/main · 5 conflicts left".
- State cards: (1) Loading "Computing 3-way chunks…" skeleton rows, toolbar disabled. (2) All resolved "Conflict 4 of 4 ✓ all resolved", primary "Apply ⌘↩" (focus ring), "Abort", "Next file in list opens automatically." (3) Binary conflict `public/images/hero-banner.webp`: radios "Keep yours · 184 KB · today 09:12" / "Take theirs · 212 KB · yesterday", primary "Resolve", "Open both externally". (4) Deleted by them: "Deleted on origin/main, modified on feat/checkout-v2 (+12 −3).", "Keep file", danger "Delete file", "Show yours". (5) Abort confirm: "Abort merging OrderController.php? Your 2 resolved hunks in this file are discarded. Other files keep their state." primary "Keep merging" (default focus), danger "Abort file", danger "Abort merge".

## 2. Today (verified in code)

| Board element | Status | Where | Gap |
|---|---|---|---|
| Conflict markers parsed per buffer | BUILT | `ConflictSet::parse` `crates/project/src/git_store/conflict_set.rs:185`; `ConflictRegion { ours_branch_name, theirs_branch_name, range, ours, theirs, base }` `:105-112`; `GitStore::open_conflict_set` `crates/project/src/git_store.rs:2251` | none; reused |
| Inline per-conflict buttons in any editor | BUILT | `conflict_view::register_editor` on every new `Editor` (`crates/git_ui/src/git_ui.rs:96-99`), buttons "Use <ours>", "Use <theirs>", "Use Both" (`crates/git_ui/src/conflict_view.rs:349-387`), resolve via `ConflictRegion::resolve` (`conflict_set.rs:115`) | Comes free in the Result pane. |
| Conflict row tints | BUILT | `version_control_conflict_marker_ours/theirs` rows (`conflict_view.rs:303-332`) | Upstream colours in Result; Zenith tints side panes with `T::CONFLICT_BG`. |
| Conflicts list | PARTIAL | git panel `Section::Conflict` "Conflicts" (`crates/git_ui/src/git_panel.rs:687-829`); status item `MergeConflictIndicator` (`git_ui.rs:64`) | No resolved list, no per-file counts. New list column inside the merge Item (D2). |
| 3-way view (Yours / Result / Theirs) | MISSING | none | New Item (37.2). |
| Accept Left / Right per hunk, prev / next | MISSING (toolbar) | `ConflictRegion::resolve` is public | New toolbar + actions. |
| Accept Yours / Theirs per file, Abort, Apply | MISSING | `GitRepository` trait has no checkout-stage / abort (`crates/git/src/repository.rs:800-1120`) | Runner (`zenith_git::runner`, UI-36 36.4). Apply = save + `Repository::stage_entries` (`git_store.rs:8163`). |
| Merge kind (merge / rebase / cherry-pick / revert) | PARTIAL | `MergeDetails` reads `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REBASE_HEAD`, `REVERT_HEAD` but keeps them per path only (`git_store.rs:752-755`, `:6556-6570`) | Zenith reads the git dir files itself (D5). |
| Binary, modify/delete | MISSING | `FileStatus::Unmerged(UnmergedStatus { first_head, second_head })` with `UnmergedStatusCode::{Added, Deleted, Updated}` (`crates/git/src/status.rs:10-28`) | New cards (37.3). |
| Incoming commits list, merge options | OUT | NOTES.md: invented extras | §10 Q3 |
| Auto-merged hunk count / tint | OUT (for now) | git writes auto-merged hunks without markers; nothing records them | §10 Q2 |
| Hatched filler, per-line alignment of the three panes | OUT (for now) | upstream alignment exists only for 2 panes (`SplittableEditor`, `crates/editor/src/split.rs:534`) | D3; §10 Q1 |
| Status bar "Merging … · N conflicts left" | OUT here | UI-05 | n/a |

## 3. Decisions

- **D1. The Result pane is the real file buffer.** Git already wrote it with conflict markers and auto-merged the rest. Opening it in an `Editor` gives undo, save, upstream's inline "Use …" buttons and highlights for free. Accept Left / Right call `ConflictRegion::resolve(buffer, &[region.ours.clone()], cx)` / `&[region.theirs.clone()]` (`conflict_set.rs:115`). Rejected: building a clean Result from stage 1 with our own diff3 (new merge engine, much code, new bugs).
- **D2. One Item holds the list and the panes.** The board's left tool window becomes a 290 px column inside the "Merge: <file>" tab. Rejected: a new dock panel (more code; a second place that must stay in sync).
- **D3. Side panes are derived from the Result, and scroll by conflict, not by line.** Left text = the Result with every conflict replaced by its `ours` side; right text = by its `theirs` side. Each conflict's start row in each pane is known exactly, so prev / next scrolls all three panes to the same conflict (`Autoscroll::center()`). Labels say "Yours (as merged)" and "Theirs (as merged)" in the tooltip, because auto-merged changes from the other side also show. Rejected: loading stage `:2:` / `:3:` and aligning with padding blocks (needs a 3-pane alignment engine; §10 Q1).
- **D4. Destructive git commands always go through `runner::run_git`** (UI-36 D7: safety flags, `--end-of-options`/`--` before paths) and each has a confirm: "Accept Yours/Theirs" for a whole file replaces local resolutions ⇒ prompt when that file has resolved hunks; "Abort merge" ⇒ prompt with "Keep Merging" first (default).
- **D5. Merge kind from the git dir.** `RepositorySnapshot.repository_dir_abs_path` (`git_store.rs:773`): `rebase-merge` or `rebase-apply` dir ⇒ Rebase; file `MERGE_HEAD` ⇒ Merge; `CHERRY_PICK_HEAD` ⇒ CherryPick; `REVERT_HEAD` ⇒ Revert. Abort runs `git <merge|rebase|cherry-pick|revert> --abort`. Read with `fs.is_dir` / `fs.is_file` on the background executor (project `Fs`, `project.read(cx).fs()`).
- **D6. Opening:** action `zenith_git::OpenMergeView` (command palette, Git menu "Resolve Conflicts…", the UI-36 conflict toast's button). It opens the active editor's file if conflicted, else the first conflicted file. One `MergeView` per repository: a second open reuses the tab and switches file.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Item tab "Merge: X" + git-merge icon | `impl Item for MergeView` (`tab_content_text`, `tab_icon` `IconName::GitBranch`), pattern `crates/zenith_local_history/src/history_view.rs:808-830` | upstream tab | UI-04 |
| List column | `v_flex().w(px(290.)).border_r_1().border_color(c.border_variant)`; rows `ListItem::new(..)` 40 px (`.h(px(40.))`) with `Icon::new(IconName::Warning).color(Color::Warning)` | selected `c.element_selected`; dir `c.text_placeholder` | caps `T::FS_CAPS` |
| "N left" / "done" pills | `zenith_ui::Badge::new("2 left", Tone::Warn)` / `Badge::new("done", Tone::Ok)` | UI-01 | 18 px |
| Ref chips "origin/main" | `Badge::new(name, Tone::Info)` | `s.info_background` / `c.text_accent` | 18 px |
| Toolbar | `h_flex().h(px(40.)).px_3().gap_2().border_b_1()` | `c.border_variant` | 40 px |
| Prev / next | `IconButton::new("prev-conflict", IconName::ChevronUp)` + `.tooltip(Tooltip::for_action("Previous Conflict", &PreviousConflict, cx))` | ghost | 24 px |
| "Conflict 3 of 4" | `Label::new(..).size(LabelSize::Custom(T::FS_HEAD)).weight(FontWeight::SEMIBOLD)` (`FontWeight` from `gpui`, ERRATA 5) | `c.text` | 14 px |
| Counters | `Badge::new("✓ 1 resolved", Tone::Ok)`, `Badge::new("⚠ 2 left", Tone::Warn)` | UI-01 | |
| Accept Left / Right | `ZButton::secondary("accept-left", "« Accept Left").key_hint(..)` | UI-01 | 24 px |
| Apply / Abort | `ZButton::primary("apply","Apply").disabled(left > 0)`, `ZButton::danger("abort","Abort")` | UI-01 | 24 px |
| Pane header | `h_flex().h(px(30.)).border_b_1()` × 3, each `flex_1()`; "read-only" / "editable" `Badge::new(.., Tone::Neutral)` | `c.text_muted` | 30 px, `T::FS_SMALL` semibold |
| Three panes | 3 × `Entity<Editor>` from `Editor::for_buffer` (`crates/editor/src/editor.rs:1881`) in `h_flex()` children `div().flex_1().child(editor)`; sides `editor.set_read_only(true)` (`editor.rs:3451`) | `c.editor_background` | flex 1/3 each |
| Side conflict tint | `editor.highlight_rows::<SideConflict>(range, \|_\| T::rgba(T::CONFLICT_BG), RowHighlightOptions { include_gutter: true, ..Default::default() }, cx)` (`editor.rs:9332`, options `:1552`) | `T::CONFLICT_BG` | rows |
| Active conflict mark | `highlight_rows::<ActiveConflict>(.., \|cx\| cx.theme().colors().element_selected, ..)` in all three | `c.element_selected` | rows |
| Legend footer | `h_flex().h(px(28.))` with three `Badge`s | UI-01 tones | 28 px |
| Loading | `zenith_ui::Skeleton::new(id, rems(..), px(12.))` × 4 + toolbar buttons `.disabled(true)` | UI-01 | |
| Binary / modify-delete cards | `zenith_ui::ZRadio`, `ZButton` inside the main area instead of panes | UI-01 | |
| Abort confirm | `window.prompt(PromptLevel::Warning, "Abort merging X?", Some(detail), &["Keep Merging", "Abort File", "Abort Merge"], cx)` | system prompt | |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```
README `> [!IMPORTANT]` rule as in UI-36.

### Chunk 37.1 — merge model (pure)

- Goal: everything the view needs that can be tested without a window.
- Files: NEW `crates/zenith_git/src/merge_model.rs`; EDIT `crates/zenith_git/src/zenith_git.rs` (`mod merge_model;`).
- Steps:
  1. Side texts:
     ```rust
     use project::ConflictRegion;
     use text::{BufferSnapshot, ToPoint as _};

     #[derive(Debug, Default, PartialEq)]
     pub struct SideTexts {
         pub ours: String,
         pub theirs: String,
         /// For conflict i: (row in Result, row in ours text, row in theirs text).
         pub rows: Vec<(u32, u32, u32)>,
     }

     /// Builds the left and right pane texts from the Result buffer and its conflicts (in order).
     pub fn side_texts(snapshot: &BufferSnapshot, conflicts: &[ConflictRegion]) -> SideTexts
     ```
     Walk the conflicts in order; append the text between the previous conflict end and `region.range.start` to both sides; record rows as the current line count of each side (`count of '\n'`) and the Result row `region.range.start.to_point(snapshot).row`; append `snapshot.text_for_range(region.ours.clone())` to ours and `region.theirs` to theirs; continue after `region.range.end`. Append the tail. `ConflictRegion` is re-exported from `project` (`use project::ConflictRegion` is how `crates/git_ui/src/conflict_view.rs:13-15` imports it).
  2. Merge kind:
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum MergeKind { Merge, Rebase, CherryPick, Revert }
     impl MergeKind {
         pub fn abort_args(self) -> [&'static str; 2] { match self { Self::Merge => ["merge", "--abort"], Self::Rebase => ["rebase", "--abort"], Self::CherryPick => ["cherry-pick", "--abort"], Self::Revert => ["revert", "--abort"] } }
         pub fn label(self) -> &'static str { /* "Merging", "Rebasing", "Cherry-picking", "Reverting" */ }
     }
     /// `present` = the names that exist in the git dir among "rebase-merge", "rebase-apply", "MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD".
     pub fn merge_kind(present: &[&str]) -> Option<MergeKind>
     ```
     Order: rebase dirs first (a rebase can also leave `CHERRY_PICK_HEAD`-like state), then MERGE_HEAD, CHERRY_PICK_HEAD, REVERT_HEAD.
  3. File kind:
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum ConflictFileKind { Text, Binary, DeletedByUs, DeletedByThem, BothAdded }
     pub fn file_kind(status: git::status::UnmergedStatus, looks_binary: bool) -> ConflictFileKind
     /// Git's own heuristic: a NUL byte in the first 8000 bytes.
     pub fn looks_binary(bytes: &[u8]) -> bool { bytes.iter().take(8000).any(|b| *b == 0) }
     ```
     `first_head` = ours, `second_head` = theirs (`crates/git/src/status.rs:18-28`): `Deleted` on ours ⇒ `DeletedByUs`; on theirs ⇒ `DeletedByThem`; binary check only when both sides exist.
- Tests (`#[cfg(test)]` in the same file; buffers via `#[gpui::test]` + `cx.new(|cx| language::Buffer::local(text, cx))`, then `ConflictSet::parse(&buffer.read(cx).text_snapshot())` `conflict_set.rs:185`):
  - `side_texts_two_conflicts`: Result `"a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> b\nc\n<<<<<<< HEAD\np\n=======\nq\nr\n>>>>>>> b\n"` → ours `"a\nx\nc\np\n"`, theirs `"a\ny\nc\nq\nr\n"`, rows `[(1,1,1),(7,3,3)]`.
  - `side_texts_no_conflicts_is_identity`: `"a\nb\n"` → both sides `"a\nb\n"`, rows empty.
  - `merge_kind_prefers_rebase`: `["rebase-merge","CHERRY_PICK_HEAD"]` → `Rebase`; `["MERGE_HEAD"]` → `Merge`; `[]` → `None`.
  - `file_kind_cases`: (Updated, Deleted, false) → `DeletedByThem`; (Deleted, Updated, false) → `DeletedByUs`; (Updated, Updated, true) → `Binary`; (Added, Added, false) → `BothAdded`.
  - `looks_binary_nul`: `b"ab\0c"` true; `b"abc"` false.
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Commit: `feat(zenith_git): merge model for the three-pane conflict view`
- Done when: tests pass.

### Chunk 37.2 — `MergeView` item: three panes and the toolbar

- Goal: open a conflicted text file in a 3-pane tab; resolve hunk by hunk; Apply stages it.
- Files: NEW `crates/zenith_git/src/merge_view.rs`; EDIT `zenith_git.rs` (actions, `init`), `assets/keymaps/zenith.json`, `crates/zenith_menus/src/bar_items.rs`.
- Steps:
  1. Actions (`zenith_git.rs`):
     ```rust
     actions!(zenith_git, [
         /// Opens the three-pane merge view for the conflicted files of the current repository.
         OpenMergeView,
         /// Moves to the next conflict in the merge view.
         NextConflict,
         /// Moves to the previous conflict in the merge view.
         PreviousConflict,
         /// Resolves the active conflict with the left (yours) side.
         AcceptLeft,
         /// Resolves the active conflict with the right (theirs) side.
         AcceptRight,
         /// Resolves the active conflict with both sides, left first.
         AcceptBoth,
         /// Saves the merged file and marks it resolved.
         ApplyMerge,
         /// Aborts the merge, rebase, cherry-pick or revert in progress.
         AbortMerge,
     ]);
     ```
  2. Struct:
     ```rust
     pub struct MergeView {
         workspace: WeakEntity<Workspace>,
         project: Entity<Project>,
         repo: Entity<Repository>,
         path: RepoPath,
         result_buffer: Entity<Buffer>,
         conflicts: Entity<ConflictSet>,
         left: Entity<Editor>,
         result: Entity<Editor>,
         right: Entity<Editor>,
         left_buffer: Entity<Buffer>,
         right_buffer: Entity<Buffer>,
         active: usize,
         initial_count: usize,
         rows: Vec<(u32, u32, u32)>,
         focus_handle: FocusHandle,
         _subscriptions: Vec<Subscription>,
     }
     ```
  3. Open (`fn open(workspace, window, cx)`): repo = `project.active_repository(cx)` (`crates/project/src/project.rs:6807`); conflicted paths = `repo.read(cx).cached_status().filter(|e| e.status.is_conflicted())` (`git_store.rs:7121`, `status.rs:157`); none ⇒ toast "No conflicts". Project path = `repo.read(cx).repo_path_to_project_path(&path, cx)` (`git_store.rs:7133`); buffer = `project.update(cx, |p, cx| p.open_buffer(project_path, cx))` (`project.rs:3362`), awaited in `cx.spawn_in`; conflict set = `project.read(cx).git_store().update(cx, |s, cx| s.open_conflict_set(buffer.clone(), cx))` (`git_store.rs:2251`), awaited. Reuse an existing tab: `workspace.items_of_type::<MergeView>(cx).find(|v| v.read(cx).repo == repo)` (pattern `history_view.rs:76-78`), else `workspace.add_item_to_active_pane(Box::new(view), None, true, window, cx)`.
  4. Side buffers: `cx.new(|cx| Buffer::local(texts.ours, cx))` (`crates/language/src/buffer.rs:977`), then `buffer.set_language(result_buffer.read(cx).language().cloned(), cx)` (`buffer.rs:1494`, `:1759`). Editors: `cx.new(|cx| Editor::for_buffer(buf, Some(project.clone()), window, cx))`; sides `set_read_only(true)`. The Result editor gets upstream's inline buttons automatically (`git_ui.rs:96-99`); do not add more inside it.
  5. Refresh on every `ConflictSet` change: `cx.subscribe(&conflicts, |this, _, _: &ConflictSetUpdate, cx| this.refresh(cx))` (event type `ConflictSetUpdate` `conflict_set.rs:11`; upstream subscribes the same way in `conflict_view.rs:67-105`, read it). `refresh`: recompute `side_texts` (37.1), `left_buffer.update(|b, cx| b.set_text(texts.ours, cx))` and right (a read-only editor still accepts buffer `set_text`), re-apply `highlight_rows::<SideConflict>` on both sides for each conflict row range, clamp `active`, `cx.notify()`.
  6. Scroll: `fn reveal(&mut self, window, cx)`: for each editor and its row from `rows[active]`, `editor.change_selections(SelectionEffects::scroll(Autoscroll::center()), window, cx, |s| s.select_ranges([Point::new(row, 0)..Point::new(row, 0)]))` (pattern `crates/zenith_navbar/src/zenith_navbar.rs:358-365`; imports `editor::{SelectionEffects, scroll::Autoscroll}`, `language::Point`). Move focus to the Result editor only on keyboard actions, not on refresh.
  7. Accept: `let snapshot = self.conflicts.read(cx).snapshot(); let region = snapshot.conflicts.get(self.active)?.clone(); region.resolve(self.result_buffer.clone(), &[region.ours.clone()], cx);` (left), `&[region.theirs.clone()]` (right), `&[region.ours.clone(), region.theirs.clone()]` (both). Undo = the Result editor's ⌘Z (one transaction per resolve; verify by test).
  8. Apply (enabled only when `snapshot.conflicts.is_empty()`): `project.update(cx, |p, cx| p.save_buffer(result_buffer.clone(), cx))`, await, then `repo.update(cx, |r, cx| r.stage_entries(vec![path.clone()], cx))` (`git_store.rs:8163`), await; then open the next conflicted file or, if none, close the tab and show toast "All conflicts resolved. Commit to finish the merge."
  9. Abort: see 37.3 (button disabled in this chunk? No: wire it to a plain prompt + `runner::run_git(repo, kind.abort_args())` here; 37.3 adds "Abort file").
  10. Render: §4 layout. Root `.key_context("ZenithMergeView")`, `.track_focus(&self.focus_handle)`, `.on_action(cx.listener(Self::next))` etc. Toolbar disabled states while `conflicts` snapshot is not loaded yet.
  11. Keys (`assets/keymaps/zenith.json`, new block):
      ```json
      {
        "context": "ZenithMergeView",
        "bindings": {
          "cmd-alt-left": "zenith_git::AcceptLeft",
          "cmd-alt-right": "zenith_git::AcceptRight",
          "cmd-enter": "zenith_git::ApplyMerge",
          "alt-down": "zenith_git::NextConflict",
          "alt-up": "zenith_git::PreviousConflict"
        }
      }
      ```
      Context depth makes these beat the editor's own `cmd-alt-left/right` while focus is in a pane (fork-findings: keymap ranks by context depth). Keep `escape` unbound (Esc must not abort a merge; the board's ⎋ glyph on Abort is decoration, §10 Q4).
  12. Menu: `crates/zenith_menus/src/bar_items.rs` `fn git()` after `Item("Fetch", "git::Fetch"),` add `Item("Resolve Conflicts…", "zenith_git::OpenMergeView"),`.
- Tests (`#[gpui::test]`, FakeFs project with `.git` and a conflicted status: copy the setup of `crates/git_ui/src/git_panel.rs:12545` test that writes `"conflict.rs": "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> branch\n"`; read it fully and reuse its FakeFs git state calls):
  - `opens_three_panes`: left text `"ours\n"`, right `"theirs\n"`, Result has the markers.
  - `accept_left_resolves`: dispatch `AcceptLeft` → Result text `"ours\n"`, conflicts 0, Apply enabled.
  - `accept_then_undo_restores_conflict`: `AcceptRight` then `editor::actions::Undo` on the Result editor → conflicts 1 again.
  - `next_wraps_and_counts`: two conflicts; `NextConflict` twice → `active == 0` (wraps); label "Conflict 1 of 2".
  - `apply_stages_file`: after resolve + `ApplyMerge` → the fake repo's staged paths contain `conflict.rs` (read back the way the copied git_panel test asserts staging).
  - `keyboard_accept_in_result_editor`: focus the Result editor, `simulate_keystrokes("cmd-alt-left")` → resolved (proves the keymap context; bind the keys in the test with `cx.bind_keys` like UI-01's `test_support`).
- Gate: preamble; `cargo nextest run -p zenith_git -p zenith_menus` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: code-reviewer (entity re-entrancy: never `update` the view inside its own subscription callback; use `cx.notify`), accessibility, performance (refresh cost on large files: `side_texts` is O(file); only on `ConflictSetUpdate`).
- Commit: `feat(zenith_git): three-pane merge view with accept left/right and apply`
- Done when: a real `git merge` conflict opens in "Merge: <file>", ⌥⌘← / ⌥⌘→ resolve the active conflict, Apply stages the file.

### Chunk 37.3 — file list, whole-file actions, binary and modify/delete, abort file

- Goal: the left column and the special states.
- Files: NEW `crates/zenith_git/src/merge_files.rs`; EDIT `merge_view.rs`.
- Steps:
  1. List model: `Vec<FileRow { path: RepoPath, kind: ConflictFileKind, left: Option<usize>, resolved: bool }>`, built from `cached_status()` conflicted entries + paths that were conflicted when the view opened and are not now (resolved). `left` = conflict count for the open file only (others `None`, shown without a pill; counting every file would open every buffer).
  2. Header: `format!("{} {} into {}", kind.label(), theirs, ours)` from the first `ConflictRegion` branch names; if no region yet, `kind.label()` only.
  3. Rows: click / Enter switches the view's file (reuse `open` logic). Arrow keys move selection (`menu::SelectNext`/`SelectPrevious` handlers).
  4. Footer: "Accept Yours" → `run_git(["checkout","--ours","--",path])` then `["add","--",path]`; "Accept Theirs" same with `--theirs`; if the open file has `initial_count - left > 0` resolved hunks, first `window.prompt(Warning, "Replace your resolved hunks?", None, &["Cancel","Replace"])`. Progress: `zenith_ui::Progress::new("files-resolved", resolved / total, "Files resolved")` + text `"{r} of {t} files resolved · {n} conflicts left"` (n = open file's left count).
  5. Binary card (kind `Binary`): sizes from `run_git(["cat-file","-s",":2:<path>"])` and `":3:<path>"`, formatted with `util::size::format_file_size` (used in `history_view.rs:24`); radios `ZRadio::new("keep-yours", "Keep yours · 184 KB", selected)`; primary "Resolve" runs checkout `--ours`/`--theirs` + add. "Open both externally": OUT (§10 Q5), do not render.
  6. Modify/delete card: `DeletedByThem` text "Deleted on <theirs>, modified on <ours>."; "Keep file" → `["add","--",path]`; danger "Delete file" → prompt then `["rm","--",path]`; "Show yours" opens the working file in a normal editor tab. `DeletedByUs` mirrors it.
  7. Abort: prompt `&["Keep Merging", "Abort File", "Abort Merge"]` (index 0 = default, safe). "Abort File" → `["checkout","-m","--",path]` (restores the conflicted file; resolutions in it are lost) then reload; "Abort Merge" → `kind.abort_args()`, then close the tab.
  8. Loading state: until the conflict set and side buffers are ready, render 4 `Skeleton` rows per pane and disable toolbar buttons.
- Tests (temp repo with real git via `std::process::Command`, project on `RealFs`, same setup as UI-36 36.4's `runs_in_a_real_repo`):
  - `accept_theirs_whole_file`: conflict in `a.txt`; Accept Theirs → file content equals the theirs side; `git diff --name-only --diff-filter=U` empty.
  - `modify_delete_keep_file`: delete on theirs, modify on ours; Keep file → `git status --porcelain` shows `M  a.txt` (or `A`), no `UD`/`DU`.
  - `abort_file_restores_markers`: resolve one hunk, Abort File → file contains `<<<<<<<` again.
  - `abort_merge_clears_state`: Abort Merge → `.git/MERGE_HEAD` gone.
  - `binary_resolve_keeps_yours`: binary file with a NUL byte; Keep yours → bytes equal ours.
  - `untrusted_abort_skips_hooks`: hook file writing a marker is not run (copy of UI-36's hook test).
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: security (paths after `--`, untrusted hooks), code-reviewer (data loss paths), accessibility.
- Commit: `feat(zenith_git): conflict file list, whole-file accept, binary and modify/delete states`
- Done when: board cards 1, 2, 3, 4, 5 reproduce on a scratch repo (except "Open both externally").

## 6. Upstream hooks

None. All code in `crates/zenith_git` (created by UI-36 36.4), `crates/zenith_menus` (fork), `assets/keymaps/zenith.json` (fork).

## 7. Visual acceptance

Against board 38, on a scratch repo with a two-file text conflict, one binary conflict and one modify/delete:
- [ ] "Merge: <file>" tab with a merge icon; left column 290 px with caps headers, ⚠ rows 40 px, "N left" amber pill on the open file, resolved rows with green "done".
- [ ] Toolbar 40 px: ↑ ↓, "Conflict k of n" 14 px semibold, green "✓ r resolved", amber "⚠ l left"; Accept Left / Right with key hints ⌥⌘← ⌥⌘→; Apply disabled (opacity .4) until all resolved; Abort with red border.
- [ ] Pane headers 30 px: "Yours · <branch>", "Result", "Theirs · <branch>" with read-only / editable badges.
- [ ] Side panes tint conflicts orange (`T::CONFLICT_BG`), active conflict highlighted in all three and centred after ↑ / ↓.
- [ ] Known differences (accepted): no hatched filler, no per-line alignment, no auto-merged tint, upstream's "Use …" buttons above each Result conflict instead of » « × in a middle gutter.
- [ ] Binary card radios and Resolve; modify/delete card; abort prompt has "Keep Merging" focused.
- [ ] Keyboard: Tab from toolbar to Result editor; ⌥↓ / ⌥↑ move between conflicts; ⌘↩ applies when all resolved; focus ring visible on toolbar buttons.

## 8. Risks and pitfalls

- **Data loss.** `checkout --ours/--theirs`, `rm`, `checkout -m`, `--abort` discard work. Each has a prompt (D4) and a test. Never pass a path without `--` before it.
- **Entity re-entrancy.** `refresh` runs from a `ConflictSet` subscription; it must not `update` the `ConflictSet` or the Result buffer synchronously in a way that re-emits into itself. Only side buffers change in `refresh`.
- **Side buffers as project buffers.** `Buffer::local` buffers are not in the project; do not save them; `Item::is_dirty` must follow the Result buffer only (pattern `history_view.rs:829-841`).
- **Stale rows.** `rows` must be recomputed on every update before `reveal` uses them; index with `get`, never `[]` (panics on an empty list after Accept).
- **Keymap clash.** `cmd-alt-left/right` are editor bindings upstream; the `ZenithMergeView` context must be on an ancestor of the editors. Test `keyboard_accept_in_result_editor` proves it.
- **Weak-model trap:** writing a new conflict-marker parser. Forbidden: use `ConflictSet` (D1).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop AFTER UI-36 chunk 36.4 is merged; create branch ui/37-merge-conflicts.
Follow ONLY this plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-37-merge-conflicts.md
and ERRATA-UI-00-01.md in the same folder. Do chunk 37.1 now; repeat for 37.2 and 37.3, one commit each.
Fork rules:
- All code in crates/zenith_git (GPL-3.0-or-later). This plan touches no upstream file.
- Keys only in assets/keymaps/zenith.json.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Every git command goes through zenith_git::runner::run_git, with "--" before paths.
- Conventional commits only.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  the chunk's cargo nextest and cargo clippy lines
If an API in the plan does not compile, STOP and report it with file:line; do not invent another.
Never push. Never edit upstream files. Never delete, skip or weaken a test. A hanging test is a failed test.
Report: files changed, gate commands with exit codes, screenshots the owner must take (plan §7).
```

## 10. Open questions for the owner

1. Line-aligned panes with hatched filler (board) need a 3-pane alignment engine (about 600 lines, high risk). Accept "scroll by conflict" for now? Recommendation: yes.
2. Auto-merged hunk count and tint: git does not record them. Computing them needs stage `:1:` vs `:2:`/`:3:` diffs. Build later? Recommendation: later.
3. "Incoming commits" list and "Merge options" checkboxes (NOTES: invented). Drop? Recommendation: drop; "Stage file after Apply" is always on.
4. Board shows ⎋ on Abort. Esc aborting a merge is dangerous. Keep Esc unbound? Recommendation: unbound.
5. "Open both externally" for binary files: which app? Recommendation: drop for now.
6. Keys ⌥↑ / ⌥↓ for previous / next conflict are my proposal (board shows none; JetBrains uses F7 / ⇧F7, which Zenith gives to the debugger). OK?
