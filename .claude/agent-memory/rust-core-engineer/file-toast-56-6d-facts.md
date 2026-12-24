---
name: file-toast-56-6d-facts
description: 56.6d file toast design and the toast-button test recipe in zenith_settings_sync (scan-click, Open without icon)
metadata:
  type: project
---

`toasts.rs`: `file_toasts(&RunReport)`, `SyncFileToast` id, dedupe memory in `init` closure; empty list resets memory but never dismisses (the AfterWrites rerun after a pull has no DeleteLocal and must not remove the delete toast).

Toast buttons use `("notification-primary", entity_id)` ids, so `debug_bounds` cannot find them: tests scan-click the bottom-right strip until the modal opens. Do NOT use `status_item::init` in that test (the status icon opens the dialog too, test passes for the wrong reason); register `Open` via `observe_new` + `dialog::open` instead.

BSD sed has no `0,/re/` address: sabotage with python replace and assert count==1. `cargo fmt --check` diffs after new tests: run `rustfmt --edition 2024 <files>`.
