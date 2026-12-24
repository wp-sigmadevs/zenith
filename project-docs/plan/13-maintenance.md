# 13 — Maintenance: Upstream Sync, Release, QA

## Upstream sync

- Cadence: weekly (Zed ships weekly). Small merges beat big ones.
- Single-repo flow (2026-11-29): `main` is the Zenith branch; there is no separate `zenith` branch. Remote `upstream` = `zed-industries/zed`. Procedure:
  ```sh
  git remote add upstream https://github.com/zed-industries/zed.git   # once per clone
  git fetch upstream
  git checkout main && git merge upstream/main
  cargo build && cargo test -p zenith -p zenith_*   # all zenith crates
  ```
- Merge, don't rebase `main` (shared history, fewer repeated conflict resolutions). Never force-push `main`.
- Every clone that merges upstream runs once: `git config rerere.enabled true && git config rerere.autoupdate true` (local setting, not pushed; enabled in the main clone 2026-11-17). Resolutions live in `.git/rr-cache`, so a fresh clone starts with none.
- GPUI is an external crate since the merge of `61d40031a8` (2026-12-24): a sync can move its pinned revision in `Cargo.toml`/`Cargo.lock`. We carry no patches. After such a move, look at lists, menus, fonts and window sizes in the running app, and read "behaviour changes in the external gpui" in fork-findings.
- Track time per merge in a log (`project-docs/plan/sync-log.md`) → kill criteria in README.
- Each upstream release: scan changelog for features overlapping ours → drop ours if equivalent.
- `render_settings_item_layout` in `crates/settings_ui/src/settings_ui.rs` is reduced to one statement that delegates to `zenith_pages::item_layout` (UI-11 11.3); upstream's ~55-line body is deleted and its argument list is mirrored in `item_layout`. An upstream edit to that function conflicts loudly at sync: port it into `item_layout`. The delegating call is 11 lines after rustfmt (UI-11 upstream budget: 8 lines at 6 sites, the owner approved 8; these 3 rustfmt lines need a lead-engineer/owner exception).

## Release (personal use)

- Build: release bundle script → copy `.app` to `/Applications/Zenith.app`.
- Distinct bundle id/name so it coexists with stable Zed (*verify how dev/preview channels set this*).
- Disable/redirect auto-update to avoid being replaced by upstream builds.
- Tag `zenith-vYYYY.MM.DD`.

## CI (optional, GitHub Actions on fork)

- On push to `main`: `cargo check`, `cargo test -p zenith_*`, clippy on zenith crates.
- Weekly scheduled job: test-merge `upstream/main` into `main`, open an issue on conflict.
- macOS runners are expensive: run the full build locally; CI only checks zenith crates.

## QA checklist (per release)

- [ ] Open Laravel project, WP plugin, TS project.
- [ ] LSP: completion, go-to-def, rename, diagnostics.
- [ ] Each zenith feature smoke test (scratch run, history revert, IDE server `/ide` from Claude Code, test run, HTTP request, refactor preview, merge view, compose exec, DB query).
- [ ] Agent Panel + Claude Code via ACP still work.
- [ ] No settings migration errors on startup.

## Docs

- Each feature doc gets an "Implemented" section: crate, settings, known gaps.
- `zed-kit/README.md` explains install + config for a fresh machine.

## Pinned dependencies that carry a format promise

- `unicode-normalization` is pinned `=0.1.25` in `zenith_settings_sync` (passphrase NFC; the envelope has no normalisation-version field). If an upstream sync adds a dependency needing `^0.1.26`, resolution fails: decide between a normalisation-version field in the envelope and a deliberate bump, and re-check the known-answer tests.
