---
name: gpui-recent-preview-facts
description: Recent Files preview/remove/footer (UI-16 16.2) - header overflow layout, selected_index_changed lease trap, persisted history, sabotage mtime trap (zenith_search, fork 4525d37ef6)
metadata:
  type: project
---

- Layout: picker is only the 372 px list column; its header row (`render_editor`) is given `.w(card inner)` (`delegate.header_width`, set in modal render) and overflows the column visibly. Preview column sits beside it with a 52 px spacer; footer lifted out of the picker (`render_footer` returns only the no-match card for Recent) so `test_list_and_footer_span_the_whole_popup` passes unedited. `Frame::size` for `PopupKind::Recent` now always returns a height (`default_body_height` 600 px) so the row has a definite height.
- `PickerDelegate::selected_index_changed` closure runs INSIDE `Picker::set_selected_index` (picker leased, and modal too when called from `modal.update(.. picker.update(select_next))`, e.g. the Switcher): never read/update picker or modal there; `window.defer(cx, ..)` then `modal.update`. A new result list (`set_matches`) does NOT call it: schedule the preview explicitly in the `update_matches` task via `update_in`.
- `WeakEntity<Entity>::update(AsyncWindowContext)` returns the value (not Result) for `Entity<Project>::update(cx, ..)`; `WeakEntity::update` returns Result. `cx.background_executor().timer(..)` works in `spawn_in` closures; tests advance with `cx.executor().advance_clock(..)` then `run_until_parked`.
- `Workspace::persisted_recent_navigation_history` is private: `Pane::remove_navigation_history_paths` alone does not keep a closed file out of `recent_navigation_history` (persisted list re-adds it). Fix used: session `HiddenRecent` global in zenith_search, un-hidden when the path is open or has a pane nav entry (`live_paths`). Survives only the session.
- Nav-history `row` is not the last cursor: a file whose cursor moved while it stayed open has no entry for it. Preview row = open editor's cursor (`open_cursor_rows`) else newest nav entry.
- `Editor` focus: clicking the read-only preview editor takes focus; `cx.on_focus(&editor.focus_handle(cx), window, |this,..| picker focus)` bounces it back (test must assert the preview exists first or it passes vacuously).
- `MultiBufferRow` is private to editor; use `snapshot.clip_point(Point::new(row, u32::MAX), Bias::Left)` for end of line.
- `debug_bounds` takes `&'static str`: no `format!` selectors in tests.
- cmd-backspace binding `SearchEverywhere > Editor` falls through to the editor's own binding when the action handler calls `cx.propagate()` (verified by test with `editor::DeleteToBeginningOfLine` bound in "Editor").
- Sabotage harness trap: restoring with `shutil.copy2` keeps the OLD mtime, so cargo may reuse the sabotaged artifacts; the next full run failed on a sabotaged binary. Use `shutil.copy` + `touch` the restored files before the final gates. Scratch harness: scratchpad `gpui-ui/sab.py` (json spec of [file, old, new]).
- Cold home-machine build was 1m47s (sccache warm); Xcode path here is `/Applications/Xcode.app/Contents/Developer` (no Xcode-27.2.0).
- R1 (bc9efc529c): `Editor::for_buffer(buf, None, ..)` is the cheap way to make a preview inert: `register_buffer` needs `self.project` (no didOpen) and `deploy_context_menu` returns early without a project (`mouse_context_menu.rs:185`); syntax highlighting still works. Test API: `editor.project()`, `editor.has_mouse_context_menu()`; `VisualTestContext::simulate_mouse_down(pos, MouseButton::Right, Modifiers::none())`.
- Split-pane test: `workspace.split_and_clone(pane, SplitDirection::Right, ..).await` then `activate_pane_in_direction` to make the new pane active; `open_cursor_rows` lists the active pane first.
- Selection after removing a list row: set `delegate.selected_ix` before the refresh (keep_selection_once keeps it, then `nearest_selectable`).
