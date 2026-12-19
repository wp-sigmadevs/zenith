---
name: gpui-rollback-step-facts
description: Verified facts from the rollback step of the sync dialog (zenith_settings_sync 56.6e-5b) - digest binding without touching Rollback/Generations, additive model API, link element, sabotage layers
metadata:
  type: reference
---

Fork branch ui/00-design-tokens on a8fa67a3a0, uncommitted at write time.

- Existing tests pin `Rollback {remote, seen}` literals, `Generations {seen, remote, accept_rollback}` literals, `sync.rollback() == Some(Rollback{..})` and `accept_rollback(Rollback)`: the C1 digest (`run::CopyId`, SHA-256 hex via `state::sha256_hex` over sync_id/generation/nonce/ciphertext) therefore lives beside them (`RunAnswers.accept_copy`, `SettingsSync.rollback: (Rollback, CopyId, Option<String>)`, `rollback_held()`, `accept_rollback_copy`), and `accept_rollback` became `#[cfg(test)]` (binds the held copy).
- `Envelope` nonce is fresh per `seal`: `remote(&same, 40)` twice gives two different copies at the same generation (no content change needed for a C1 test). `remote()` seals with the raw KEY (no PBKDF2), cheap.
- A run is `G, G, P` after the first refused `G` (answers test `[G,G,G,P]`); PATCH is recorded in events when it starts, so a `slow_next_patch(10s)` hold already shows `P`.
- `ZButton` fixes `Role::Button`; a Link role needs its own `div().id().role(Role::Link).track_focus(&handle.tab_index(n).tab_stop(true)).tab_index(n).focus_ring(R_CTL, cx).on_action(Confirm).on_click(..)` (copy of welcome learn.rs).
- Layers: `rollback_out_of_date` (view) + `use_it_anyway_copy` refusal + `accept_rollback_copy` + `local_pass` digest compare. A test of one layer passes with another's sabotage; sabotage both to see it fail.
- Tab-order sabotage must change the RELATIVE order (Not now `tab+5`), `tab_index(9)` on the last button changes nothing.
- `stop_triggers` clears `rollback`/`session.state` on switch-off and sign-out, so the `answerable()` filters in `rollback_held`/`gist_id` are defence in depth: a C3 test fails only with the clear removed too.
- Sabotage script: scratchpad `sab.sh FILE OLD NEW FILTER` (absolute FILE, cp backup, trap restore+touch); the fmt hook reshapes edits, so re-read the file before building OLD strings.
