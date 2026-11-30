# UI-13 — About and updates

| | |
|---|---|
| Boards | v3 `g11-system-agents/61-about-and-updates.html` + `.png` |
| Feature plan | project-docs/plan/13-maintenance.md ("Disable/redirect auto-update"); project-docs/plan/18-*.md A8 (telemetry off, own release feed) |
| Depends on | UI-00, UI-01 (`DialogFrame` not used: separate window; `ZButton`, `Badge`, `Progress::indeterminate`, `InlineMessage`, `FocusRingExt`, `move_focus`, tokens) |
| Tier | 13.1 T1. 13.2 and 13.3 **T2** (network request, parsing a remote JSON response, opening a URL taken from it): Opus plan review, `security-engineer`, `accessibility-engineer`, cap 3 rounds. 13.4 T2 (CI). |
| Size | M, 3 chunks (+1 needing the owner), about 10 builder-hours |
| Upstream lines | 0 (the About override is a later global action listener; `crates/zenith/src/zenith.rs` documents that later Zenith listeners win). Root `Cargo.toml` +2 (new crate). 13.4 edits `.github/workflows/build-mac-dmg.yml` (fork file). |
| Crates | NEW `zenith_about`; `zenith` (umbrella, 2 lines) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

**About window** (480 wide, radius 12, `T::shadow_dialog()`, padding 28, over a dimmed editor; on macOS it is its own floating window):
- ✕ close button top right (24, ghost).
- Header row: app icon 72×72 (radius 12); "Zenith" `FS_DISPLAY` 20 semibold; "Version 0.1.0-alpha.1" + "Alpha" badge (warn tone); "Build 7f63d1bae6" mono `FS_SMALL` + copy icon button.
- Update card (radius 8, bg `c.element_background`, padding 12 14): icon + two lines + button at the right. States:
  1. Idle: "Not checked yet in this session" + "↻ Check for Updates" (focus default).
  2. Checking: spinner, "Checking for updates", "Asking the Zenith release feed", "Cancel".
  3. Up to date: ✓ ok, "Zenith is up to date", "Last checked today at 14:08", "Check for Updates".
  4. Update available: ⚡ accent, "Zenith 0.1.0-alpha.2 is available", "48 MB download, you are on 0.1.0-alpha.1", "Release notes ↗" link; buttons "Download and Install" (primary) and "Later".
  5. Failed: error card (left error border, `s.error_background`), ⊗ "Could not check for updates", "You appear to be offline. Nothing was changed."; "↻ Try Again", "Open release page".
- Text: "A fast native editor for PHP, JavaScript, WordPress and Laravel work." / "Built on Zed by Zed Industries." (`FS_BASE`, `c.text_muted`; the credit line appears here only).
- Footer: "Open source licences" link, "GPL-3.0-or-later" label, "⧉ Copy Version Info" button at the right.
- Board keyboard note: Tab order Close, Check for Updates, licences link, Copy Version Info; Esc closes; status is icon + sentence, never colour alone.

**Privacy states 6 and 7:** "Send crash reports" and "Share usage data" switches, off by default, with "Off"/"On" tags and explanations; "Both are off until you turn them on. Change any time in Settings, Trust and privacy."; the next crash shows a preview with Send / Discard. See D5: OUT.

Decoration: the editor behind, sample version numbers, time, size.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| About window | PARTIAL | upstream `open_about_window` `crates/zed/src/zed.rs:1546-1757` (440×340 floating window "About Zenith", icon `resources/app-icon.png`, release channel + `CARGO_PKG_VERSION`, commit, version, fork credit line "A fork of Zed (zed.dev), GPL-3.0-or-later. Not affiliated with Zed Industries.", OK and Copy buttons, Esc closes); registered at `zed.rs:327-329` (`zed::init`, `main.rs:592`) | Board layout, Zenith version, update card, licences link |
| Zenith version in the binary | MISSING | `AppVersion` is the `zed` crate version `1.32.0` (`crates/zed/Cargo.toml:5`); the release version exists only in CI (`.github/workflows/build-mac-dmg.yml:41-55`, tag `zenith-v<semver>`) | compile-time `ZENITH_VERSION` (13.4) |
| Build hash | BUILT | `AppCommitSha` from `ZED_COMMIT_SHA` set by `crates/zed/build.rs:47-68`, read at `main.rs:310`; `.short()` / `.full()` `crates/release_channel/src/lib.rs:80-88` | none |
| Licences | BUILT | `zed_actions::OpenLicenses` (`crates/zed_actions/src/lib.rs:73`) opens `licenses.md` (`zed.rs:234-243`) | link in About |
| Copy version info | BUILT | `copy_details` `zed.rs:1595-1608` | Zenith fields |
| Update check | MISSING (by design so far) | upstream `auto_update::Check` asks Zed's servers (`crates/auto_update/src/auto_update.rs:310`, URL built at `:356`); Zenith turns it off (`"auto_update": false`, `assets/settings/default.json:1776`) and drops the menu item (`crates/zenith_menus/src/app_menu.rs:13-16`) | Zenith feed from GitHub Releases |
| Release feed | BUILT (server side) | GitHub Releases of `wp-sigmadevs/zenith`, tags `zenith-v*`, DMG `Zenith-<version>-aarch64.dmg` (`build-mac-dmg.yml:1-20`, `:128`) | none |
| In-app install | OUT | DMG is ad-hoc signed (owner decision, handoff); no updater for it | "Download and Install" opens the release page (Q2) |
| Crash reports / usage data switches | OUT, BLOCKED | `telemetry.diagnostics` / `telemetry.metrics` default false (`default.json:1761-1766`); turning metrics on posts to Zed's API (`crates/client/src/telemetry.rs:659`, `build_zed_api_url("/telemetry/events")`) | plan 18 A8 must first point or cut the endpoints (D5, R1) |

## 3. Decisions

- **D1. New crate `zenith_about`** (GPL-3.0-or-later) with the About window and the update checker. It overrides `zed_actions::About` by registering `cx.on_action(|_: &zed_actions::About, cx| zenith_about::open(cx))` in its `init`, called from `zenith::init` after `zed::init` (global listeners run newest first and stop propagation by default: `crates/gpui/src/window.rs:7230-7238`; precedent comment `crates/zenith/src/zenith.rs:25-26`). Upstream's window stays compiled and unused. 0 upstream lines.
- **D2. Version.** `pub const ZENITH_VERSION: &str = match option_env!("ZENITH_VERSION") { Some(v) => v, None => "dev" };`. "Alpha" badge when the version has a `-alpha` pre-release, "Beta" for `-beta`, none otherwise; "dev" builds show "Development build" (`Tone::Neutral`) and the update card says "Update checks need a release build." with the button disabled (comparing "dev" to a feed is meaningless).
- **D3. Feed** = `GET https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=20` with headers `Accept: application/vnd.github+json` and `User-Agent: Zenith` (GitHub rejects requests without one). Pure parser picks the highest semver among entries that are not `draft`, whose `tag_name` is `zenith-v<semver>`, and whose `html_url` starts with `https://github.com/wp-sigmadevs/zenith/releases/`; pre-releases count only when the running version is itself a pre-release. Size = the asset whose name ends in `-aarch64.dmg`. Response body capped at 2 MiB; timeout 15 s; any failure → Failed state, nothing changes. Never downloads or runs anything.
- **D4. Actions.** "Download and Install" and "Release notes" both open the validated `html_url` with `cx.open_url` (board label kept, Q2). "Open release page" (Failed) opens the constant `https://github.com/wp-sigmadevs/zenith/releases`. "Later" returns to the Idle card for this session. New action `zenith_about::CheckForUpdates` (command palette) opens About and starts a check.
- **D5. Crash and usage switches are OUT** until plan 18 A8 replaces or removes Zed's telemetry and crash endpoints. Showing them now would let a user send data to Zed Industries. This plan only states the finding (R1).
- **D6. Last checked** is kept for the session in a `Global` (board: "Not checked yet in this session"). No disk state, no background checks.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Window | `cx.open_window` with options copied from `zed.rs:1736-1750` (floating, not resizable), size `px(480.) × px(420.)` | bg `c.background` | 480 |
| Root | `v_flex().id("zenith-about").key_context(zenith_ui::DIALOG_CONTEXT).tab_group().track_focus(..).on_action(menu::Cancel → window.remove_window()).p(px(28.)).gap(px(16.))` + kit `FocusNextControl`/`FocusPreviousControl` handlers calling `zenith_ui::move_focus` | | |
| Close | `ZButton::icon_only("zenith-about-close", IconName::Close, "Close", ZButtonVariant::Ghost).tab_index(0)` absolute top-right | kit | 24 |
| Icon | `img(Arc<Image>)` from `include_bytes!("../../zed/resources/app-icon@2x.png")`, `.size(px(72.)).rounded(T::R_MODAL)` | | 72 |
| Name / version | `Label("Zenith").size(LabelSize::Custom(T::FS_DISPLAY)).weight(gpui::FontWeight::SEMIBOLD)`; `Label(format!("Version {v}"))` + `Badge::new("Alpha", Tone::Warn)` | | |
| Build | `Label(format!("Build {short}")).buffer_font(cx).size(LabelSize::Custom(T::FS_SMALL))` + `ZButton::icon_only("zenith-about-copy-sha", IconName::Copy, "Copy build hash", Ghost)` | | |
| Update card | `h_flex().id("zenith-about-update").p(px(12.)).px(px(14.)).gap(px(10.)).rounded(T::R_CARD).bg(c.element_background)`; Failed: `.bg(s.error_background).border_l_2().border_color(s.error)` | | |
| Spinner | `zenith_ui::Progress::indeterminate("zenith-about-progress")` (UI-01) | kit | |
| Status icons | `IconName::Check` (`Color::Success`), `IconName::Download`, `IconName::XCircle`, `IconName::RotateCw` | | 16 |
| Buttons | `ZButton::secondary("zenith-about-check", "Check for Updates").icon(IconName::RotateCw).tab_index(1)`, `ZButton::primary("zenith-about-download", "Download and Install")`, `ZButton::ghost("zenith-about-later", "Later")`, `ZButton::ghost("zenith-about-cancel", "Cancel")` | kit | 24 |
| Licences link | `Button::new("zenith-about-licences", "Open source licences").style(ButtonStyle::Transparent).color(Color::Accent).tab_index(2)` dispatching `zed_actions::OpenLicenses` | | |
| Copy Version Info | `ZButton::secondary("zenith-about-copy", "Copy Version Info").icon(IconName::Copy).tab_index(3)` | kit | |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_about
cargo clippy -p zenith_about --tests -- -D warnings
```
Fork rules: README.md must start with the `> [!IMPORTANT]` review line; never remove it. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1). Click-by-key tests send a key-up too (ERRATA 3). `FontWeight` from `gpui` (ERRATA 5). Focus cycling copies `move_focus` from `crates/zenith_deploy/src/dialog.rs:1511-1532` via the kit (ERRATA 4).

### Chunk 13.1 — `zenith_about` crate and the About window (no network)

- Files: NEW `crates/zenith_about/{Cargo.toml, LICENSE-GPL (symlink like other zenith crates), src/zenith_about.rs, src/window.rs}`; EDIT root `Cargo.toml` (members + `zenith_about = { path = "crates/zenith_about" }`), `crates/zenith/Cargo.toml` (`zenith_about.workspace = true`, not optional), `crates/zenith/src/zenith.rs` (`zenith_about::init(cx);` right after `zenith_title_bar::init(cx);` line 30).
- Cargo deps: `gpui`, `ui`, `zenith_ui`, `zed_actions`, `menu`, `release_channel`, `http_client`, `serde`, `serde_json`, `semver`, `time`, `anyhow`, `futures`, `log`. Dev: `gpui = { workspace = true, features = ["test-support"] }`, `http_client = { workspace = true, features = ["test-support"] }`, `settings = { workspace = true, features = ["test-support"] }`.
- Steps:
  1. `zenith_about.rs`: `ZENITH_VERSION` (D2); `pub fn release_tag_label(version: &str) -> Option<&'static str>` ("Alpha" / "Beta" / None); `pub fn version_info(version: &str, sha: Option<&str>) -> String` = `format!("Zenith {version}\nBuild: {sha}\nBased on Zed {zed_version}\nmacOS {os}")` (zed version from `AppVersion::global`, os from `cx.platform_info()`: pass both in as arguments to keep it pure). `actions!(zenith_about, [/// Opens About Zenith and checks for a newer release.\n CheckForUpdates])`. `init`: register `About` (D1) and `CheckForUpdates` global listeners.
  2. `window.rs`: `pub struct AboutWindow { focus: FocusHandle, check_focus: FocusHandle, state: UpdateState, task: Option<Task<()>> }` with `enum UpdateState { Idle, DevBuild, Checking, UpToDate { at: time::OffsetDateTime }, Available(Release), Failed(String) }` (only Idle/DevBuild used in this chunk). Reuse the "don't open twice" logic of `zed.rs:1723-1734`. Layout per §4; Esc closes; initial focus on the Check button (board state 1: "focus default").
  3. Copy Version Info writes `version_info(..)` to the clipboard (`cx.write_to_clipboard(ClipboardItem::new_string(..))`) and shows "Copied" for 2 s on the button label (no window close, unlike upstream).
- Tests (`#[gpui::test]` unless pure):
  1. `release_tag_label("0.1.0-alpha.1") == Some("Alpha")`, `("0.2.0-beta.3") == Some("Beta")`, `("1.0.0") == None`, `("dev") == None`.
  2. `version_info("0.1.0-alpha.1", Some("7f63d1bae6"), "1.32.0", "15.4")` equals the literal four-line string.
  3. `test_about_action_opens_zenith_window`: `let store = SettingsStore::test(cx); cx.set_global(store);` `theme::init(..)` as other zenith window tests do; register a dummy upstream listener `cx.on_action(|_: &zed_actions::About, _| panic!("upstream"))` FIRST, then `zenith_about::init(cx)`; `cx.dispatch_action(&zed_actions::About)`; assert one window whose root downcasts to `AboutWindow` and no panic.
  4. `test_escape_closes`: open, `simulate_keystrokes("escape")`, assert the window count drops by one.
  5. `test_tab_order`: open with focus on Check; Tab → licences; Tab → Copy; Tab → Close (wrap); assert via each control's focus handle `is_focused`.
- Commit: `feat(zenith_about): About Zenith window with version, build and licences`

### Chunk 13.2 — Release feed parser (T2, pure)

- Files: NEW `crates/zenith_about/src/feed.rs`.
- Code:
  ```rust
  pub const FEED_URL: &str = "https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=20";
  pub const RELEASES_PAGE: &str = "https://github.com/wp-sigmadevs/zenith/releases";
  const RELEASE_URL_PREFIX: &str = "https://github.com/wp-sigmadevs/zenith/releases/";
  pub const MAX_BODY: usize = 2 * 1024 * 1024;

  #[derive(Deserialize)] struct RawAsset { name: String, size: u64 }
  #[derive(Deserialize)] struct RawRelease { tag_name: String, html_url: String, #[serde(default)] draft: bool, #[serde(default)] assets: Vec<RawAsset> }

  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct Release { pub version: semver::Version, pub url: String, pub dmg_size: Option<u64> }

  pub enum Outcome { UpToDate, Available(Release) }

  /// `body` is untrusted. Never panics; unknown fields ignored; bad entries skipped.
  pub fn pick(body: &[u8], current: &semver::Version) -> anyhow::Result<Outcome>;
  ```
  Rules (D3): `body.len() > MAX_BODY` → `Err`; JSON must be an array (else `Err`); skip `draft`; tag must be `zenith-v` + a semver that parses (`semver::Version::parse`); `html_url` must start with `RELEASE_URL_PREFIX` and contain no whitespace or `"`; skip pre-releases (`!version.pre.is_empty()`) unless `!current.pre.is_empty()`; pick the max version; `Available` only if `max > *current`. `dmg_size` = first asset whose name ends with `-aarch64.dmg`.
  `pub fn size_label(bytes: u64) -> String` → `"48 MB"` (decimal MB, rounded, min "1 MB").
- Tests (literal JSON strings):
  1. newer alpha available: current `0.1.0-alpha.1`, feed `[{tag zenith-v0.1.0-alpha.2, html_url .../releases/tag/zenith-v0.1.0-alpha.2, assets [{name "Zenith-0.1.0-alpha.2-aarch64.dmg", size 48123456}]}]` → `Available(Release { version 0.1.0-alpha.2, url .., dmg_size Some(48123456) })`; `size_label(48123456) == "48 MB"`.
  2. same version → `UpToDate`.
  3. draft newer → `UpToDate`.
  4. stable current `1.0.0` ignores `zenith-v1.1.0-beta.1` → `UpToDate`; but takes `zenith-v1.1.0` → `Available`.
  5. upstream tag `v0.200.0` and `zenith-vbad` skipped → `UpToDate`.
  6. `html_url` `https://evil.example/x` skipped; `https://github.com/wp-sigmadevs/zenith/releases/tag/x" onclick` skipped.
  7. body of `MAX_BODY + 1` bytes → `Err`; `{"message":"API rate limit exceeded"}` (object) → `Err`; `[]` → `UpToDate`; invalid JSON → `Err`.
  8. 20 entries, highest in the middle → picks it.
- Commit: `feat(zenith_about): parse the Zenith release feed safely`
- Reviewers: `security-engineer` (untrusted input, URL allowlist), `code-reviewer`.

### Chunk 13.3 — Update check in the About window (T2)

- Files: `crates/zenith_about/src/window.rs`, NEW `crates/zenith_about/src/check.rs`.
- Steps:
  1. `check.rs`: `pub async fn fetch(client: Arc<dyn HttpClient>) -> anyhow::Result<Vec<u8>>`: build `http::Request::get(FEED_URL)` with the two headers (D3), `client.send(req)`; non-2xx → `Err(anyhow!("status {}", status))`; read the body with a cap: `futures::AsyncReadExt::take(body, MAX_BODY as u64 + 1).read_to_end(&mut buf)`; wrap the whole future in a 15 s timeout (`cx.background_executor().timer(Duration::from_secs(15))` raced with `futures::select_biased!`, as other fork code does; grep `select_biased!` in `crates/zenith_*` for the house pattern).
  2. `AboutWindow::start_check(&mut self, cx)`: `self.state = Checking`; `self.task = Some(cx.spawn(async move |this, cx| { let result = fetch(client).await.and_then(|body| feed::pick(&body, &current)); this.update(cx, |this, cx| { this.state = match result { Ok(UpToDate) => UpToDate { at: time::OffsetDateTime::now_utc().to_offset(time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC)) }, Ok(Available(r)) => Available(r), Err(e) => Failed(message_for(&e)) }; record last-checked in the Global; cx.notify(); }).ok(); }))`. `client = cx.http_client()` (`crates/gpui/src/app.rs:2242`). Cancel → `self.task = None` (drops and cancels) and `state = Idle`.
  3. `message_for(err)`: connection errors → "You appear to be offline. Nothing was changed."; status 403/429 → "The release feed is busy. Try again later. Nothing was changed."; anything else → "The release feed answered with something unexpected. Nothing was changed." (no raw error text in the UI; `log::warn!` gets the detail).
  4. Card per state (§1, §4). Available: "Zenith {v} is available", "{size} download, you are on {current}" (omit size part when unknown), "Release notes" link and "Download and Install" → `cx.open_url(&release.url)` (already allow-listed by the parser); "Later" → Idle. Failed: "Try Again" → `start_check`; "Open release page" → `cx.open_url(feed::RELEASES_PAGE)`. Up to date: "Last checked today at HH:MM" (`format!("{:02}:{:02}", at.hour(), at.minute())`; local offset as in `crates/zenith_local_history/src/history_view.rs:795`).
  5. Status text is also the card's `aria_label` (icon + sentence, board rule). Focus stays on the button that replaced the clicked one (Check → Cancel → Check).
  6. `CheckForUpdates` action: open the window and call `start_check`.
- Tests (`FakeHttpClient::create(|req| async move { .. })`, `crates/http_client/src/http_client.rs:439`; install it with `cx.update(|cx| cx.set_http_client(client))`, grep `set_http_client` in `crates/gpui/src/app.rs` for the exact name):
  1. `test_check_up_to_date`: feed `[]` → state `UpToDate`, card text contains "Zenith is up to date".
  2. `test_check_available`: feed from 13.2 test 1 with `ZENITH_VERSION` simulated: make `start_check` take `current: semver::Version` from a field set in `AboutWindow::new_for_test(version)`; state `Available`, text "Zenith 0.1.0-alpha.2 is available", "48 MB download, you are on 0.1.0-alpha.1".
  3. `test_check_offline`: client returns `Err(anyhow!("connection refused"))` → `Failed("You appear to be offline. Nothing was changed.")`.
  4. `test_cancel_drops_request`: client future never resolves (`futures::future::pending()`); start, Cancel → state `Idle`, task `None`.
  5. `test_request_headers`: client handler asserts `req.uri() == FEED_URL`, header `user-agent == "Zenith"`, method GET (literal).
  6. `test_dev_build_disables_check`: version "dev" → `DevBuild`, Check button disabled, no request sent (handler panics if called).
- Commit: `feat(zenith_about): check the Zenith release feed from About`
- Reviewers: `security-engineer` (request target fixed, URL opened only from the allow-list, no download, no auto-check), `accessibility-engineer`, `code-reviewer`. T2: Opus R1 on the full diff, R2 on the fix diff, cap 3.

### Chunk 13.4 — Version stamp in release builds (CI, owner's "go" only)

- `.github/workflows/build-mac-dmg.yml` step "Build Zenith DMG" (`:113-118`) `env:` add `ZENITH_VERSION: ${{ steps.version.outputs.version }}` (value already validated as semver at `:48-54`; it reaches the build only through `env:`, the workflow's own rule at `:8`). Owner reviews; agents never push; CI is T2.
- Check: a local `ZENITH_VERSION=0.1.0-alpha.9 cargo check -p zenith_about` compiles; the About window shows 0.1.0-alpha.9 in a local run (owner).
- Commit: `ci: stamp the Zenith version into release builds`

## 6. Upstream hooks

None in upstream code. Fork-owned edits: root `Cargo.toml` (+2), `crates/zenith/Cargo.toml` (+1), `crates/zenith/src/zenith.rs` (+1), `.github/workflows/build-mac-dmg.yml` (+1, chunk 13.4).

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `61-about-and-updates.png`:
1. Zenith menu > About Zenith: the new window (480 wide), Zenith icon, "Zenith", "Version …" with "Alpha" (release build) or "Development build" (local build), "Build <hash>" with a copy icon; "Built on Zed by Zed Industries." under the description; "Open source licences" opens the licences file; "GPL-3.0-or-later"; "Copy Version Info" copies four lines.
2. Idle card "Not checked yet in this session"; Check for Updates has focus; Tab order Check → licences → Copy → Close; Esc closes.
3. Release build, online: Check → spinner card with Cancel → "Zenith is up to date / Last checked today at HH:MM" (or "is available" with size, Release notes, Download and Install opening the GitHub release page in the browser).
4. Wi-Fi off: "Could not check for updates / You appear to be offline. Nothing was changed." with Try Again and Open release page.
5. Command palette "zenith about: check for updates" opens About and starts a check.
6. Nothing checks for updates by itself (watch Little Snitch or `nettop`: no request to api.github.com until Check is pressed).

## 8. Risks and pitfalls

- R1. **Pre-existing privacy finding (not built here):** upstream's settings window already shows "telemetry.diagnostics" and "telemetry.metrics" switches (`crates/settings_ui/src/page_data.rs:439`, `:461`); turning metrics on sends events to Zed's API (`crates/client/src/telemetry.rs:659`). Plan 18 A8 must cut or redirect these endpoints before Zenith shows any opt-in. Owner decision (Q3).
- R2. The feed response is untrusted: size cap, allow-listed URL, semver parse, no download (13.2 tests). Never open a URL the parser did not accept.
- R3. GitHub API rate limit (60 requests/hour per IP, unauthenticated): manual checks only; 403/429 has its own message.
- R4. `include_bytes!` across crates (`../../zed/resources/app-icon@2x.png`) breaks if upstream moves the icon; the build fails loudly.
- R5. Override by later global listener: if upstream ever registers `About` after `zenith::init`, the old window comes back silently; test 13.1-3 catches it.
- R6. Drafts are not public, so the CI's draft releases (`build-mac-dmg.yml:1`) are invisible to the check until the owner publishes them; that is the intended gate.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: /Users/radiustheme/GithubRepos/zed.
Create branch ui/13-about-updates from develop (after UI-00 and UI-01 are merged).
Follow ONLY /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-13-about-updates.md.
Do chunk 13.1 now; repeat this prompt for 13.2 and 13.3, one chunk per session. Do not do 13.4 (CI) unless the owner says so.
13.2 and 13.3 are T2: after the gates they go to Opus review + security-engineer before merge.
Fork rules:
- New code only in crates/zenith_about (GPL-3.0-or-later). Only other edits: root Cargo.toml (2 lines), crates/zenith/Cargo.toml (1), crates/zenith/src/zenith.rs (1).
- No upstream file edits (zed.rs, auto_update, client, settings_ui).
- No network request except FEED_URL, only when the user presses Check or runs CheckForUpdates. No downloads. No telemetry.
- User-visible text may say "Zed" only in "Built on Zed by Zed Industries." and the Copy Version Info line "Based on Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test. Never push.
- If an API in the plan does not compile or a grep in the plan finds nothing, stop and report the exact error; do not guess.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~   (stop if < 30 GiB free)
cargo check -p zenith ; cargo nextest run -p zenith_about ; cargo clippy -p zenith_about --tests -- -D warnings
Commit with the chunk's exact message (git commit --only <paths>).
Report: first line DONE|PARTIAL|BLOCKED; files changed; each gate with exit code; tests added and which fail without the change; screenshots the owner must take (§7 items for this chunk).
```

## 10. Open questions for the owner

1. **Version stamp** (13.4): add `ZENITH_VERSION` to the release workflow? Without it every build shows "Development build" and the update check stays off. Recommendation: yes.
2. **"Download and Install"** cannot install (ad-hoc signed DMG, no updater); it opens the GitHub release page. Keep the board label or say "Download"? Recommendation: "Download".
3. **Telemetry switches** (board states 6 and 7): blocked by R1. Recommendation: first do plan 18 A8 (remove Zed's telemetry and crash upload, or point them at a Zenith endpoint), and hide the two upstream settings rows until then.
4. **Menu item** "Check for Updates…" in the Zenith menu (zenith_menus drops upstream's): add one for `zenith_about::CheckForUpdates`? Recommendation: yes, one line in `crates/zenith_menus/src/app_menu.rs` after 13.3 lands.
5. **Credit line wording**: board "Built on Zed by Zed Industries." vs today's "A fork of Zed (zed.dev), GPL-3.0-or-later. Not affiliated with Zed Industries." The second protects against implied endorsement. Recommendation: board line plus "Not affiliated with Zed Industries." on the same line.
