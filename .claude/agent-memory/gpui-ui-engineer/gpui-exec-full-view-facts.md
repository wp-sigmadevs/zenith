---
name: gpui-exec-full-view-facts
description: Verified facts from the exec Show-full-value view (zenith_settings_sync 56.6e-4c) - paint-time measuring via canvas+defer, uniform_list sizing, scroll keys, MAX_FILE_BYTES vs 40k rows, spec-vs-existing-test conflicts
metadata:
  type: reference
---

Fork branch ui/00-design-tokens, uncommitted at write time.

- A page "read to its end" needs a layout first: `ScrollHandle::bounds()/max_offset()` are set during paint. `on_next_frame` is NOT run by `run_until_parked` in tests; a zero-size `canvas(prepaint, paint)` child whose paint does `window.defer(cx, |_, cx| entity.update(..note_scroll..; cx.notify()))` settles in the same parked cycle. canvas paint is FnOnce (clippy redundant_clone on a re-cloned weak entity).
- New `ScrollHandle::new()` per page: the old handle keeps the previous page's bounds/max_offset.
- Wheel test: `cx.simulate_event(gpui::ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(-1e5))), ..Default::default() })`. Keys end/pagedown/up/down are free in the dialog keymap context (an `on_key_down` on the root wrap gets them).
- `ElementId::from((name, &str))` does not exist; `(&str, usize)` does. Use `SharedString::from(format!(..))` for string suffixes.
- `jsonc::parse` caps a file at MAX_FILE_BYTES = 256 KiB (~4,096 rows of 64 B): a 40k-row value needs a cfg(test) `ExecChange::with_remote_full` (classify.rs).
- uniform_list bounded-render proof: container `.h(min(rows*row_h, room))`; without the `.min(room)` all rows draw (sabotage S6 fails the 40k test).
- Row struct literal in exec/tests.rs forbids adding fields to `Row`: carry new per-row flags in the model (`local_cut(row)`) and the view's ShownRow.
- Spec "Show opens a view + page seen only when scrolled" contradicts 6 existing dialog tests (apply_needs_cut_values_opened, apply_approves_then_writes, apply_stays_disabled_until_every_page_is_seen, a_cut_row_on_a_later_page_must_be_opened_too, buttons_are_disabled_while_syncing, show_full_value_by_keyboard); rule "never change an existing test" -> left red, proposed patch given to the caller.
- Defence-in-depth guards behind disabled buttons (syncing check in exec_open, can_apply check in exec_apply) are only testable through cfg(test) `exec_call_open/exec_call_apply`.
- Sabotage harness: scratchpad sab.sh (cp backup, python single-match replace, trap restore + touch, nextest -E).

## Fix round (e4c, 2026-12-17)
- `uniform_list` closure range = rows drawn (plus a measure call for item 0 in request_layout): record them in `Rc<RefCell<Drawn>>`; read after paint via `canvas`+`window.defer` (`measure_after_paint(cx, fn(&mut ExecView)->bool)`). A re-render only follows a `cx.notify`, so `note_drawn` returns true when the missing count moved.
- Marking "opened" at draw time (not on Back) keeps old test `the_row_counts_as_opened_only_when_the_view_opens` green: 10 rows fit the test window (1536x1095, list room 367 px).
- Raw-offset rows: `exec::row_starts`/`FullText` (one pass, `Vec<u32>`), escape on `row(ix)`; `split_rows` is now cfg(test) oracle; equivalence test `full_text_rows_are_split_rows`.
- Fit text to width: `window.text_system().advance(resolve_font(&gpui::font(family)), size, ch)` max over ' '..='~'; dialog list width = extra_wide_width - 64. Needs `theme` as a normal dep (moved from dev-deps; Cargo.lock unchanged). At 2x text the Show button can lie below the fold: open with `exec_call_open`, not `click`.
- Active descendant: `aria_active_descendant()` only guarded by focused ancestor + `window.a11y.is_active()`; tests do not activate a11y, so the double-claim panic is not exercised.
- A key handler that reads `this.full_open()` instead of a draw-time capture cannot be shown by a test: every `update` redraws before the next key.
- Sabotage harness: the script must use ABSOLUTE file paths (it cd's to the repo root for cargo); a failed restore deleted the backup once and the sabotage had to be reversed by hand.

## Security round 2 (e4c, 2026-12-18)
- gpui `uniform_list.rs`: `last_item_size` (`ItemSize{item,contents}`, pub fields on `UniformListScrollState`, `handle.0.borrow()`) is set in prepaint (line ~375) BEFORE `render_items` for the visible range, but AFTER the `measure_item` call (row 0, ~360): that first call sees None (frame 1) or last frame's value. `item` = padded list size (viewport inside), not the row size. Offset via `state.base_handle.offset().y`. No RefCell borrow is held while render_items runs.
- Range = floor(top/row_h)..ceil((top+h)/row_h): includes slivers. Count only rows with `row_h*ix >= top-0.5` and `row_h*(ix+1) <= top+h+0.5`; pure helper `whole_rows` is unit-testable (None view = count nothing; the None case cannot be isolated in a window test).
- Test harness (mac text system) measures real advances: a 300 px window makes `fitted_size` fail (fits=false); ui font x4 gives row 96 px > old 80 px room floor. "Show full value" exists only for cut rows: use `long_fixture` with a short `with_remote_full` for a 1-row view.
- Sabotage script in scratchpad takes (old,new,nextest filter) and traps restore; `sed -i` on macOS needs `''`: a failed sed before `&& cat >>` silently skipped the append.

## Round 3 (M1, row-height snapping)
- `window.pixel_snap(v)` (window.rs:3911) = `round_to_device_pixel(v, scale)/scale`, same rounding taffy applies to explicit lengths; uniform_list places row ix at rounded item_height*ix, so any row-height used for whole-row maths must be snapped.
- Harness: test window scale is 2.0; `cx.simulate_scale_factor_change(1.)` on VisualTestContext sets it; `adjust_ui_font_size(cx, |_| px(15.5))` sets rem (rem == ui_font_size). 15.5@2x => 23.25 laid 23 (down); 14.5@1x => 21.75 laid 22 (up).
