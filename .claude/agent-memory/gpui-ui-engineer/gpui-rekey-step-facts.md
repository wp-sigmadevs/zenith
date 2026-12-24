---
name: gpui-rekey-step-facts
description: Settings Sync rekey UI (zenith_settings_sync 56.6e-6b) - disabled ZButton label suffix, step reuse via StepKind, closed-step notices, flag-before-status trap, sab.py same-file trap
metadata:
  type: reference
---

Fork branch ui/00-design-tokens on 1da5fbcdbc, uncommitted at write time.

- A disabled `ZButton` has a11y label `"<label>, unavailable"` (`zenith_ui/src/button.rs` accessible_name) and does not track focus: tests find disabled buttons by that name.
- Rekey reuses `passphrase_step`/`PassFields::new(true)`/`submit` by adding `Setup::Rekey` arms + `StepKind::{Rekey,Rekeyed}` (they used to map to Plain); texts and `rekeyed_step` live in `dialog/rekey_step.rs`.
- Closed-step feedback: `rekey_finished` calls `dialog::rekey_note` when the step is not open (app notification, one id struct per kind; `workspace.has_notification` in tests). A step can be closed under a still-running task in tests with `sync.show_setup(Setup::None, cx)` (public to the crate, no cancel).
- `rekey_unclear` flag must be set BEFORE `finish(status)` (observers read it on the status notify). Cleared on Off/Ready/Synced, sign-out, unlink. After KeyNotSaved the next load shows the Join step (finish_when_waiting), so the note is also on the Join step.
- Wrong/refused answer focus needs `window.simulate_next_frame` in tests (focus passes through the dialog first).
- `sab.py` multi-edit on the SAME file: back up once per file, else the restore leaves the first sabotage in (it happened; steps.rs was repaired by hand).

Fix round (2026-12-18):
- AlertDialog a11y role is `"AlertDialog"` (label = title, description = message); a body-row sabotage does not fail a Done-position test (rows clamp), only the form's.
- Rekey `writing` flag is set after the first GET but BEFORE `update_gist`'s fresh GET, so Refused after a real Esc is reachable: `World::slow_get_after(1, d)` + `queue_other_writes`.
- DialogFrame footer wrap test: compare button widths at 1600 vs 500 px (at 600 px the three buttons still fit unwrapped).
- sab.py: `<BSN>` stands for a literal backslash-n in the source (e.g. `format!("..\n\n..")`).
- Ready status is reached before the gist is opened: do not clear `rekey_unclear` on Ready (reviewer repro in `an_unclear_patch_keeps_the_note_...`).
