# UI-39 — Diff and compare

| | |
|---|---|
| Boards | v3 `g6-vcs/40-diff-and-compare.html` (+ `.png`), `g6-vcs/NOTES.md` |
| Feature plan | project-docs/plan/10-git-merge-rebase.md (milestone 6: compare branches / revision) |
| Depends on | UI-00 0.1, UI-01 1.3 (`Badge`), **UI-36 36.4** (`zenith_git` crate exists) |
| Tier | T1 (keys and one toolbar item; no processes, no parsing) |
| Size | S, 2 chunks, about 4 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_git` (module `diff_counter`), `assets/keymaps/zenith.json` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Colours per UI-00. ERRATA-UI-00-01.md patterns apply.

Most of board 40 already exists upstream. This plan is short on purpose: it binds the board's keys and adds the one missing piece ("Difference 3 of 9"). Everything else is a one-line BUILT row.

## 1. Target (what the board shows)

- Tab "Compare: main ↔ feat/checkout-v2". Toolbar 36 px: ref chips "main", swap ⟳, "feat/checkout-v2" (accent chip), "Compare with… ▾", ↑ ↓ and "Difference 3 of 9", segmented "Side-by-side | Unified", "Ignore whitespace ▾", checkbox "Collapse unchanged".
- Left: "CHANGED FILES 9 +173 −57" tree grouped by directory, rows with "+18 −6" and status letter (M accent, A green, D red); footer "Group by directory ⌘⇧↓ files".
- File header "OrderController.php app/Http/Controllers modified"; side headers "main f03d9b2 read-only" | "feat/checkout-v2 working copy editable".
- Side-by-side rows 24 px, deleted `--diff-del-bg` with `--diff-del-word`, added `--diff-add-bg` + word, modified line `--diff-mod-bg` + `--diff-mod-word`, sign column "−" "+" "~" (colour never the only cue); collapsed regions "14 unchanged lines ⌘+ expand" (26 px, `--row-tint`).
- Card A: unified mode, old/new line numbers. Card B: gutter markers (added green bar, modified blue bar, deleted red triangle) and a rollback popover "Lines 29-30 · changed", "Rollback ⌘⌥Z", "Restores these 3 lines from main. Undo with ⌘Z."
- States: C loading (skeleton), D identical "No differences · main and feat/checkout-v2 point at the same tree." + "Compare with another revision…", E binary / too large "Binary file: 184 KB → 212 KB. Files over 2 MB show size only." + "Open in default app", F error "fatal: bad revision 'release/2.5'" + "Pick another ref…", "Retry ⌘R".

NOTES.md assumptions (§10): F7 / ⇧F7, ⌘⌥Z rollback; 2 MB large-file limit is a placeholder.

## 2. Today (verified in code)

| Board element | Status | Where | Gap |
|---|---|---|---|
| Compare branch with working copy | BUILT | `git::CompareWithBranch` / `git::DiffBranch` (`crates/git_ui/src/project_diff.rs:57-66`), `BranchDiff` tab "Changes since <ref>" (`crates/git_ui/src/branch_diff.rs:472-475`, base label `:771`), merge-base diff `DiffBase::Merge` (`crates/project/src/git_store/diff_buffer_list.rs:27-32`); menu row "Compare with Default Branch" (`crates/zenith_menus/src/bar_items.rs:116`) | Tab title text differs ("Changes since main" vs "Compare: main ↔ …"). Accept. |
| Changed-files tree with +/− | BUILT | git panel branch mode (`crates/git_ui/src/git_panel/branch_mode.rs:5-10`), `diff_stats: true` (`assets/settings/default.json`, git_panel block), tree view setting `tree_view` | Lives in the git panel, not inside the tab. Accept (§10 Q1). |
| Side-by-side / unified + toggle | BUILT | `SplittableEditor` (`crates/editor/src/split.rs:534`), toggle toolbar `DiffStyleControls` (`split.rs:419`), `"diff_view_style": "split"` (`default.json:438`), auto-unified under `minimum_split_diff_width` 100 (`default.json:445`) | none |
| Word-level highlights | BUILT | `"word_diff_enabled": true` (`default.json:1759`); colours `version_control.word_added/deleted` set by UI-00 | Modified-line blue tint (`--diff-mod-*`) is not an upstream concept (a change = delete + add). Accept. |
| Collapsed unchanged regions + expand | BUILT | multibuffer excerpts with expand controls (`editor::ExpandExcerpts`, `assets/keymaps/default-macos.json:1008`) | Board text "14 unchanged lines ⌘+ expand" differs. Accept. |
| Gutter markers added / modified / deleted | BUILT | git gutter + `"hunk_style": "staged_hollow"` (`default.json:1946`) | none |
| Rollback popover, ⌘⌥Z | BUILT | hunk controls "Restore" (`crates/git_ui/src/project_diff.rs:860`, `solo_diff_view.rs:856`); `cmd-alt-z` → `git::Restore` (`default-macos.json:224`) | Board key matches upstream. |
| Next / previous difference | BUILT (keys differ) | `editor::GoToHunk` / `GoToPreviousHunk` (`crates/editor/src/actions.rs:607-609`), JetBrains base keymap `ctrl-alt-shift-down/up` (`assets/keymaps/macos/jetbrains.json:63-64`), macOS `cmd-f8` / `cmd-shift-f8` (`default-macos.json:1011-1012`) | Board F7 / ⇧F7: F7 is `debugger::StepInto` in the JetBrains keymap (`jetbrains.json:18`). Bind F7 only inside diff tabs (39.1). |
| "Difference 3 of 9" counter | MISSING | none | 39.2 |
| Ignore whitespace | MISSING / UPSTREAM-HEAVY | `BufferDiff` has no whitespace mode | OUT (§10 Q2) |
| Two arbitrary refs (A vs B, neither the working copy) | MISSING | `DiffTreeType::Since { base, head }` exists in `crates/git/src/status.rs:501-513` but no view uses it for two refs | OUT (§10 Q3); single commits: `CommitView` (`crates/git_ui/src/commit_view.rs:203`) |
| Empty "No changes" state | BUILT | `DiffMultibuffer::new(.., "No changes", ..)` (`branch_diff.rs:315`), empty pane context `"EmptyPane"` (`crates/git_ui/src/diff_multibuffer.rs:920`) | Text differs. Accept. |
| Loading skeleton, binary / too large card, bad-revision card | PARTIAL / OUT | upstream loads progressively (`diff_multibuffer.rs:40`); refs come from a branch picker so a bad revision cannot be typed | Accept upstream (§10 Q4). |

## 3. Decisions

- **D1. No new compare view.** Upstream's `BranchDiff` + split diff covers the board's main case (base branch vs working copy, editable right side). Rejected: a Zenith compare Item with its own file tree (duplicates upstream; heavy).
- **D2. F7 / ⇧F7 only in diff tabs.** Context `"GitDiff > Editor"`: `DiffMultibuffer` sets `key_context("GitDiff")` (`diff_multibuffer.rs:920`), and a deeper context wins over the JetBrains `Workspace` F7 binding. Outside diff tabs F7 stays Step Into.
- **D3. "Difference k of n" is a toolbar item** in `zenith_git`, shown when the active item acts as an `Editor` and sits inside a `GitDiff` view, i.e. when `item.act_as::<SplittableEditor>(cx)` is `Some` (`BranchDiff` and `ProjectDiff` answer it: `branch_diff.rs:597-607`, `project_diff.rs:525-535`). n = number of diff hunks in the right-hand editor's multibuffer; k = 1 + number of hunks that start before the newest cursor row (0 when the cursor is above the first). Pattern for registering: `crates/zenith_markdown/src/zenith_markdown.rs:40-85` (subscribe to `workspace::Event::PaneAdded`, `toolbar.add_item`).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| "Difference 3 of 9" | `Label::new(format!("Difference {k} of {n}")).size(LabelSize::Custom(T::FS_SMALL))` in a `ToolbarItemView` at `ToolbarItemLocation::PrimaryRight` | `c.text_muted` | 12 px, toolbar height upstream |
| ↑ ↓ next to it | `IconButton::new("prev-diff", IconName::ChevronUp)` / `ChevronDown`, `.tooltip(Tooltip::for_action("Previous Difference", &editor::actions::GoToPreviousHunk, cx))`, click dispatches the action to the editor's focus handle | ghost | 24 px |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```

### Chunk 39.1 — F7 / ⇧F7 in diff tabs

- Goal: board keys for next / previous difference.
- Files: EDIT `assets/keymaps/zenith.json`; NEW test in `crates/zenith_git/src/diff_counter.rs` (module created here with only the test; 39.2 fills it).
- Steps:
  1. Append a block to `assets/keymaps/zenith.json`:
     ```json
     {
       // Next / previous difference in diff tabs, as in PhpStorm's diff viewer. F7 stays Step Into elsewhere.
       "context": "GitDiff > Editor",
       "bindings": {
         "f7": "editor::GoToHunk",
         "shift-f7": "editor::GoToPreviousHunk"
       }
     }
     ```
- Tests: `#[gpui::test] fn f7_resolves_to_go_to_hunk_in_git_diff(cx)`: load `default-macos.json`, `macos/jetbrains.json` and `zenith.json` with the `bind_keymap` helper (copy `crates/zenith_local_history/src/history_view_tests.rs:15-30`); assert that `cx.key_bindings().borrow().bindings_for_action(&editor::actions::GoToHunk)` (`crates/gpui/src/keymap.rs:95`) yields a binding with keystroke `"f7"` whose context predicate prints `GitDiff > Editor`. Fails without the block.
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Commit: `feat(zenith_git): F7 and Shift-F7 move between differences in diff tabs`
- Done when: in "Changes since main", F7 jumps to the next hunk; in a normal editor during a debug session F7 still steps in.

### Chunk 39.2 — "Difference k of n" toolbar item

- Goal: the board's counter with ↑ ↓.
- Files: EDIT `crates/zenith_git/src/diff_counter.rs`, `crates/zenith_git/src/zenith_git.rs` (`init` registers it).
- Steps:
  1. Pure function (unit-tested):
     ```rust
     /// `starts` = first row of each hunk in order; `cursor` = the newest cursor row.
     pub fn position(starts: &[u32], cursor: u32) -> (usize, usize) {
         let n = starts.len();
         let k = starts.iter().take_while(|start| **start <= cursor).count();
         (k, n)
     }
     ```
  2. `pub struct DiffCounter { editor: Option<WeakEntity<Editor>>, _subscription: Option<Subscription> }` with `impl ToolbarItemView` (`crates/workspace/src/toolbar.rs`; pattern `zenith_markdown.rs:387-403`): in `set_active_pane_item`, `let editor = item.and_then(|i| i.act_as::<SplittableEditor>(cx)).map(|s| s.read(cx).rhs_editor().clone())` (`split.rs:558`); subscribe `cx.subscribe(&editor, |_, _, _: &EditorEvent, cx| cx.notify())`; return `ToolbarItemLocation::PrimaryRight` when `Some`, else `Hidden`.
  3. Render: read the editor; `let snapshot = editor.buffer().read(cx).snapshot(cx); let starts: Vec<u32> = snapshot.diff_hunks().map(|h| h.row_range.start.0).collect();` (`crates/multi_buffer/src/multi_buffer.rs:3538`, field `row_range` `:137`); cursor row = `editor.selections.newest_anchor().head().to_point(&snapshot).row` (`crates/editor/src/selections_collection.rs:301`). Show nothing when `n == 0`. `diff_hunks()` walks every hunk: fine for typical diffs; if n > 5 000, show "Many differences" and skip the walk on later renders (cache `n` per `snapshot.version`; shortcut comment required).
  4. Registration in `zenith_git::init`: copy `zenith_markdown.rs:40-85` (`observe_new` workspace → for each existing pane and on `Event::PaneAdded`, `pane.toolbar().update(cx, |t, cx| t.add_item(cx.new(|_| DiffCounter::default()), window, cx))`).
- Tests:
  - `position_cases` (`#[test]`): `position(&[3,10,20], 0) == (0,3)`; `(&[3,10,20], 10) == (2,3)`; `(&[], 5) == (0,0)`.
  - `#[gpui::test] counter_follows_cursor`: FakeFs project, open a `BranchDiff`-like view is heavy; instead build a `SplittableEditor` over a buffer with a `BufferDiff` the way `crates/git_ui/src/solo_diff_view.rs` tests do (read one of its tests and copy the setup), activate it, then assert the counter label is `"Difference 1 of 2"` after `GoToHunk`.
- Gate: preamble; `cargo nextest run -p zenith_git` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: performance (render-path hunk walk), accessibility (buttons labelled).
- Commit: `feat(zenith_git): difference counter in diff tab toolbars`
- Done when: a diff tab shows "Difference k of n" right of the toolbar; F7 advances k.

## 6. Upstream hooks

None.

## 7. Visual acceptance

Against board 40 (open "Compare with Default Branch" on a branch with 9 changed hunks):
- [ ] Side-by-side by default; the toolbar toggle switches to unified; narrow windows fall back to unified.
- [ ] Added / deleted rows and word highlights use the UI-00 diff colours.
- [ ] Unchanged regions collapsed with an expand control.
- [ ] Gutter bars on a modified file; hovering a hunk shows "Restore"; ⌘⌥Z restores; ⌘Z undoes.
- [ ] Toolbar shows "Difference k of n" with ↑ ↓; F7 / ⇧F7 move; k updates.
- [ ] Known differences (accepted): tab title "Changes since main", file tree in the Git panel, no "Ignore whitespace", no two-ref compare, upstream empty / loading states.

## 8. Risks and pitfalls

- **F7 leaking out of diff tabs.** The context must be exactly `"GitDiff > Editor"`; the test asserts it.
- **Render cost.** `diff_hunks()` on every render of a huge diff; cache by snapshot version above 5 000 hunks.
- **Wrong editor.** In split mode the left editor is read-only; count on `rhs_editor()` (the right, editable one), where the cursor lives.
- **Weak-model trap:** building a new compare Item. Forbidden by D1.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop after UI-36 chunk 36.4 is merged; create branch ui/39-diff-and-compare.
Follow ONLY this plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-39-diff-and-compare.md
and ERRATA-UI-00-01.md in the same folder. Do chunk 39.1 now, then 39.2, one commit each.
Fork rules:
- All code in crates/zenith_git (GPL-3.0-or-later); keys only in assets/keymaps/zenith.json. No upstream file changes.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Conventional commits only.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_git ; cargo clippy -p zenith_git --tests -- -D warnings
If an API in the plan does not compile, STOP and report it with file:line.
Never push. Never edit upstream files. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, screenshots the owner must take (plan §7).
```

## 10. Open questions for the owner

1. Changed-files tree inside the compare tab (board) vs upstream's Git panel branch mode? Recommendation: keep upstream.
2. "Ignore whitespace": needs `BufferDiff` support upstream (UPSTREAM-HEAVY). Ask upstream or drop? Recommendation: drop; file an upstream issue.
3. Compare two refs where neither is the working copy (e.g. `main` vs `release/2.4`): a new view on `DiffTreeType::Since` (about 400 lines). Build later? Recommendation: later; single commits already open in the commit view.
4. Binary / over-2 MB card and the bad-revision card: upstream shows its own states. Accept? Recommendation: accept.
5. F7 / ⇧F7 inside diff tabs (board) while F7 is Step Into elsewhere: OK?
