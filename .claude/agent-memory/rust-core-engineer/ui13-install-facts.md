---
name: ui13-install-facts
description: UI-13 13.5 installer facts at fork sha 07960cd037 — auto_update seams, redirect handling, test seams, plan deviations
metadata:
  type: project
---

- `auto_update::download_release` (auto_update.rs ~1089) has no size cap and `on_progress` cannot abort; `install_release_macos` is NOT cfg-gated (runtime `match OS`), so `pub mod zenith` must not be `cfg(macos)` or Linux fails to compile. Download lives in `zenith_about/src/install.rs` (`Arc<dyn HttpClient>`, FakeHttpClient-testable).
- `http_client::RedirectPolicy::NoFollow` returns the 3xx; explicit `User-Agent` header overrides the reqwest default (reqwest_client.rs:91, :279).
- Restart seam: `workspace::reload(cx)` (workspace.rs:12444) -> `cx.restart()`; test with `TestAppContext::expect_restart()` (oneshot, `let mut`, `try_recv()`); `Platform::app_path` is `unimplemented!()` in the test platform, so inject the path via the Runner.
- (Updated 2026-12-05) `script/bundle-mac` now stamps `CFBundleShortVersionString` from a validated ZENITH_VERSION, `verify-zenith-dmg` FAILS on a mismatch, and `install.rs check_app` runs the version gate for ad-hoc builds too (spctl stays Team-ID-only). The stamp has not yet run in a real CI build.
- `util::command::new_command(..).args().kill_on_drop(true).output().await` on macOS (darwin.rs).
- Sabotage harness: scratchpad python, per-case `cp` backup + `diff -q` restore; rustfmt reflows patterns, so match after `rustfmt`.
