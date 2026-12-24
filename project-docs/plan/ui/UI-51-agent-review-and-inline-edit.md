# UI-51 — Agent review and inline agent edit

| | |
|---|---|
| Boards | v3 `g11-system-agents/63-agent-review.html` (+ `.png`), original `AgentReview.dc.html`, `InlineAgentEdit.dc.html` |
| Feature plan | project-docs/plan/23-agent-review-queue.md (M1 merged in fork, `aa2247a2d2` + fixes) |
| Depends on | UI-00, UI-01 chunks 1.1 (keycaps), 1.2 (`ZButton`), 1.3 (`Badge`, `Spinner`), 1.6 (`ZBanner`, `EmptyState`); UI-50 chunk 50.2 (`popover::{avatar_letter, avatar_color}` helpers); UI-03 owns the tool-window header look |
| Tier | **T2.** It changes how agent edits are kept, rejected and undone on the user's files (owner rule: agent edits are T2). Opus plan (this), gates, Opus review R1 on the full diff, R2 on the fix diff, cap 3. `security-engineer` reviews chunk 51.3. |
| Size | M, 4 chunks, about 12 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_agent_review` (existing) |

Fork checked at `e18075c028` (branch `develop`).

## 1. Target (what the board shows)

Window: right tool window "Review" (360 px, today's `default_size`), center hunk diff tab, status bar.

### 1a. Review tool window (right)
- Session block, per agent thread: 18 px avatar letter (agent colour, as UI-50), title 13 px weight 600 ("Fix rounding in CouponService::percentage"), below it a status tag (`Needs review` warn tag 18 px, radius 5, 11 px / 600) and the branch in mono 12 px `c.text_muted`.
- Turn row (28 px): chevron, "Turn 2", "4 files" muted, `+84 −12` (`s.success` / `s.error`), "↶ Revert turn" ghost link at the right.
- File rows (28 px, indent 20): status letter `M` / `A` (accent / ok), file-type badge, name 13 px, directory 12 px muted, `+N −M`, on hover or selection a ✕ (reject) and ✓ (keep) icon button. One row selected (`c.element_selected`). One file has a `Mixed` warn tag.
- Earlier turn collapsed: "› Turn 1 ✓ Kept 2 files +31 −5".
- Running session: spinner + `Running` info tag + "turn 1 · 1 file so far, not ready to review".
- Needs-input session: warning icon + `Needs input` warn tag + "waiting to run vendor/bin/pest".
- "CHECKS ON PENDING CHANGES": Inspections "2 warnings in 4 files", Tests "Not run yet".
- Footer (fixed, border top): `Keep All ⌥⌘⏎` primary, `Reject All`, `▷ Run checks` ghost, help text "Keep marks reviewed. Reject restores from the checkpoint and can be undone with ⌘Z".

### 1b. Center hunk diff tab
- Tab "Review: Money.php 3 hunks"; breadcrumbs; info bar `Needs review` tag + "Claude Code, turn 2 · checkpoint agent:fix-coupon:2" + "Next file ⌥⌘]".
- Per hunk header 32 px (`c.border` bg): symbol name ("Money::percentage()"), `Reject ⌥⌘Z`, `Keep ⌥⌘Y` (primary, focus ring on the first). Kept hunk header shows "✓ Kept" and "↶ Undo".
- Diff lines 24 px mono, `--diff-add-bg` / `--diff-del-bg`, `+` / `−` marks.

### 1c. Strip
1. Inline edit prompt: prompt field, `Submit ⏎`, `Cancel Esc`, model "Zed Agent".
2. Inline edit streaming: "Editing 1 line", progress bar, `Stop ⌘.`.
3. Inline edit result: diff, `Accept ⌘⏎`, `Reject ⌘⌫`, `Retry`, `+1 −1`.
4. Agent popover (owned by UI-50).
5. Keep All undo toast: "Kept 4 files from turn 2 / Queue is empty. Checkpoint kept in Local History.", `Undo ⌘Z`. Note: Reject All shows the same toast with "Rejected 4 files".
6. Empty "Nothing to review / Agent changes from Zed Agent, Claude Code and other agents will queue here."; error card "Could not restore Coupon.php / The file changed on disk. Reload it, then reject again."

Keyboard (board): Tab order file list → Keep/Reject per hunk → Keep All → Reject All; focus ring on the first hunk's Keep; ⇧⌥R (board) toggles the panel. Status is icon + word, never colour alone.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Panel, right dock, toggle, badge count | BUILT | `crates/zenith_agent_review/src/panel.rs:824-879` (`position` Right, `default_size` 360, `icon_label` pending count) | none |
| Thread row (title, status word, turn) | PARTIAL | `panel.rs:575-612` | No avatar; status is an orange pill for every state (board: tone per state); no sub-line |
| File rows with +/-, Keep, Reject | PARTIAL | `panel.rs:613-666` | Text buttons always visible (board: ✕ ✓ icons on hover/selection); no M/A letter, no file icon |
| Turn grouping | MISSING | rows are flat thread → files → actions (`panel.rs:229-307`) | Data exists: `ThreadReview.turns: Vec<Turn { number, files: Vec<TurnFile { buffer, created, .. }> }>` (`queue.rs:66-86`) |
| Revert turn (latest), confirm, partial-failure report | BUILT | `panel.rs:418-534`, `queue.rs:262 revert_turn` | Moves from the actions row to the turn row |
| Keep All / Reject All per thread | BUILT | `panel.rs:404-414`, `queue.rs:221-230` | Board has one project-wide footer |
| Keep All across the project | BUILT | `queue.rs:232 keep_all_in_project`, action `KeepAll` registered on the workspace (`zenith_agent_review.rs:60-64`) | none |
| Reject All across the project | MISSING | none | New `reject_all_in_project` |
| Undo of a Reject | BUILT upstream | `action_log/src/action_log.rs:978 pub fn undo_last_reject(&mut self, cx) -> Task<()>`; `reject_all_edits` stores it (`:923-960`) | No UI offers it |
| Undo of a Keep | MISSING upstream | `ActionLog` has no un-keep (public fns `action_log.rs:533-1039`) | Cannot be built without an upstream change. See Q1 |
| Toasts | BUILT upstream | `notifications::status_toast::StatusToast::new(text, cx, |this, cx| this.icon(..).action(label, f))` (`crates/notifications/src/status_toast.rs:20,43,53`), shown with `Workspace::toggle_status_toast` (`workspace/src/workspace.rs:8988`); example `git_ui/src/clone.rs:50-58` | UI-18 restyles toasts later; this plan only uses the API |
| Empty state | PARTIAL | `panel.rs:748-764` | Text differs; board uses an icon + title + description |
| Reject failure | PARTIAL | modal `detach_and_prompt_err` (`panel.rs:395-400`) | Board: inline error card in the panel |
| Mixed marker | MISSING (deferred by plan 23 M1) | none | See Q2 |
| Checks on pending changes, Run checks | MISSING (plan 23 M4) | none | OUT here; see Q3 |
| Branch under the session title | MISSING | `AcpThread::work_dirs()` (`acp_thread.rs:4467`) gives folders, not a branch | OUT (needs a repository lookup per row); see Q4 |
| Center hunk diff with Keep/Reject per hunk | BUILT upstream | `agent_ui/src/agent_diff.rs:41 AgentDiffPane`, opened by `queue.rs:341 open_diff`; keys `cmd-alt-y` Keep, `cmd-alt-z` Reject (`assets/keymaps/default-macos.json:231-238`) match the board's ⌥⌘Y / ⌥⌘Z | Look from UI-00 theme only |
| Hunk symbol names, "Kept / Undo" hunk header, info bar with checkpoint label, Next file ⌥⌘] | UPSTREAM-HEAVY | inside `agent_diff.rs` render (`:693`, `:1074`) | OUT |
| Inline agent edit (prompt, streaming, result) | BUILT upstream, different look and keys | `agent_ui/src/inline_prompt_editor.rs:824 render_buttons` (Start, Stop = Esc, Restart, Accept = Enter); bound `ctrl-enter` `assistant::InlineAssist` (`default-macos.json:1013`) | Restyle beyond the theme is upstream-heavy. OUT; see Q5. **Gone since 2026-12-24:** upstream removed the Inline Assistant (merge of `61d40031a8`); its entries are now "Add to Agent Thread" |
| Status bar "Claude Code: 4 files waiting for review" | BUILT | `status.rs:39 status_text` ("… waiting for review (4 files)") | Wording differs slightly; keep |
| Panel key ⌘⇧0, Revert Turn ⇧⌥R | BUILT | `assets/keymaps/zenith.json:33,145-154` | Board says ⇧⌥R toggles; see Q6 |

## 3. Decisions

1. **One panel, rebuilt rows; no new crate.** All changes stay in `zenith_agent_review/src/panel.rs` and `queue.rs`. The list stays a `uniform_list` with one row height (28 px). The board's two-line session block becomes two rows: `Session` (avatar, title, tag) and `SessionDetail` (sub-line). Rejected: a variable-height `list` (more code, scroll anchoring changes).
2. **Turn grouping rule.** A pending file (in `action_log.changed_buffers`) belongs to the newest turn whose `Turn.files` contains its buffer (by `EntityId`); a pending file found in no turn belongs to the newest turn. Turns are listed newest first. The newest turn is expanded; older turns are one collapsed row each. A turn with zero pending files shows a `Reviewed` ok tag and its file count, without +/- (the action log forgets kept lines). Rejected: "Kept" (a reviewed turn may have been rejected); see §7.
3. **Revert turn only on the newest turn row** (unchanged behaviour of `revert_latest_turn`, `panel.rs:418`), keeping its confirm prompt and partial-failure report. The prompt already warns that it also undoes the user's own edits.
4. **Footer acts on the whole project.** `Keep All` = existing `keep_all_in_project`. `Reject All` = new `reject_all_in_project`, which refuses while any thread of the project is running (same rule and message as Revert Turn, because a reject while the agent writes races it). Per-thread Keep All / Reject All buttons go away from the rows; the per-thread actions stay reachable with the existing keys on a selected row (`KeepAll`, `RejectAll` handlers `panel.rs:404-414`).
5. **Undo:** Reject (file or all) shows a toast with `Undo`, which calls `ActionLog::undo_last_reject` on each affected thread. Keep shows a toast without Undo ("Checkpoint kept in Local History" is still true: the user can restore from Local History). Rejected: faking un-keep by re-applying text (would lose the agent-edit tracking and could clobber user edits).
6. **Errors inline, not modal**, for file reject failures: the panel holds `last_error: Option<(SharedString, SharedString)>` (title, message) shown as a `ZBanner` (Tone::Error) above the list with a close button; it clears on the next successful action. Revert Turn keeps its modal confirm (destructive, needs explicit consent).
7. **No changes upstream.** The center diff and inline edit keep upstream's UI; Zenith Dark colours them (UI-00).
8. **Security rules this plan keeps** (T2): never revert or reject while the agent is generating; never touch a file with no checkpoint (existing `RevertOutcome.missing`); every reject is undoable; no confirm for Reject (undoable, board) but always confirm Revert Turn (it also removes user edits); the Undo toast acts only on the threads that were rejected, captured at reject time by `EntityId`, never "all threads now".

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / setting | Size |
|---|---|---|---|
| Session row | `ListItem` (existing `item` closure, `panel.rs:543`) + avatar `div().size(px(18.)).rounded_full()` + `Label` weight SEMIBOLD + `zenith_ui::Badge::new(word, tone)` | avatar per UI-50; title `c.text` | 28 px row |
| Status tag | `Badge::new("Needs review", Tone::Warn)`, `("Running", Tone::Info)`, `("Needs input", Tone::Warn)`, `("Done", Tone::Ok)` | `Tone::colors(&theme)` (UI-01 1.3) | 18 px, 11 px |
| Session detail | `Label::new(text).size(LabelSize::Small).color(Color::Muted)`; running adds `Spinner::new("Running").size(px(12.))`, needs input adds `Icon::new(IconName::Warning).color(Color::Warning)` | `c.text_muted` | 28 px |
| Turn row | `ListItem` with `Disclosure`-like chevron `Icon::new(IconName::ChevronDown / ChevronRight)`, "Turn N", "N files", `+N` `Color::Created`, `−M` `Color::Deleted`; newest turn: `Button::new(.., "Revert turn").style(ButtonStyle::Subtle).start_icon(IconName::Undo)` | as today | 28 px |
| File row | `ListItem` indent 1, letter `Label` ("M" `Color::Accent`, "A" `Color::Created`), `Icon::from_path(FileIcons::get_icon(path, cx))` (`file_icons/src/file_icons.rs:28`, `ui/src/components/icon.rs:173`), name, dir, +/-, `IconButton` ✕ (`IconName::Close`) and ✓ (`IconName::Check`) shown when the row is selected (`.end_slot`) or hovered (`.end_slot_on_hover`, `list_item.rs:236`) | `c.element_selected` | 28 px |
| Footer | `h_flex().border_t_1().border_color(c.border_variant).p(px(8.))` with `ZButton::primary("keep-all", "Keep All").key_hint(KeyCaps::for_action(&KeepAll, window))`, `ZButton::secondary("reject-all", "Reject All")`, help `Label` 12 px muted | `T::PRIMARY` via ZButton | buttons 24 px |
| Error card | `ZBanner::new(Tone::Error, message).title(title).action(close button)` | `s.error_background`, text `s.error` | auto |
| Empty | `EmptyState::new(IconName::Check, "Nothing to review").description("Agent changes from Zed Agent, Claude Code and other agents will queue here.")` | `c.text_muted` | centered |
| Toast | `StatusToast::new(text, cx, |this, _| this.icon(Icon::new(IconName::Check).color(Color::Success)).action("Undo", f))` | upstream | upstream |

## 5. Build chunks

Each chunk: branch `ui/51-agent-review` from `develop`, one commit per chunk.

### Chunk 51.1 — Turn grouping in the queue (pure logic)

- Goal: a tested function that groups a thread's pending files by turn.
- Files: EDIT `crates/zenith_agent_review/src/queue.rs`, `crates/zenith_agent_review/src/zenith_agent_review.rs` (re-export), `crates/zenith_agent_review/src/tests.rs`.
- Steps:
  1. In `queue.rs` add:
     ```rust
     /// One turn's share of a thread's pending files, newest turn first.
     #[derive(Clone, Debug, PartialEq, Eq)]
     pub struct TurnGroup {
         pub number: u32,
         /// Files the turn changed (pending or not).
         pub touched: usize,
         /// Pending buffers owned by this turn, in action-log order.
         pub pending: Vec<EntityId>,
     }

     /// Rule: a pending buffer belongs to the newest turn whose files contain it, else to
     /// the newest turn. Turns with no files are skipped. Newest first.
     pub fn group_by_turn(turns: &[Turn], pending: &[EntityId]) -> Vec<TurnGroup>
     ```
     Implementation: iterate `turns.iter().rev()`; for each pending id, find the first (newest) turn whose `files.iter().any(|f| f.buffer.entity_id() == id)`; else assign to `turns.last()`. Build `TurnGroup { number, touched: turn.files.len(), pending }` for turns with `files.len() > 0 || !pending.is_empty()`.
  2. Add `TurnGroup, group_by_turn` to the `pub use queue::{..}` list in `zenith_agent_review.rs:18-22`.
- Tests (in `tests.rs`, using the existing `setup`, `start_turn`, `agent_writes`, `end_turn` helpers):
  - `test_group_by_turn_puts_a_file_under_its_newest_turn`: turn 1 writes `a.txt`; turn 2 writes `a.txt` again and `b.txt` (add a helper `agent_writes_file(&setup, "b.txt", "x\n", cx)` modelled on `agent_writes`). Read `thread.turns` and the action log's pending buffer ids; assert `group_by_turn` returns `[TurnGroup { number: 2, touched: 2, pending: [a, b] (any order: compare as sets) }, TurnGroup { number: 1, touched: 1, pending: [] }]`.
  - `test_group_by_turn_unknown_file_goes_to_newest_turn`: pure test with two `Turn { number: 1, files: vec![], held: vec![] }` style values is not possible (fields `pub(crate) held`); write it inside the crate's `tests.rs` (same crate, so `held: Vec::new()` compiles). Pending id not in any turn ⇒ in `number: 2`.
  - `test_group_by_turn_empty`: `group_by_turn(&[], &[]) == vec![]`.
- Gates:
  `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target`
  `df -h ~` (stop if < 30 GiB free)
  `cargo check -p zenith` ; `cargo nextest run -p zenith_agent_review` ; `cargo clippy -p zenith_agent_review --tests -- -D warnings`
- Commit: `feat(zenith_agent_review): group pending files by agent turn`
- Done when: the three tests pass and fail if the "newest turn" rule is changed to "oldest".

### Chunk 51.2 — Session, turn and file rows

- Goal: the panel list of 1a (without footer and checks).
- Files: EDIT `crates/zenith_agent_review/src/panel.rs`, `crates/zenith_agent_review/src/tests.rs`, `crates/zenith_agent_review/Cargo.toml` (add `zenith_ui.workspace = true`, `file_icons.workspace = true`).
- Steps:
  1. Replace `enum Row` (`panel.rs:78-101`) with:
     ```rust
     enum Row {
         Session { thread: WeakEntity<AcpThread>, title: SharedString, agent: SharedString, status: ReviewStatus, pending: usize },
         SessionDetail { thread: WeakEntity<AcpThread>, status: ReviewStatus, turn: u32, pending: usize },
         Turn { thread: WeakEntity<AcpThread>, number: u32, newest: bool, touched: usize, pending: usize, added: u32, removed: u32, running: bool },
         File { thread: WeakEntity<AcpThread>, buffer: WeakEntity<Buffer>, name: SharedString, directory: SharedString, path: Option<Arc<Path>>, created: bool, added: u32, removed: u32 },
     }
     ```
     and `RowKey` with `Session(EntityId)`, `SessionDetail(EntityId)`, `Turn { thread: EntityId, number: u32 }`, `File { thread, buffer }`. Update `RowKey::thread`, `Row::key`, `Row::thread`.
  2. `Row::text` (screen-reader and tests), literal formats:
     - Session: `"{title}, {status word}, {files_word(pending)} to review"`.
     - SessionDetail: Running ⇒ `"turn {turn} · {files_word(pending)} so far, not ready to review"`; NeedsInput ⇒ `"waiting for your approval"`; Review ⇒ `"{files_word(pending)} waiting"`; Idle ⇒ `"done"`.
     - Turn: pending > 0 ⇒ `"Turn {n}, {files_word(pending)}, +{added} −{removed}"`; pending == 0 ⇒ `"Turn {n}, reviewed, {files_word(touched)}"`.
     - File: as today (`panel.rs:156-169`), prefixed by `"modified "` or `"added "`.
     Status words: change `status_word` (`panel.rs:58`) to Review ⇒ `"Needs review"`, keep others.
  3. `rebuild` (`panel.rs:229`): per thread (newest first, same filters as today): push `Session`, then `SessionDetail`; compute pending files as today (`changed_buffers` + `DiffStats::single_file`) into a `HashMap<EntityId, Row::File-data>`; call `group_by_turn(&thread_review.turns, &pending_ids)`; for each group push a `Turn` row (sum +/- over its pending files; `newest` = first group; `running` = `thread_review.is_running()`), and only for the newest group push its `File` rows (`created` from the matching `TurnFile.created`). Older groups are collapsed: no file rows. Keep the selection fallback (`panel.rs:297-305`), mapping `File`/`Turn`/`SessionDetail` to `Session`.
  4. `render_row`: implement per §4. Avatar: `crate::popover::avatar_letter(&agent)` and `crate::popover::avatar_color(&agent, cx)` (from UI-50 chunk 50.2; if UI-50 is not merged, stop and report). Agent name: `thread.read(cx).connection().agent_id().0.clone()` read in `rebuild`, never in render. Badge: `zenith_ui::Badge::new(status_word(status), tone_for(status))` with `fn tone_for(ReviewStatus) -> Tone { Review | NeedsInput => Tone::Warn, Running => Tone::Info, Idle => Tone::Ok }`. File row end slot: `+N`, `−M`, then two `IconButton`s, `IconButton::new(format!("agent-review-reject-{thread_id}-{buffer_id}"), IconName::Close).icon_size(IconSize::Small).tooltip(Tooltip::for_action_title("Reject", &Reject)).aria_label(format!("Reject the agent's edits to {name}"))` and the same with `IconName::Check`, `"Keep"`, `&Keep`. Put the `+N −M` labels in `.end_slot(..)` and, when the row is selected, the two buttons there too; when not selected, give the buttons through `.end_slot_on_hover(..)` (`crates/ui/src/components/list/list_item.rs:231 end_slot`, `:236 end_slot_on_hover`). Keyboard users act with the keys on the selected row, so the buttons need no Tab stop.
     Turn row newest: Revert button with the existing tooltip logic and `.disabled(running)` (move from `panel.rs:705-738`). Older turn rows: chevron right, no button.
  5. Delete the `Row::Actions` rendering (`panel.rs:667-741`); its Keep All / Reject All / Open Diff move: Open Diff = Enter on any row (unchanged `confirm`), Keep All / Reject All = footer (chunk 51.3).
  6. Header label stays "Agent Review" (`panel.rs:805`); UI-03 restyles tool-window headers.
- Tests (update, never delete; the old `row_texts` expectations change because the rows change. Keep each old test and update its literal expectations in the same commit; say so in the commit body):
  - Update `test_panel_lists_a_pending_file_and_keep_removes_it` (`tests.rs:484`). Today's literals are `["Fix nonce, Review, turn 1, 1 file to review", "a.txt, +1 −1", "Actions for turn 1"]` and, after Keep, `["Fix nonce, Done, turn 1, 0 files to review", "Actions for turn 1"]`. New literals: after `run_turn(&setup, "one\n", cx)` ⇒ `["Fix nonce, Needs review, 1 file to review", "1 file waiting", "Turn 1, 1 file, +1 −1", "modified a.txt, +1 −1"]`; the keyboard path becomes `cx.simulate_keystrokes("down down down down")` and `selected() == Some(3)`; after `agent_ui::Keep` ⇒ `["Fix nonce, Done, 0 files to review", "done", "Turn 1, reviewed, 1 file"]`. The `summary(..) == Summary::default()` assertion stays.
  - New `test_two_turns_show_newest_expanded_and_older_collapsed`: turn 1 writes `a.txt`, Keep All; turn 2 writes `b.txt`. Rows: Session, SessionDetail, `"Turn 2, 1 file, …"`, `"modified b.txt, …"` (or `"added b.txt"` when created), `"Turn 1, reviewed, 1 file"`.
  - New `test_running_thread_shows_not_ready_text`: during a running turn with one write, the SessionDetail text is `"turn 1 · 1 file so far, not ready to review"`.
  - Keep `test_opening_a_file_and_toggling_the_panel_renders` (`tests.rs:558`) green: it is the real-workspace render gate.
- Gates: same as 51.1, plus `cargo nextest run -p zenith_agent_review -p zenith_title_bar`.
- Commit: `feat(zenith_agent_review): review rows by session and turn`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: the panel shows the 1a list for a live agent thread; screen reader reads each row's text.

### Chunk 51.3 — Footer, project Reject All, undo toasts, inline errors (security-relevant)

- Goal: the footer of 1a and strip cards 5 and 6 (error).
- Files: EDIT `crates/zenith_agent_review/src/queue.rs`, `panel.rs`, `zenith_agent_review.rs`, `tests.rs`, `Cargo.toml` (add `notifications.workspace = true`).
- Steps:
  1. `queue.rs`:
     ```rust
     /// Why a project-wide reject did not start.
     #[derive(Debug, PartialEq, Eq)]
     pub enum RejectRefused { AgentRunning }

     /// Rejects every pending agent edit of the project's threads. Refuses while any of
     /// them runs. Returns the threads it rejected (for Undo) and the reject tasks.
     pub fn reject_all_in_project(
         project_id: EntityId,
         cx: &mut App,
     ) -> Result<(Vec<WeakEntity<AcpThread>>, Vec<Task<()>>), RejectRefused>
     ```
     Collect threads with `project_id` and `pending_files > 0`; if any thread of the project `is_running()`, return `Err(RejectRefused::AgentRunning)` before touching anything. Else call `reject_all(&thread, cx)` for each and return their weak handles and tasks.
     ```rust
     /// Undoes the last reject of each thread (upstream ActionLog keeps one per thread).
     pub fn undo_reject(threads: &[WeakEntity<AcpThread>], cx: &mut App) -> Vec<Task<()>> {
         threads.iter().filter_map(|t| t.upgrade()).map(|thread| {
             let log = thread.read(cx).action_log().clone();
             log.update(cx, |log, cx| log.undo_last_reject(cx))
         }).collect()
     }
     ```
     (`ActionLog::undo_last_reject`, `action_log/src/action_log.rs:978`.)
  2. Actions: add `RejectAllInProject` to the `actions!` list in `zenith_agent_review.rs:24-34` with doc `/// Rejects every pending agent edit in this project.`; register it on the workspace next to `KeepAll` (`zenith_agent_review.rs:60-64`) calling a new panel-independent fn `reject_all_with_toast(workspace, window, cx)` defined in `panel.rs` (so it works with the panel closed). No default key (the board's keys are proposals, §10).
  3. `reject_all_with_toast`: count pending files first (`summary(project_id).review`); call `reject_all_in_project`. On `Err(AgentRunning)` ⇒ `window.prompt(PromptLevel::Info, "The agent is still working", Some("Reject All is available once every agent turn in this project has ended."), &["OK"], cx)`. On `Ok((threads, tasks))` ⇒ `cx.spawn_in(window, async move |workspace, cx| { for t in tasks { t.await; } workspace.update(cx, |workspace, cx| { let toast = StatusToast::new(format!("Rejected {n} files"), cx, |this, _| this.icon(Icon::new(IconName::Check).size(IconSize::Small).color(Color::Success)).action("Undo", move |_, cx| { for task in undo_reject(&threads, cx) { task.detach(); } })); workspace.toggle_status_toast(toast, cx); }) }).detach()`. `n == 1` ⇒ "Rejected 1 file". Pattern: `git_ui/src/clone.rs:50-58`.
  4. Keep All footer: call `keep_all_in_project`, then the toast `"Kept {n} files"` without action (Decision 5), icon Check / Success.
  5. Panel footer render (below the list, `flex_none`): `ZButton::primary("agent-review-keep-all", "Keep All").key_hint(KeyCaps::for_action(&KeepAll, window)).disabled(self.pending_files == 0).tab_index(0).on_click(..)`, `ZButton::secondary("agent-review-reject-all", "Reject All").disabled(self.pending_files == 0).tab_index(0).on_click(..)` (dispatch `RejectAllInProject`), and the help label "Keep marks reviewed. Reject restores from the checkpoint and can be undone." 12 px `Color::Muted`. Render needs `window`: change `fn render(&mut self, _: &mut Window, ..)` to use `window`.
  6. Inline errors: add field `last_error: Option<(SharedString, SharedString)>`. In `fn reject` (`panel.rs:390`) replace `.detach_and_prompt_err(..)` with a `cx.spawn_in(window, async move |this, cx| { if let Err(error) = task.await { this.update(cx, |this, cx| { this.last_error = Some((format!("Could not restore {name}").into(), format!("{error:#}").into())); cx.notify(); }).ok(); } }).detach()`, where `name` is the file name cloned before spawning. Clear `last_error` at the start of `keep`, `reject`, `keep_all`, `reject_all`. Render above the list: `ZBanner::new(Tone::Error, message).title(title).action(IconButton::new("agent-review-error-close", IconName::Close).tooltip(Tooltip::text("Dismiss")).on_click(cx.listener(|this, _, _, cx| { this.last_error = None; cx.notify(); })))`.
- Tests:
  - `test_reject_all_in_project_refuses_while_running`: start a turn, `agent_writes`, do not end; `reject_all_in_project(project_id, cx) == Err(RejectRefused::AgentRunning)`; file text unchanged (read FakeFs or buffer: still the agent's text).
  - `test_reject_all_in_project_then_undo_restores_agent_text`: turn writes `"one\n"` and ends; `reject_all_in_project` ⇒ Ok with 1 thread; await tasks; buffer text == `"base\n"`; `undo_reject(&threads, cx)`, await; buffer text == `"one\n"`; `summary(..).review == 1`.
  - `test_undo_reject_ignores_threads_that_were_not_rejected`: two threads (second via `connection.new_session` like `setup`), reject only thread A with `reject_all`, call `undo_reject(&[weak B], cx)` ⇒ thread A's buffer stays `"base\n"`.
  - `test_reject_error_text`: build the banner text through a pure helper `pub(crate) fn reject_error(name: &str, error: &anyhow::Error) -> (SharedString, SharedString)` used by `fn reject`; assert `reject_error("Coupon.php", &anyhow::anyhow!("The file changed on disk")) == ("Could not restore Coupon.php".into(), "The file changed on disk".into())`. The wiring (banner shows, close clears it) is checked on screen (§7); forcing a real reject failure in FakeFs is not reliable.
- Gates: as 51.1.
- Commit: `feat(zenith_agent_review): project-wide reject with undo, footer and inline errors`
- Reviewers: `code-reviewer`, `security-engineer` (reject/undo on user files: fail-closed while running, Undo scoped to captured threads), `accessibility-engineer`.
- Done when: Reject All with an agent running shows the info prompt and changes nothing; after it ends, Reject All reverts files and the toast's Undo brings them back.

### Chunk 51.4 — Empty state

- Goal: strip card 6 empty.
- Files: EDIT `panel.rs`.
- Steps: replace the empty branch (`panel.rs:748-764`) with `EmptyState::new(IconName::Check, "Nothing to review").description("Agent changes from Zed Agent, Claude Code and other agents will queue here.")`. Footer is hidden when `rows.is_empty()`.
- Tests: `test_empty_panel_shows_nothing_to_review`: fresh workspace, toggle the panel, `row_texts()` is empty and rendering does not panic (extend `test_opening_a_file_and_toggling_the_panel_renders` pattern; assert through a `#[cfg(test)] pub(crate) fn empty_title(&self) -> &'static str` returning the title constant used in render, value `"Nothing to review"`).
- Gates: as 51.1.
- Commit: `feat(zenith_agent_review): empty review queue state`

## 6. Upstream hooks

None. `AgentDiffPane`, `ActionLog`, the inline assistant and `StatusToast` are used through their public APIs.

## 7. Visual acceptance

With one thread waiting for review over two turns, one running, next to board 63:
- [ ] Session row: avatar letter in the agent colour, title, `Needs review` amber tag; next row muted "N files waiting".
- [ ] "Turn 2 · N files · +a −r" with "Revert turn" at the right; its files below with M/A letter, file icon, +/-.
- [ ] Hover or select a file row: ✕ and ✓ appear; tooltips "Reject ⌥⌘Z"-style key hints show the panel keys (⌘Y, ⌥⌘Z).
- [ ] "Turn 1 · Reviewed · N files" collapsed (board says "Kept"; Decision 2).
- [ ] Running thread: blue spinner, `Running` tag, "turn 1 · 1 file so far, not ready to review".
- [ ] Footer: blue `Keep All` with ⇧⌥Y caps, `Reject All`, help text. No "Run checks" (Q3).
- [ ] Reject All while running: info prompt, nothing changes. After: files revert; toast "Rejected N files" with Undo; Undo restores them.
- [ ] Keep All: toast "Kept N files", no Undo.
- [ ] Reject failure: red banner "Could not restore X" in the panel with a close button.
- [ ] Empty: check icon, "Nothing to review", description.
- [ ] Enter on any row opens the "Review: …" diff; ⌥⌘Y / ⌥⌘Z work per hunk there (upstream).
- [ ] Keyboard walk: ⌘⇧0 focuses the panel; Up/Down move rows; ⌘Y keeps the selected file, ⌥⌘Z rejects it; Tab reaches Keep All then Reject All; Esc returns to the editor.
- [ ] The center diff look follows Zenith Dark only (Q5). (Inline edit was dropped: upstream removed the Inline Assistant, 2026-12-24.)

## 8. Risks and pitfalls

- Re-entrancy: the panel observes the queue, the queue notifies inside action-log updates. Never `update` the queue or a thread from `render`; compute in `rebuild`. `reject_all_with_toast` runs from a workspace action: read summaries first, then call `reject_all_in_project`, then spawn.
- Dropped tasks: `reject_all` returns `Task<()>`; awaiting them inside the spawned task before showing the toast is required, else Undo may run before the reject lands.
- Undo scope: capture `Vec<WeakEntity<AcpThread>>` at reject time. Never recompute "threads with a pending undo" when Undo is clicked: another thread's later reject would be undone by mistake.
- `undo_last_reject` keeps only the last reject per thread. A per-file reject after Reject All replaces it; that matches upstream's own behaviour. Do not try to stack undos.
- Tests are the contract: updating literal row texts in existing tests is allowed only because the rows themselves change; never weaken an assertion to `contains` when an exact value is known.
- `uniform_list` needs equal row heights: do not give the session row two lines.
- `end_slot_on_hover` replaces the end slot on hover: put the +/- labels in both slots so they do not vanish on hover.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor. This work is tier T2 (it changes how agent edits on the user's files are rejected and undone).
Repo: /Users/radiustheme/GithubRepos/zed, branch develop. Create branch ui/51-agent-review from develop.
Follow UI-51-agent-review-and-inline-edit.md, chunk 51.1 only, then stop and report. (Repeat for 51.2, 51.3, 51.4 in order, one commit each, after review of the previous one.)
Fork rules:
- Code only in crates/zenith_agent_review (GPL-3.0-or-later). No upstream file edits.
- Keys only in assets/keymaps/zenith.json (this plan adds none).
- Nothing user-visible says "Zed" except "Zed Agent".
- Never update an entity from render; never drop a Task you need to finish.
- Never revert or reject while an agent turn runs; every reject must stay undoable.
- Use zenith_ui components and theme keys named in the plan; no hard-coded hex.
Gates (after the last edit, unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_agent_review
  cargo clippy -p zenith_agent_review --tests -- -D warnings
A test that hangs counts as failed.
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never delete, skip or weaken a test (updating literal row texts is allowed only where the plan says so).
Report: files changed, gate commands with exit codes, screenshots the owner needs (plan §7).
```

## 10. Open questions for the owner

1. Board shows Undo on "Kept 4 files". Upstream's ActionLog cannot un-keep. Recommendation: Keep toast without Undo (Local History still has the checkpoint); ask upstream for an un-keep API later.
2. "Mixed" marker (user edited during an agent turn). Plan 23 deferred it. Recommendation: separate later chunk, fail closed (mark Mixed when unsure), after plan 23 M2.
3. "Checks on pending changes" and "Run checks" (plan 23 M4: inspections from plan 21, tests from plan 07). Recommendation: a later plan once the test runner (UI-46) lands.
4. Branch name under the session title needs a git lookup per thread work dir. Recommendation: skip until plan 22 M2 (agent worktrees) is decided.
5. Inline agent edit (board strip 1-3) and the center diff's hunk headers, "Kept / Undo" per hunk, info bar, Next file: all inside upstream `agent_ui`. Recommendation: theme only; no fork edits.
6. Keys: board ⌥⌘⏎ Keep All and ⇧⌥R toggle panel. Today ⇧⌥Y Keep All (upstream) and ⌘⇧0 toggle, ⇧⌥R Revert Turn. Recommendation: keep today's keys.
7. "Kept" vs "Reviewed" for a finished turn. Recommendation: "Reviewed" (a turn's files may have been rejected).
