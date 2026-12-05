# UI-50 — Agent worktrees and agent chip popover

| | |
|---|---|
| Boards | v3 `g8-run-agents/49-agent-worktrees.html` (+ `.png`), v3 `g11-system-agents/63-agent-review.html` card 4 "Agent popover" (+ original `AgentPopover.dc.html`) |
| Feature plan | project-docs/plan/22-agent-worktrees.md (config only, owner 2026-11-23), project-docs/plan/23-agent-review-queue.md (M1 merged) |
| Depends on | UI-00 (tokens, theme), UI-01 chunks 1.1 (keycaps) and 1.3 (`Spinner`), plan 23 M1 (`zenith_agent_review`, merged) |
| Tier | T1 (UI over existing queue data; no process spawn, no parsing). Board 49's worktree panel, if the owner reopens it (Q1), is T2: delete and squash run git on the user's repo. |
| Size | S, 2 chunks, about 5 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_title_bar` (existing), `zenith_agent_review` (existing) |

Fork checked at `e18075c028` (branch `develop`).

## 1. Target (what the board shows)

### 1a. Board 49, "Agents" tool window and "Worktree" detail (plan 22)
- Left tool window "Agents" (header 36 px `--h-panel-head`): filter tabs `All 6`, `Running 2`, `Review 1`, `Done 2` and a `+ New` button; group row `LUMEN-GALLERY · main · 6 linked worktrees`; one row per agent worktree: 22 px agent avatar letter (C / X / G), title, branch `agent/<slug>` in mono, status tag (`Needs review` warn, `Running` info with spinner, `Setting up` warn with spinner, `Done` ok, `Error` err), `+N −M` counts, row actions on hover/selection (terminal, review, delete). Row 1 selected (`--sel`), row 3 hovered with a focus ring on Delete. Footer note: "Worktrees live in ~/Sites/lumen-gallery-wt/. Nothing is merged or committed for you."
- Center Item "Worktree": title + `Needs review` tag; facts grid (Agent, Branch, Path, Base, Changes, Setup); buttons `Review changes` (primary), `Open in terminal`, `Open in new window`, `Squash into base…`, `Delete worktree…` (danger); "CHANGES SINCE MAIN" file list with +/-; "LATEST AGENT MESSAGE" (agent-tinted card); "ACTIVITY" timeline; "SETUP HOOK" log (mono).
- Status bar left: "Claude Code (fix-coupon-rounding) waiting for review" (orange).
- Strip: (1) deleted toast with Undo ⌘Z, "archived to refs/archived-worktrees/3c91e0"; (2) empty "No agent worktrees" with `New worktree…` and `Read the guide`; (3) "setup failed" card with `Retry setup`, `Open in terminal`, `Delete`.

### 1b. Board 63 card 4, agent popover (opens from the title-bar chip)
- Menu surface: width 330 px, padding 6 px, `c.background`, 1 px `c.border_variant`, radius `T::R_POPOVER` (10), `T::shadow_popup()`.
- Caption row: "AGENTS · 1 RUNNING, 2 TO REVIEW", 11 px (`T::FS_CAPS`), weight 600, upper case, `c.text_muted`, padding 6 8 2.
- Thread rows, 40 px tall, radius `T::R_CTL` (6), padding 0 8, gap 8:
  - 18 px avatar circle with the agent's letter, 11 px bold, text `c.border` (#1e1f22). Claude Code = `T::rgb(T::AGENT)`, Codex = `c.text_accent`, Gemini CLI = `s.success`.
  - Two lines: title 13 px weight 500 `c.text`; sub-line 12 px `c.text_muted`: "Needs review · 4 files +84 -12", "Running · 1 file", "Needs input · wants to run a command".
  - Trailing mark: Running = 13 px spinner `c.text_accent`; Needs input = 13 px warning triangle `s.warning`; Needs review = none.
  - First row selected (`c.element_selected`).
- Separator (1 px `c.border_variant`, margin 4 2).
- "Open Review" (check icon 14 px) with key caps ⇧ ⌥ R; "Open Agents panel" (bot icon 14 px).
- Decoration only: the board's sample numbers and titles.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Title-bar chip "1 running · review" + badge | BUILT | `crates/zenith_title_bar/src/zenith_title_bar.rs:255 fn agent_chip`, label `:224 agent_chip_label`, counts global `:200 AgentChip` | Click toggles the Agent Panel (`:306`), no popover |
| Chip counts written from the queue | BUILT | `crates/zenith_agent_review/src/status.rs:11-25` | none |
| Status bar "… waiting for review (2 files)" | BUILT | `crates/zenith_agent_review/src/status.rs:39 fn status_text` | Board 49 adds the worktree name in brackets: no worktree data in the queue; skip |
| Popover (1b) | MISSING | none | Whole chunk 50.1 / 50.2 |
| Per-thread data for popover rows | BUILT | `queue.rs:74 ThreadReview` (title, status, pending_files, thread), `queue.rs:163 AgentReview::summary` | Agent name comes from `AcpThread::connection().agent_id()` (`acp_thread/src/acp_thread.rs:4349`, `acp_thread/src/connection.rs:103`, `project/src/agent_server_store.rs:74 AgentId(pub SharedString)`) |
| Agents list with status, worktree name, branch, +/-, archive, restore (1a list) | UPSTREAM (built, different look) | `crates/sidebar/src/sidebar.rs:6538 ThreadItem::new(..).status(..).worktrees(..).added(..).removed(..)`, `crates/ui/src/components/ai/thread_item.rs:11 AgentThreadStatus {Completed, Unconfirmed, Running, WaitingForConfirmation, Error}`, archive `crates/agent_ui/src/thread_worktree_archive.rs` | Look comes from UI-00 theme only. Filter tabs, row actions and status words differ. Owner decided no Zenith panel (plan 22) |
| Worktree detail Item (1a center) | MISSING (by owner decision) | none | Plan 22 "Not built: … Agents panel". See Q1 |
| Setup hook, squash recipe | PARTIAL (plan 22 recipes, not UI) | plan 22 "Gaps → recipes" | Recipes are plan 22's deliverable, not this plan |
| Delete toast with Undo, empty, setup failed (1a strip) | UPSTREAM / MISSING | upstream archive keeps `refs/archived-worktrees/<id>` | Depends on Q1 |

## 3. Decisions

1. **Board 49's panel and Worktree Item are not built in this plan.** Owner decision 2026-11-23 (plan 22): upstream's Threads Sidebar covers the list, status, linked worktrees, ± lines, archive and restore; Zenith ships recipes only. The kill criterion (plan README) applies. Board 49 gets its colours from UI-00's theme. A Zenith view over upstream data is possible without upstream edits (`agent_ui::thread_metadata_store::ThreadMetadataStore` is `pub`, `thread_metadata_store.rs:546`, with `entries()`, `archive()`, `unarchive()`), so Q1 asks the owner. Rejected: building it now against an owner decision.
2. **The popover lives in `zenith_agent_review`, the chip stays in `zenith_title_bar`.** `zenith_agent_review` already depends on `zenith_title_bar` (`crates/zenith_agent_review/Cargo.toml`), so the title bar cannot call the queue. The title bar gets a global hook `AgentPopover` holding a menu builder; `zenith_agent_review::init` installs it. No builder installed (feature `agent_review` off) ⇒ the chip keeps today's click (toggle the Agent Panel). Rejected: moving the chip into `zenith_agent_review` (the title-bar middle is one element, `zenith_title_bar.rs:105`).
3. **Menu = upstream `ui::ContextMenu` in a `ui::PopoverMenu`.** It already gives keyboard navigation (up/down, enter, esc), focus return and the menu surface. Rows are `ContextMenu::custom_entry` (`crates/ui/src/components/context_menu.rs:756`). Rejected: a hand-made popover (would re-do focus handling).
4. **Row order:** Needs input first, then Needs review, then Running, each newest first. The first row is what needs the user. Idle threads are not listed.
5. **Row click:** Needs review ⇒ open that thread's hunk diff (`zenith_agent_review::open_diff`, `queue.rs:341`). Running or Needs input ⇒ focus the Agent Panel (`Workspace::focus_panel::<agent_ui::AgentPanel>`, `workspace/src/workspace.rs:4903`). shortcut: it shows the panel's active thread, not necessarily the clicked one; upgrade when a public "show thread by entity" API exists (`AgentPanel::open_thread` at `agent_ui/src/agent_panel.rs:1772` only routes native-agent threads). Clicks go through a `no_register` action carrying the thread's `EntityId`, because a menu handler has no `Workspace`.
6. **"Open Review" shows the real binding** of `zenith_agent_review::ToggleFocus` (⌘⇧0, `assets/keymaps/zenith.json:33`). The board's ⇧⌥R is `RevertTurn` in the panel (`zenith.json:153`). See Q2.
7. **Caption numbers** use the chip's numbers (`Summary.running`, `Summary.review` = files) so chip and popover never disagree: "Agents · 1 running, 2 to review"; zero parts dropped; both zero ⇒ "Agents".

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / setting | Size |
|---|---|---|---|
| Chip trigger | existing `ButtonLike` in `agent_chip` (`zenith_title_bar.rs:261`), wrapped by `ui::PopoverMenu::new("zenith-agent-popover").menu(..).anchor(Anchor::TopRight).trigger_with_tooltip(..)` (`crates/ui/src/components/popover_menu.rs:150,169,198,222`) | unchanged | 26 px |
| Menu surface | `ContextMenu::build(window, cx, f)` (`context_menu.rs:358`), `.fixed_width(px(330.).into())` (`:966`) | ContextMenu's own (`c.background`, `c.border_variant`) | 330 px |
| Caption | `ContextMenu::header(text)` (`:585`) | `c.text_muted` | upstream header size |
| Thread row | `.custom_entry(render, handler)` (`:756`) rendering `h_flex().h(px(40.)).gap(px(8.))` | title `c.text`, sub `c.text_muted` | 40 px |
| Avatar | `div().size(px(18.)).rounded_full().bg(color)` + letter `Label` | `T::rgb(T::AGENT)` / `c.text_accent` / `s.success` / fallback `c.text_muted`; letter `c.border` | 18 px, 11 px bold |
| Running mark | `zenith_ui::Spinner::new("Running").size(px(13.))` (UI-01 chunk 1.3) | `c.text_accent` | 13 px |
| Needs input mark | `Icon::new(IconName::Warning).size(IconSize::Small).color(Color::Warning)` | `s.warning` | 14 px |
| Separator | `ContextMenu::separator()` (`:590`) | `c.border_variant` | 1 px |
| "Open Review" | `.entry("Open Review", Some(Box::new(ToggleFocus)), handler)` (`:609`); the menu shows the binding | n/a | 26 px |
| "Open Agents panel" | `.entry("Open Agents panel", Some(Box::new(zed_actions::assistant::ToggleFocus)), handler)` | n/a | 26 px |

## 5. Build chunks

### Chunk 50.1 — `AgentPopover` hook in the title bar

- Goal: the chip opens a menu when a builder is installed; else it behaves as today.
- Files: EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs`.
- Steps:
  1. Imports: add `use std::rc::Rc;` and extend the gpui import with `Anchor` (`gpui/src/geometry.rs:2247 pub enum Anchor { TopLeft, TopRight, … }`, the type `PopoverMenu::anchor` takes at `popover_menu.rs:222`). Extend the `ui` import with `ContextMenu, PopoverMenu`. Pattern to copy: the run-configuration menu, `crates/zenith_title_bar/src/run.rs:522-538` (`PopoverMenu::new(..).menu(..).trigger_with_tooltip(button, Tooltip::text(..))`).
  2. Add after `impl AgentChip { … }` (anchor line: `/// Chip text and the review count for its badge`; insert above it):
     ```rust
     /// Builds the agent popover for a project; installed by the agent review crate so the
     /// title bar needs no dependency on it.
     #[derive(Clone)]
     pub struct AgentPopover(
         pub Rc<dyn Fn(EntityId, &mut Window, &mut App) -> Entity<ContextMenu>>,
     );

     impl Global for AgentPopover {}
     ```
  3. In `fn agent_chip`, keep the `ButtonLike` as `let chip = ButtonLike::new(..)…` but drop its `.tooltip(..)` and `.on_click(..)` from the shared part. Then:
     ```rust
     let project_id = project.entity_id();
     match cx.try_global::<AgentPopover>().cloned() {
         Some(popover) => PopoverMenu::new("zenith-agent-popover")
             .menu(move |window, cx| Some((popover.0)(project_id, window, cx)))
             .anchor(Anchor::TopRight)
             .trigger_with_tooltip(chip, Tooltip::text("Agents"))
             .into_any_element(),
         None => chip
             .tooltip(action_tooltip("Agents", Box::new(zed_actions::assistant::ToggleFocus)))
             .on_click(dispatch(Box::new(zed_actions::assistant::ToggleFocus)))
             .into_any_element(),
     }
     ```
     Change the return type to `AnyElement`. `trigger_with_tooltip` needs `PopoverTrigger + ButtonCommon` (`popover_menu.rs:198`); `ButtonLike` is `Clickable + Toggleable + ButtonCommon`. If the compiler says otherwise, stop and report.
  4. Keep `.aria_label(agent_chip_aria_label(counts))` on the button.
- Tests (in the existing `mod tests` of that file):
  - `test_agent_chip_without_popover_has_no_global`: `cx.update(|cx| assert!(cx.try_global::<AgentPopover>().is_none()))` after `init_test` (errata 1: `let store = SettingsStore::test(cx); cx.set_global(store);`). Guards the fallback branch.
  - Render coverage is in chunk 50.2 (the popover needs the queue).
- Gates:
  `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target`
  `df -h ~` (stop if < 30 GiB free)
  `cargo check -p zenith` ; `cargo nextest run -p zenith_title_bar` ; `cargo clippy -p zenith_title_bar --tests -- -D warnings`
- Commit: `feat(zenith_title_bar): agent chip opens a popover when one is installed`
- Done when: with `agent_review` compiled out the chip still toggles the Agent Panel; gates green.

### Chunk 50.2 — Popover content in `zenith_agent_review`

- Goal: the menu of 1b, live from the queue.
- Files: NEW `crates/zenith_agent_review/src/popover.rs`; EDIT `crates/zenith_agent_review/src/zenith_agent_review.rs`, `crates/zenith_agent_review/src/tests.rs`, `crates/zenith_agent_review/Cargo.toml` (add `zenith_ui.workspace = true`, `zed_actions.workspace = true` if not present).
- Steps:
  1. In `zenith_agent_review.rs`: `mod popover;` and in `init`, after `status::init(cx);`, call `popover::init(cx);`.
  2. `popover.rs`:
     ```rust
     //! The title-bar chip's menu: every busy agent thread of the project, most urgent first.
     use std::rc::Rc;
     use gpui::{Action as _, App, Entity, EntityId, FontWeight, Hsla, Window};
     use ui::{ContextMenu, prelude::*};
     use workspace::Workspace;
     use zenith_title_bar::AgentPopover;
     use zenith_ui::{Spinner, tokens as T};
     use crate::{AgentReview, ReviewStatus, ToggleFocus, open_diff};

     /// Opens one thread from the popover: its diff when it waits for review, else the
     /// Agent Panel. Not in the command palette.
     #[derive(Clone, Debug, PartialEq, gpui::Action)]
     #[action(namespace = zenith_agent_review, no_json, no_register)]
     pub struct ShowThread { pub thread: EntityId }

     pub(crate) fn init(cx: &mut App) {
         cx.set_global(AgentPopover(Rc::new(build)));
         cx.observe_new(|workspace: &mut Workspace, _, _| {
             workspace.register_action(|workspace, action: &ShowThread, window, cx| {
                 show_thread(workspace, action.thread, window, cx)
             });
         }).detach();
     }
     ```
  3. Pure helpers (unit-tested, no gpui):
     ```rust
     /// "Agents · 1 running, 2 to review"; zero parts dropped.
     pub(crate) fn caption(running: usize, review: usize) -> String
     /// "Needs review · 4 files +84 -12" | "Running · 1 file" | "Needs input · wants to run a command".
     pub(crate) fn sub_line(status: ReviewStatus, files: usize, added: u32, removed: u32) -> String
     /// Sort key: NeedsInput 0, Review 1, Running 2; Idle is filtered out before.
     pub(crate) fn urgency(status: ReviewStatus) -> u8
     /// First letter of the agent name, upper case; "?" when empty.
     pub(crate) fn avatar_letter(agent: &str) -> char
     ```
     `files` text: 1 ⇒ "1 file", else "N files" (reuse `panel::files_word` by making it `pub(crate)`).
  4. `fn build(project_id: EntityId, window: &mut Window, cx: &mut App) -> Entity<ContextMenu>`:
     - Collect rows from `AgentReview::global(cx)` → `review.read(cx).threads()` filtered by `project_id` and `status != ReviewStatus::Idle`, iterate `.iter().rev()` (newest first) then stable-sort by `urgency`.
     - For each row read, from the upgraded `thread_review.thread`: agent name `thread.read(cx).connection().agent_id().0.clone()`; files and +/- by summing `DiffStats::single_file(diff.read(cx))` over `thread.read(cx).action_log().read(cx).changed_buffers(cx)` (same walk as `panel.rs:247-263`). Skip rows whose thread is gone.
     - `let summary = review.read(cx).summary(project_id);` caption = `caption(summary.running, summary.review)`.
     - Build:
       ```rust
       ContextMenu::build(window, cx, move |mut menu, _, _| {
           menu = menu.fixed_width(px(330.).into()).header(caption);
           for row in rows {
               let thread = row.thread_id;
               menu = menu.custom_entry(
                   move |_, cx| render_row(&row, cx),
                   move |window, cx| window.dispatch_action(ShowThread { thread }.boxed_clone(), cx),
               );
           }
           menu.separator()
               .entry("Open Review", Some(ToggleFocus.boxed_clone()), |window, cx| {
                   window.dispatch_action(ToggleFocus.boxed_clone(), cx)
               })
               .entry("Open Agents panel", Some(zed_actions::assistant::ToggleFocus.boxed_clone()), |window, cx| {
                   window.dispatch_action(zed_actions::assistant::ToggleFocus.boxed_clone(), cx)
               })
       })
       ```
       `custom_entry` closure must be `Fn` and `'static`: clone `row` (derive `Clone` on the row struct, fields `SharedString`, `ReviewStatus`, counts, `EntityId`, avatar `char`).
     - No threads ⇒ the menu shows caption "Agents", then the separator and the two entries.
  5. `fn render_row(row: &PopoverRow, cx: &App) -> AnyElement`: `h_flex().h(px(40.)).gap(px(8.))` → avatar (`div().flex_none().size(px(18.)).rounded_full().bg(avatar_color(&row.agent, cx)).flex().items_center().justify_center().child(Label::new(row.letter.to_string()).size(LabelSize::Custom(T::FS_PILL)).weight(FontWeight::BOLD).color(Color::Custom(cx.theme().colors().border)))`), then `v_flex().flex_1().min_w_0()` with `Label::new(title).weight(FontWeight::MEDIUM).truncate()` and `Label::new(sub_line).size(LabelSize::Small).color(Color::Muted).truncate()`, then the trailing mark (Running ⇒ `Spinner::new("Running").size(px(13.))`; NeedsInput ⇒ `Icon::new(IconName::Warning).size(IconSize::Small).color(Color::Warning)`). `FontWeight` is imported from gpui (errata 5).
     `avatar_color`: lower-cased agent name contains "claude" ⇒ `T::rgb(T::AGENT)`; "codex" ⇒ `c.text_accent`; "gemini" ⇒ `cx.theme().status().success`; else `c.text_muted`.
  6. `fn show_thread(workspace: &mut Workspace, thread: EntityId, window: &mut Window, cx: &mut Context<Workspace>)`: find the `ThreadReview` with `thread.entity_id() == thread` in `AgentReview::global(cx)`; upgrade; if `status == ReviewStatus::Review` ⇒ `open_diff(thread, workspace.weak_handle(), window, cx)`; else `workspace.focus_panel::<agent_ui::AgentPanel>(window, cx);`. Read the queue first, drop the borrow, then act (no entity read while updating).
- Tests (`tests.rs`, reuse `setup`, `setup_in_workspace`, `start_turn`, `agent_writes`, `end_turn`):
  - `test_popover_caption`: `caption(1, 2) == "Agents · 1 running, 2 to review"`, `caption(0, 1) == "Agents · 1 to review"`, `caption(2, 0) == "Agents · 2 running"`, `caption(0, 0) == "Agents"`.
  - `test_popover_sub_line`: `sub_line(ReviewStatus::Review, 4, 84, 12) == "Needs review · 4 files +84 -12"`, `sub_line(ReviewStatus::Running, 1, 0, 0) == "Running · 1 file"`, `sub_line(ReviewStatus::NeedsInput, 0, 0, 0) == "Needs input · wants to run a command"`.
  - `test_popover_order_and_letters`: `urgency(NeedsInput) < urgency(Review) < urgency(Running)`; `avatar_letter("Claude Code") == 'C'`, `avatar_letter("") == '?'`.
  - `test_popover_is_installed_and_lists_the_thread`: after `setup_in_workspace`, `cx.update(|_, cx| cx.try_global::<AgentPopover>().is_some())`; start a turn; build the menu via the global with `project_id` inside `cx.update(|window, cx| ..)`; assert the built `ContextMenu` is created without panic and `AgentReview` lists 1 row for the project (assert on the row-collect helper `rows_for(project_id, cx).len() == 1` and its title `"Fix nonce"`). Extract the collect step as `pub(crate) fn rows_for(project_id, cx: &App) -> Vec<PopoverRow>` so the test reads it directly.
  - `test_show_thread_opens_the_diff_when_waiting_for_review`: turn with `agent_writes` then `end_turn`; dispatch `ShowThread { thread: setup.thread.entity_id() }` on the workspace window; `run_until_parked`; assert the active center item is an `agent_ui::AgentDiffPane` (`workspace.active_item(cx).and_then(|i| i.downcast::<AgentDiffPane>()).is_some()`; import path from `agent_ui/src/agent_diff.rs:41`).
- Gates: same exports and `df -h ~`; `cargo check -p zenith` ; `cargo nextest run -p zenith_agent_review -p zenith_title_bar` ; `cargo clippy -p zenith_agent_review -p zenith_title_bar --tests -- -D warnings`
- Commit: `feat(zenith_agent_review): agent popover from the title-bar chip`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: clicking the chip opens the menu with live rows; Enter on a review row opens its diff; Esc closes and focus returns to where it was.

## 6. Upstream hooks

None. All edits are in `crates/zenith_title_bar/**`, `crates/zenith_agent_review/**`.

## 7. Visual acceptance

Owner ticks these on a screenshot of the running app with one agent running and one waiting for review, next to board 63 card 4:
- [ ] Click the chip: a 330 px menu opens under it, right edges aligned.
- [ ] Caption "AGENTS · 1 RUNNING, 1 TO REVIEW" style text matches the chip's numbers (upstream header style; upper case if the header renders it so).
- [ ] Rows are 40 px, avatar 18 px with the right colour per agent, title 13 px medium, sub-line 12 px muted.
- [ ] Running row has a spinning 13 px blue mark; needs-input row has an amber triangle.
- [ ] Separator, then "Open Review" with ⌘⇧0, then "Open Agents panel".
- [ ] Keyboard: focus the chip (Tab in the title bar is not available upstream; use click), then Up/Down move the highlight, Enter on a review row opens "Review: …" diff tab, Esc closes and returns focus.
- [ ] VoiceOver reads the chip as "Agents: 1 running, N files to review".
- [ ] Board 49 list: open upstream's Threads Sidebar; colours follow Zenith Dark (UI-00). No other check (Decision 1).

## 8. Risks and pitfalls

- Reading an entity while it is being updated: `build` runs inside the popover's render path. Only `read` entities there; never `update`. `show_thread` collects data, drops the borrow, then calls `open_diff` (it already defers, `queue.rs:347`).
- The `custom_entry` render closure runs every frame: no allocation-heavy walks there. Compute rows once in `build` and move them in.
- Do not add a dependency from `zenith_title_bar` to `zenith_agent_review` (cycle). The global hook is the only link.
- `no_register` action: do not put it in `actions!`; it is not bindable and that is intended.
- Agent names are whatever `AgentId` holds ("Claude Code", or an id like `claude-acp`). The colour match is by substring; the letter is the first char. Do not hard-code ids.
- Spinner motion: the popover opens from a click; reduced-motion is handled inside `Spinner` (UI-01). Never add an open animation to the menu.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed, branch develop. Create branch ui/50-agent-popover from develop.
Follow the plan file UI-50-agent-worktrees-and-chip-popover.md, chunk 50.1 only. Then stop and report. (Repeat later for chunk 50.2.)
Fork rules:
- New code only in crates/zenith_* (GPL-3.0-or-later). This plan touches no upstream file.
- Keys go in assets/keymaps/zenith.json only; never edit upstream default keymaps.
- Nothing user-visible says "Zed" (except "Zed Agent").
- Read entities in render paths; never update an entity you are inside of. Never drop a Task you need; detach or store it.
- Use the theme keys and zenith_ui names in the plan; never hard-code a hex that has a theme key.
- Do not edit README or docs.
Gates (run after the last edit, unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_title_bar
  cargo clippy -p zenith_title_bar --tests -- -D warnings
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files. Never delete, skip or weaken a test.
Report: files changed, each gate command with its exit code, what the owner must check on screen (plan §7).
```

## 10. Open questions for the owner

1. Board 49 shows a Zenith "Agents" tool window and "Worktree" Item. Plan 22 (your decision 2026-11-23) says upstream's Threads Sidebar plus recipes, no panel. Reopen plan 22 M2 for this board? Recommendation: no for now. If yes, it is a new plan (crate `zenith_agent_tasks`, T2 because Delete and Squash run git), built on `ThreadMetadataStore` (public) without upstream edits.
2. Board shows ⇧⌥R for "Open Review"; ⇧⌥R is Revert Turn in the panel and ⌘⇧0 toggles the panel. Recommendation: keep ⌘⇧0, the menu shows the real key.
3. Clicking a Running or Needs-input row focuses the Agent Panel but may show a different thread (no public "show this thread" API for external agents). Accept? Recommendation: accept; revisit when upstream adds one.
4. Caption counts: board says "2 to review" with one review thread of 4 files. Recommendation: use the chip's file count, so chip and popover always agree.
