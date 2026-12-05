---
name: sccache-stale-developer-dir
description: cc-rs build scripts (ring) fail via sccache with "missing DEVELOPER_DIR Xcode-27.2.0" even after unset; use a private sccache port
metadata:
  type: reference
---

2026-12-04: a long-running sccache server (started by an earlier session with
DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/..., which does not exist) makes `ring`'s build
script fail ("Compiler not supported: xcrun: error: missing DEVELOPER_DIR"). `unset DEVELOPER_DIR`
does not help: the server's env is stale.

Workaround without killing a server another builder may use: `export SCCACHE_SERVER_PORT=4999`
(starts a clean private server). Also: `serde` in the workspace has no `derive`; new crates need
`serde = { workspace = true, features = ["derive"] }`.
