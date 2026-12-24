---
name: settle-missing-side-56-6e3b
description: 56.6e-3b-1 design - Sides/AnswerOutcome/OpenConflict, leave_both settles settings/keymap conflicts with one side missing
metadata:
  type: project
---

Built 2026-12-17 (uncommitted on ui/00-design-tokens a967187674): `engine.rs` `Sides{Both,LocalMissing,RemoteMissing}` (`Sides::of`), `AnswerOutcome`, `answer_outcome(kind,sides,&Resolution)`, `leave_both(&Prepared)` (settings/keymap Keep local w/ local gone => SetBase(stripped remote); Use remote w/ remote gone => SetBase(stripped local) only via `push()`). `run.rs` `OpenConflict{id,sides}`, `RunReport.conflict_ids: BTreeMap<String, OpenConflict>`. `PendingConflict.sides` + `.outcome(&Resolution)`.

Traps: sabotage that puts a struct literal in a `match` scrutinee needs parens; `engine::*` glob re-exports Sides/AnswerOutcome; df was 29.99 GiB (under 30) at gate time.
