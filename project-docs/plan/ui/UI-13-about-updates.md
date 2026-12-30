# UI-13 — About and updates

| | |
|---|---|
| Boards | v3 `g11-system-agents/61-about-and-updates.html` + `.png` |
| Feature plan | project-docs/plan/13-maintenance.md ("Disable/redirect auto-update"); project-docs/plan/18-*.md A8 (telemetry off, own release feed) |
| Depends on | UI-00, UI-01 (`DialogFrame` not used: separate window; `ZButton`, `Badge`, `Progress::indeterminate`/`determinate`, `InlineMessage`, `FocusRingExt`, `move_focus`, tokens). UI-07b places the menu item (§6). |
| Tier | 13.1 T1. 13.2, 13.3, 13.5 **T2** (untrusted remote JSON, network, download, install over the running app): Opus plan review, `security-engineer`, `accessibility-engineer` (13.1, 13.3), Opus R1 full diff, R2 fix diff, cap 3. 13.4 T2 (CI, owner "go" only). |
| Size | L, 5 chunks, about 18 builder-hours |
| Upstream lines | `crates/auto_update/src/auto_update.rs`: 1 inline line (`:1207` mount dir `"Zed"` → `"Zenith"`) + appended block of about 30 lines (`pub` wrappers over the private installer). Fork files: root `Cargo.toml` +2, `crates/zenith/Cargo.toml` +1, `crates/zenith/src/zenith.rs` +1, `crates/zenith_look/src/palette.rs` +1, `crates/settings_content/src/zenith.rs` (fork file, new struct), `assets/settings/default.json` `zenith.updates` (+5), `.github/workflows/build-mac-dmg.yml` +2 (13.4). |
| Crates | NEW `zenith_about`; `zenith` (umbrella); `auto_update` (hook) |

Verified 2026-12-03 against `~/GithubRepos/zenith` @ `13e42749d4` (branch `ui/00-design-tokens`; same upstream base as the `~/GithubRepos/zed` checkout the builder uses). Line numbers below are at that commit; re-grep before building. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

Status (git log 2026-12-05): chunks 13.1-13.5 built (`38b3b4f3ac`, `07960cd037`, `0adbf0bbda`, `a4d4e62aab`, `c4cca9e74c`, `c85796605a` for 13.4). Built, not yet checked in the app.

## 0. Verification (2026-12-03): what the previous version got wrong or missed

| # | Previous plan said | Code says | Effect on this plan |
|---|---|---|---|
| V1 | Update check only, never downloads; "Download and Install" opens the release page (old D3, D4, Q2) | Owner now wants a one-click "Install and restart" (decision O1) | New chunk 13.5 reuses upstream's macOS installer |
| V2 | 13.4 must still add a checksum to CI | CI **already** writes and publishes `Zenith-<v>-aarch64.dmg.sha256` (`build-mac-dmg.yml` step "Name, verify and checksum the DMG": `shasum -a 256 … > ….sha256`; release job re-checks it with `shasum -c` and uploads both files; it also runs `actions/attest-build-provenance`) | CI change shrinks to 2 `env:` lines (13.4). The checksum format is fixed by `shasum`: `<64 lowercase hex><2 spaces><file name>\n` |
| V3 | Upstream updater is off (`"auto_update": false`, menu item dropped) | Only *polling* is off. `auto_update::Check` is still in the command palette (`crates/zenith_look/src/palette.rs:12-19` hides other upstream actions, not this one) and title bar "Please update Zenith to Collaborate" calls it (`crates/title_bar/src/title_bar.rs:1206-1229`). On a release build (channel `stable`, `crates/zed/RELEASE_CHANNEL`) it asks `https://cloud.zed.dev/releases/stable/latest/asset?asset=zed&os=macos&arch=aarch64` (`auto_update.rs:677-737`, base `server_url` `https://zed.dev`, `default.json:3131`), downloads **Zed's** DMG, and runs `rsync --delete` into the running app. It fails today only because the mount path does not match (V4). Setting `"auto_update": true` starts hourly polling of Zed's server (`auto_update.rs:289-300`). | Pre-existing hazard closed here: CI sets `ZED_UPDATE_EXPLANATION` (upstream then never polls and `Check` shows a prompt, `auto_update.rs:285-287`, `:311-324`), and `zenith_look` hides the `auto_update` namespace from the palette (13.3) |
| V4 | (not covered) | `install_release_macos` mounts the DMG under `<tmp>/Zed` (`auto_update.rs:1207`), but Zenith's DMG volume is `Zenith` (`script/bundle-mac:304` `-volname Zenith`), so hdiutil mounts at `<tmp>/Zenith` and rsync finds no source | 1 inline upstream edit (`"Zed"` → `"Zenith"`) |
| V5 | (not covered) | Upstream's version compare strips pre-release parts (`auto_update.rs:960-968`): `0.1.0-alpha.2` counts as equal to `0.1.0-alpha.1` | Zenith does its own full-semver compare; it does not reuse `AutoUpdater`'s state machine, only `download_release` + `install_release_macos` |
| V6 | `ZENITH_VERSION` is added by 13.4 | Still absent everywhere (no grep hit in `crates/`, `script/`, `.github/`); `AppVersion` is the `zed` crate's `1.32.0` (`crates/zed/Cargo.toml:5`) | 13.4 is a hard prerequisite of 13.3 and 13.5 being useful; without it every build is "dev" and checks stay off |
| V7 | Release builds are ad-hoc signed | Confirmed: `script/bundle-mac:144` signs with a real identity only when the five `MACOS_CERTIFICATE*`/`APPLE_NOTARIZATION_*` secrets exist; otherwise `codesign --force --deep --sign -` (`:266`). The workflow passes no secrets ("NOT notarised", header comment). `script/verify-zenith-dmg:78` runs `codesign --verify --deep --strict` | Signature (Team ID + notarisation) check is planned now but **gated** until a Team ID is baked in (D9) |
| V8 | GitHub "pre-release" = not stable | The release job marks **every** `0.*` version and every `*-*` version `prerelease: true` (`build-mac-dmg.yml`, step "Re-verify checksum and prepare notes") | The updater ignores GitHub's flag and uses the tag's semver suffix (D3, Q2) |
| V9 | Gate preamble `CARGO_TARGET_DIR=…/zed/target` | Correct for the `~/GithubRepos/zed` checkout only; a build in `~/GithubRepos/zenith` must use `~/GithubRepos/zenith/target` (two clones sharing one target reuse the wrong `assets` crate) | Preamble notes both |
| V10 | No background checks (old D6) | Owner decision O1 needs an in-app notice, so checks run in the background, rate-limited (D6) | Persisted last-check time and ETag in the KVP store |

## Owner decisions (2026-12-03)

- **O1.** Show "Update available" in the app, with a one-click **Install and restart**. No silent install, ever.
- **O2.** Verify every download by Apple code signature / notarisation **and** a SHA-256 checksum file published with the release. Releases are not signed yet: ship the checksum check now, keep the signature check gated until signing exists.
- **O3.** Only stable `zenith-v*` tags. Pre-releases only when the user turns on a "beta updates" setting.
- **O4.** A "Check for Updates…" item in the Zenith app menu. UI-13 owns the action; UI-07b places it (§6).
- **O5 (answers to §10, 2026-12-03, owner "go with your recommendations").** Q1 background checks **on** by default (≤1 request per 4 h; setting turns it off). Q2 "stable" = the **tag** semver suffix, workflow pre-release flag left alone. Q3 **allow** one-click install now with checksum + `codesign --verify`; Team-ID/notarisation check turns on when CI sets `ZENITH_TEAM_ID`.

## 1. Target (what the board shows)

**About window** (480 wide, radius 12, `T::shadow_popup()`, padding 28 28 20; on macOS its own floating window):
- ✕ close button top right (24, ghost), absolutely placed (no row of its own).
- Header row: app icon 72×72 (radius 12); "Zenith" `FS_DISPLAY` 20 semibold; "Version 0.1.0-alpha.1" + "Alpha" badge (warn tone); "Build 7f63d1bae6" mono `FS_SMALL` + copy icon button.
- Update card (radius 8, bg `c.element_background`, padding 12): icon + two lines (13 px semibold, 12 px muted); the text column is `flex_1().min_w_0()` and wraps, never the buttons. A state with one button has it at the right (`flex_none`); a state with more (Later, Release notes, Open release page) puts the button row under the text and lets it wrap (board 61 cards 4 and 5). Owner feedback 2026-12-05: in light the Check button was clipped. States:
  1. Idle: "Not checked yet" or "Last checked today at 14:08" + "↻ Check for Updates" (focus default).
  2. Checking: spinner, "Checking for updates", "Asking GitHub Releases", "Cancel".
  3. Up to date: ✓ ok, "Zenith is up to date", "Last checked today at 14:08", "Check for Updates".
  4. Update available: ⚡ accent, "Zenith 0.1.1 is available", "48 MB download, you are on 0.1.0", "Release notes ↗" link; buttons **"Install and Restart"** (primary; board said "Download and Install", O1) and "Later".
  5. Installing (new, not on the board): determinate progress "Downloading 37 %", then "Verifying", then "Installing"; "Cancel" only while downloading.
  6. Ready (new): "Zenith 0.1.1 is installed", "Restart Now" (primary), "Later". Shown when the user picked Later after install or the restart was refused (unsaved work).
  7. Failed: error card (left error border, `s.error_background`), ⊗ "Could not check for updates" / "Could not install the update", reason sentence, "Nothing was changed."; "↻ Try Again", "Open release page".
- Text (13 px muted; credit 12 px): "A fast native editor for PHP, JavaScript, WordPress and Laravel work." / credit line (Q5 of the old plan, settled below in D8).
- Footer (wraps to a second row rather than pushing Copy Version Info out): "Open source licences" link, "GPL-3.0-or-later" label (13 px muted), "⧉ Copy Version Info" button at the right.
- Keyboard: Tab order Close, primary card button, licences link, Copy Version Info; Esc closes; status is icon + sentence, never colour alone.

**In-app notice** (not on the board, O1): workspace toast "Zenith 0.1.1 is available" with "Install and Restart", "Release notes", "Later" (dismiss).

**Privacy states 6 and 7 of the board** (crash/usage switches): OUT (D5).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| About window | PARTIAL | upstream `open_about_window` `crates/zed/src/zed.rs` (floating "About Zenith", icon, channel + `CARGO_PKG_VERSION`, commit, fork credit line, OK and Copy) | Board layout, Zenith version, update card, licences link |
| Zenith version in the binary | MISSING | V6 | 13.4 |
| Build hash | BUILT | `AppCommitSha` (`crates/release_channel/src/lib.rs`, `.short()`/`.full()`) | none |
| Licences | BUILT | `zed_actions::OpenLicenses` | link in About |
| Upstream updater | LIVE HAZARD | V3, V4 | neutralise (13.3, 13.4) |
| Release feed | BUILT (server side) | GitHub Releases of `wp-sigmadevs/zenith`, tags `zenith-v<semver>`, assets `Zenith-<v>-aarch64.dmg` + `Zenith-<v>-aarch64.dmg.sha256`, and the same pair with `x86_64` when `.github/publish-intel` is `beta` or `yes`, created as **draft**, published by the owner | none |
| Installer | BUILT upstream, unusable as is | `download_release` (`auto_update.rs:1076`, private, follows redirects, no size cap), `install_release_macos` (`:1197`, private: `hdiutil attach -nobrowse` → `rsync -av --delete --exclude Icon?` into the running `.app` → detach; returns `Ok(None)` = relaunch same path), `InstallerDir` (`:376`, private, 0700 temp dir) | `pub` wrappers (appended block), mount dir fix (V4) |
| Restart | BUILT | `workspace::reload(cx)` (`crates/workspace/src/workspace.rs:12444`; used by the title bar for the same purpose, `title_bar.rs:1225`) | none |
| Persistence | BUILT | `db::kvp::KeyValueStore::global(cx)` `write_kvp`/`read_kvp` (pattern `auto_update.rs:975-995`) | 3 keys |
| Toast | BUILT | `show_app_notification` + `MessageNotification` (pattern `crates/auto_update_ui/src/auto_update_ui.rs:315-330`) | none |
| Crash/usage switches | OUT, BLOCKED | telemetry posts to Zed's API | plan 18 A8 (D5) |

## 3. Decisions

- **D1. New crate `zenith_about`** (GPL-3.0-or-later): About window, feed parser, checker, installer driver. Overrides `zed_actions::About` with a later global listener registered in `zenith_about::init`, called from `zenith::init` after `zed::init` (newest global listener wins and stops propagation). Upstream's window stays compiled and unused.
- **D2. Version.** `pub const ZENITH_VERSION: &str = match option_env!("ZENITH_VERSION") { Some(v) => v, None => "dev" };` "Alpha"/"Beta" badge from the semver pre-release; "dev" (or an unparsable value) → "Development build", update checks and install disabled ("Update checks need a release build.").
- **D3. Feed and selection.** `GET https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=20`, headers `Accept: application/vnd.github+json`, `User-Agent: Zenith/<ZENITH_VERSION>`, `X-GitHub-Api-Version: 2022-11-28`, `If-None-Match: <etag>` when one is stored. HTTPS only, host fixed by the constant; **redirects not followed** for the API call. Candidates: not `draft`; `tag_name` = `zenith-v<semver>`; pre-release (non-empty semver `pre`) only when `zenith.updates.beta` is true, or unset while the running build is itself a pre-release (642b8a8119, 2026-12-09); GitHub's `prerelease` flag is ignored (V8). Pick the highest semver; `Available` only if **strictly greater** than the running `ZENITH_VERSION` with full semver ordering (pre-release parts included). A candidate counts only if its `assets` list both `Zenith-<v>-aarch64.dmg` and `Zenith-<v>-aarch64.dmg.sha256` (exact names; `<v>` = the tag's version). Download URLs are **built by Zenith**, never taken from the JSON: `https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v<v>/<name>`. The release-notes link is the constant `https://github.com/wp-sigmadevs/zenith/releases/tag/zenith-v<v>`. Body cap 2 MiB, timeout 15 s. **Second source (B5-3):** only when the user started the check and the API answers with its rate limit, `fallback.rs` reads versions from `releases.atom` and opens the two asset addresses of at most three newer versions; see "Beta.5 follow-ups".
- **D4. Notice and actions.** Background check finds an update → one toast per version per session (dismiss = "Later"; the same version is not toasted again until restart). Toast and About card offer "Install and Restart" → opens About (so progress is visible) and starts 13.5's install. "Release notes" opens the constant tag URL with `cx.open_url`. Nothing installs without that click (O1).
- **D5. Crash and usage switches are OUT** until plan 18 A8 cuts or redirects Zed's endpoints (R1).
- **D6. Schedule and rate limit.** Setting `zenith.updates.check_automatically` (default true, Q1): first check 60 s after launch if the stored last-check time is ≥ 4 h old, then every 4 h while running. Manual checks (menu, palette, About button) always run. Stored in KVP: `zenith-updates-last-check` (unix seconds), `zenith-updates-etag`, `zenith-updates-latest` (JSON `{"version":"0.1.1","dmg_size":48123456}` of the last picked candidate, so a `304 Not Modified` reuses it; it is re-compared with the running version every time). 403/429 → next background check no earlier than `x-ratelimit-reset` (capped at 24 h) and the manual message "GitHub is limiting requests. Try again later." Background failures (offline, timeout, 5xx) are logged only; manual failures show the Failed card.
- **D7. Install = upstream installer, Zenith verification in front of it** (13.5): download DMG + `.sha256` into an upstream `InstallerDir` → size check (equals the API `size`, ≤ 1 GiB) → SHA-256 match → signature step (D9) → `install_release_macos` → state Ready → "Restart Now" calls `workspace::reload(cx)` (it handles unsaved work; if the user cancels, state stays Ready). Downgrade guard runs again immediately before install: target version must be `> ZENITH_VERSION`, else abort.
- **D8. Credit line**: "Built on Zed by Zed Industries. Not affiliated with Zed Industries." (old Q5 recommendation; owner rule allows upstream credit in About).
- **D9. Signature gate.** `pub const TEAM_ID: Option<&str> = option_env!("ZENITH_TEAM_ID");` Always: mount the downloaded DMG read-only (`hdiutil attach -nobrowse -readonly -mountpoint <dir>/verify`), require `<mnt>/Zenith.app` and `codesign --verify --deep --strict` exit 0, detach. Only when `TEAM_ID` is `Some`: also `codesign -dv --verbose=4` must print `TeamIdentifier=<TEAM_ID>` and `spctl --assess --type execute` must exit 0 (notarised); any failure aborts. While `None`, the About card's Installing line reads "Verified by checksum (this build is not notarised)". Setting `ZENITH_TEAM_ID` is a later CI change made together with signing (not in this plan).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Window | `cx.open_window` with upstream's About options (floating, not resizable), `px(480.) × px(436.)` (`WINDOW_SIZE`; 440 before the 2026-12-05 owner feedback, whose fixes were mostly smaller fonts. Review 2026-12-05: 380 clipped a release build's header with the build-hash row (≈ 85 px) plus the longest failure reason (3 lines); 436 holds it, 410 does not. The middle (header, card, description) is a scroll region above a pinned footer, a safety net for a larger UI font; the status card itself must never be cut off, tests `test_*_card_is_not_clipped` for dev, failed, available, read-only, rate-limited and unexpected, with a build hash, light and dark. Top padding 32 clears the traffic lights, which end at y 26) | bg `c.background` | 480 |
| Root | `v_flex().id("zenith-about").key_context(zenith_ui::DIALOG_CONTEXT).tab_group().track_focus(..).on_action(menu::Cancel → window.remove_window()).px(px(28.)).pt(px(28.)).pb(px(20.)).gap(px(16.))` + kit focus cycling via `zenith_ui::move_focus` | | |
| Close | `ZButton::icon_only("zenith-about-close", IconName::Close, "Close", ZButtonVariant::Ghost).tab_index(0)`, in an `absolute().top(6).right(6)` div | kit | 24 |
| Icon | `img(..)` from `include_bytes!("../../zed/resources/app-icon@2x.png")`, `.size(px(72.)).rounded(T::R_MODAL)` | | 72 |
| Name / version | `Label("Zenith")` `FS_DISPLAY` semibold; `Label(format!("Version {v}"))` + `Badge::new("Alpha", Tone::Warn)` | | |
| Build | mono `FS_SMALL` label + `ZButton::icon_only("zenith-about-copy-sha", IconName::Copy, "Copy build hash", Ghost)` | | |
| Update card | `h_flex().id("zenith-about-update").p(px(12.)).px(px(14.)).gap(px(10.)).rounded(T::R_CARD).bg(c.element_background)`; Failed: `.bg(s.error_background).border_l_2().border_color(s.error)` | | |
| Progress | `zenith_ui::Progress::indeterminate("zenith-about-progress")` (checking, verifying, installing); determinate for download percent (*verify* the kit has one; else a label "Downloading 37 %") | kit | |
| Buttons | `ZButton::secondary("zenith-about-check", "Check for Updates").icon(IconName::RotateCw).tab_index(1)`, `ZButton::primary("zenith-about-install", "Install and Restart")`, `ZButton::primary("zenith-about-restart", "Restart Now")`, `ZButton::ghost("zenith-about-later", "Later")`, `ZButton::ghost("zenith-about-cancel", "Cancel")` | kit | 24 |
| Licences link | `Button::new("zenith-about-licences", "Open source licences").style(ButtonStyle::Transparent).color(Color::Accent).tab_index(2)` → `zed_actions::OpenLicenses` | | |
| Copy Version Info | `ZButton::secondary("zenith-about-copy", "Copy Version Info").icon(IconName::Copy).tab_index(3)` | kit | |
| Toast | `show_app_notification(NotificationId::unique::<UpdateAvailable>(), cx, ..)` with `MessageNotification::new("Zenith 0.1.1 is available", cx).primary_message("Install and Restart").secondary_message("Release notes")` (*verify* `secondary_*` names in `crates/workspace/src/notifications.rs`) | | |

## 5. Build chunks

Gate preamble (exact; pick the target dir of the checkout you build in, V9):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer
export CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target   # in ~/GithubRepos/zenith: /Users/radiustheme/GithubRepos/zenith/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_about
cargo clippy -p zenith_about --tests -- -D warnings
```
Fork rules: README.md starts with the `> [!IMPORTANT]` review line; never remove it. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1). Click-by-key tests send a key-up too (ERRATA 3). `FontWeight` from `gpui` (ERRATA 5). Every test below must fail before its code exists (write it first, run it red, record the red run).

### Chunk 13.1 — `zenith_about` crate and the About window (no network, T1)

- Files: NEW `crates/zenith_about/{Cargo.toml, LICENSE-GPL (symlink like other zenith crates), src/zenith_about.rs, src/window.rs}`; EDIT root `Cargo.toml` (member + workspace dep), `crates/zenith/Cargo.toml` (+1), `crates/zenith/src/zenith.rs` (`zenith_about::init(cx);` after `zenith_title_bar::init(cx);`).
- Deps: `gpui`, `ui`, `zenith_ui`, `zed_actions`, `menu`, `release_channel`, `semver`, `time`, `anyhow`, `log`. Dev: `gpui`/`settings` with `test-support`.
- Steps: `ZENITH_VERSION` (D2); `pub fn release_tag_label(version: &str) -> Option<&'static str>`; `pub fn version_info(version, sha, zed_version, os) -> String` (pure); `actions!(zenith_about, [CheckForUpdates])` (doc comment: "Checks GitHub Releases for a newer Zenith."); `init` registers the `About` override. `AboutWindow { focus, check_focus, state: UpdateState, task: Option<Task<()>> }`, `enum UpdateState { Idle { last: Option<OffsetDateTime> }, DevBuild, Checking, UpToDate { at }, Available(Release), Installing(Step), Ready(Version), Failed { title: &'static str, reason: String } }` (only Idle/DevBuild rendered here). Don't-open-twice logic copied from upstream's `open_about_window`. Copy Version Info → clipboard, label "Copied" for 2 s.
- Tests (fail first; literal values):

| # | Test | Input | Expected |
|---|---|---|---|
| 1 | `release_tag_label` | `"0.1.0-alpha.1"`, `"0.2.0-beta.3"`, `"1.0.0"`, `"dev"` | `Some("Alpha")`, `Some("Beta")`, `None`, `None` |
| 2 | `version_info` | `("0.1.0-alpha.1", Some("7f63d1bae6"), "1.32.0", "15.4")` | `"Zenith 0.1.0-alpha.1\nBuild: 7f63d1bae6\nBased on Zed 1.32.0\nmacOS 15.4"` |
| 3 | `test_about_action_opens_zenith_window` | upstream-style listener `cx.on_action(\|_: &zed_actions::About, _\| panic!("upstream"))` registered first, then `zenith_about::init`; dispatch `About` | one window, root downcasts to `AboutWindow`, no panic |
| 4 | `test_escape_closes` | open, `simulate_keystrokes("escape")` | window count −1 |
| 5 | `test_tab_order` | focus on Check; Tab ×3 | licences → Copy → Close (Enter on each focused control; `ZButton` has no `track_focus`, so no `is_focused`; built 2026-12-04, also covered with a build hash: check, licences, copy, close, hash button) |
| 6 | `test_dev_build_card` | version `"dev"` | card text `"Update checks need a release build."`, Check button disabled |

- Commit: `feat(zenith_about): About Zenith window with version, build and licences`

### Chunk 13.2 — Feed and checksum parsers (T2, pure)

- Files: NEW `crates/zenith_about/src/feed.rs`. Deps add `serde`, `serde_json`.
- Code:
  ```rust
  pub const FEED_URL: &str = "https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=20";
  pub const RELEASES_PAGE: &str = "https://github.com/wp-sigmadevs/zenith/releases";
  pub const MAX_BODY: usize = 2 * 1024 * 1024;
  pub const MAX_DMG: u64 = 1024 * 1024 * 1024;
  pub const MAX_SUM: usize = 256;

  #[derive(Deserialize)] struct RawAsset { name: String, size: u64 }
  #[derive(Deserialize)] struct RawRelease { tag_name: String, #[serde(default)] draft: bool, #[serde(default)] assets: Vec<RawAsset> }

  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct Release { pub version: semver::Version, pub dmg_size: u64 }
  impl Release {
      pub fn tag(&self) -> String;            // "zenith-v{version}"
      pub fn dmg_name(&self) -> String;       // "Zenith-{version}-{arch}.dmg", arch = aarch64 or x86_64 (2026-12-29)
      pub fn dmg_url(&self) -> String;        // RELEASES_PAGE + "/download/" + tag + "/" + dmg_name
      pub fn sum_url(&self) -> String;        // dmg_url + ".sha256"
      pub fn notes_url(&self) -> String;      // RELEASES_PAGE + "/tag/" + tag
  }
  pub enum Outcome { UpToDate, Available(Release) }

  /// `body` is untrusted. Never panics; unknown fields ignored; bad entries skipped.
  pub fn pick(body: &[u8], beta: bool) -> anyhow::Result<Option<Release>>; // highest eligible candidate
  pub fn outcome(best: Option<Release>, current: &semver::Version) -> Outcome; // Available iff best.version > *current
  /// Parses `shasum -a 256` output for exactly `expected_name`; returns the 32-byte digest.
  pub fn parse_sum(body: &[u8], expected_name: &str) -> anyhow::Result<[u8; 32]>;
  pub fn size_label(bytes: u64) -> String; // decimal MB, rounded, min "1 MB"
  ```
  Rules: D3. `pick`: `body.len() > MAX_BODY` → Err; top level must be a JSON array; skip `draft`; tag must be `zenith-v` + `semver::Version::parse` OK and must have empty build metadata; pre-release skipped unless `beta`; both exact asset names present; DMG `size` in `1..=MAX_DMG`. `parse_sum`: `len > MAX_SUM` → Err; ASCII only; strip exactly one trailing `\n`; must be `<64 chars [0-9a-f]>` + `"  "` + `expected_name`, nothing else.
- Tests (literal JSON; `A2` = the asset pair for a version, sizes 48123456 and 92):

| # | current, beta | Feed / input | Expected |
|---|---|---|---|
| 1 | `0.1.0`, false | `[{"tag_name":"zenith-v0.1.1","assets":A2(0.1.1)}]` | `Available`, version `0.1.1`, `dmg_size` 48123456, `dmg_url()` = `https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.1.1/Zenith-0.1.1-aarch64.dmg`; `size_label(48123456)` = `"48 MB"` |
| 2 | `0.1.1`, false | same | `UpToDate` |
| 3 | `0.1.2`, false | same (older) | `UpToDate` (downgrade never offered) |
| 4 | `0.1.0`, false | `zenith-v0.2.0-beta.1` only | `UpToDate` |
| 5 | `0.1.0`, true | `zenith-v0.2.0-beta.1` + `zenith-v0.1.1` | `Available` `0.2.0-beta.1` |
| 6 | `0.1.0-alpha.1`, true | `zenith-v0.1.0-alpha.2` | `Available` `0.1.0-alpha.2` (full semver, unlike upstream V5) |
| 7 | `0.1.0`, false | `"draft":true` on `zenith-v0.9.0` | `UpToDate` |
| 8 | `0.1.0`, false | tags `v0.200.0`, `zenith-vbad`, `zenith-v0.2.0+build.1` | `UpToDate` |
| 9 | `0.1.0`, false | `zenith-v0.2.0` with only the DMG asset (no `.sha256`) | `UpToDate` |
| 10 | `0.1.0`, false | `zenith-v0.2.0` with assets named for `0.2.1` | `UpToDate` |
| 11 | `0.1.0`, false | DMG `size` 0, and `MAX_DMG + 1` | `UpToDate` both |
| 12 | `0.1.0`, false | `"prerelease":true` on stable tag `zenith-v0.1.1` | `Available` `0.1.1` (GitHub flag ignored, V8) |
| 13 | any | `MAX_BODY + 1` bytes; `{"message":"API rate limit exceeded"}`; `not json`; `[]` | Err; Err; Err; `UpToDate` |
| 14 | `0.1.0`, false | 20 entries, highest `zenith-v0.3.0` at index 9 | `Available` `0.3.0` |
| 15 | `parse_sum` | `"<64 hex>  Zenith-0.1.1-aarch64.dmg\n"`, name `Zenith-0.1.1-aarch64.dmg` | `Ok(bytes)` |
| 16 | `parse_sum` | uppercase hex; 63 hex; one space; other file name; two lines; 257 bytes; `"\r\n"` ending | Err each |

- Commit: `feat(zenith_about): parse GitHub release feed and checksum files safely`
- Reviewers: `security-engineer`, `code-reviewer`.

### Chunk 13.3 — Check, schedule, notice, settings, upstream updater neutralised (T2)

- Files: NEW `crates/zenith_about/src/check.rs`, `src/schedule.rs`; EDIT `src/window.rs`, `src/zenith_about.rs`; `crates/settings_content/src/zenith.rs` (`pub updates: Option<ZenithUpdatesSettingsContent>` beside `empty_editor` `:62`, fields `check_automatically: Option<bool>`, `beta: Option<bool>`); `assets/settings/default.json` `"zenith"` block (`:2985`): `"updates": { "check_automatically": true }` with comments (`beta` is left unset since 642b8a8119, 2026-12-09: unset = betas are offered while the running build is itself a pre-release; explicit true/false wins; originally planned `"beta": false`); `crates/zenith_look/src/palette.rs`: `filter.hide_namespace("auto_update");` in `hide` (V3). Deps add `http_client`, `db`, `workspace`, `settings`, `futures`.
- Steps:
  1. `check::fetch(client, etag: Option<String>) -> Result<Fetched>` where `enum Fetched { Body { body: Vec<u8>, etag: Option<String> }, NotModified, RateLimited { reset: Option<u64> } }`: GET `FEED_URL`, headers of D3, **no redirect following** (*verify* the `HttpClient` API for that, e.g. `http_client.get(url, body, false)` as upstream calls it with `true` at `auto_update.rs:722`), 15 s timeout (`select_biased!` with `background_executor().timer`, house pattern: grep `select_biased!` in `crates/zenith_*`), body read with `take(MAX_BODY + 1)`; 200 → Body; 304 → NotModified; 403/429 → RateLimited (`x-ratelimit-reset`); any 3xx or other status → Err.
  2. `Updater` global entity (one per app) holding state, KVP keys (D6), the session's toasted versions, and the 4 h timer (`schedule.rs`: pure `fn due(now, last: Option<u64>, reset: Option<u64>) -> Duration`).
  3. On a new `Available`: if not toasted this session → toast (§4) in the active workspace.
  4. `CheckForUpdates` action and the About Check button: manual check, open/refresh About. Failed messages (`message_for`): connection error/timeout → "You appear to be offline."; RateLimited → "GitHub is limiting requests. Try again later."; other → "GitHub answered with something unexpected."; each followed by " Nothing was changed." Raw errors go to `log::warn!` only.
- Tests (fail first; `FakeHttpClient::create`, `crates/http_client/src/http_client.rs`; fake clock via `cx.executor().advance_clock`):

| # | Test | Setup | Expected |
|---|---|---|---|
| 1 | `test_request_shape` | handler records the request | method GET, uri == `FEED_URL`, `user-agent` == `"Zenith/0.1.0"`, `accept` == `"application/vnd.github+json"`, no `if-none-match` on the first call |
| 2 | `test_etag_roundtrip` | 1st reply 200 + `etag: "W/\"abc\""` + feed of 13.2 #1; 2nd reply 304 | 2nd request carries `if-none-match: W/"abc"`; state still `Available 0.1.1` |
| 3 | `test_redirect_is_error` | reply 302 `location: https://evil.example/` | `Failed`, handler called once (not followed) |
| 4 | `test_rate_limited` | reply 403 + `x-ratelimit-reset` = now+600 | manual text "GitHub is limiting requests. Try again later. Nothing was changed."; `due(..)` = 600 s |
| 5 | `test_offline_manual` | handler returns `Err(anyhow!("connection refused"))` | "You appear to be offline. Nothing was changed." |
| 6 | `test_offline_background_silent` | same, background | no toast, no Failed card, state unchanged |
| 7 | `test_schedule_4h` | last check now−1 h (next due 4 h after it, so in 3 h); advance 2 h 59 min | 0 requests; advance 2 min more (3 h 01) → 1 request; then the next at 7 h (built 2026-12-04) |
| 8 | `test_disabled_setting` | `check_automatically: false`; advance 24 h | 0 requests; manual action → 1 request |
| 9 | `test_toast_once_per_version` | two background checks return 0.1.1 | exactly 1 toast |
| 10 | `test_dev_build_no_request` | version `"dev"`; handler panics | manual action → `DevBuild`, no panic |
| 11 | `test_cancel_drops_request` | handler `pending()`; Cancel | state Idle, task None |
| 12 | `test_upstream_check_hidden` (in `zenith_look`) | after `zenith_look::init` | `CommandPaletteFilter::is_hidden(&auto_update::Check)` is true |

- Commit: `feat(zenith_about): check GitHub Releases for updates and show a notice`
- Reviewers: `security-engineer`, `accessibility-engineer`, `code-reviewer`.

### Chunk 13.4 — Release build stamps (CI, T2, owner's "go" only)

- `.github/workflows/build-mac-dmg.yml`, step "Build Zenith DMG", `env:` add:
  - `ZENITH_VERSION: ${{ steps.version.outputs.version }}` (validated semver; reaches the build only via `env:`, the workflow's own rule).
  - `ZED_UPDATE_EXPLANATION: "Use Zenith > Check for Updates…"` (upstream never polls Zed's server and its `Check` shows a prompt, V3).
- The checksum asset needs **no change**: it already exists (V2). When signing lands, the same step gets `ZENITH_TEAM_ID` (D9) in that later change.
- Checks: `script/check-release-workflow` exit 0; locally `ZENITH_VERSION=0.1.0-alpha.9 cargo check -p zenith_about` compiles; a test `test_version_stamp` asserting `ZENITH_VERSION == option_env!("ZENITH_VERSION").unwrap_or("dev")` is trivially true, so the real check is the owner's About window showing `0.1.0-alpha.9` from a local stamped build.
- Commit: `ci: stamp the Zenith version into release builds and silence the upstream updater`

### Chunk 13.5 — Download, verify, install, restart (T2)

- Files: NEW `crates/zenith_about/src/install.rs`; EDIT `src/window.rs`; upstream `crates/auto_update/src/auto_update.rs` (§6). Deps add `auto_update`, `sha2`, `smol` (or `util::command`, *verify* which the fork uses for subprocesses), `client` (for `Client::global(cx).http_client()` → `Arc<HttpClientWithUrl>`, the type `download_release` takes; *verify*).
- Steps (all off the main thread; each step updates `Installing(Step)`):
  1. Guard: `ZENITH_VERSION` parses, `release.version > current` (else abort "This update is not newer than the installed version.").
  2. `auto_update::zenith::InstallerDir::new()`; download `sum_url()` with a 256-byte cap (own request, no redirects other than GitHub's asset redirect, see R7) → `feed::parse_sum`.
  3. `auto_update::zenith::download(dmg_path, release.dmg_url(), client, on_progress)`; then `metadata.len() == release.dmg_size` else abort.
  4. Stream the file through `sha2::Sha256`; compare to the parsed digest with `==` (public value, no constant-time need); mismatch → abort "The download did not match its checksum."
  5. Signature step (D9).
  6. `auto_update::zenith::install_macos(&dir, &dmg_path, cx.app_path()?, &executor)`.
  7. State `Ready(version)`; About shows "Restart Now" (focus) and the toast is replaced by "Zenith 0.1.1 is installed. Restart now?"; "Restart Now" → `workspace::reload(cx)`.
  Abort at any step deletes the `InstallerDir` (drop) and shows Failed "Could not install the update" + reason + " Nothing was changed." (true before step 6; a failed step 6 says "The update could not be copied into Zenith.app. Reinstall from the release page." instead, R5).
- Process calls go through one `trait Runner { async fn run(&self, program: &str, args: &[&OsStr]) -> Result<Output> }` so tests fake `hdiutil`/`codesign`/`spctl`; the real one uses `util::command::new_command`.
- Tests (fail first; FakeHttpClient serves the two assets; fake Runner; install wrapper replaced by a test hook that records its call):

| # | Test | Setup | Expected |
|---|---|---|---|
| 1 | `test_install_happy_path_unsigned_gate` | DMG bytes `b"zenith"`, sum = `sha256("zenith")` hex + `"  Zenith-0.1.1-aarch64.dmg\n"`, size 6, `TEAM_ID` None, codesign verify exit 0 | install hook called once with the DMG path; state `Ready(0.1.1)`; Runner saw `hdiutil attach -nobrowse -readonly`, `codesign --verify --deep --strict`, `hdiutil detach`; never `spctl` |
| 2 | `test_checksum_mismatch` | sum of `b"other"` | Failed "The download did not match its checksum. Nothing was changed."; install hook not called |
| 3 | `test_size_mismatch` | API size 7, body 6 bytes | Failed; install hook not called |
| 4 | `test_downgrade_refused` | current `0.2.0`, release `0.1.1` forced into `start_install` | Failed "This update is not newer than the installed version. Nothing was changed."; 0 HTTP requests |
| 5 | `test_codesign_fails` | verify exit 1 | Failed; install hook not called; detach still ran |
| 6 | `test_team_id_gate` | test-only override `TEAM_ID = Some("ABCDE12345")`; `codesign -dv` prints `TeamIdentifier=ZZZZZ99999` | Failed; install hook not called. With `TeamIdentifier=ABCDE12345` and `spctl` exit 0 → `Ready` |
| 7 | `test_spctl_rejects` | `TEAM_ID` Some, team matches, `spctl` exit 3 | Failed; install hook not called |
| 8 | `test_bad_sum_file` | sum body `"zz  Zenith-0.1.1-aarch64.dmg\n"` | Failed; DMG never requested |
| 9 | `test_cancel_download` | DMG body never ends; Cancel | state `Available` again; temp dir removed |
| 10 | `test_restart_dispatches_reload` | state Ready, press Restart Now | `workspace::reload` reached (*verify* a test seam; else assert `cx.restart` via the test platform's `did_restart` flag, grep `TestPlatform` for it) |
| 11 | `auto_update::zenith_tests::mount_dir_is_zenith` (upstream appended test) | `zenith::MOUNT_DIR` | `"Zenith"` and equals the `-volname` in `script/bundle-mac` (read the file, find `-volname Zenith`) |

- Owner acceptance (§7 item 6) on a real published pre-release with beta on: install 0.x.y → 0.x.(y+1) end to end.
- Commit: `feat(zenith_about): install verified updates from GitHub Releases`
- Reviewers: `security-engineer` (mandatory), `code-reviewer`; Opus R1/R2, cap 3.

## 6. Upstream hooks and cross-plan edits

- `crates/auto_update/src/auto_update.rs` (13.5):
  - Inline `:1207` `let mount_path = temp_dir.path().join("Zed");` → `.join(zenith::MOUNT_DIR);` (V4). Upstream builds never set this up for a "Zenith" volume, so nothing else changes.
  - Appended block before `#[cfg(test)] mod tests` (`:1359`; about 30 lines): `#[cfg(target_os = "macos")] pub mod zenith { pub const MOUNT_DIR: &str = "Zenith"; pub struct InstallerDir(super::InstallerDir); impl InstallerDir { pub async fn new() -> Result<Self>; pub fn path(&self) -> &Path } pub async fn download(target: &Path, url: String, client: Arc<HttpClientWithUrl>, on_progress: impl FnMut(Option<f32>)) -> Result<()> /* wraps download_release with ReleaseAsset { version: String::new(), url } */; pub async fn install_macos(dir: &InstallerDir, dmg: &Path, app: PathBuf, ex: &BackgroundExecutor) -> Result<Option<PathBuf>> /* wraps install_release_macos */ }` + `mod zenith_tests` (13.5 test 11).
  - Record both in `project-docs/plan/02-fork-architecture.md` "Approved upstream hooks" when 13.5 is built (not before; the ledger lists built hooks).
- Fork files: listed in the header table. `assets/settings/default.json` change ⇒ run the touched crates' tests (CLAUDE.md fork reflex).
- **UI-07b (owner of the menu bar) must**: add a row to "Zenith (app menu)" right after "About Zenith": `Check for Updates… | zenith_about::CheckForUpdates | add`; and remove "Check for Updates (updater points at Zed, plan 13/18)" from §4 "Missing / File". Until UI-07b builds that, 13.3 leaves the menu alone (the palette action works). Upstream's `auto_update::Check` stays in `DROP` (`crates/zenith_menus/src/app_menu.rs:15`).

## 6b. Security requirements for 13.3 and 13.5 (security review of 13.2, 2026-12-04)

`pick` ignores the running version: always pass its result through `outcome()`.

13.3 (fetch and check):
1. Cap the body while reading (`take(MAX_BODY + 1)`); the 15 s timeout covers reading the body too.
2. API call with redirects off; any 3xx is an error.
3. Re-check the cached pick (`zenith-updates-latest`) on read with the same rules as `pick` (empty build metadata, `beta || pre.is_empty()`, size `1..=MAX_DMG`). Clear the ETag and cached pick when `zenith.updates.beta` changes (else a 304 re-offers a cached beta after the user turned beta off, breaking O3).
4. `x-ratelimit-reset`: saturating arithmetic, clamp 24 h.
5a. Release pages (B5-3): from the feed take only a strict semver version of at most 64 bytes behind our repository's raw `<id>`; 200 only, no redirect, `take(MAX_BODY + 1)`; assets through `install::get_asset` (https and exact hosts on every hop), body never read, `Content-Length` in `1..=MAX_DMG`; 15 s for all requests together; nothing stored but the last-check time; "up to date" only when every newer version was looked at and the feed goes back to the running one.
5. CI stamps non-tag builds `0.0.0-dev.g<sha7>` (valid semver): decide in 13.3 whether that counts as DevBuild.

13.5 (download and install):
6. `.sha256` is its own request capped with `take(MAX_SUM + 1)`; call `parse_sum(body, &release.dmg_name())` (the DMG name, not the `.sha256` name).
7. Upstream `download_release` has no size cap: stop as soon as bytes exceed `release.dmg_size`.
8. Order: size equals `dmg_size`, SHA-256 matches, only then `hdiutil attach`. Hash, verify and install the same file in the 0700 `InstallerDir`; no re-download; no path or name from the JSON.
9. Downgrade guard again right before install, on the same `Release` that built the URL.
10. D9 verifies `<mnt>/Zenith.app` but `install_release_macos` rsyncs `<tmp>/Zenith/<running_app_filename>/`: verify the exact directory rsync copies, or refuse when the running app is not `Zenith.app`.
11. Always (with or without `TEAM_ID`): the mounted app's version must equal `release.version` (blocks a genuine old DMG uploaded under a higher tag).
12. Redirects on assets: enforce https on every hop if the API exposes it, else document under R7.
13. Set a Zenith User-Agent on asset requests (`Client::global` sends `Zed/<version>`).
14. CI tag regex (`build-mac-dmg.yml:71`) allows `alpha.01`, which semver rejects (release published but never offered): tighten in 13.4.

## 7. Visual acceptance (owner, Zenith Dark, next to `61-about-and-updates.png`)

1. Zenith menu > About Zenith: 480-wide window, icon, "Zenith", version + "Alpha" (stamped build) or "Development build", "Build <hash>" + copy icon, credit line (D8), licences link, "GPL-3.0-or-later", Copy Version Info copies four lines.
2. Idle card; Check for Updates has focus; Tab order Check → licences → Copy → Close; Esc closes.
3. Stamped build, online: Check → spinner + Cancel → "Zenith is up to date" with time, or "is available" with size, Release notes, Install and Restart.
4. Wi-Fi off: "Could not check for updates / You appear to be offline. Nothing was changed." with Try Again and Open release page. Background check offline: no toast.
5. Command palette: "zenith about: check for updates" works; "auto update: check" is not listed.
6. Install: from a published test pre-release with `zenith.updates.beta: true`: toast → Install and Restart → progress → "Verified by checksum (this build is not notarised)" → Restart Now → About shows the new version. Grants under Privacy & Security may need re-approval (R6).
7. `nettop`/Little Snitch: first request to `api.github.com` ≥ 60 s after launch, then at most every 4 h; none to `zed.dev`/`cloud.zed.dev` from update code.

## 8. Risks and pitfalls

- R1. Pre-existing privacy finding (not built here): upstream settings show telemetry switches; metrics post to Zed's API. Plan 18 A8 first.
- R2. Checksum and DMG come from the same release: the checksum catches corruption and tampering in transit or storage, **not** a compromised repo or release token. Only the Team-ID + notarisation check (D9) closes that, so until signing exists the in-app install is exactly as trustworthy as a manual download from the release page. Mitigations already in place: releases are drafts the owner publishes by hand, tag ruleset, build provenance attestation (`gh attestation verify` by hand; not in-app).
- R3. In-app downloads carry no quarantine flag, so Gatekeeper does not assess them at launch; that is why D9 runs `spctl` itself once signing exists.
- R4. Rate limit 60/h per IP unauthenticated: worst case 6 background checks/day + manual clicks; 304s with ETag are cheap. Shared office IPs can still hit 403 → handled (D6); a check the user starts then asks the release pages (B5-3), which have a limit of their own that GitHub does not publish.
- R5. Upstream install is `rsync --delete` over the running app; a failure midway can leave a mixed bundle. Same risk upstream ships with; message tells the user to reinstall. App must be writable by the user (e.g. dragged to /Applications by the same user), else install fails cleanly before copying.
- R6. Ad-hoc signature changes with every build, so macOS treats each update as a new app for TCC (Accessibility, Full Disk Access, Automation grants may be lost). Goes away with a stable Team ID.
- R7. The DMG download follows GitHub's redirect to its asset CDN (`download_release` follows redirects). The host of the *first* URL is fixed by Zenith; the CDN host is GitHub's choice. Integrity rests on the checksum/size (R2), not on the CDN host.
- R8. `ZED_UPDATE_EXPLANATION` only takes effect in CI builds (13.4). Local `-i` bundles from `script/bundle-mac` without it still have the upstream hazard (V3) until 13.3's palette hide lands; they never poll (auto_update false) but the title-bar collab button can still call it.
- R9. Upstream may rename `install_release_macos`/`download_release` or change the mount logic; the appended wrappers then fail to compile (loud), and test 13.5-11 pins the mount dir.
- R10. Override of `About` by a later global listener: test 13.1-3 catches upstream re-registering it.
- R11. Open item, keyboard scroll of the About body (review 2026-12-05): the middle (header, card, description) is a scroll region only as a safety net for a larger UI font; at the default font it does not scroll. It is not focusable and a focused control is not scrolled into view, so after a mouse-wheel scroll a focused button can sit partly above the visible area. Fix when it bites: `ScrollHandle` has no scroll-to-descendant, so track the focused child's bounds in `AboutWindow` and set the offset in the `on_focus_in` handler. The card's focus ring is kept whole by 4 px of side padding on the body (tests assert it for light, dark and high contrast).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer; rust-core-engineer for 13.2 and 13.5) on Zenith, a Zed fork. Model: Sonnet. Repo: /Users/radiustheme/GithubRepos/zed (CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target).
Create branch ui/13-about-updates from develop (after UI-00 and UI-01 are merged).
Follow ONLY project-docs/plan/ui/UI-13-about-updates.md. One chunk per session, in order 13.1, 13.2, 13.3, 13.5. Do not do 13.4 (CI) unless the owner says so.
13.2, 13.3 and 13.5 are T2: after the gates they go to Opus review + security-engineer before merge.
Fork rules:
- New code only in crates/zenith_about (GPL-3.0-or-later). Other edits only those listed in the plan header and §6 (auto_update.rs: one inline line + appended block, 13.5 only).
- Network: only FEED_URL and the two asset URLs Zenith builds itself (D3). Never install without the user's click. No telemetry.
- User-visible text may say "Zed" only in the credit line and "Based on Zed" in Copy Version Info.
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Write each test first and show it failing. Never delete, skip or weaken a test. Never push.
- If an API marked *verify* does not exist or a grep in the plan finds nothing, stop and report the exact error; do not guess.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~   (stop if < 30 GiB free)
cargo check -p zenith ; cargo nextest run -p zenith_about ; cargo clippy -p zenith_about --tests -- -D warnings
13.3 also: cargo nextest run -p zenith_look -p settings_content. 13.5 also: cargo nextest run -p auto_update.
Commit with the chunk's exact message (git commit --only <paths>).
Report: first line DONE|PARTIAL|BLOCKED; files changed; each gate with exit code; tests added and their red run; screenshots the owner must take (§7 items for this chunk).
```

## 10. Open questions for the owner (answered 2026-12-03, see O5)

1. **Background checks on by default?** `zenith.updates.check_automatically` default true sends one request to api.github.com (IP + "Zenith/<version>") at most every 4 h. Recommendation: **on** (O1 needs it to show a notice); the setting turns it off.
2. **What counts as "stable"?** The workflow marked every `0.*` release as a GitHub pre-release (V8); since 0f730b22be (2026-12-09) it publishes them as normal releases. The plan uses the tag instead: `zenith-v0.1.1` is stable, `zenith-v0.1.1-alpha.2` is a pre-release. All tags so far are `-alpha`, so nobody gets an update until `zenith-v0.1.0` exists unless they turn on beta updates. Recommendation: **use the tag** (as planned) and leave the workflow's flag alone.
3. **Install before signing exists?** O2 asks for signature and checksum; signing is not set up. Recommendation: **allow one-click install with checksum + `codesign --verify` now** (no weaker than a manual download, R2), with the Team-ID/notarisation check switching on automatically when CI sets `ZENITH_TEAM_ID`. Alternative: until then "Install and Restart" opens the release page instead.

## 13.5 as built (supersedes §13.5 steps 2/3/6, §6 auto_update hook, test 6/11, R7, R9)

- No upstream edit: `crates/auto_update` has zero diff. `zenith_about::install` owns download (own client, streaming cap, exact CDN hosts, one https hop), single read-only `hdiutil attach`, verify and `rsync` from that same mount through a fake-able `Runner`, then detach (RAII force-detach on drop). Nothing is added to the plan 02 hook ledger.
- Signed builds: `codesign --verify --deep --strict -R=...leaf[subject.OU] = "<TEAM>"` plus `spctl`; Team ID must be 10 alphanumerics.
- Version gate (§6b-11) runs on every install (it was Team-ID-only until 2026-12-04). `script/bundle-mac` stamps `CFBundleShortVersionString` from `ZENITH_VERSION` (13.4), so a stamped CI build passes; an unstamped bundle never installs (dev build).
- Open follow-ups: writability pre-check before download (R5), timeout for `detach_now`, multi-volume images not rejected.

## Beta.5 follow-ups (owner, 2026-12-24; built)

Build plan: [feedback/2026-12-24-updater-rate-limit-plan.md](feedback/2026-12-24-updater-rate-limit-plan.md).

Why: the updater calls `api.github.com` without signing in, which GitHub limits to 60 requests an hour per IP address. Offices and VPNs share that number. A beta.3 user got "GitHub is limiting requests. Try again later." while updating to beta.4.

1. **Say when, and offer a way out (T1). Built 2026-12-24, not seen in the app.** Show the reset time in local time when GitHub sent one (`rate_limited_until`), and the current wording when it did not. The button that opens the release page already exists on every failed check.
2. **Fallback without the API (T2). Built 2026-12-26 (B5-2 `2884bfe7be`, B5-3 `efc2edd64f`), not seen in the app with a real limit.** A limited check that the user started reads the public release feed, then opens the checksum and DMG addresses of up to three newer versions; the DMG's `Content-Length` is the size on the card and the installer's cap. Background checks do not do this. If the pages do not settle it, the card says when the limit ends, as in 1.
   - Assumes versions are published in ascending order: with a backport (0.2.1 after 0.3.0) and ten newer betas in the feed, it could say "up to date" too early.
   - For the release notes: such a check contacts github.com and its download host before the user agrees to install, and probably adds one to the download counter.
   - Owner check on a build stamped with an older version: use up the hourly limit (loop in the plan, section G), then Check for Updates offers the newest beta with its size.
3. **A proxy's 403** has its own words since 1: "The request was refused, probably by a proxy or firewall."

## What's New as built (2026-12-26; plan: [feedback/2026-12-24-whats-new-plan.md](feedback/2026-12-24-whats-new-plan.md))

- `zenith_about::notes` reads `project-docs/docs/release-notes` and accepts exactly what `script/zenith-whats-new-check` accepts (a test runs both on the same files). `whats_new.rs` is the page (board 61b), `updated.rs` the notice on the first start after an update, stored under `zenith-whats-new-seen`.
- Open it from the notice, Help > What's New, the link in About, or the command palette.
- `ZenithWhatsNew > Markdown` in the keymap repeats the page keys: after a click in the text the base keymap's context-less keys would win.
- Seen in the app: the notice (dark), the page (dark and light, top part, 790 px and wider). Not seen: 420 px, the lower part of the page, the beta.3 table, the menu row and the About link.
- Known limits: code fences nested in longer fences are misread, by the scripts too. A long code line scrolls by mouse only.
