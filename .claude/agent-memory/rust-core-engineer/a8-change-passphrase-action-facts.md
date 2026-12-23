---
name: a8-change-passphrase-action-facts
description: A8 palette action ChangePassphrase design (status_item.rs + dialog::open_change_passphrase), no upstream touch, test recipe; S1/C1-C3 were already shipped before the 2026-12-20 round
metadata:
  type: project
---

- A fix-round brief on 2026-12-20 asked for S1+C1-C3 again, but they were already in HEAD (`53ee4af3d7`, b-3, b-4; tests `switching_sync_off_keeps_the_unclear_note`, `a_sync_that_opened_the_gist_clears_the_note_whatever_it_ends_with`, `CAVEAT_LITERAL`). Check `git log` + plan §7 "56.6e-6b-2" before redoing a handoff item.
- A8: `ChangePassphrase` in `status_item.rs` `actions!`, registered with `workspace.register_action` next to `Open` (no upstream file touched); handler `dialog::open_change_passphrase` calls `sync.open_rekey` first, opens the modal only if `setup()` is `Rekey` afterwards (so not-ready = nothing visible). Existing `open()` returns early if the modal is open; the open dialog follows the session.
- Tests in `dialog/tests/rekey_step.rs` (`the_palette_*`); sabotage via python driver, absolute paths, copy+touch restore.
- Disk fell from 32.6 to 28.6 GiB during one 4-row sabotage run + builds: check `df -k ~` again before the gates.
