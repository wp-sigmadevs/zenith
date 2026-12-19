---
name: rollback-e5a-facts
description: 56.6e-5a rollback runtime + model design (dialog/rollback.rs), real names vs planner's, sabotage driver recipe
metadata:
  type: project
---

- `RunError::Rollback(Rollback, Option<String>)` (planner said `Option<DateTime>`): the string is `Payload::written_at_text()` = `printable_ascii` (1..=32 chars of 0x20..=0x7E else None). `is_written_at` already pins the shape, so a hostile date never parses; the accessor is defence in depth (test via struct update `Payload { written_at, ..payload }` in payload/tests.rs).
- `SettingsSync.rollback` field is now `Option<(Rollback, Option<String>)>`; getters `rollback()`, `rollback_saved_at() -> Option<&str>`, `gist_id() -> Option<&str>` live in runtime/answers.rs.
- `github::gist_page(id) -> Option<String>` uses `state::is_gist_id` (now pub(crate); lowercase hex 1..=64; note `github::gist_url` accepts any alphanumeric, a different rule).
- Model: `RollbackModel::new(shown, saved_at, gist_id)`, `use_it_anyway(accept: impl FnOnce(Rollback)->bool) -> Answer{Accepted,Stale,Ignored}`, `check(current)` sticky stale, `enabled()`, `note()`.
- The `Rollback` seen in `run.rs` is built from payload of the OLD remote copy; the `resolve_conflict(...).map_err` site is unreachable with the same Generations (not provable by test).
- Bash hook blocks any command whose text contains "pass it" (read as a password print): avoid that phrase in code comments written via shell heredocs.
- Sabotage driver pattern: python script in scratchpad, list of (file, old, new, nextest filter), try/finally restore + filecmp + utime; check output has no `error[`.
