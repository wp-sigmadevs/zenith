---
name: settings-sync-chrono-clock
description: zenith_settings_sync cannot use chrono::Local or Utc::now() as its Cargo.toml stands (no chrono "clock" feature); 56.5b-1 stopped on it
metadata:
  type: project
---

Verified 2026-12-15 at 597a6ba0b9: workspace `chrono` (`Cargo.toml:675`) is `default-features = false, features = ["std","serde"]`, and `cargo tree -p zenith_settings_sync -e features -i chrono` shows no `clock`. A probe `chrono::Local::now()` in the crate fails with E0433 ("could not find `Local`"). The app build unifies `clock` in from other crates, so only `-p zenith_settings_sync` check/test/clippy break.

**Why:** the UI-56 56.5b-1 plan said "verify chrono Local builds here; if not, STOP". Stopped and reported; options were (a) `features = ["clock"]` on the crate's existing chrono dep (recommended, no new dependency), (b) `libc::localtime_r` (libc already a dep).

**How to apply:** before any `WallClock`/`SystemWallClock` work in this crate, check whether the owner/lead approved the `clock` feature line.

**Resolved 2026-12-15:** owner approved option 1; the crate now has `chrono = { workspace = true, features = ["clock"] }` (56.5b-1 shipped, `961c5054dd`).
