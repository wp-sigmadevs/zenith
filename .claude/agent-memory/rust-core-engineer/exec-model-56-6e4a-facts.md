---
name: exec-model-56-6e4a-facts
description: 56.6e-4a ExecModel design (dialog/exec.rs), dead_code expect trick, sabotage script recipe, cut detection rule
metadata:
  type: project
---

`dialog/exec.rs` (+ `exec/tests.rs`): pure model for the exec confirm. `visible()` escapes all non-0x20-0x7E as `\u{XXXX}` (uppercase, 4+ digits); `split_rows` splits the escaped form at 64 bytes without cutting an escape; `ExecModel::new(pending_exec) -> Option`, dedupes identical pairs (so `len()` == `approve_exec` count), `approve() -> Option<&[(String, ExecChange)]>` only when `can_apply()`; `files()` for `decline_exec`.

- Cut rule: `change.remote.as_deref() != change.remote_full()` (keymap actions nested in a sequence also count: safe side). The cut marker's `…` is non-ASCII so it shows escaped (`\u{2026}`); deliberate, a remote value cannot fake the marker.
- Dead code for a model with no caller: `#![cfg_attr(not(test), expect(dead_code, reason = ".."))]` at top of the module file; the lint fires on `cargo check -p zenith`/clippy, and becomes "unfulfilled expectation" once e4b uses it, forcing removal.
- Sabotage driver: python script in scratchpad, absolute path, applies one string replace per mutation, runs `cargo test -p zenith_settings_sync --lib dialog::exec`, restores by copy + utime, `filecmp`. The `cargo fmt` hook reformats multi-line chains: re-read the real text before writing mutation patterns (a `.checked_sub(1)` chain was split over lines). `ch.is_ascii()` is NOT a useful sabotage of the escape (non-ASCII still escaped); use `!ch.is_ascii_control()`.
- `ExecChange` fields are private outside classify: build test instances with `classify::exec_changes("{}", remote_json)`; identical keys across `changes(n)` calls collapse in the dedupe, so index-replace instead of appending.
- Real-runtime test recipe (no conflict): World, set_remote SHELL, write_config OLD, store_state(bases), store_token, store_key, `start`, `sync_now` twice.

Fix round 1: ExecChange now derives Hash (classify.rs:13); dedupe is `HashSet<(String, ExecChange)>` (20k array elements, same shown path/remote, only the index differs: bucketed dedupe took 8.3 s debug, HashSet < 0.3 s). `split_rows` treats a source backslash plus the next char as one token (typed `\\u{..}` cannot start a row like a real escape). Sabotage patterns containing `…` must be written as the literal char in the python file, not `\u{2026}`.
