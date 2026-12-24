---
name: gpui-consent-modal-facts
description: Verified facts for the IDE-server consent modal (zenith_ide_server 06.5c) - non-dismissable ModalView, KVS global test db, real-socket test recipe
metadata:
  type: project
---

- Non-dismissable modal: `ModalView::on_before_dismiss -> DismissDecision::Dismiss(current.is_none())`; clear `current` BEFORE `cx.emit(DismissEvent)`. `toggle_modal::<V>` of the open type HIDES it, so guard with `active_modal::<V>().is_none()` (workspace.rs:8948, modal_layer.rs:153).
- `KeyValueStore::global(cx)` falls back to a shared static DB under test-support: tests must `cx.set_global(db::AppDatabase::test_new())` first. `ScopedKeyValueStore::delete_all` exists (db/src/kvp.rs:134).
- Server entity is leased inside the pump update: modal `new` must only `observe_in` the server; show via `AnyWindowHandle::update(cx, |_, w, cx| workspace.update(...))`.
- Tab/Esc in tests need the real keymaps bound (`default-macos.json` + `zenith.json`, as zenith_welcome open_choice tests); path from this crate is `../../../assets/keymaps/`.
- futures mpsc: `try_next` is deprecated, use `try_recv` (`TryRecvError::Closed` after all senders drop).
- Real-socket gpui test: `cx.executor().allow_parking()`, client on `cx.background_executor.spawn` (field, not method on VisualTestContext), loop `run_until_parked` + short `std::thread::sleep` until the modal's `debug_bounds` appear.
- Output of big `cat`/Read in this env gets elided ("caveman"): read files in <100-line `sed -n` slices.
- Forget (fixed bfcd9315fd): clearing `running.clients` only closes connections that said `initialized`; the rest are closed by `revoked: Arc<AtomicU64>` (ws::serve_revocable) compared at their next Tool/Ready. `forget_stored` returns a Task; `stored_ignored` blocks stored reads until it commits. Known window: a Forget between pump answer and connection receipt of the decision is not seen.
- Test traps: `simulate_keystrokes` sends key DOWN only (div Enter/Space click needs down+up via `window.dispatch_event`); `Window::simulate_next_frame` runs `on_next_frame` callbacks in tests; input guard uses `cx.background_executor().now()` + `executor().advance_clock`; gpui has no live-region API (swap re-announces by focusing the AlertDialog root for one frame); `ZButton` Enter = `menu::Confirm`.
