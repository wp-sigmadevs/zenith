# UI-05: Status bar

| | |
|---|---|
| Boards | orig `claude-design/Main.dc.html` (status row); v3 `g1-shell/12-empty-editor.html` (`.status`); v3 `g5-panels/31-*.html` (status with LS item); chrome rules `claude-design-v3/BOARD-GUIDE.md` rule 2 |
| Feature plan | project-docs/plan/14-ui-toolbar.md (🟨), plan 34 Main board check + Live check 2026-11-27 |
| Depends on | UI-00 (0.2 Zenith Dark: `status_bar.background` = `--bg-window`). Sibling plans that add items here: UI-30 (language-server item), UI-31 (Problems counts), UI-45 (interpreter tag), UI-50 (agent item). |
| Tier | T1 |
| Size | S, 3 chunks, about 4 builder-hours |
| Upstream lines | 6 (owner accepted): 3 in `crates/workspace/src/status_bar.rs` (`:152` changed, `:363` and `:386` inserted) + 3 default lines in `assets/settings/default.json`; plus a block appended at the end of `status_bar.rs` and `pub use status_bar::ZenithStatusOrder;` in the block appended to `workspace.rs` (`:21616`) |
| Crates | `workspace` (`status_bar.rs` hook + appended block), `zenith` umbrella (new `status_order.rs`), `zenith_agent_review` (1 `pub use`) |

Fork @ `e18075c028`, branch `develop`. Paths relative to `/Users/radiustheme/GithubRepos/zed`.

## 1. Target (what the board shows)

`.status`: 26 px (`--h-status`), fill `--bg-window`, padding 0 12, items 14 px apart, 12 px `--text-2`.

- **Left, in order:** problems count (`⚠ 1`), then the agent message (`Claude Code waiting for review`, Main) or the branch (`⎇ main`, board 31) or the project (`larkspur-shop`, board 12).
- **Right, left to right:** language server (`Intelephense ✓` / `PHPantom 0.11.1`), interpreter (`PHP 8.5 · docker`), cursor (`13:9`), encoding (`UTF-8`), line ending (`LF`), indent (`4 spaces`).
- Nothing else: no search button, no language name, no edit-prediction icon.

Decoration only: the sample text values.

## 2. Today (verified in code)

Registration order in `crates/zed/src/zed.rs:606-656`: left `search_button`, `lsp_button`, `diagnostic_summary`, `active_file_name`, `git_blame_status`, `merge_conflict_indicator`, `activity_indicator`; right `edit_prediction_ui`, `active_buffer_encoding`, `active_buffer_language`, `active_toolchain_language`, `line_ending_indicator`, `cursor_position`, `image_info`, `vim_mode_indicator`, `pending_keystrokes_indicator`. Zenith adds later: `AgentStatus` left (`crates/zenith_agent_review/src/status.rs:32`), `NavBar` left (`crates/zenith_navbar/src/zenith_navbar.rs:77`), `IndentIndicator` right (`crates/zenith_look/src/zenith_look.rs:60`), `PhpStatus` right (`crates/zenith_php_tools/src/zenith_php_tools.rs:703`). Right items draw reversed (`crates/workspace/src/status_bar.rs:217-224` `.rev()`), so the first pushed is the rightmost.

| Element | Status | Where | Gap |
|---|---|---|---|
| Height 26, padding 0 12 | PARTIAL | `status_bar.rs:152` `.p(DynamicSpacing::Base04.rems(cx))` (4 px all round, bar ≈ 30 px) | Hook (chunk 5.1). |
| Fill `--bg-window` | BUILT (UI-00) | `status_bar.rs:153` `status_bar_background` | |
| Problems count | BUILT | `diagnostics::items::DiagnosticIndicator` | Counts style `⊗ 4 ⚠ 5` is UI-31. |
| Agent message | BUILT | `zenith_agent_review::status::AgentStatus` | |
| Navigation bar (path) | BUILT, board has none | `zenith_navbar::NavBar`, `zenith.navbar.enabled` true | Depends on UI-04 Q1 (breadcrumbs). Kept. |
| Language server item | PARTIAL | upstream `lsp_button` icon on the left (`global_lsp_settings.button` true, `default.json:2866`) | Board's text item is UI-30. Until UI-30 lands, keep the upstream button. |
| Interpreter `PHP 8.5 · docker` | BUILT (PHP version) | `PhpStatus`; docker tag UI-45 | |
| Cursor, UTF-8, LF, indent | BUILT | `CursorPosition`, `ActiveBufferEncoding` (`"active_encoding_button": "enabled"`), `LineEndingIndicator`, `IndentIndicator` | Order differs (below). |
| Item order | DIFFERS | push order: right side today reads (left to right) `PhpStatus? Indent … cursor, line ending, toolchain, language, encoding, edit prediction` | Board: LS, PHP, cursor, UTF-8, LF, indent. Chunk 5.2. |
| Search button | DIFFERS | `default.json:840` `search.button` true | Board: none (Find in Files is ⌘⇧F and the menu). Chunk 5.3. |
| Language name | DIFFERS | `default.json:2103` `status_bar.active_language_button` true | Board: none (PHP is in the interpreter item). Chunk 5.3. |
| Edit-prediction icon | DIFFERS | `default.json:2000` `edit_predictions.button` true (provider `"none"`) | Board: none. Chunk 5.3. |
| Keyboard: arrows move between items | BUILT | `status_bar.rs:130-143`, `move_item_focus` `:412` | Focus ring on items: UI-21 Q4 names this plan. Decision D5. |
| Threads sidebar toggle | BUILT, upstream | `status_bar.rs:194-200` | Shows only while the sidebar is closed. Kept. |

## 3. Decisions

- **D1. Order by type, in one global.** `workspace::status_bar::ZenithStatusOrder { left: Vec<TypeId>, right: Vec<TypeId> }` (appended block). `add_left_item` / `add_right_item` call `zenith_sort_items` after each push: a stable sort by the item's `AnyView::entity_type()` (`crates/gpui/src/view.rs:73`). Listed types go first, in list order; unlisted items keep push order and sit toward the middle of the bar. `right` is written left to right as the user sees it; the sort applies it backwards because of `.rev()`. Rejected: moving the registration calls in `zed.rs` (many upstream lines, and Zenith items register in their own crates).
- **D2. The list lives in the `zenith` umbrella** (new `crates/zenith/src/status_order.rs`). It is the only crate that may name upstream item types and Zenith item types together; only `zed` depends on `zenith`, so the new deps (`diagnostics`, `go_to_line`, `encoding_selector`, `line_ending_selector`) make no cycle. Feature-gated Zenith types are added under their `#[cfg(feature = ..)]`. UI-30 adds its LS item at the front of `right`.
- **D3. Hide the three extra items by default** (search button, language name, edit-prediction icon). All stay in Settings. The upstream LSP icon stays until UI-30 replaces it.
- **D4. Height by a padding hook** gated on `IslandsActive` (the board layout), as UI-04 4.4 does for the toolbar.
- **D5. Focus ring on status items: not in this plan.** Upstream items are `ButtonLike`s with upstream focus visuals; a Zenith ring would need each item changed. UI-21 Q4 stays with the owner (§10 Q3).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Bar | `StatusBar::render` | `c.status_bar_background` | h 26, px 12, py 2 |
| Items | existing `StatusItemView`s | `c.text_muted` (their own) | upstream |
| Order | `ZenithStatusOrder` global | | |

## 5. Build chunks

Gates (unpiped, check exit codes):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```

### Chunk 5.1: Sort hook and 26 px height in `status_bar.rs`

- Goal: the status bar can be ordered by a Zenith list and is 26 px under islands.
- Files: EDIT `crates/workspace/src/status_bar.rs`, `crates/workspace/src/workspace.rs` (1 re-export line).
- Steps:
  1. Anchor `            .p(DynamicSpacing::Base04.rems(cx))` (unique, `status_bar.rs:152`) → `            .map(|el| zenith_status_padding(el, cx))`.
  2. In `add_left_item`, after `        self.left_items.push(Box::new(item));` insert `        self.zenith_sort_items(cx);`. In `add_right_item`, after `        self.right_items.push(Box::new(item));` insert `        self.zenith_sort_items(cx);`.
  3. Append at the end of the file:
     ```rust
     // Zenith: status bar layout from the design boards (UI-05). Order list set by `zenith::status_order`.
     /// Status item types in board order. `right` is left to right as drawn.
     #[derive(Default)]
     pub struct ZenithStatusOrder {
         pub left: Vec<std::any::TypeId>,
         pub right: Vec<std::any::TypeId>,
     }

     impl gpui::Global for ZenithStatusOrder {}

     /// Stable sort: types in `order` first, in that order; the rest keep their order after them.
     fn zenith_sort<T>(items: &mut [T], order: &[std::any::TypeId], type_of: impl Fn(&T) -> std::any::TypeId) {
         items.sort_by_key(|item| {
             let ty = type_of(item);
             order.iter().position(|t| *t == ty).unwrap_or(usize::MAX)
         });
     }

     impl StatusBar {
         fn zenith_sort_items(&mut self, cx: &App) {
             let Some(order) = cx.try_global::<ZenithStatusOrder>() else {
                 return;
             };
             zenith_sort(&mut self.left_items, &order.left, |item| item.to_any().entity_type());
             // Right items are drawn reversed, so the left-to-right list applies backwards.
             let right: Vec<_> = order.right.iter().rev().copied().collect();
             zenith_sort(&mut self.right_items, &right, |item| item.to_any().entity_type());
         }
     }

     fn zenith_status_padding(el: Div, cx: &App) -> Div {
         if cx.has_global::<crate::IslandsActive>() {
             el.px(px(12.)).py(px(2.))
         } else {
             el.p(DynamicSpacing::Base04.rems(cx))
         }
     }

     #[cfg(test)]
     mod zenith_tests {
         use std::any::TypeId;

         #[test]
         fn test_listed_types_first_in_list_order() {
             let (a, b, c) = (TypeId::of::<u8>(), TypeId::of::<u16>(), TypeId::of::<u32>());
             let mut items = vec![c, a, b];
             super::zenith_sort(&mut items, &[b, a], |t| *t);
             assert_eq!(items, vec![b, a, c]);
         }

         #[test]
         fn test_unlisted_keep_push_order() {
             let (a, b, c, d) = (TypeId::of::<u8>(), TypeId::of::<u16>(), TypeId::of::<u32>(), TypeId::of::<u64>());
             let mut items = vec![d, a, c, b];
             super::zenith_sort(&mut items, &[b], |t| *t);
             assert_eq!(items, vec![b, d, a, c]);
         }
     }
     ```
     `px`, `App`, `DynamicSpacing` come from the file's `ui::prelude::*` and `gpui` imports (`status_bar.rs:5-12`); `Div` is in `ui::prelude::*`, add it to the `gpui::{..}` list only if the compiler asks. `IslandsActive` is `crate::IslandsActive` (`workspace.rs:182`).
  4. `crates/workspace/src/workspace.rs:126` (re-export, since `mod status_bar` is private at `:23`): `pub use status_bar::{HideStatusItem, StatusItemView, add_hide_button_entry};` → `pub use status_bar::{HideStatusItem, StatusItemView, ZenithStatusOrder, add_hide_button_entry};`.
- Tests: the two unit tests above (pure logic; ERRATA patterns not needed). Bar height is checked in §7: the bar has no debug selector and adding one costs another upstream line.
- Gates: `-p workspace`.
- Commit: `feat(workspace): Zenith status item order hook and 26 px bar`
- Done when: tests pass; with no `ZenithStatusOrder` global, order is unchanged (upstream behaviour).

### Chunk 5.2: The board order

- Goal: items read as the board.
- Files: NEW `crates/zenith/src/status_order.rs`; EDIT `crates/zenith/src/zenith.rs`, `crates/zenith/Cargo.toml`, `crates/zenith_agent_review/src/zenith_agent_review.rs`.
- Steps:
  1. `zenith_agent_review.rs`: after `pub use panel::AgentReviewPanel;` add `pub use status::AgentStatus;`.
  2. `crates/zenith/Cargo.toml` `[dependencies]`: add `diagnostics.workspace = true`, `encoding_selector.workspace = true`, `go_to_line.workspace = true`, `line_ending_selector.workspace = true` (after `editor.workspace = true`, alphabetical).
  3. NEW `status_order.rs`:
     ```rust
     //! Status bar order from the design boards (UI-05): problems and agent on the left;
     //! interpreter, cursor, encoding, line ending, indent on the right.

     use std::any::TypeId;

     use gpui::App;
     use workspace::ZenithStatusOrder;

     pub fn order() -> ZenithStatusOrder {
         let mut left = vec![TypeId::of::<diagnostics::items::DiagnosticIndicator>()];
         #[cfg(feature = "agent_review")]
         left.push(TypeId::of::<zenith_agent_review::AgentStatus>());
         #[cfg(feature = "navbar")]
         left.push(TypeId::of::<zenith_navbar::NavBar>());

         let mut right = Vec::new();
         #[cfg(feature = "php")]
         right.push(TypeId::of::<zenith_php_tools::PhpStatus>());
         right.extend([
             TypeId::of::<go_to_line::cursor_position::CursorPosition>(),
             TypeId::of::<encoding_selector::ActiveBufferEncoding>(),
             TypeId::of::<line_ending_selector::LineEndingIndicator>(),
         ]);
         #[cfg(feature = "look")]
         right.push(TypeId::of::<zenith_look::IndentIndicator>());
         ZenithStatusOrder { left, right }
     }

     pub fn init(cx: &mut App) {
         cx.set_global(order());
     }

     #[cfg(test)]
     mod tests {
         use super::*;

         #[test]
         fn test_cursor_before_encoding_before_line_ending() {
             let right = order().right;
             let pos = |t: TypeId| right.iter().position(|r| *r == t).unwrap();
             assert!(pos(TypeId::of::<go_to_line::cursor_position::CursorPosition>()) < pos(TypeId::of::<encoding_selector::ActiveBufferEncoding>()));
             assert!(pos(TypeId::of::<encoding_selector::ActiveBufferEncoding>()) < pos(TypeId::of::<line_ending_selector::LineEndingIndicator>()));
         }

         #[test]
         fn test_problems_first_on_the_left() {
             assert_eq!(order().left[0], TypeId::of::<diagnostics::items::DiagnosticIndicator>());
         }
     }
     ```
     `mod status_bar` is private (`workspace.rs:23`). Chunk 5.1 therefore also changes the re-export `workspace.rs:126` `pub use status_bar::{HideStatusItem, StatusItemView, add_hide_button_entry};` → `pub use status_bar::{HideStatusItem, StatusItemView, ZenithStatusOrder, add_hide_button_entry};`, and this file imports `use workspace::ZenithStatusOrder;` (not `workspace::status_bar::..`).
  4. `zenith.rs`: `mod status_order;` at the top with the other `mod`s, and in `init` after `env_highlight::init(cx);` add `status_order::init(cx);`. It runs before workspaces open (`zenith::init` runs at app start), so every `add_*_item` sorts.
- Tests: the two in `status_order.rs`. `cargo nextest run -p zenith -p workspace -p zenith_agent_review`.
- Commit: `feat(zenith): status bar items in board order`
- Done when: the running app shows, left, `⚠ n` then the agent message; right, `PHP 8.x`, `line:col`, `UTF-8`, `LF`, `4 spaces` at the far right.

### Chunk 5.3: Hide the three extra items by default

- Files: EDIT `assets/settings/default.json`.
- Steps (anchors unique):
  1. `    // Whether to show the project search button in the status bar.` next line `    "button": true,` → `    "button": false,`.
  2. `    // Whether to show the active language button in the status bar.` next line `    "active_language_button": true,` → `false`.
  3. `    // Whether to show the edit prediction button in the status bar.` next line `    "button": true,` → `false` (only if the owner answers Q2 "hide"; it is the entry point to enable edit predictions).
- Tests: `default.json` changed → `cargo nextest run -p search -p language_selector -p edit_prediction_ui -p workspace -p settings`. If an upstream test asserts one of these defaults, stop and report (do not edit it).
- Commit: `feat(settings): hide status bar items the board leaves out`
- Done when: the status bar shows no magnifier, no "PHP" language button, (no edit-prediction icon).

## 6. Upstream hooks

| File | Anchor line | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `crates/workspace/src/status_bar.rs` | `.p(DynamicSpacing::Base04.rems(cx))` | → `.map(|el| zenith_status_padding(el, cx))` | bar padding is upstream |
| `crates/workspace/src/status_bar.rs` | `self.left_items.push(Box::new(item));` | + `self.zenith_sort_items(cx);` | items are private fields |
| `crates/workspace/src/status_bar.rs` | `self.right_items.push(Box::new(item));` | + `self.zenith_sort_items(cx);` | same |
| `crates/workspace/src/status_bar.rs` end |: | appended block (~55 lines with tests) | |
| `crates/workspace/src/workspace.rs` | `pub use status_bar::{HideStatusItem, StatusItemView, add_hide_button_entry};` | + `ZenithStatusOrder` in the list | `mod status_bar` is private |
| `assets/settings/default.json` | 3 lines in §5.3 | `true` → `false` | upstream defaults |

New upstream lines: 6, accepted by the owner (3 in `status_bar.rs`, 3 default values; the re-export and the order block are appended).

Owner decision (2026-12-01): four upstream buttons are hidden by fork defaults even with the Zenith bars off: `title_bar.show_worktree_name`, `search.button`, `edit_predictions.button`, `status_bar.active_language_button` (`assets/settings/default.json:647, :840, :2000, :2103`). Users turn them back on in settings.

## 7. Visual acceptance

Against `Main.png` and `12-empty-editor.png`, app at 1568 × 930, a PHP file open:
- [ ] Status bar 26 px high; first item text starts 12 px from the left window edge (after the rail when rails sit beside it: check where the bar starts today and keep it).
- [ ] Left: `⚠ n` first, then the agent message when an agent waits.
- [ ] Right, left to right: (LS item when UI-30 lands) `PHP 8.x`, `line:col`, `UTF-8`, `LF`, `4 spaces`.
- [ ] No search magnifier, no language button.
- [ ] Keyboard: focus an item (Tab from the editor to the status bar as today), Left/Right arrows walk the new order.

## 8. Risks and pitfalls

- The sort changes item indexes; `render_hideable_item("status-bar-left", index, ..)` uses the index in element ids. Ids stay unique; a hidden item's state is keyed by its setting, not the index. Check right-click → Hide still hides the right item after sorting.
- `StatusBar` exists per workspace; the global is read on each push only, never in render (no per-frame cost).
- Items added after the global changes are sorted; existing ones re-sort on the next push. The list is static, so this does not matter.
- The `zenith` crate gets 4 upstream deps; they are already in the `zed` binary, so no build-size change.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI engineer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Branch: create `ui/05-status-bar` from `develop`.
Plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-05-status-bar.md. Do Chunk 5.1 now (then 5.2, then 5.3 with the owner's Q2 answer).
Fork rules:
- New code in crates/zenith_* only. Upstream files: only the lines and the appended block in plan §6.
- Any source edit: README.md must start with the `> [!IMPORTANT]` review line (add if missing, never remove).
- Nothing user-visible says "Zed". default.json changed => run the touched crates' tests.
- New non-test fork code: `cargo check -p zenith` must pass.
- Conventional commits.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if < 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p <crates named in the chunk>
  cargo clippy -p <crates named in the chunk> --tests -- -D warnings
If an API in the plan does not compile, stop and report; do not guess.
Never push. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, §7 items for the owner's screenshot.
```

## 10. Open questions for the owner

1. **Navigation bar in the status bar.** Board has none (it shows a breadcrumb row instead). Tied to UI-04 Q1. Recommendation: keep it until you decide UI-04 Q1.
2. **Edit-prediction icon**: hide by default? It is how users turn edit predictions on. Recommendation: hide (Settings and the AI menu still reach it).
3. **Focus ring on status items** (UI-21 Q4): upstream items keep their own focus look. Recommendation: accept for now; a later pass can add `FocusRingExt` per Zenith-owned item (AgentStatus, PhpStatus, IndentIndicator, NavBar).
4. **Upstream LSP icon** (left): keep until UI-30's text item ships, then turn `global_lsp_settings.button` off in UI-30. Recommendation: yes.
