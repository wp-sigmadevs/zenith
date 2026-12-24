---
name: rekey-e6a2-facts
description: 56.6e-6a-2 rekey runtime wiring (runtime/rekey.rs), KeyNotSaved choice, reset-session rule, sabotage rows, unpinned is_ready/debounce arms
metadata:
  type: project
---

- Code lives in `src/runtime/rekey.rs` (child of runtime, sees private fields/Op) + `rekey/tests.rs`; `Op::Rekey`, `Setup::Rekey{login,error}`, `Setup::Rekeyed`, `SetupError::Changed`.
- `rekey_finished`: busy/setup_writing cleared first; if `session.client` is None (session reset while writing) EVERY end ends in clear_setup + `reload_after_reset` (generalised past the spec's Done/Rejected). KeyNotSaved: key=None, clear step, `finish(status)`, never Rekeyed.
- `rekey_running()` is `cfg_attr(not(test), expect(dead_code))`; a test must call it or the test build warns.
- Sabotage recipe: python driver (scratchpad sab_e6a2.py) with rows (file, old, new, filter); "compile_error" detector must not match plain `error:` (nextest prints `error: test run failed`).
- Not pinned by a test: `is_ready()` in rekey_allowed (redundant with status check), the debounce_fired Rekey queue arm, a queued trigger lost when cancel_setup drops a pre-write Rekey.
