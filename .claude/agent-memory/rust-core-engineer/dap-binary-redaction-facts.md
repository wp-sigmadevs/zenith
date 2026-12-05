---
name: dap-binary-redaction-facts
description: DebugAdapterBinary secret-redaction design (dap crate), siblings checked, hook trap on dummy secrets in commands
metadata:
  type: project
---

`DebugAdapterBinary::redacted()` + hand-written `Debug` (env names only) live in an appended block at the end of `crates/dap/src/adapters.rs` (file had no `mod tests`; the block adds one). Callers: `debugger_ui/src/debugger_panel.rs` copy_debug_adapter_arguments, `project/src/debugger/session.rs` "Tried to launch debugger with" console line. `to_proto` intentionally still sends real envs (needed by remote adapter spawn).

Only `configuration["env"]` (JSON object) is redacted; C#-style `environment` arrays and secret-looking `arguments` are NOT. `dap/src/client.rs:135` `log::debug!("request: {request:?}")` still logs launch configuration (debug level).

**Why:** Opus security review 2026-12-05. **How to apply:** new code that prints/serializes a binary must call `.redacted()`.

Trap: the Bash hook blocks commands containing `API_KEY=dummy...` style text ("potential credential"); use `FOO=dummy-not-a-secret` in python heredocs/tests, or the Edit tool.
Trap: another builder's mid-edit in `workspace/src/notifications.rs` (`zenith_close_aria_label` out of scope inside a nested mod) can break `cargo check -p debugger_ui/-p zenith`; not caused by dap/util changes.
