## Handoff (deep) — Zenith — 2026-12-16 (branch `ui/00-design-tokens`)

Supersedes the settings-sync parts of `.claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md` (rules there still hold: push only on the owner's explicit word; Sonnet builds, Opus reviews T2, never Fable; gates unpiped + rc; sabotage every new test; `df -h ~` >= 30 GiB before cargo).

### Done
- 56.5c-1 local IO: committed and PUSHED (`1f6deca518` crate, `76f129202d` plan doc). `local_files.rs`, `apply.rs`; `ensure_within` deleted.
- 56.5c-2 pipeline: committed LOCALLY, NOT PUSHED (ahead 2): `4d042de673` crate (`run.rs`, runtime/status/envelope/test_support edits, `sysinfo.workspace = true`, Cargo.lock), `e773bc6820` plan doc (rows, §5.2/§4.3/§7 fixes).
- Gates after last edit (all rc 0): fmt --check, `cargo nextest run -p zenith_settings_sync` 417/417, clippy --all-targets -D warnings, `cargo check -p zenith`. Reviews (security, Opus code, performance): no MUST.

### In Flight
- 56.5d triggers: Opus planner `ad283cc39c3f36c64` was launched (read-only, background). If the session ended, its report is gone: re-run `lead-engineer` (Opus) with brief = §7 row 56.5d + extras below.
- Nothing uncommitted except this brief and `.claude/agent-memory` notes (leave out of commits).

### Decisions Made (owner, 2026-12-16)
- 56.5c-1: delete `ensure_within`; skip linked files; pulled files 0600, a pull that creates `snippets/`/`themes/` makes it 0700 and tightens the config root once; case-clash group skipped until renamed.
- 56.5c-2: O1 `sysinfo::System::host_name()` for the machine tag; O2 13 new status texts; O3 build+seal next payload before any local write; O4 no backup for an unresolved conflict (made at resolution, 56.6).
- Auto-merged conflict is written locally and pushed by the NEXT run (two-run convergence); 56.5d must trigger one rerun after a run's own writes. Recorded in plan §5.2.

### What Failed
- Stopping the 56.5c-2 builder mid-build left a non-compiling tree for the night; resuming it by SendMessage fixed it. Fix: resume, don't restore.
- Builder first sabotage attempts sometimes don't compile: fix the sabotage, not the code.
- Home Mac: `DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/...` does not exist; link fails with it set. Use `unset DEVELOPER_DIR` (xcode-select = /Applications/Xcode.app).

### Blockers (owner)
- Push of 2 local commits: waiting on "push".
- Still open from home-tasks list `.claude/home-tasks-2026-12-14.md`: DMG check, Claude Code `/ide` probe, 81 glyph rows, beta.4 merge decisions, phpcs C0 result.

### Worktrees
- none (main checkout only).

### Files Touched
- `crates/zenith_settings_sync/src/{local_files,apply,run}.rs` + `*/tests.rs` (new); `runtime.rs`, `status.rs`, `envelope.rs`, `test_support.rs`, `files.rs`, `private_fs.rs`, `zenith_settings_sync.rs`, `Cargo.toml`. Diffs are in the commits.
- `project-docs/plan/ui/UI-56-settings-sync.md` §7 (56.5c-1, 56.5c-2 rows, notes).
- This brief; older briefs `handoff-2a32d0d0…` and `handoff-ae9f32b2…` still present (single-handoff rule: git rm them only on the owner's word).

### Measurements
- nextest `-p zenith_settings_sync`: 384 (start) → 399 (c-1) → 400 (c-1 round 1) → 417 (c-2), ~15 s per run.
- Disk: 71 GiB free at start, 60-66 GiB after builds.
- Perf review (code read only, not timed): all blocking work in `background_spawn`; ≤ 8 requests per run; worst local-pass peak ≈ 150 MiB.

### Rejected — do not rebuild
- `libc::gethostname` (needs `unsafe`) and the `gethostname` crate (new direct dep): rejected for `sysinfo`.
- Keeping `ensure_within`: cannot fail after `DiskPrivateFs` confinement, so no sabotage could prove it.
- Putting stripped merged text into `next_files` to push auto-merges in the same run: more code in a T2 path for a small gain; two-run convergence accepted.
- Status text carrying a file name: would break `Status: Copy`; 56.6 dialog lists files from `last_run()`.

### Dead ends
- none.

### Open questions
- Does `GET /gists/{id}` return the whole `history` array, so many PATCHes could exceed `MAX_BODY_BYTES` 2 MiB (github.rs:35)? Unverified: check a real gist's response size after many revisions.
- Foreground JSON parse/serialise cost in `gist.rs` (lines ~104-107, 218, 223-224, 240) near the caps: unmeasured; needs tracing spans (56.5e) and a release build.
- Nothing in 56.5 has run in the app, a real Keychain or GitHub; `start_run` has no caller until 56.5d.

### Reproduce
```
cd /Users/srafiz/GithubProjects/zenith; export CARGO_INCREMENTAL=0; unset DEVELOPER_DIR; df -h ~
cargo fmt -p zenith_settings_sync -- --check
cargo nextest run -p zenith_settings_sync
cargo clippy -p zenith_settings_sync --all-targets -- -D warnings
cargo check -p zenith
rg -n 'log::|std::fs::' crates/zenith_settings_sync/src/run.rs
```

### Resume With
"Continue Zenith on `ui/00-design-tokens`. Read `.claude/handoff-106edb50-d035-4b6b-84e4-b3ecb1e2ec61.md`. Wait for the owner's 'push' (2 local commits). Then 56.5d triggers: Opus plan (watcher on config dir via `check_path`+`syncs`, debounce, one rerun incl. after own writes, echo check, `sync_now`, cancel on disable/sign-out, `not_before`), paste rows into UI-56 §7, Sonnet builds, gates, security + Opus + (perf) review."

### Start With
none. `/sc-autopilot status` if prompts reappear (autopilot on until ~20:46 on 2026-12-16).
