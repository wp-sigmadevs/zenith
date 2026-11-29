---
name: gpui-round2-fixes-facts
description: UI facts from the 2026-11-29 round 2 review/fix rounds: paint order for the editor skeleton, modal centring hook, deploy Type dropdown Enter, empty-pane hint roles, pinned-tab test helper (read from reviews + builder reports, NOT seen in the running app)
metadata:
  type: reference
---

- Editor paint order in `crates/editor/src/element.rs`: `paint_background` fills `gutter_hitbox`/`text_hitbox` with opaque colours, so anything painted BEFORE it is invisible. The loading skeleton now paints after `paint_indent_guides` and before `paint_text` (above background, below text) and the old early `return` that skipped the text was removed. Skeleton arming (`try_arm_skeleton`) is disabled under `cfg!(test)`, so paint order has no test: needs a screenshot.
- Modal centring: `workspace::ModalView::vertically_centered()` (default false) added in `modal_layer.rs`; only `SecurityModal` overrides it. Centring every modal moved pickers vertically while results filtered.
- A `DropdownMenu` (ButtonLike trigger) has no `menu::Confirm` handler: Enter on the focused trigger bubbles to the dialog's `confirm` and SAVES. Pattern (deploy dialog Type control): keep a `PopoverMenuHandle<ContextMenu>` field, pass `.handle(..)`, wrap with `.on_action(menu::Confirm -> handle.toggle(window, cx); cx.stop_propagation())`, add `.aria_label`. With the menu open, ContextMenu's own Confirm/Cancel run first.
- `ui::Label` text is NOT in the a11y tree (SharedString has no role): a row needs `.role(Role::Button)` + `.aria_label(..)` to be read (empty-pane hint rows; spell out "Double Shift", not the symbol). A "Type" label next to a control does not name the control.
- A selected state must not be colour-only: the Deployment tab keeps a bolder label (`FontWeight::SEMIBOLD`) as the non-colour cue.
- Pinned tabs: default `show_pinned_tabs_in_separate_row = true` (owner, 2026-11-29); the three upstream `pane.rs` drag tests set the value through `set_pinned_tabs_separate_row` (helper near `pane.rs:9484`), workspace `pin` filter = 49 tests passing.
- Context menu icons are matched by LABEL for every menu in the app (`zenith_default_icon` in `ui/components/context_menu.rs`): upstream menus with "Delete"/"Copy"/"Paste" now get icons and an icon column; `has_leading_icon()` runs per item per render (quadratic on long menus). Upstream removes unused icons (#67229): use own `Zenith*` icon variants (`ZenithBookCopy`).
- Dev builds read grammar/query/config assets from the MAIN checkout (`util::dev_repo_root`), not the worktree.
