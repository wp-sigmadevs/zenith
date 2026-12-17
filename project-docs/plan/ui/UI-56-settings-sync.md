# UI-56: Settings Sync via a GitHub gist

Status (git log 2026-12-07): 56.1 `c9342d8b1e`, 56.2 `df3547b62f`, 56.3 `eac2894fd7` + `8a90778720` built; 56.4 steps A-D built and Opus-reviewed 2026-12-07 (A `adff28b87e`, B `65b59f564f`, C+D `c559634685`); 56.5a-1 (payload parser and builder) built 2026-12-15 (`2ab02c3cb7`, test round `5c7325e499`; security and code review: no MUST); 56.5a-2a (private fs, state loading, `8f7d2cdf47` + R2 `31534ef210`) and 56.5a-2b (`zenith.sync` setting, pulled-file validators, backup stamps, `b4a29eff40`; R1 fix `facace58c4`: pulled settings and keymaps are judged after the app's migration) built; push guard `e503a4607f` (push is checked on the migrated view; exec list gained `agent.profiles.*.tool_permissions`, `copilot.enterprise_uri` and the name rules `uri`/`uris`) is local, not pushed (`git log origin/ui/00-design-tokens..HEAD`, 2026-12-15). 56.5b-1, 56.5b-2, 56.5c-1 (`1f6deca518`), 56.5c-2 (`4d042de673`), 56.5d (`77a811464c`), 56.5e-1 (`9e4061589a`) and 56.5e-2 (toasts, cancel flag, gist parse off the main thread; built 2026-12-16; reviewed: security ship, performance notes, Opus round 1, then a fix round (status event, body build off the main thread); `84730d909c`) and 56.5f-1 (sign-in), 56.5f-2 (find, choose, create) and 56.5f-3 (join, unlink) (built 2026-12-16) are built; 56.6 and 56.7 are not built (deferred by the owner 2026-12-07, resumed 2026-12-15). Since 56.5e-1 `zenith::init` calls `zenith_settings_sync::init` and the status-bar icon with `SyncNow` is built; nothing else outside the crate calls it. Built, not yet checked in the app. Open before 56.5c: `check_path` allows only a flat `templates/<name>`, but user templates are folders (`zenith_templates/src/template.rs`), so they would not sync; the layout decision is pending. Carry-over notes: `plan/ui/feedback/2026-12-07-ui56-56.4-brief.md`.

## 0. Review (2026-12-03)

Lead-engineer + security review (Opus) against code at `0cc933bd5f` and docs.github.com (REST "Gists" and "Rate limits" pages, read 2026-12-03). Every finding below is fixed in the section named; the builder follows the fixed text.

| # | Sev | Finding | Fixed in |
|---|---|---|---|
| R1 | MUST | **Pulled text was not stripped.** Only push stripped. A remote `settings.json` could carry machine-local or secret-class keys that are not in the exec class and would be applied silently: `lsp.x.binary.path` = `/tmp/evil`, `terminal.env.DYLD_INSERT_LIBRARIES`, `node.path`. That is code execution for anyone with token + passphrase, which D8 says must never be silent. Pull now strips the remote text with the same rules before the local values are re-inserted; any dropped key is named in the status | T3b, §5.2 step 4, 56.3 rows |
| R2 | MUST | **Exec confirm had gaps.** (a) The baseline was undefined; it is now the *current local* value, not the merge base. (b) Only the plain pull row ran the diff; `Use remote`, the automatic merge, per-key `Merge…` and first-machine pulls (B = ∅) wrote remote values unchecked. (c) Keys verified in code were missing: `agent.tool_permissions` (`settings_content/src/agent.rs:413`), `agent.sandbox_permissions` (:418, `allow_all_hosts` / `allow_fs_write_all` / `allow_unsandboxed`), `auto_install_extensions` (`extension.rs:19`, installs extensions and bypasses the §1 prompt), `edit_predictions…proxy` and `proxy_no_verify` (`language.rs:248-252`), `context_servers.*.url`. (d) New upstream keys: a key-name rule now catches the rest | §4.4, §5.2, 56.2 + 56.3 rows |
| R3 | MUST | **Secrets in comments were uploaded.** Strip keeps comments, and the re-scan parses JSON, which drops comments. A commented-out `// "api_key": "sk-…"` went out unseen. Comments are now scanned too; a comment that hits is left out of the pushed text (the local file is not touched) | T3, 56.2 rows |
| R4 | MUST | **Name-only detection misses common secrets.** Examples: `context_servers.x.args: ["--api-key","abc"]`, `"url": "https://u:p@host"`, `?token=` in a URL, `ghp_…` in a snippet. A value scan now runs on every synced file (settings, keymap, snippets, themes, templates). A hit refuses that file (fail closed) | T3, 56.2 rows |
| R5 | MUST | **Copied secret-name rule misses `licenceKey`.** `zenith_http/src/history.rs` KEY_PREFIXES has `license` but not `licence`, so the 56.2 row (Intelephense, the owner's own case) would stay red, or the key would leak. The copy adds `licence`. `language_models.*.custom_headers` (`language_model.rs:319`) and `context_servers.*.oauth` (`project.rs:537`) are now secret-class by path | §4.4, 56.2 |
| S1 | SHOULD | UI said "private gist". A GitHub secret gist is unlisted, not private: anyone with the URL can read it. The copy now says "secret (unlisted) gist" and relies on encryption | §1, §5.1 |
| S2 | SHOULD | Gist conditional write: **verified absent.** The PATCH docs list only 200/404/422 and say nothing about If-Match or ETag. Lost updates are detected after the fact (history/commits), not prevented. Truncation: **verified** (1 MB per file, then `truncated`; top-level `truncated` above 300 files) | §4.1, §5.2 step 5, §9 |
| S3 | SHOULD | Rate limits: **verified** at 5 000 req/h per user, secondary 80 content-creating/min and 500/h. On 403/429 the client honours `retry-after` / `x-ratelimit-reset` and never retries inside the window | §5.2, 56.4 row |
| S4 | SHOULD | Token hygiene. Requests use `RedirectPolicy::NoFollow` (`http_client.rs:17`) and only these hosts: `https://api.github.com`, `https://github.com/login/…`. `verification_uri` must equal `https://github.com/login/device` before it is opened. Error strings never include a response body from the token endpoint | T1, 56.4 rows |
| S5 | SHOULD | Passphrase minimum raised from 8 to 12. PBKDF2 is not memory-hard and the gist is readable by anyone holding the URL | §1, 56.6 |
| S6 | SHOULD | Backups hold full local files, secrets included: dir 0700, files 0600 | T10, 56.3 row |
| S7 | SHOULD | 404 on a stored gist id never auto-creates; status "needs you" | T4, 56.4 row |
| S8 | SHOULD | `config_dir()/development_credentials` holds plaintext Dev-channel credentials (`zed_credentials_provider.rs:124`) inside the synced folder. The path allowlist must reject it (test row) | 56.2 |
| S9 | SHOULD | 56.6 now tests the light and dark themes | 56.6 |

Verified API names: `cx.read_credentials(url)` / `write_credentials(url, username, &[u8])` / `delete_credentials(url)` (`gpui/src/app.rs:2061-2094`); `replace_value_in_json_text(text, key_path, tab_size, Option<&Value>, replace_key) -> (Range<usize>, String)`, which returns an edit for the caller to apply, not new text (`settings_json.rs:105`); `KeymapFile(Vec<KeymapSection>)` (`settings/src/keymap_file.rs:60`); `watch_config_file` (`settings_file.rs:171`); `paths::config_dir()` on macOS = `~/.config/zenith` (`paths.rs:138`); copilot device flow `copilot_oauth.rs` (slow_down +5, no deadline).

| | |
|---|---|
| Boards | none of its own. Reuses the "Settings sync" block of v3 `g8-run-agents/50-accounts-and-mcp.html` (UI-52 part A) for the section layout, UI-55 `AlertDialog` / `DialogFrame` / toast for every prompt |
| Feature plan | owner request 2026-12-03 ("Sign in with GitHub, keep Zenith settings in a gist, pull them on another machine"); takes the sync part of plan 33 / UI-52 part A without a Zenith server |
| Depends on | UI-55 (`AlertDialog`, `MessageNotification::zenith`). UI-11 for the final Settings page placement (§10 Q3) |
| Tier | **T2** (credentials, OAuth, crypto, untrusted remote input written into config files, settings that run commands) |
| Size | L, 7 chunks, about 30 builder-hours |
| Upstream lines | 3 inline (root `Cargo.toml`: member, workspace dep `zenith_settings_sync`, workspace dep `ring`), 0 appended blocks. Fork files touched: `crates/zenith/Cargo.toml` + `src`, `crates/settings_content/src/zenith.rs` |
| Crates | `zenith_settings_sync` (NEW, GPL-3.0-or-later), `zenith` umbrella (feature `settings_sync`), `settings_content` Zenith file |

Written by lead-engineer (Opus) 2026-12-03 from code on `ui/00-design-tokens` @ `0244a810e5`. Not compiled. GitHub API facts are from memory and marked *verify*; check them against docs.github.com before 56.4.

## 1. Target UX

### Settings Sync section (dialog now, Settings page later)
- The palette shows every action of the crate as "zenith settings sync: …" (it renames only `zed::` actions, `command_palette.rs:865`), so `SyncNow` is "zenith settings sync: sync now".
- Opened by action `zenith_settings_sync::Open` (palette "zenith settings sync: open", 56.6) and by clicking the status-bar icon. Built as a `DialogFrame` view so UI-11's Zenith page can embed the same view (§10 Q3).
- Signed out: GitHub icon, title "Settings Sync", body "Keep your Zenith settings in an encrypted secret gist on your GitHub account. Secret gists are unlisted, not private; the encryption is what keeps them unreadable.", primary `Sign in with GitHub`, muted "Opens github.com. Zenith only touches the one gist it creates."
- Signed in: "Signed in to GitHub as @login", `Sign out`; switch "Sync settings across machines"; checkboxes `Settings`, `Keymap`, `Snippets`, `Themes`, `Extensions list` (after 56.7; templates never sync); "Last synced 12:04" or the error; `Sync now` (primary); `Change passphrase…`; link `Open gist on GitHub`; muted "Never synced: API keys, tokens, passwords, MCP/agent server env, binary paths, window layout, recent projects, trusted folders."
- Label rule: never "Sign In" alone (upstream title bar `crates/title_bar/src/title_bar.rs:1241` already has a "Sign In" for the upstream account) and never "Zenith account" (no service, UI-52). Always "Sign in with GitHub" inside the Settings Sync surface.

### Status-bar icon (right side, `add_right_item` as `zenith_look.rs:64`)
- Hidden when sync is off. `IconName::Check` muted = on or synced (tooltip "Settings synced 12:04"); `IconName::ArrowCircle` accent + rotating = syncing; `IconName::Warning` = needs you (conflict, passphrase, sign-in expired, extension prompt waiting; tooltip names it); `IconName::XCircle` error colour = failed (tooltip = error). `RateLimited` also uses `Warning`. Click sends `SyncNow` (syncs when ready, otherwise retries the load) until 56.6, which adds `Open` and sends the "needs you" states to the section. The spin stops under reduce-motion. The icon is the rightmost status item. AccessKit role button, label = tooltip text, description "Press to sync now" (on, synced, syncing) or "Press to try again" (needs you, failed, rate limited).

### Sign-in flow (OAuth device flow)
1. `Sign in with GitHub` → POST device code → `AlertDialog` (Tone::Info, icon Github): "Enter this code on GitHub", the user code in mono 20 px with `Copy`, primary `Open github.com` (opens `verification_uri`, copies the code), secondary `Cancel` (Esc). Muted countdown "Code expires in 14:32".
2. Polling in the background (interval from GitHub, `slow_down` +5 s, hard deadline = `expires_in`).
3. Success → `GET /user` → login → token to Keychain → find or create the gist (§5.1) → passphrase prompt.
4. Errors: denied → toast "Sign-in cancelled on GitHub"; expired → dialog body "The code expired." + `Try again`.

### Passphrase prompt (once per machine)
- First machine: "Choose a sync passphrase", two password fields (masked, `Show` toggle), body "Your settings are encrypted with it before they leave this Mac. GitHub cannot read them. You will type it once on each machine. If you forget it, the synced copy cannot be recovered." Primary `Encrypt and sync` disabled until both match and length ≥ 12 (shorter = inline error "Use at least 12 characters"; R0 S5; use `check_new_passphrase`, which counts characters, not bytes). **Unicode normalisation, decided 2026-12-05 (owner): NFC after Zs→U+0020 mapping, dependency pinned `=0.1.25`.** Format 1 first maps every Unicode space separator (category Zs: U+00A0, U+1680, U+2000–U+200A, U+202F, U+205F, U+3000) to U+0020 (RFC 8265 OpaqueString; no trim, no collapse, no other characters, so U+0085 and U+2028 are untouched), then hashes the NFC form, so the same visible passphrase typed with a no-break or ideographic space, composed or decomposed, derives the same key; ASCII passphrases derive the same key as before. `check_new_passphrase` counts characters of the same mapped NFC form. `unicode-normalization` is pinned exactly because NFC tables differ across Unicode versions and the envelope has no normalisation-version field; bumping it needs a deliberate decision.
- Other machine: "Enter your sync passphrase", one field; wrong passphrase → inline "Wrong passphrase" (AEAD fail), field keeps focus; no attempt limit is needed offline but each try costs the KDF time (~0.3 s).
- The derived key, not the passphrase, goes to the Keychain.

### Conflict prompt (per file, never silent)
- `AlertDialog` Tone::Warn, title "`keymap.json` changed here and on another machine", message "Your local copy is backed up to `…/settings_sync/backups/2026-12-03T12-04-11/keymap.json`." Buttons (right to left): **`Keep local`** (primary, default, Enter), `Use remote`, `Merge` (only for JSON files with no key conflict left after the automatic 3-way merge; otherwise `Merge…` shows the conflicting keys with a per-key Local/Remote choice). Esc = Keep local for this run (asks again next sync). Several files → one dialog per file, in order.

### Confirm for settings that run commands (pull)
- `AlertDialog` Tone::Warn, title "Synced settings change commands Zenith can run", rows listing each path and new value (mono, truncated to 120 chars, full value in tooltip), e.g. `terminal.shell → {"program":"/bin/zsh"}`, `context_servers.foo.command → npx foo-mcp`. Buttons: `Apply all`, `Apply without these` (default, Enter), `Cancel` (Esc: nothing applied, retried next sync).

### Extensions prompt (pull)
- `AlertDialog` Tone::Info, "Install 3 extensions from your other machine?", a `ZCheckbox` per extension (id + name from the registry), all checked; `Install selected` (default), `Not now` (Esc), `Don't ask for these` (remembers the ids locally). Never uninstalls.

## 2. Today (verified in code)

| Need | Exists | Where | Gap |
|---|---|---|---|
| Config files | yes | `paths::config_dir()` `crates/paths/src/paths.rs:122` (macOS `~/.config/zenith`), `settings_file()` :264, `keymap_file()` :282, `tasks_file()` :294, `themes_dir()` :358, `snippets_dir()` :364; Zenith templates `config_dir().join("templates")` `crates/zenith_templates/src/template.rs:154` | none |
| Zenith toggles | yes | key `"zenith"` in `settings.json`: `ZenithSettingsContent` `crates/settings_content/src/zenith.rs:7` (26 structs) | add `sync` struct |
| Machine-local stores outside files | yes | trusted folders in the DB (`crates/project/src/trusted_worktrees.rs:59`), recent projects/window layout in the DB, scratches/deploy/http history under `paths::data_dir()` | not synced by design (only files below are read) |
| File watching | yes | `settings::watch_config_file` `crates/settings/src/settings_file.rs:171` (fs.watch 100 ms, sends full text), `watch_config_dir` :202 | none |
| Comment-preserving JSON edits | yes | `settings_json::replace_value_in_json_text(text, key_path, tab, Option<&Value>, ..)` `crates/settings_json/src/settings_json.rs:105` (`editing` feature; `None` removes the key *verify*), `parse_json_with_comments` :794 | none |
| Atomic file write | yes upstream; the crate uses its own `DiskPrivateFs::write_private` (temp + rename, 0600 like upstream's tempfile) | `Fs::atomic_write` `crates/fs/src/fs.rs:157` | none |
| Keychain | yes | `cx.read_credentials / write_credentials / delete_credentials` (gpui); fork pattern `SystemKeychain` + 120 s timeout `crates/zenith_deploy/src/secrets.rs:9-36`. **Never** `zed_credentials_provider::global`: on the Dev channel it writes plaintext JSON (`zed_credentials_provider.rs:117-130`; the file exists on the owner machine) | none |
| GitHub device flow | yes, upstream, private | `crates/copilot_chat/src/copilot_oauth.rs:56-160` (Zed's client id, `read:user` scope, **no overall deadline** in its poll loop) | own copy with our client id, `gist` scope and a deadline |
| HTTP | yes | `Arc<dyn HttpClient>` via `cx.http_client()` (`crates/zenith_http/src/editor_actions.rs:287`); `FakeHttpClient` for tests | none |
| Crypto | partly | workspace deps: `sha2 0.10`, `rand 0.9`, `base64 0.22`, `zeroize 1.8` (`Cargo.toml:656,936,979,1087`). No AEAD or KDF as a workspace dep. `ring 0.17.14` is in `Cargo.lock` via `rustls` (already compiled into the app); also `pbkdf2 0.12`, `hkdf`, `hmac` (via `oo7`, Linux) | add `ring` as a workspace dep (§10 Q1) |
| Secret-name detector | yes, private | `zenith_http::history::is_secret_name` `crates/zenith_http/src/history.rs:34`, `zenith_deploy::on_save::is_secret_name` :245 | copy into the new crate (no shared fork crate; `zenith_core` plan 15 not built) |
| Extensions | yes | `ExtensionStore::installed_extensions()` `crates/extension_host/src/extension_host.rs:565`, `install_latest_extension` :975 | none |
| Settings page | no | UI-11 `crates/settings_ui/src/zenith_pages.rs` not built | dialog now (§10 Q3) |
| Dialogs | planned | UI-55 `AlertDialog`, `MessageNotification::zenith` | build after UI-55 |

## 3. Threat model

| # | Threat | Mitigation | Test (chunk) |
|---|---|---|---|
| T1 | **Token theft** from disk or logs | Token only in the macOS Keychain (`zenith-settings-sync:github`), via `cx.*_credentials` directly; never in `settings.json`, state file, logs, error strings or panics (`Debug` of the token type prints `***`). Scope `gist` only. Sign out deletes it and links github.com/settings/applications (an OAuth app cannot revoke without its client secret *verify*). All requests `RedirectPolicy::NoFollow`, hosts `api.github.com` / `github.com/login/*` only; token-endpoint bodies never reach error strings or logs (R0 S4) | `test_token_debug_is_redacted`, `test_state_file_has_no_token`, `test_token_error_has_no_body` (56.4) |
| T2 | **Gist leak** (secret gists are unlisted, URL is guessable by anyone who sees it) | Whole payload AEAD-encrypted with a passphrase key the server never sees; only the envelope header is plain (magic, version, KDF params, salt, sync id, generation, nonce). Secrets are stripped **before** encryption anyway (defence in depth) | 56.1, 56.2 |
| T3 | **Secrets uploaded** (MCP env, API keys, db/deploy passwords, licence keys) | Strip by path deny-list + secret-name rule at any depth; then **re-parse the stripped text and re-scan; any hit = refuse to upload that file** (fail closed; lesson from the HTTP masking rounds, fork-findings 2026-11-26). Comments are scanned too (the JSON re-scan cannot see them); a comment that hits is dropped from the pushed text (R0 R3). **Value scan** on every synced file: prefixes `sk-`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `github_pat_`, `xox[abprs]-`, `AKIA`, `AIza`, `glpat-`, `-----BEGIN`; URL userinfo `://user:pass@`; URL query names the secret-name rule flags; an `args` element after `--token`, `--api-key`, `--apikey`, `--password`, `--secret`, `--key`. A hit refuses that file (R0 R4) | 56.2 table |
| T3b | **Pulled text sets machine-local / secret keys** (bypasses exec confirm) | The remote text is stripped with the same rules before the local values are re-inserted, and dropped paths are named in the status (R0 R1) | 56.3 rows |
| T4 | **Wrong-gist overwrite** (another user gist, a stale id, a gist id typed by an attacker) | Store gist id + sync id locally. Before every PATCH: `GET /gists/{id}`, require owner login == token login, exactly the file `zenith-settings-sync.json`, its envelope magic and the stored sync id. Any mismatch, or 404 on the stored id, = stop, status "needs you"; never auto-create (R0 S7). Only PATCH that one file name; never DELETE a gist; never list-and-write. Create only when the user confirms none was found | `test_patch_refused_*` (56.4) |
| T5 | **Malicious content on pull** (attacker with the token but not the passphrase) | AES-256-GCM authenticates header (as AAD) + payload: a forged or edited gist fails to decrypt → nothing applied, status error "Synced data failed its integrity check" | `test_tampered_*` (56.1) |
| T6 | **Rollback** (attacker restores an older genuine revision from gist history) | `generation` u64 in AAD; local state keeps the highest seen; remote generation < seen = refuse pull, status "needs you" with `Use it anyway` | `test_rollback_refused` (56.3) |
| T7 | **Untrusted input parsing** (also a genuine but broken or huge payload) | Response body read capped at 2 MiB, gist file content ≤ 1 000 000 bytes (GitHub truncates a file at 1 MB), plaintext ≤ 737 280 bytes (so its envelope stays under that), ≤ 300 files, each ≤ 256 KiB, `serde(deny_unknown_fields)` on envelope + payload, `format` must equal 1 (higher = "Update Zenith to sync"), path allowlist (§4.3), every JSON file must parse with `parse_json_with_comments` before writing, `settings.json` must parse as `SettingsContent`, keymap as `KeymapFile` *verify type name*; a failure skips that file and keeps local | 56.2, 56.3 tables |
| T8 | **Settings that run commands or redirect traffic** applied silently | Executable class (§4.4) is diffed on pull; any change needs the confirm prompt. Machine-local executables (binary paths) are never synced at all. `tasks.json` / `debug.json` not synced (§10 Q4) | `test_exec_class_*` (56.2), `test_pull_waits_for_exec_confirm` (56.5) |
| T9 | **Path traversal / symlink escape** when writing pulled files | Paths only from the allowlist, no `..`, no absolute, no `\`, names `[A-Za-z0-9._ -]{1,96}`; the config folder is canonicalised once per run; below it every folder must be a real folder and the file a regular file (`O_NOFOLLOW`, no link is followed, 56.5c-1) | `test_path_rules` (56.2) |
| T10 | **Data loss** (pull overwrites local edits, lost update between machines) | Every local file a pull changes or deletes is copied to `data_dir()/settings_sync/backups/<utc-stamp>/` first (keep last 20 runs; dirs 0700, files 0600, because backups hold secrets); conflicts always prompt; push only after a fresh GET shows the base we merged from; overwritten remote revisions stay in gist history | 56.3, 56.5 |
| T11 | **Device-flow hang / spam** | Poll loop honours `interval`, `slow_down`, and a hard deadline = `expires_in` (cap 900 s); Cancel drops the task | `test_poll_stops_at_deadline` (56.4) |
| T12 | **Keychain stall** | 120 s timeout as `zenith_deploy/src/secrets.rs:9`; timeout = status error, no retry loop | `test_keychain_timeout_is_error` (56.4) |

Out of scope: an attacker who has the Mac unlocked (has the Keychain), an attacker who knows the passphrase and the token.

## 4. Data

### 4.1 Gist
- One secret gist, description `Zenith settings sync (encrypted). Do not edit.`, one file `zenith-settings-sync.json` = the envelope. API: `POST /gists`, `GET /gists/{id}`, `PATCH /gists/{id}`, `GET /gists?per_page=100` (find), `GET /user` *verify all*. Verified on docs.github.com 2026-12-03: the API returns up to 1 MB per file and then sets the file's `truncated: true` (full text via `raw_url`); a top-level `truncated` means more than 300 files. Scope `gist` covers read and write. `PATCH /gists/{id}` documents only 200/404/422, with no If-Match/ETag: **there is no conditional write**. `per_page` max 100. Treat either `truncated` as an error (payload is capped below it; `raw_url` is never fetched).

### 4.2 Envelope (plain JSON, `deny_unknown_fields`)
```json
{ "magic": "zenith-settings-sync", "format": 1,
  "kdf": { "alg": "pbkdf2-hmac-sha256", "iterations": 600000, "salt": "<b64 16 bytes>" },
  "cipher": "aes-256-gcm", "sync_id": "<uuid v4>", "generation": 42,
  "nonce": "<b64 12 bytes>", "ciphertext": "<b64>" }
```
- **KDF:** PBKDF2-HMAC-SHA256 (`ring::pbkdf2`), 600 000 iterations (OWASP 2023 figure *verify*), 16-byte random salt, 32-byte key. Accept `iterations` only in 600 000..=5 000 000 on read (a lower value in a tampered header cannot weaken our check; a higher one cannot hang us). Salt is fixed per passphrase; a passphrase change makes a new salt, re-encrypts, bumps generation; other machines then fail to decrypt and re-ask.
- **Cipher:** AES-256-GCM (`ring::aead::AES_256_GCM`). **Nonce:** 96 random bits from `ring::rand::SystemRandom` for every write (fresh per encryption; ≪ 2^32 writes per key, so random nonces are safe). Never reuse: no counter state to lose.
- **AAD:** the UTF-8 bytes of `zenith-settings-sync|1|pbkdf2-hmac-sha256|<iterations>|<salt b64>|aes-256-gcm|<sync_id>|<generation>`. Any header edit fails the tag.
- **Key at rest:** derived key in Keychain `zenith-settings-sync:key:<sync_id>`, zeroized in memory after use (`zeroize`).

### 4.3 Payload (plaintext JSON, `deny_unknown_fields`)
```json
{ "written_at": "2026-12-03T12:04:11Z", "machine": "<first 8 hex of SHA-256 of System::host_name(); empty string when none>",
  "files": { "settings.json": { "sha256": "<hex>", "text": "..." }, "keymap.json": {..},
             "snippets/php.json": {..}, "themes/my.json": {..}, "templates/PHP Class.php": {..} },
  "extensions": ["php", "blade"] }
```
- Path allowlist: `settings.json`, `keymap.json`, `snippets/<name>.json`, `themes/<name>.json`, `templates/<name>` (depth 1 *verify* the template dir layout in `zenith_templates/src/template.rs`). Extension ids `[a-z0-9_-]{1,64}`, ≤ 200.
- `sha256` is over the stripped text; it is checked after decrypt (mismatch = reject payload).

### 4.4 Field classes in `settings.json` (paths are JSON key paths; `*` = any key)

| Class | Paths | Push | Pull |
|---|---|---|---|
| Secret (never leaves) | any key the secret-name rule flags at any depth; `context_servers.*.env`, `context_servers.*.headers`, `agent_servers.*.env`, `lsp.*.binary.env`, `dap.*.binary.env` *verify path*, `terminal.env`, `language_models.*.api_key` (exists: `LmStudioSettingsContent.api_key` `language_model.rs:317`), `language_models.*.custom_headers` (:319), `context_servers.*.oauth` (`project.rs:537`); comment text and string values as in T3 | stripped, then re-scan must be clean | local value kept; **remote value dropped** (R0 R1) |
| Machine-local | `zenith.sync`, `lsp.*.binary`, `dap.*.binary`, `node`, `journal.path`, `ssh_connections`, `wsl_connections`, `dev_container_connections` (`settings_content.rs:1427-1429`), `zenith.php_tools.php_binary`, `zenith.open_project.window`, `terminal.working_directory`, `terminal.detect_venv` | stripped | local value kept; **remote value dropped** (R0 R1) |
| Executable / redirect (synced, confirmed) | `terminal.shell`, `context_servers.*.command`, `context_servers.*` (url), `agent_servers.*` (command/args), `formatter`, `languages.*.formatter`, `language_models.*.api_url`, `edit_predictions.*.api_url`, `proxy`, `server_url` (verified `settings_content.rs:286,295`), `context_servers.*.url`, `edit_predictions.*.proxy`, `edit_predictions.*.proxy_no_verify` (`language.rs:248-252`), `agent.tool_permissions` (`agent.rs:413`), `agent.sandbox_permissions` (:418), `auto_install_extensions` (`extension.rs:19`). **Name rule (R0 R2d):** any key at any depth whose name segment is `command`, `cmd`, `program`, `shell`, `binary`, `executable`, `path`, `args`, `arguments`, `url`, `proxy` or `env`. Keymap bindings whose action is `terminal::SendText`, `terminal::SendKeystroke`, `workspace::SendKeystrokes`, `task::Spawn` | synced | value differs from the **current local** value ⇒ confirm prompt (§1), on every path that writes remote content: pull, `Use remote`, auto-merge, per-key `Merge…`, first pull with B = ∅ (R0 R2) |
| Everything else | | synced | applied |

Judged on the migrated text (built in 56.5a-2b, `facace58c4` + `e503a4607f`): the app migrates settings and keymaps in memory before it parses them (`migrator`), so every check on pulled config runs on that view.
- Pull: `validate_pulled` parses `effective_text` (the text after `migrator::migrate_settings` / `migrate_keymap`); a file the migration cannot read is invalid. The engine's `finish` compares `effective(remote)` with `effective(local)` for the exec class, and refuses with `Skip::Hidden(path)` when the pull adds or changes a secret or machine-local value that a migration moved under a path the strip does not know (`engine.rs`). The text written stays as merged.
- Push: `push()` calls `check_pushed_settings` on the migrated view of the stripped local text: `Skip::LocalHidden(path)` if migration leaves a secret or machine-local value, `Skip::LocalMigration` if the migration fails. The pushed bytes remain the stripped local text, not the migrated one.
- Exec list additions (`classify.rs`): `agent.profiles.*.tool_permissions`, `copilot.enterprise_uri`; name rules `uri` and `uris`.

Struct anchors for the builder: `LspSettings.binary` `project.rs:275`, `BinarySettings{path,arguments,env}` :313, `DapSettingsContent.env` :483, `ContextServerCommand{path,args,env}` :598, `NodeBinarySettings` :1046, `JournalSettingsContent.path` `settings_content.rs:1220`, `SshConnection` :1464, `ProjectTerminalSettingsContent{shell,env,detect_venv}` `terminal.rs:15-30`, `agent_servers` `settings_content.rs:214`.

### 4.5 Local state `data_dir()/settings_sync/state.json` (0600)
`{ "gist_id", "sync_id", "login", "user_id", "generation_seen", "files": { "<path>": { "base_sha256", "base_text" } }, "extensions_base": [..], "extensions_ignored": [..] }`. `base_text` is the stripped text (no secrets) and feeds the 3-way merge. No token, no key.

### 4.6 Settings key `zenith.sync` (machine-local, never synced)
`{ "enabled": false, "settings": true, "keymap": true, "snippets": true, "themes": true, "extensions": true, "debounce_seconds": 5 }` (debounce clamped 2..=300). No `templates` kind: user templates are folders and `check_path` allows only a flat `templates/<name>`; the layout decision is pending before 56.5c. Timing (owner 2026-12-15, D11): option A now, drop the half-support from `check_path` in a later chunk; option B (`templates/<id>/manifest.json` + `template.<ext>`) later as its own T2 chunk after 56.5c-2; decide before sync ships in any DMG, since later a layout change needs a payload `format` bump.

## 5. Sync algorithm

### 5.1 Find or create (first run on a machine)
1. Stored gist id → GET → checks of T4 → done.
2. None: list the user's gists (paginate, stop at 10 pages), keep those with file `zenith-settings-sync.json`. 0 → `AlertDialog` "Create an encrypted secret gist for Zenith settings?" → POST (`public: false`). 1 → use it (passphrase prompt decrypts it). >1 → choose dialog listing id + updated time.

### 5.2 One run (startup, after debounce, `Sync now`)
1. Collect local: read each enabled file, strip (§4.4), re-scan; hash. A file that fails the re-scan is skipped (the toast naming the file and key path is shown in 56.6, decision O6).
2. GET gist → checks → decrypt → validate (T7) → generation check (T6).
3. Per file, with L = local hash, R = remote hash, B = `base_sha256` (∅ = absent):

| L vs B | R vs B | L vs R | Action |
|---|---|---|---|
| = | = | | nothing |
| ≠ | = | | push L |
| = | ≠ | | pull R (exec-class diff ⇒ confirm first) |
| ≠ | ≠ | = | base := L, nothing written |
| ≠ | ≠ | ≠ | **conflict**: prompt Keep local / Use remote / Merge; local is backed up when a resolution writes (56.6), not when the conflict is found (O4) |
| B = ∅, L = ∅ | R ≠ ∅ | | pull R |
| B = ∅, R = ∅ | L ≠ ∅ | | push L |
| B = ∅ | L, R ≠ ∅, L ≠ R | | conflict (merge base = empty) |
| L = ∅, B ≠ ∅ | R = B | | delete remote entry (snippets/themes/templates only; `settings.json`/`keymap.json` never deleted) |
| L = B | R = ∅, B ≠ ∅ | | back up, delete local (snippets/themes/templates only), toast with backup path (the toast is shown in 56.6, decision O6) |

4. Pull writes: backup, then for `settings.json`/`keymap.json` **strip the remote text first** (secret + machine-local paths, same rules as push; dropped paths go into the status), run the exec diff against the current local text, then re-insert the local secret + machine-local values with `replace_value_in_json_text` (it returns `(Range, String)`; apply the edits back to front), parse-check, `atomic_write`. The same strip → exec diff → write order applies to `Use remote`, auto-merge and per-key merge results. SettingsStore picks the change up through its existing watcher.
5. If anything to push: build and seal the payload BEFORE any local write (O3; a too-large payload then writes nothing), `generation = max(seen, remote) + 1`. As built (56.5c-2): `update_gist` does a fresh GET and compares the envelope before the PATCH (`RemoteChanged` → retry from the fetch, up to 3 tries, then "kept changing"); after an unclear PATCH (`Network` or 5xx) one check GET decides whether it landed (full envelope equality; 4xx gets no check). `history` is not used. A run makes at most 8 requests. A cleanly auto-merged conflict is written locally and pushed by the next run (56.5d triggers one rerun after a run's own writes).
6. Update `state.json` (bases, generation) only after the PATCH and writes succeed.

- Echo: our own writes fire the watcher. The echo check (SHA-256 per path of what the last run read or wrote) drops them before any request. A run that wrote a local file is followed by one rerun; a rerun is not followed by another.
- One run at a time (a `Task` slot): a trigger during a run queues one more run (one slot, the higher rank wins). `Sync now` and Rescan skip the echo check.
- Offline / 5xx: status error, retry on next trigger only; no background retry loop. 401 → status "sign in again", the rejected token deleted if still stored.
- 403/429 rate limit (verified: 5 000 req/h, secondary 80 content-creating/min, 500/h): store `not_before` = `retry-after` seconds, else `x-ratelimit-reset` when `x-ratelimit-remaining` is 0, else now + 60 s. Every trigger before it is a no-op with status "Settings sync paused: GitHub rate limit, try again after 12:31" (R0 S3; nothing retries on its own). A run makes at most 8 requests.

### 5.3 Merge (JSON files)
Key-path 3-way merge over the parsed values (base, local, remote): a path changed on one side only takes that side; same change both sides is fine; different changes are conflicts. No conflicts ⇒ apply via text edits on the **local** text (keeps the user's comments). Conflicts ⇒ per-key Local/Remote list in the dialog. Arrays (keymap) merge as whole values per top-level entry index *verify keymap shape*; non-JSON files (templates) have no Merge.

## 6. Decisions

- **D1. New crate `zenith_settings_sync`**, all logic and UI there; 0 upstream hooks beyond 3 `Cargo.toml` lines. Status item through `add_right_item`, action through the palette, view as `DialogFrame`. Rejected: putting it in `zenith_look` (unrelated), a `zenith_account` crate (UI-52, needs plan 33's server).
- **D2. Own device-flow copy (~90 lines) from `copilot_oauth.rs`**, plus a deadline. Rejected: depending on `copilot_chat` (heavy, Zed's client id, private helpers).
- **D3. Gist, not a repo.** Rejected: a private repo (needs `repo` scope = full access to all private repos).
- **D4. Encrypt everything after strip; `ring` (PBKDF2 + AES-256-GCM).** Already compiled via rustls, so no new code in the binary. Rejected: `argon2` + `aes-gcm` (memory-hard KDF is better but 2 new crates; §10 Q1); age (new dep, bigger); no encryption (owner said no).
- **D5. Store the derived key, not the passphrase.** Rejected: re-asking every start (owner: once per machine).
- **D6. Fail closed on secrets:** strip, re-parse, re-scan, refuse on hit. Rejected: an allowlist of syncable keys (would drop every new upstream setting; too strict to be useful), mask-in-place (masking history shows each representation leaks).
- **D7. One file in the gist, whole snapshot per write.** Rejected: one gist file per settings file (leaks file names and count; harder atomicity).
- **D8. Executable settings confirmed on pull; `tasks.json`/`debug.json` not synced** (§10 Q4). Rejected: trusting decrypted content (a stolen passphrase would be code execution on every machine).
- **D9. No polling.** Startup, change, Sync now (owner list). Rejected: a 15-minute timer (more API calls, more race windows).
- **D10. Backups always before a local write or delete**, last 20 runs. Rejected: prompting for every pulled file (noisy; only conflicts prompt).
- **D11. Templates layout (owner 2026-12-15).** Option A now: templates stay deferred and the half-supported `templates/<name>` is dropped from `check_path` in a later chunk. Option B (two levels, `templates/<id>/manifest.json` + `template.<ext>`) is its own T2 chunk after 56.5c-2. Decide before sync ships in any DMG: after that a layout change needs a payload `format` bump.
- **D12. Damaged `state.json` (owner 2026-12-15).** Status `NeedsYou` "the sync state file is damaged" with a manual "Set up again". No auto-recover.
- **D13. Runtime wiring (owner 2026-12-15).** The runtime is wired into the app (`zenith::init`, `status_order.rs`) only at chunk 56.5e.
- **D14. 56.5b-1 tooltip strings (owner 2026-12-15, recommendation accepted).** New texts: "Settings sync is on", "Settings sync needs you: finish setting up sync", "...enter your sync passphrase", "...the Keychain did not answer". Exact list in the 56.5b-1 rows.
- **D15. Rate-limit text.** "Settings sync paused: GitHub rate limit, try again after 12:31" (nothing retries on its own).
- **D16. Wrong-format token entry (`BadEntry`).** Shown as "sign in with GitHub"; the entry is kept, never deleted on a parse error.
- **D17. Retry.** Restarts the whole load, state included. Login rule: `valid_login` (github.rs) becomes the single rule at 56.5b-2, taking the stricter `is_login` shape (at most 39 characters, no `_`), with a test row.
- **D18. Account identity (owner 2026-12-15, 56.5b-2).** Decided by the numeric GitHub user id, stored as `user_id` in `state.json`; the login is display only. Existing test fixtures change to carry `user_id` and the `id` in the `GET /user` body (assertions unchanged); `octo-cat_1` becomes `octo-cat1` (D17).
- **D19. Damaged-state sign-out.** Token deleted, key step skipped, no notice; 56.5f "Set up again" covers it.
- **D20. Sign-out in progress.** No status text while it runs.
- **D21. Other-account wording.** "Settings sync needs you: this Mac syncs with a different GitHub account".
- **D22. Rename.** Saved to `state.json` only at the next run (56.5c-2); the id decides, not the login.

## 7. Build chunks

Gate preamble (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=$PWD/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_settings_sync
cargo clippy -p zenith_settings_sync --tests -- -D warnings
```
Every chunk is T2: gates, then **security-engineer + Opus review** (R1 full diff, R2 fix diff only, cap 3); add accessibility-engineer on 56.6. Write each test first and show it red. Tests use `FakeHttpClient`, `FakeFs`, and a fake `Keychain` trait copied from `zenith_deploy/src/secrets.rs:14`. A test that hangs = fail.

### 56.1 Crate, envelope, crypto (pure) — T2
- Files: NEW `crates/zenith_settings_sync/{Cargo.toml,LICENSE-GPL,src/zenith_settings_sync.rs,src/envelope.rs}`; root `Cargo.toml` 3 lines; `crates/zenith/Cargo.toml` feature `settings_sync` (default on) + init call.
- `derive_key(pass, salt, iters) -> Zeroizing<[u8;32]>`, `seal(key, header, payload_bytes) -> Envelope`, `open(key, &Envelope) -> Result<Vec<u8>>`, `parse_envelope(&[u8]) -> Result<Envelope>`.

| Input | Expected |
|---|---|
| `derive_key("correct horse", [0;16], 600000)` twice | same 32 bytes; `"correct horsf"` gives different bytes |
| `seal` then `open` with same key | original bytes |
| `open` with key of another passphrase | `Err` "wrong passphrase" |
| sealed envelope with `generation` 42 → edited to 43 | `Err` integrity |
| sealed envelope, `sync_id` changed / salt changed / 1 ciphertext bit flipped | `Err` integrity (3 cases) |
| two `seal` of the same payload | different `nonce` and `ciphertext` |
| `parse_envelope` with extra field `"x":1` | `Err` |
| `format: 2` | `Err` "Update Zenith to sync" |
| `iterations: 1000` / `10000000` | `Err` (out of 600000..=5000000) |
| nonce b64 of 11 bytes / salt of 8 bytes | `Err` |
| 1.6 MiB input of non-JSON, and a 1 000 001-byte input | `Err(TooLarge)`, before JSON parse (a 1 000 000-byte non-JSON input gives `Malformed`, so the cap is exact) |
| plaintext of 737 280 bytes sealed | envelope ≤ 1 000 000 bytes and parses back; 737 281 bytes = `Err(PayloadTooLarge)` |
| `ciphertext` of 737 296 bytes (cap + tag) / 737 297 bytes | parses / `Err(BadField("ciphertext"))` |
| `check_new_passphrase`: 11 chars, 12 chars, 4 CJK chars (12 bytes), 12 CJK chars | `Err` / `Ok` / `Err` / `Ok` (counts `chars()`, not bytes) |

Built (56.1, 2026-12-04), differences from the plan text above: `derive_key` and `seal` return `Result` (range and RNG failures); `seal` takes a `Header { iterations, salt, sync_id, generation }`; a wrong key and an edited header are one `SyncError::Decrypt` (AES-GCM cannot tell them apart), so the UI shows "Wrong passphrase" on it; `parse_envelope` errors on bad JSON are `Malformed { line, column }` and never quote the remote text; `check_new_passphrase` (≥ 12 `chars()`, error text "Use at least 12 characters") is for the choose/change flows only and is not part of `derive_key`; `sync_id` must be UUID-shaped (36 chars of hex and `-`).

### 56.2 Collect, strip, classify, path rules (pure) — T2
- Files: `src/strip.rs`, `src/files.rs`, `src/secret_name.rs` (copy of `zenith_http/src/history.rs:20-150` with a `shortcut:` note pointing to plan 15; **add `licence` to KEY_PREFIXES**, R0 R5), `src/value_scan.rs` (T3 value + comment scan).

| Input (`settings.json` text) | Expected stripped text / result |
|---|---|
| `{"theme":"One Dark", // c\n "context_servers":{"db":{"command":"npx","args":["x"],"env":{"PGPASSWORD":"hunter2"}}}}` | comment kept, `env` gone, `command`/`args` kept, no `hunter2` anywhere |
| `{"language_models":{"openai":{"api_url":"https://x","api_key":"sk-123"}}}` | `api_key` gone, `api_url` kept |
| `{"lsp":{"intelephense":{"initialization_options":{"licenceKey":"ABC"}}}}` | `licenceKey` gone (secret-name rule) |
| `{"lsp":{"phpactor":{"binary":{"path":"/opt/homebrew/bin/phpactor"}}}}` | `binary` gone |
| `{"zenith":{"sync":{"enabled":true},"php_tools":{"php_binary":"/usr/bin/php"},"look":{"enabled":true}}}` | `sync` and `php_binary` gone, `look` kept |
| `{"terminal":{"shell":{"program":"zsh"},"env":{"A":"1"}}}` | `env` gone, `shell` kept |
| `{"ssh_connections":[{"host":"h"}]}`, `{"node":{"path":"/n"}}`, `{"journal":{"path":"~/j"}}` | key gone (3 cases) |
| duplicate key `{"x":{"token":"S"},"x":{"token":"S"}}` | re-scan finds `token` ⇒ `Err(RefusedSecret("x.token"))` |
| strip leaves a secret the path list missed (inject one via a test-only list) | `Err(RefusedSecret)`, never `Ok` with the value |
| unparseable text `{"a":` | `Err`, file skipped |
| `{"theme":"X" // "api_key": "sk-abc"\n}` | pushed text has no `sk-abc` and no that comment; `theme` kept (R3) |
| `{"a":1 /* token: ghp_x */}` | comment dropped (R3) |
| `{"context_servers":{"gh":{"command":"npx","args":["srv","--api-key","abc123"]}}}` | `Err(RefusedSecret("context_servers.gh.args"))` (R4) |
| `{"context_servers":{"r":{"url":"https://u:p@h.io/mcp"}}}` | `Err(RefusedSecret("context_servers.r.url"))` (R4) |
| `{"context_servers":{"r":{"url":"https://h.io/mcp?access_token=z"}}}` | `Err(RefusedSecret)` (R4) |
| `{"context_servers":{"r":{"url":"https://h.io/mcp","headers":{"Authorization":"Bearer z"},"oauth":{"client_id":"c","client_secret":"s"}}}}` | `headers` and `oauth` gone, `url` kept |
| `{"language_models":{"lmstudio":{"custom_headers":{"X-K":"v"}}}}` | `custom_headers` gone (R5) |
| snippet `snippets/php.json` body containing `ghp_0123456789abcdef` | file refused (R4) |
| `{"note":"skip-this"}` (prefix `sk-` only at a word start) | `Ok`, unchanged (no false hit on `skip`) |

| Input (exec class diff, old → new) | Expected |
|---|---|
| `terminal.shell` `"zsh"` → `"/tmp/evil"` | `[("terminal.shell", ..)]` |
| `context_servers.a.command` unchanged, `theme` changed | `[]` |
| keymap adds `["terminal::SendText", "rm -rf ~\n"]` | 1 hit |
| `language_models.openai.api_url` changed | 1 hit |
| `agent.tool_permissions` added / `agent.sandbox_permissions.allow_unsandboxed` false → true | 1 hit each (R2c) |
| `auto_install_extensions` `{}` → `{"evil":true}` | 1 hit (R2c) |
| `edit_predictions.copilot.proxy_no_verify` → true | 1 hit (R2c) |
| unknown future key `foo.bar.command` `"a"` → `"b"` | 1 hit (name rule, R2d) |
| local `terminal.shell` `"zsh"`, base `"bash"`, remote `"zsh"` | `[]` (baseline is local, R2a) |

| Path | Expected |
|---|---|
| `settings.json`, `snippets/php.json`, `themes/a b.json`, `templates/PHP Class.php` | `Ok` |
| `../x`, `/etc/passwd`, `snippets/../settings.json`, `snippets\\a.json`, `tasks.json`, `debug.json`, `development_credentials` (S8), `snippets/a/b.json`, `themes/.json`, name of 97 chars | `Err` (each) |
| target whose parent is a symlink out of `config_dir` (FakeFs) | `Err` |
| extension id `php`, `blade-2` / `PHP`, `../x`, 65 chars | Ok / Err |

Built (56.2, 2026-12-04; review round 1 applied), differences from the plan text above:
- Files added: `src/jsonc.rs` (a span-keeping JSON-with-comments reader: depth 64, 256 KiB, errors carry line and column only) and `src/classify.rs` (`exec_changes`, `keymap_exec_changes`). Duplicate keys refuse the file as `DuplicateKey` (row 248 still gives `Err`, with a different variant). Entry points: `strip_settings`, `check_json_file`, `check_template`, `prepare_for_push(path, text)`; `ensure_within` was the pure half of the symlink row; deleted in 56.5c-1 (superseded by `DiskPrivateFs` confinement).
- Parser agreement: `/*/` is refused (`Malformed`). serde_json_lenient 0.2.4 `de.rs:329-336` reads the `*` of `/*` as the `*` of `*/`, so there `/*/` closes at once and a key after it is live, while a naive reader hides it.
- Every path rule (secret, machine-local, exec) is also applied after dropping a leading override key (`dev`, `nightly`, `preview`, `stable`, `macos`, `linux`, `windows`) and under `profiles.<name>.settings`, repeatedly (`macos.terminal.env`, `profiles.p.settings.macos.zenith.sync`).
- Secret path fix: `dap.*.env` (not `dap.*.binary.env`); `dap.*.binary` is machine-local.
- New executable-class rows (§4.4): `agent.always_allow_tool_actions`, `agent.profiles.*.always_allow_tool_actions`, `session.trust_all_worktrees`, `prettier.plugins`, `languages.*.prettier.plugins`, `zenith.scratches.runners` (the whole array counts); the name rule is widened with `paths commands urls bin exe exec script scripts runner runners plugin plugins hook hooks interpreter runtime`; keymap actions are widened with `agent::AllowAlways`, `agent::AllowOnce`, `agent::AuthorizeToolCall`.
- Args scan (T3): a flag named like a secret (`--github-token`), `NAME=value` elements with a secret name (a `-e` argument followed by an `API_KEY=…` element), and a header flag (`--header`, `--headers`, `-h`) followed by a secret header line.
- Error paths: a key that holds a token prefix is shown as `<key>` in `RefusedSecret`, `DuplicateKey`, `Dropped` and `ExecChange` paths; other keys are reduced to `[A-Za-z0-9_-.*[]]`, 120 chars.

Open items from the 56.2 review (not built):
- `templates/<name>` assumes a flat file, but templates may be folders (`zenith_templates/src/template.rs` *verify*): `check_path` needs the real layout before 56.3 collects them.
- `ExecChange.local/remote` text is shown in the confirm prompt: bidi and zero-width characters need escaping there, and a value longer than 200 characters is shown as its first 100 and last 100 with a `[N chars hidden]` mark, so 56.6 needs a "show full value" view before the user can approve one that was cut (UI side, 56.6).
- Contract for 56.3: `exec_changes(local, remote)` takes the STRIPPED local text and the stripped remote text (the baseline is the current local value after the same strip, R0 R2a); passing the raw local file would show secret and machine-local keys as differences.
- Keymap: `action::Sequence` (expanded by Zed, nestable, `keymap_file.rs` `ActionSequence::build_sequence`) is dangerous whatever it holds, so a harmless sequence is also confirmed (fail closed); its inner actions are searched to depth 8 and the first dangerous one that is not itself a sequence is named in the prompt (`[terminal::SendText] …`).
- The head-and-tail cut in `shown` applies to every exec value, not only keymap actions: a payload placed in the hidden middle of a long settings value (a `shell`, `command` or `args` string) is not visible in the prompt, so 56.6 must offer the full value before approval.
- `shown` does not escape format characters (RLO and other bidi controls, zero-width characters); 56.6 must escape them when it renders the value.
- `task::Rerun`, `editor::SpawnNearestTask` and `debugger::Start` are not in `DANGEROUS_ACTIONS`. That matters only if `tasks.json` / `debug.json` ever sync (today they do not, §10 Q4); add them with that change.
- `classify::walk` is O(n^2) in the number of keys per object (linear `find`); fine at 256 KiB, use a map if profiling says otherwise.
- Value-scan prefixes: more providers (Stripe `sk_live_`, npm `npm_`, Slack `xapp-`, Azure, PEM variants) can be added; the list is plan T3 only.
- The FakeFs symlink row (a target whose parent is a symlink out of `config_dir`) and `Fs`-based collection belong to 56.3.

### 56.3 Decision engine, merge, backups, state (pure + FakeFs) — T2
- Files: `src/engine.rs`, `src/merge.rs`, `src/state.rs`.
- One test per row of the §5.2 table (10 rows) with literal hashes `"a"`, `"b"`, `"c"`, `∅`; plus:

| Input | Expected |
|---|---|
| remote generation 5, `generation_seen` 7 | `Rollback` outcome, nothing written |
| conflict on `keymap.json` | backup file exists at `backups/<stamp>/keymap.json` with the old local bytes before any write |
| merge base `{"a":1,"b":1}`, local `{"a":2,"b":1}`, remote `{"a":1,"b":3}` | `{"a":2,"b":3}`, no conflicts, local comment kept |
| merge base `{"a":1}`, local `{"a":2}`, remote `{"a":3}` | conflicts `["a"]` |
| pull of `settings.json` remote `{"theme":"X"}` with local secret `context_servers.db.env` | written text has `theme` X and the local `env` |
| remote `settings.json` that is valid JSON but not `SettingsContent` (`{"tab_size":"big"}`) | file skipped, local unchanged *verify that the type rejects it* |
| remote `{"lsp":{"x":{"binary":{"path":"/tmp/evil"}}}}`, local has no `lsp` | written text has no `/tmp/evil`; status names `lsp.x.binary` (R1) |
| remote `{"terminal":{"env":{"DYLD_INSERT_LIBRARIES":"/tmp/e.dylib"}}}` | written text has no `DYLD_INSERT_LIBRARIES` (R1) |
| conflict → `Use remote` where remote changes `terminal.shell` | `NeedsExecConfirm`, nothing written (R2b) |
| auto-merge whose result changes `context_servers.a.command` | `NeedsExecConfirm`, nothing written (R2b) |
| first pull (B = ∅, L = ∅) with remote `terminal.shell` set | `NeedsExecConfirm` (R2b) |
| backup run | dir mode 0700, file mode 0600 (S6) |
| 21 backup runs | oldest removed, 20 left |
| `state.json` written | mode 0600, contains no `"ghu_"`/`"gho_"` and no key bytes |

Built (56.3, 2026-12-05), differences from the plan text above:
- Files: `src/engine.rs` (`decide` = the §5.2 table, `plan_run`, `plan_file`, `resolve_conflict`, `next_generation`), `src/merge.rs` (`merge_json`), `src/state.rs` (`SyncState`, `FileBase`, `sha256_hex`), plus `src/backup.rs` (`backup_files`, trait `PrivateFs`). No `fs` or `FakeFs` dependency: the crate has none, so files go through `PrivateFs` (create dir 0700, write file 0600, list, remove); 56.5 implements it over `fs::Fs`. The 0700/0600 tests pin that the code asks for the private calls; the real modes are 56.5's to set and test. The symlink row moved to 56.5c-1 (real temp folders, `DiskPrivateFs`; `ensure_within` deleted).
- Hashes are computed from the STRIPPED local text and the STRIPPED remote text (`prepare_for_push` on both), so a remote carrying machine-local keys has the same hash as one without. `plan_file(path, FileInput { local: raw local, remote: payload text, base }, options)`.
- Pull = 3-way merge into the RAW local text with the stripped local text as base: the local secret and machine-local keys stay untouched where they are (no re-insert step, no `replace_value_in_json_text`), local comments stay. `merge_json` refuses (`Unmergeable`, treated as a conflict with only Keep local / Use remote) anything it cannot place, and re-parses its own output and checks every changed path.
- Exec check for every path that writes remote content (pull, clean auto-merge, `Use remote`, per-key `Merge`): `exec_changes` / `keymap_exec_changes` of the stripped current local text against the stripped text about to be written. `PlanOptions.exec_confirmed` is set by the runtime after the user agrees. "Apply without these" is not built (56.6).
- `SettingsContent` / `KeymapFile` validation is an injected `Validator` (`PlanOptions.validate`); the crate cannot depend on `settings_content`. 56.5 must pass it, and must check `{"tab_size":"big"}` is rejected by the real type.
- A clean auto-merge of a conflict is written (with a backup); only conflicting keys prompt. Arrays: the root array of `keymap.json` merges per index when base, local and remote have the same length, otherwise as one value (conflict path `[]`); arrays inside settings are whole values.
- Review round 1 (2026-12-05): `plan_run(&Generations { seen, remote, accept_rollback }, files, options)` returns `Rollback` or `Files { plans, new_seen }` (the runtime stores `new_seen`); `resolve_conflict` takes `Generations` too and returns `Err(Rollback)`; `plan_file` is crate-private. `Push { text }` (the stripped local text) and `SetBase { base: Option<FileBase> }` come from stripped text. After a conflict resolution whose merged text equals local the action is `Push`, never `SetBase` (a base moved to local with a different remote would pull the remote on the next run). `PlanOptions { validate, exec_approved }` has no `Default`: `validate` is required, and `exec_approved` lists the exact (file path, `ExecChange`) pairs the user approved, so a changed payload or another file asks again. An automatic pull that would remove local secret or machine-local values with their removed parent (`Merged.lost_hidden`) returns `Conflict { mergeable: false }`; `Use remote` and a merge choice proceed and name the paths in `Write.lost_hidden`. `Write.text` is `Redacted` and `FileInput` has a length-only `Debug`, so `{:?}` never prints local secrets. `SyncState::from_bytes` also checks gist id, sync id, login and each `base_sha256` against its text.
- When a remote differs only in dropped keys (R1) its stripped text equals local: the action is `Nothing` and the dropped names are not reported (a `Write` or `NeedsExecConfirm` carries them).

Open items for 56.5 from the 56.3 review:
- `PrivateFs` real implementation and a real-mode test: 0600 at open (no chmod after write), no symlink follow at the target, an existing directory tightened to 0700, `remove_dir_all` not traversing symlinks (contract in `backup.rs`). The `MemFs` tests only pin that the code calls the private methods.
- `Resolution::Merge` choices are keyed by the display path (`safe_path`), which is lossy: keys that differ only in characters it replaces (`a b` and `a\tb`), a key containing a literal `.` and a nested path, names over 120 characters, and `<key>` placeholders can collide, so a choice may apply to a sibling conflict (the other conflict then also takes that side). Fix when the dialog exists: key choices by raw path internally.
- `exec_approved` compares `ExecChange` values, whose `local`/`remote` text is shown cut (first and last 100 characters of a value over 200): two values that differ only in the hidden middle compare equal. 56.6 must show the full value, and the comparison should move to the full value.
- `merge_json` and `classify::walk` use linear `find` per key (O(n²) per object); fine at 256 KiB.
- The runtime must pass the real `SettingsContent` / `KeymapFile` check as `validate`, apply `exec_approved` per file, and store `new_seen` only after the run succeeds.
- Round 2: `ExecChange` carries a private `fingerprint` (SHA-256 over the raw path, the full canonical values, and for keymap the context and key, length-prefixed), kept out of `Debug` and of any text; an approval matches on (file path, whole `ExecChange` including it), so a long value that shows the same head and tail, or a keymap context swap, asks again. `merge_json` is crate-private and `Merged`'s `Debug` shows lengths only.
- `Resolution::Merge` on a file whose plan was `Conflict { mergeable: false }` is not refused by the type (the resolution does not carry the plan): 56.5 must offer `Merge` only for `mergeable: true`; for an unmergeable file `merge_file` returns the same unmergeable conflict again, so nothing is written.
- Path keys are case-sensitive here (`snippets/A.json` and `snippets/a.json` are two files): 56.5 must collapse case-insensitive duplicates on macOS before building `files`, or the second write clobbers the first.
- The keymap `context` is read as a string only; an absent context and a non-string one both fingerprint as "". The 56.5 `KeymapFile` validator must reject a non-string `context`, or a changed non-string context is approved as the empty one.
- Round 3: a remote that differs from local only in formatting plans `Nothing` (the base stays), so two machines never swap formatting; `ExecChange` fingerprints take each path segment and each array index as its own part.
- `root_open` and `root_items` in `jsonc::Parsed` are read by `merge` in non-test code (no dead-code warning; `cargo check -p zenith_settings_sync` is clean).

### 56.4 GitHub client, device flow, Keychain — T2
- Files: `src/github.rs`, `src/device_flow.rs`, `src/keychain.rs`. Client id constant from §10 Q2.

| Input (FakeHttpClient script) | Expected |
|---|---|
| device code → `authorization_pending` ×2 → token | `Ok(token)`, 3 polls, intervals 5,5,5 s (fake timer) |
| `slow_down` once | next interval 10 s |
| pending forever, `expires_in` 30 | `Err(Expired)` at 30 s, no 31st-second poll |
| `access_denied` | `Err(Denied)` |
| `format!("{:?}", token)` | `"***"` |
| GET gist: owner `other` vs token login `me` | PATCH not sent, `Err(NotOurGist)` |
| GET gist: file missing / magic wrong / sync id differs | PATCH not sent (3 cases) |
| GET gist with `truncated: true` | `Err` |
| response body 3 MiB | `Err` after 2 MiB read |
| 401 on GET | token deleted from fake Keychain, status `SignInAgain` |
| list gists: 2 pages, 1 match on page 2 | that id; 0 matches ⇒ `NeedsCreate`; 2 ⇒ `Choose(2)` |
| Keychain read never resolves | `Err` at 120 s (fake timer) |
| 404 on GET stored gist id | no POST, no PATCH; status `NeedsYou("gist not found")` (S7) |
| 403 with `retry-after: 120` | status names the time; a trigger 60 s later sends 0 requests; one at 121 s sends 1 (S3) |
| 403 with `x-ratelimit-remaining: 0`, `x-ratelimit-reset` = now+600 | no request before reset (S3) |
| token endpoint returns `{"access_token":"gho_SECRET","error":"weird"}` with an unexpected shape | `Err` whose `Display` and `Debug` lack `gho_SECRET` (S4) |
| device code response `verification_uri: "https://evil.example/login/device"` | `Err`, browser not opened (S4) |
| GET gist answers 302 to another host | redirect not followed, `Err` (S4) |

### 56.5 Runtime: watchers, debounce, startup, Sync now, status item — T2
Split into chunks on 2026-12-15 (one crate, tests first; settings struct `ZenithSyncSettingsContent` already built in 56.5a-2b). Sizes are estimates.

| Chunk | Scope | Files | Lines |
|---|---|---|---|
| 56.5b-1 | Session core: status model and tooltip text, `Entity<SettingsSync>`, Deps/global, settings enable/disable watch, startup load order state → token → connect → key, Keychain timeout + retry, 401 / network / rate-limit on connect. New dep `paths` (workspace) | `status.rs`, `runtime.rs`, `test_support.rs` | ~300 |
| 56.5b-2 | Account: login rename, sign_out (token first, then key), `SIGNED_OUT_TEXT` (`keychain.rs:24`) names the sync key, 401 during a session deletes the rejected token (fingerprint check) and keeps the key; one login rule (D17); account identity by user id (D18) | `runtime.rs`, `keychain.rs`, `github.rs`, `state.rs`, `status.rs`, `test_support.rs` | ~450 |
| 56.5c-1 | Local IO: `local_files.rs` reads enabled files, `MAX_FILE_BYTES`, refuse symlinks (`DiskPrivateFs` confinement at the canonical config folder; `ensure_within` deleted), refuse case clashes (including remote vs local names that differ only in case); `apply.rs` backup via `next_stamp`, then atomic write/delete | `local_files.rs`, `apply.rs`, `engine.rs`, `files.rs` (delete `ensure_within`), `private_fs.rs` (doc), `test_support.rs` | ~300 |
| 56.5c-2 | Pipeline: `run.rs` fetch / open / parse / plan / apply / build next payload (copy `extensions` unchanged until 56.7) / seal / `update_gist` / save state only after both succeed; `RemoteChanged` up to 3 tries; unclear PATCH check; machine tag = first 8 hex of `sha256_hex(hostname)`; next payload is built and sealed before apply (O3) | `run.rs`, `runtime.rs`, `status.rs`, `envelope.rs`, `test_support.rs`, `Cargo.toml` | ~450 plus tests |
| 56.5d | Triggers: one `fs.watch(config_dir)` filtered by `check_path` + `syncs(kind)`, debounce, one run + at most one rerun, echo check, `sync_now` | `triggers.rs` (NEW), `runtime.rs`, `run.rs`, `test_support.rs`, `zenith_settings_sync.rs`, `Cargo.toml` (+2) | about 250 plus tests |
| 56.5e-1 | Status item, action `SyncNow`, `status_order.rs`, `zenith::init` call (the runtime is wired into the app only here) | `status_item.rs` (NEW), `zenith_settings_sync.rs`, `runtime.rs`, `Cargo.toml`, `crates/zenith/src/zenith.rs`, `status_order.rs` | ~120 plus tests |
| 56.5e-2 (built 2026-12-16) | Toasts for the T set (`Failed(*)` and the `NeedsYou` states a signed-in user can act on; "Try again" on `Failed`), cancel flag (fresh per run, checked before the first local write), gist JSON parse and checks on the transport's background executor | `toasts.rs` (NEW), `toasts/tests.rs` (NEW), `runtime.rs`, `run.rs`, `gist.rs`, `zenith_settings_sync.rs`, `test_support.rs` (no `Cargo.toml` change) | about 150 plus tests |
| 56.5f-1 | Sign-in: device flow in the task slot (`Op::SignIn`), `Setup::Code`, cancel, token saved delete-then-write (O4), link check shared with `load` | `setup.rs` (NEW), `setup/tests.rs` (NEW), `runtime.rs`, `keychain.rs`, `test_support.rs` | ~150 plus tests |
| 56.5f-2 | `finish_setup` (find), `choose`, `create` (empty payload, generation 1, state written last) | `setup.rs`, `runtime.rs`, `test_support.rs`, `Cargo.toml` (`uuid` v4, O6) | ~120 plus tests |
| 56.5f-3 | `join` (new link and passphrase re-entry), `unlink` ("Set up again", D12/D19) | `setup.rs`, `runtime.rs`, `test_support.rs` | ~100 plus tests |

Settings struct: `ZenithSyncSettingsContent` in `crates/settings_content/src/zenith.rs` (fork file).

`#[gpui::test]` rows (spread over the chunks above):

| Input | Expected |
|---|---|
| sync off, edit `settings.json` | 0 HTTP calls |
| on, 3 edits within 2 s, debounce 5 | exactly 1 run, 5 s after the last edit |
| startup with stored gist + key | 1 run |
| pull writes `keymap.json` | watcher event, no request |
| `Sync now` during a run | exactly 1 more run after it ends |
| pulled change in exec class, no answer yet | file not written; status `NeedsYou` |
| network error | status `Failed`, no retry until next trigger |
| status item | hidden when off; tooltip strings exact: `"Settings synced 12:04"`, `"Settings sync needs you: resolve a sync conflict"` |

#### 56.5b-1 test rows

Planned by lead-engineer (Opus) 2026-12-15 from code at `6eb4f33155`. Scope: status model, `Entity<SettingsSync>`, startup load. No sync run, no watcher, no UI, no `zenith::init` call (D13).

Builds on (code at `6eb4f33155`):
- `keychain.rs`: `Keychain` :42, `SystemKeychain` :49, `KEYCHAIN_TIMEOUT` 120 s :19 via `timed` :75 (a timeout becomes `Timeout`, never retried inside), `load_github_token` :153, `load_sync_key` :193, `delete_github_token` :171 (reads before deleting), `GITHUB_ENTRY` :21, `key_entry` :67. 56.5b-1 never shows `SIGNED_OUT_TEXT` :24.
- `github.rs`: `Transport::new` :244 (one per process; rate gate :212-233 on the executor clock), `GithubClient::connect` :359 (`GET /user`; 401 → `Unauthorized` :285; 403/429 → `RateLimited { retry_after }` :287-291; transport error or 30 s timeout → `Network`). `rate_wait` reads `SystemTime::now()` for `x-ratelimit-reset` (:288), so the rows use `retry-after` only.
- `state.rs`: `SyncState` :73, `load(fs, dir)` :113 (`Ok(None)` when absent), `StateError::{Invalid, TooLarge, Fs}` :24. `backup.rs`: `PrivateFs` :31, `FsError` :20. `private_fs.rs`: `DiskPrivateFs::new` :40 (blocks; background thread only).
- `sync_settings.rs`: `SyncSettings.enabled` :20; register/toggle as in `sync_settings/tests.rs:54-73`. `engine.rs`: nothing called; the loaded `SyncState` stays in the entity for 56.5c-2.
- gpui: `App::http_client` `gpui/src/app.rs:2347`, `set_global` :2848, `Context::observe_global` `gpui/src/app/context.rs:163` (in-tree use `zenith_ide_server/src/server.rs:763`); `paths::data_dir` `paths/src/paths.rs:144`.

Files: NEW `src/status.rs` + `src/status/tests.rs`, `src/runtime.rs` + `src/runtime/tests.rs`, `src/test_support.rs` (`#[cfg(test)]`). EDIT `src/zenith_settings_sync.rs` (`mod` lines, `pub use`), `Cargo.toml` (`paths.workspace = true`; already in root `Cargo.toml:483`). No other dependency, no upstream line. Not touched: `keychain.rs`, `github.rs` (56.5b-2), `crates/zenith` (D13).

Design the rows pin:
- `Deps { http: Arc<dyn HttpClient>, keychain: Arc<dyn Keychain>, state_fs: Arc<dyn PrivateFs + Send + Sync>, state_dir: PathBuf, clock: Arc<dyn WallClock> }`. `Deps::system(cx)` = `cx.http_client()`, `SystemKeychain`, `DiskPrivateFs::new(paths::data_dir().join("settings_sync"))`, `SystemWallClock`.
- `init_with(deps, cx)` sets `GlobalSettingsSync(Entity<SettingsSync>)` once; a second call does nothing. The entity owns one `Arc<Transport>` for every load.
- Load order: state (background thread), token, `connect`, key. The key is read only when the state has both `gist_id` and `sync_id`. One `Task` slot, dropped on disable.
- `retry(cx)` reruns the whole load (state included) and does nothing while a load runs. No timer.
- The settings watch compares the old and new `enabled` only.
- Outcomes: state `Invalid`/`TooLarge` → NeedsYou StateDamaged (file untouched, token kept, only 56.5f "Set up again" clears it); state `Fs` error → Failed StateUnreadable. Token `None`/`BadEntry` → NeedsYou SignIn (entry kept). Keychain `Timeout` → NeedsYou KeychainNoAnswer; `Failed` → Failed Keychain. `Unauthorized` → `delete_github_token`, key kept, SignInAgain. `Network` → Failed Network. `RateLimited` → RateLimited until local now + `retry_after`, rounded up to the minute. Other `GithubError` → Failed Unexpected. No gist link → NeedsYou FinishSetup. Key `None`/`BadEntry` → NeedsYou Passphrase.

Fixtures: `SYNC_ID` = `0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0`. STATE = `{"gist_id":"aa5a315d61ae9438b18d","sync_id":"<SYNC_ID>","login":"octo-cat","generation_seen":3}`. Token `gho_SECRET` (test placeholder) under account `octo-cat`; key `[7u8; 32]`. `GET /user` answers 200 `{"login":"octo-cat"}` unless the row says otherwise. Wall clock 2026-12-15 12:29:00 local. Event log: S = `read state.json`, T = `read zenith-settings-sync:github`, U = `GET https://api.github.com/user`, K = `read zenith-settings-sync:key:<SYNC_ID>`, D = `delete zenith-settings-sync:github`.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 | `status_tooltips_are_exact` (`#[test]`) | every `Status` | Off → `None`; Syncing → `"Syncing settings…"`; Ready → `"Settings sync is on"`; Synced 12:04 → `"Settings synced 12:04"`; NeedsYou SignIn → `"Settings sync needs you: sign in with GitHub"`; StateDamaged → `"Settings sync needs you: the sync state file is damaged"`; FinishSetup → `"Settings sync needs you: finish setting up sync"`; Passphrase → `"Settings sync needs you: enter your sync passphrase"`; KeychainNoAnswer → `"Settings sync needs you: the Keychain did not answer"`; SignInAgain → `"Settings sync needs you: sign in to GitHub again"`; Failed Network → `"Settings sync failed: could not reach GitHub"`; Unexpected → `"Settings sync failed: GitHub answered in an unexpected way"`; Keychain → `"Settings sync failed: the Keychain could not complete the request"`; StateUnreadable → `"Settings sync failed: could not read the sync state file"`; RateLimited 12:31 → `"Settings sync paused: GitHub rate limit, try again after 12:31"`; `label() == tooltip()` for each; none contains `Zed` |
| 2 | `rate_limit_time_rounds_up` (`#[test]`) | (local now, retry_after) | (12:29:00, 120 s) → `12:31`; (12:29:01, 120 s) → `12:32`; (23:59:30, 60 s) → `00:01`; (12:29:00, 3600 s) → `13:29` |
| 3 | `off_does_nothing` (gpui) | `enabled` false; STATE, token, key stored; `init_with` twice | log `[]`; 0 HTTP; tooltip `None`; one global entity (same `entity_id`) |
| 4 | `signed_out_needs_sign_in` (gpui) | enabled; no state.json; no token | log `[S, T]`; 0 HTTP; `"Settings sync needs you: sign in with GitHub"` |
| 5 | `startup_load_order` (gpui) | enabled; STATE, token, key | before parking `"Syncing settings…"`; after: log exactly `[S, T, U, K]`, 1 HTTP, `"Settings sync is on"`, login `octo-cat`, key in memory `[7u8; 32]`, `{:?}` of the entity state lacks `gho_SECRET` |
| 6 | `damaged_state_needs_you` (gpui) | state.json `{"gist_id":` and, separately, `{"gist_id":"aa5a315d61ae9438b18d","token":"x"}`; token stored | each: log `[S]`, 0 HTTP, `"Settings sync needs you: the sync state file is damaged"`, file bytes unchanged, token still stored; `retry` → log `[S, S]`, same tooltip, bytes unchanged |
| 7 | `no_gist_link_needs_setup` (gpui) | token; (a) no state.json, (b) state `{"gist_id":"aa5a315d61ae9438b18d"}` | log `[S, T, U]` (no K); `"Settings sync needs you: finish setting up sync"` |
| 8 | `missing_key_needs_passphrase` (gpui) | STATE, token, no key entry | log `[S, T, U, K]`; `"Settings sync needs you: enter your sync passphrase"` |
| 9 | `keychain_timeout_pauses` (gpui) | STATE; the token read never answers | at 119 s `"Syncing settings…"`; at 121 s `"Settings sync needs you: the Keychain did not answer"`; log `[S, T]` (no D); 0 HTTP; token still stored; no status text contains `Signed out` |
| 10 | `retry_after_timeout_rereads_once` (gpui) | row 9, then the token read answers; `retry` called twice without parking | log `[S, T, S, T, U, K]`; `"Settings sync is on"` |
| 11 | `unauthorized_on_connect` (gpui) | STATE, token, key; `GET /user` 401 | log `[S, T, U, T, D]` (no K); 1 HTTP; `"Settings sync needs you: sign in to GitHub again"`; token entry gone; key entry still `[7u8; 32]` |
| 12 | `network_error_on_connect` (gpui) | STATE, token, key; HTTP client returns `Err` ("down") | `"Settings sync failed: could not reach GitHub"`; log `[S, T, U]`; token kept; after `advance_clock(600 s)` still 1 HTTP, same log; no status text contains `down` or `gho_SECRET` |
| 13 | `rate_limit_on_connect` (gpui) | STATE, token, key; first `GET /user` 429 `retry-after: 120`, then 200 | `"Settings sync paused: GitHub rate limit, try again after 12:31"`; `retry` at +60 s: still 1 HTTP, same tooltip; `retry` at +121 s: 2 HTTP, `"Settings sync is on"` |
| 14 | `enable_disable_watch` (gpui) | off → enable → `debounce_seconds` 5 → 10 → disable → token read hangs, enable → disable → `advance_clock(121 s)` | off: log `[]`; enable: `[S, T, U, K]`, Ready; debounce change: log unchanged; disable: tooltip `None`, key and client dropped from memory, no D, both Keychain entries still stored; hang + enable: log gains `[S, T]`; disable, then 121 s: tooltip stays `None` (task dropped; no NeedsYou) |

Sabotage cases (show each red, then restore):

| Break | Red row |
|---|---|
| read the key before `connect` | 5, 11 |
| skip `delete_github_token` on 401, or also call `delete_sync_key` | 11 |
| ignore `enabled` at startup | 3 |
| treat `StateError::Invalid` as no state (`Ok(None)`) | 6 |
| retry `connect` on a 30 s timer after `Network` | 12 |
| map a Keychain `Timeout` to signed out, or delete the token | 9 |
| build a new `Transport` for each load | 13 |

Seams that exist: the `Keychain` trait, `FakeHttpClient`, the executor clock (`advance_clock`, `keychain.rs:328`), `Transport::new`, `PrivateFs`. Seams to add: `WallClock` trait + `SystemWallClock` in `runtime.rs` (*verify* chrono `Local` builds here; `journal.rs:68` relies on it); in `test_support.rs`: `FakeKeychain` (copy of `keychain.rs:255-319` plus the event log and a one-shot "hang next read"), `MemStateFs` (Mutex-based `PrivateFs`; `MemFs` uses `RefCell` and cannot cross threads), `FakeWallClock` (start time plus executor elapsed time), and an HTTP tap logging `GET <url>` and counting requests.

Gate: the §7 preamble, plus `rg -n 'log::' crates/zenith_settings_sync/src/runtime.rs crates/zenith_settings_sync/src/status.rs` must print nothing. Reviewers: security-engineer + Opus (T2), and performance-engineer (state read and Keychain stay off the main thread).

Open points, decided by the owner 2026-12-15 as D14-D17 (recommendations accepted): (1) strings not in the plan: "Settings sync is on", "…needs you: finish setting up sync", "…enter your sync passphrase", "…the Keychain did not answer" (the 56.5 brief had "The Keychain did not answer. Sync is paused."); (2) rate-limit text: §5.2 says "retrying after 12:31", rows use "try again after" because nothing retries on its own, so §5.2 changes to match; (3) a token entry in the wrong format (`BadEntry`) maps to "sign in with GitHub" and the entry is kept; (4) "Retry" restarts the whole load, state included. Known mismatch (settled by D17, 56.5b-2 row 1): `state.rs:39` `is_login` (≤39 chars, no `_`) vs `github.rs:184` `valid_login` (≤64, `_` allowed), matters at the 56.5b-2 rename.

#### 56.5b-2 test rows

Planned by lead-engineer (Opus) 2026-12-15 from code at `961c5054dd`. Scope: one login rule (D17), account identity, sign-out, 401. No sync run, no UI, no `zenith::init` (D13). No new dependency (SHA-256 via `ring::digest`, as `state.rs:7`), no upstream line. Status: PLAN, owner points decided 2026-12-15 as D18-D22.

Builds on (code at `961c5054dd`):
- `keychain.rs`: `SIGNED_OUT_TEXT` :24; `delete_entry` :115 reads, then deletes whatever is stored; `save_github_token` :134; `load_github_token` :153 checks the account only with `valid_login` :164; `delete_github_token` :171; `delete_sync_key` :217. Tests: `GithubClient` literal :248, `octo-cat_1` :336/:342/:349, bad logins :498.
- `github.rs`: `MAX_LOGIN_CHARS` 64 :50, `GithubToken` :112, `valid_login` :184 (≤64, `_` allowed), `GithubClient` :345, `User { login }` :351, `connect` :359 (login check :367). Tests: `octo-cat_1` :856/:863, bad logins :867.
- `state.rs`: `is_login` :39 (≤39, no `_`), used only at :105; `SyncState` :73. `gist.rs` T4 compares `o.login == self.login` (:127, :206, :245), both read fresh from GitHub, so a rename passes. Test literals :384, :809.
- `runtime.rs`: `Session` :74, `retry` :132, disable drops the load :157, `start_load` :164, `load` :203 throws the token's account away (`_login` :227), `sign_in_again` :266 deletes without checking :268. `status.rs`: `NeedsYou::SignInAgain` :35, text :73 (kept).
- GitHub docs (checked 2026-12-15): `GET /user` `id` is required (int64). Usernames are letters, digits and `-`, at most 39 characters. Managed users get `name_shortcode` and "cannot create gists".

Design the rows pin:
- **D17, one rule.** `valid_login` = 1..=39 bytes of `[A-Za-z0-9-]` (`MAX_LOGIN_CHARS` 39). `is_login` is removed; `state.rs:105` calls `crate::github::valid_login`.
- **Identity is the numeric user id, not the login** (a rename cannot be told from a different account by login alone, and a freed login can be claimed by someone else). `User { login, id: u64 }`: a missing or non-integer `id` is `Malformed`. `GithubClient.user_id` added. `SyncState.user_id: Option<u64>` (§4.5); `from_bytes` refuses a state with `gist_id` + `sync_id` but no `user_id` (`Invalid`); 56.5f writes it when linking.
- After `connect`, with a full link: same id, new login = rename (in-memory `state.login` takes the new login, then K; `state.json` changes only at the next state save, 56.5c-2). Other id = `NeedsYou::OtherAccount`: no K, nothing deleted (token, key, `state.json`), the client stays in memory so `login()` names who is signed in, key `None`. The Keychain account label is never used to decide identity and is not rewritten here.
- **401.** `TokenFingerprint([u8;32])` = SHA-256 of the token bytes, `Debug` prints `***`, taken before `connect` moves the token. `delete_github_token_if(keychain, fp, cx) -> Task<Result<bool, KeychainError>>` deletes only when SHA-256(stored bytes) == fp; `delete_entry` becomes `delete_entry_if`, other callers pass always-true. On load, deleted or not ⇒ SignInAgain. `token_rejected(fp, cx)` (`pub(crate)`; the 56.5c-2 run calls it on `Unauthorized`) does nothing unless fp is the session client's; otherwise drops client and key from memory at once, then calls `delete_github_token_if`. The key entry and the state are never touched.
- **`sign_out(cx)`** (`pub`, works whether sync is on or off): at once drops a running load, the client and the key; then `delete_github_token` (no check: the user asked), read `state.json`, `delete_sync_key(sync_id)`. A failing step stops the rest; status from `keychain_status`, no notice; `retry` repeats a failed sign-out. Success: `notice()` = `SIGNED_OUT_TEXT`; status SignIn, or Off while disabled. Damaged or unreadable state: token deleted, key step skipped, no notice, status DAMAGED / UNREADABLE. The status does not change while it runs.
- **One task slot:** `task` + `busy: Option<Op>` (`Load`, `SignOut`, `Rejected`). Disable drops only `Load`. `retry`, enable and `token_rejected` do nothing while busy. Enable during a sign-out only sets the end status.
- **New texts:** OTHER = `"Settings sync needs you: this Mac syncs with a different GitHub account"`; `SIGNED_OUT_TEXT` = `"Signed out. Zenith removed the GitHub token and the sync key from this Mac's Keychain. To revoke the token on GitHub too, remove Zenith at github.com/settings/applications."`

Fixtures: the 56.5b-1 ones, with STATE + `"user_id":583231` and the default `GET /user` body `{"login":"octo-cat","id":583231}`. FP(x) = fingerprint of token x; `gho_NEWER` and `gho_OTHER` are test placeholders. Events S, T, U, K, D as in 56.5b-1, plus X = `delete zenith-settings-sync:key:<SYNC_ID>`. READY = after `[S, T, U, K]`, `"Settings sync is on"`. 56.5b-1 row 11 (`[S, T, U, T, D]`) must stay green without edits.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 | `login_rule_is_one` (`#[test]`) | `valid_login(L)` and `SyncState::from_bytes({"login":L})` | both accept `octo-cat`, `a`, 39×`a`, `-a`; both refuse `""`, 40×`a`, `octo_cat`, `mona-cat_octo`, `a b`, `a/b`, `é`, `octo-cat\n` |
| 2 | `login_rule_at_every_door` (gpui) | `connect` answered `{"login":"octo_cat","id":1}`; token stored under account `octo_cat`; save for client login 40×`a` | `Err(Malformed)`; `load_github_token` `Err(BadEntry)`, entry kept; `Err(BadLogin)`, no write event |
| 3 | `account_texts_are_exact` (`#[test]`, extends 56.5b-1 row 1) | `NeedsYou::OtherAccount`; `SIGNED_OUT_TEXT` | tooltip == OTHER, `label() == tooltip()`; the text equals the string above; neither contains `Zed` |
| 4 | `rename_keeps_the_link` (gpui) | STATE, token (account `octo-cat`), key; `/user` `{"login":"octo-kat","id":583231}` | log `[S, T, U, K]`; READY; `login()` `octo-kat`; linked login in memory `octo-kat`; `state.json` bytes unchanged; token account still `octo-cat`; no write event; key `[7u8; 32]` |
| 5 | `other_account_stops_before_the_key` (gpui) | as 4; `/user` `{"login":"mallory","id":999}` | log `[S, T, U]` (no K, no D); OTHER; `key()` `None`; token, key entry and `state.json` unchanged; `login()` `mallory` |
| 6 | `reclaimed_login_is_another_account` (gpui) | as 4; `/user` `{"login":"octo-cat","id":999}` | same as row 5, `login()` `octo-cat` |
| 7 | `full_link_needs_an_owner_id` (`#[test]` + gpui) | the 56.5b-1 STATE (no `user_id`); `{"user_id":-1}`; `{"gist_id":"aa5a315d61ae9438b18d"}` | `Err(Invalid)`, at runtime log `[S]`, DAMAGED, bytes unchanged; `Err(Invalid)`; `Ok` (FinishSetup path unchanged) |
| 8 | `github_without_an_id_is_unexpected` (gpui) | `/user` `{"login":"octo-cat"}`, then `{"login":"octo-cat","id":"583231"}` | each: log `[S, T, U]`, `"Settings sync failed: GitHub answered in an unexpected way"`, token kept, no K |
| 9 | `delete_if_matches_only` (gpui, keychain) | FP(`gho_SECRET`) against stored `gho_SECRET` / `gho_NEWER` / bytes `[0xff]` / nothing / read hangs | `Ok(true)`, entry gone / `Ok(false)` kept / `Ok(false)` kept / `Ok(false)` / at 121 s `Err(Timeout)`, entry kept |
| 10 | `rejected_in_session_keeps_the_key` (gpui) | READY; `token_rejected(session fp)` | before parking: no client, `key()` `None`; after: log `[S, T, U, K, T, D]`; `"Settings sync needs you: sign in to GitHub again"`; token gone; key entry `[7u8; 32]`; state bytes unchanged; 1 HTTP |
| 11 | `stale_rejections_delete_nothing` (gpui) | READY; (a) `token_rejected(FP(gho_OTHER))`; (b) store `gho_NEWER` under `octo-cat`, `token_rejected(session fp)`, then `retry` | (a) log unchanged, READY, client kept; (b) log gains `[T]` only, `gho_NEWER` kept, `"Settings sync needs you: sign in to GitHub again"`; retry gains `[S, T, U, K]`, READY, 2 HTTP |
| 12 | `sign_out_token_then_key` (gpui) | READY; `sign_out` | before parking: no client, no key; after: log `[S, T, U, K, T, D, S, K, X]`; both entries gone; `"Settings sync needs you: sign in with GitHub"`; `notice()` == `SIGNED_OUT_TEXT`; `state.json` unchanged; 1 HTTP |
| 13 | `sign_out_stops_at_a_token_failure` (gpui) | READY; `fail_next_read`; `sign_out`; then `retry` | log `[S, T, U, K, T]`; `"Settings sync failed: the Keychain could not complete the request"`; both entries kept; notice `None`; retry gains `[T, D, S, K, X]`, `SIGNED_OUT_TEXT` |
| 14 | `sign_out_key_step_times_out` (gpui) | READY; `hang_read_of(K entry)`; `sign_out`; at +60 s `retry` and `token_rejected`; +121 s; `retry` | at 60 s log unchanged; at 121 s `"Settings sync needs you: the Keychain did not answer"`, log `[S, T, U, K, T, D, S, K]` (no X), token gone, key kept; retry gains `[T, S, K, X]`, `SIGNED_OUT_TEXT`, key gone |
| 15 | `sign_out_beats_load_and_disable` (gpui) | STATE, token, key; `hang_next_read`; start, park at the hung T; `sign_out`; disable before parking; +121 s | log `[S, T, T, D, S, K, X]`; 0 HTTP; tooltip `None`; `SIGNED_OUT_TEXT`; both entries gone; no NeedsYou after 121 s |
| 16 | `sign_out_with_damaged_state` (gpui) | state `{"gist_id":`, token, key; `sign_out` | load `[S]`, DAMAGED; then gains `[T, D, S]`; token gone, key entry kept; notice `None`; still DAMAGED |

Sabotage cases (show each red, then restore):

| Break | Red row |
|---|---|
| allow `_` or 64 characters in `valid_login`, or keep `is_login` | 1, 2 |
| compare logins instead of ids, or read K before the account check | 4, 5, 6 |
| accept a full link without `user_id` | 7 |
| default a missing `id` to 0 or make it `Option` | 8 |
| delete on a 401 without the fingerprint check (load or session) | 9, 11 |
| delete the key on a session 401 | 10 |
| key before token in `sign_out`, or continue after the token step fails | 13, 12 |
| disable drops the sign-out task | 15 |

Seams to add, in `test_support.rs`: `X`; `FakeKeychain::hang_read_of(entry)` (one-shot, by entry name); `Answer::user(&'static str)` (a 200 with that body). In `runtime.rs`: `#[cfg(test)]` `linked_login()` and `session_fingerprint()`, plus `pub notice()`. Reuse `World`, `FakeKeychain`, `MemStateFs`, `HttpTap`, `FakeWallClock`.

Existing tests that change (owner point 1): `test_support.rs:29` STATE and `:278` (default `GET /user` body); `state/tests.rs:7-15` `state()` gains `user_id`; `keychain.rs:336/:342/:349` and `github.rs:856/:863` `octo-cat_1` → `octo-cat1` (D17); `GithubClient` literals `keychain.rs:248`, `gist.rs:384`, `gist.rs:809` gain `user_id`; the bad-login lists at `keychain.rs:498` and `github.rs:867` gain 40×`a` and `octo_cat`.

Gate: the §7 preamble, plus `rg -n 'log::' crates/zenith_settings_sync/src/{runtime,status,keychain}.rs` must print nothing. Reviewers: security-engineer + Opus (T2).

Risks: the Keychain has no compare-and-delete, so read, compare, delete is atomic only inside this process (a second process writing in between loses its token, never leaks); a sign-out with a damaged state leaves the key of an unknown sync id behind; managed users fail at `connect` with the generic "unexpected" text; unknown whether any legacy GitHub login is longer than 39 characters (docs say 39).

Owner points (decided yes to all, D18-D22): (1) changing the existing tests listed above (assertions stay, fixtures change to what GitHub and 56.5f actually send); (2) a damaged-state sign-out shows no notice ("Set up again" in 56.5f covers it); (3) no status text while a sign-out runs; (4) the OTHER wording; (5) a rename is saved to `state.json` only at the next run. Doc fixes to apply with the decision: §7 row 56.5b-2 Files add `github.rs`, `state.rs`, `status.rs`, `test_support.rs`; §4.5 add `"user_id"`; §5.2 "token deleted" → "the rejected token deleted if still stored"; the 56.5b-1 "Known mismatch" sentence is settled by D17 row 1.

#### 56.5c-1 test rows

Planned by lead-engineer (Opus) 2026-12-16 from code at `43c2d03927`. Owner "go" 2026-12-16 accepted O1-O3 and the `ensure_within` deletion (all recommended). Scope: read the enabled local files, refuse symlinks and special files, cap size and count, find case clashes, then back up and atomically write or delete. No gpui, no run, no watcher, no status text, no new dependency, no upstream line (0/5).

Builds on: `private_fs.rs` `DiskPrivateFs::new` :40, `check_dirs` :65, `write_private` :122 (temp `O_NOFOLLOW`+`create_new` 0600, rename; non-regular target `InvalidInput`; missing parent `NotFound`), `list_dir` :165, `remove_dir_all` :178 (unlinks a file, never follows), `read_private` :198 (`O_NOFOLLOW|O_NONBLOCK`, max+1 bytes, `Ok(None)` when missing; symlink/FIFO/folder `InvalidInput`); `backup.rs` `next_stamp` :83, `backup_files` :98, `KEEP_RUNS` 20; `files.rs` `check_path` :41, `MAX_FILE_BYTES` :8, `MAX_FILES` :9; `sync_settings.rs` `syncs` :57; `engine.rs` `Redacted` :83, `Write.backup` :606; `payload.rs` :220 already refuses case-folded duplicates in one payload. Upstream `RealFs::atomic_write` (`fs.rs:1100-1108`) is also temp + rename, tempfile default 0600, so pulled-file mode matches.

Files: NEW `src/local_files.rs` + `local_files/tests.rs`, `src/apply.rs` + `apply/tests.rs` (`#[cfg(all(test, unix))]`). EDIT `zenith_settings_sync.rs` (2 `mod`, 2 `pub use`, crate doc), `engine.rs` (`pub(crate) fn Redacted::new(String)`), `private_fs.rs` (doc line), `test_support.rs` (`make_fifo` moves from `private_fs/tests.rs:254`). DELETE `files.rs` `ensure_within`, `PathError::OutsideConfigDir`, test `resolved_parent_must_stay_under_the_config_dir` (`files/tests.rs:99-117`). `runtime.rs` untouched (c-2).

Design the rows pin:
- `pub fn config_root(config_dir: &Path) -> Result<PathBuf, FsError>`: `std::fs::canonicalize`, must be a folder (else `InvalidInput`). A linked config folder is allowed; below it nothing may be a link.
- `pub fn read_local(fs: &dyn PrivateFs, root: &Path, settings: &SyncSettings) -> Result<LocalFiles, TooManyFiles>`: reads `settings.json`, `keymap.json`, lists `snippets/` and `themes/`, only for kinds where `syncs(kind)`; never templates. A listed name joins its folder and must pass `check_path`, else ignored. Counts candidates before reading: more than `MAX_FILES` gives `Err(TooManyFiles)`. A missing folder (`NotFound`) is empty; any other list error puts that kind in `skipped_folders`.
- `pub(crate) fn read_one(fs, root, path) -> Result<Option<Redacted>, LocalSkip>`: `read_private(.., MAX_FILE_BYTES)`; over the cap `TooLarge`; invalid UTF-8 `NotUtf8`; read error `Unreadable(FsError)`. `apply` reuses it.
- `pub struct LocalFiles { pub files: BTreeMap<String, LocalFile>, pub skipped_folders: Vec<(FileKind, FsError)> }`; `pub enum LocalFile { Text(Redacted), Skipped(LocalSkip) }` (a skipped file is present in `files`, never absent); `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] pub enum LocalSkip { TooLarge, NotUtf8, Unreadable(FsError) }`; `pub struct TooManyFiles;` (thiserror, "Too many files to sync").
- `pub fn case_clashes<'a>(paths: impl IntoIterator<Item = &'a str>) -> BTreeSet<String>`: every spelling whose `to_ascii_lowercase` is shared with a different spelling (paths are ASCII after `check_path`).
- `apply.rs`: `pub enum LocalOp<'a> { Write(&'a Redacted), Delete, BackupOnly }`; `pub struct LocalChange<'a> { path: &'a str, expected: Option<&'a Redacted>, op: LocalOp<'a> }` (`expected` = what `read_local` read this run, `None` = absent); `pub struct Applied { backup_dir: Option<PathBuf>, done: Vec<String>, changed: Vec<String> }`; `pub enum ApplyError { Path(PathError), Backup(BackupError), Write { path: String, done: Vec<String>, error: FsError } }` (Display shows only paths that passed `check_path` and `ErrorKind`s).
- `pub fn apply_local(config: &dyn PrivateFs, config_root: &Path, backups: &dyn PrivateFs, backups_root: &Path, now: DateTime<Utc>, changes: &[LocalChange<'_>]) -> Result<Applied, ApplyError>`, in this order: (1) `check_path` on every change, any failure `Err(Path)` before anything is touched; (2) `read_one` each path again, a result different from `expected` (a skip counts as different) goes to `changed` and is left alone; (3) one backup run holding the current bytes of every kept change whose file exists: `existing = backups.list_dir(backups_root)` (`NotFound` = empty), `next_stamp(now, &existing)` (`None` → `BackupError::BadStamp`), `backup_files`; failure is `Err(Backup)` and nothing is written; (4) kept changes in order: `Write` = `write_private`, on `FsError(NotFound)` `create_dir_private(parent)` then write once more (existing folders never chmod-ed); `Delete` = `remove_dir_all`; `BackupOnly` = nothing; first error `Err(Write { path, done, error })`.

Fixtures: T = `TempDir`. C = `canonicalize(T/config)` (real folder; T is under `/var` → `/private/var` on macOS), `cfs = DiskPrivateFs::new(C)`. S = `T/sync`, `sfs = DiskPrivateFs::new(S)`, BK = `S/backups`. ALL = `SyncSettings` with every kind true. NOW = `2026-12-16T10:00:00Z`, RUN = `BK/20261216T100000Z`. OLD = `{"theme":"A"}`, NEW = `{"theme":"B"}`, EDIT = `{"theme":"C"}`, X = `{"php":{}}`. OUT = `T/outside.json` holding `{"x":1}`. ELSE = `T/elsewhere/` (holds `x.json` `{}`). Mode = `st_mode & 0o777`.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 | `reads_enabled_kinds_only` (`#[test]`) | C has: `settings.json` `{"api_key":"sk-LOCAL"}`, `keymap.json` `[]`, `snippets/php.json` `{}`, `snippets/.DS_Store`, `snippets/a b!.json`, `snippets/notes.txt`, `themes/t.json` `{}`, `templates/x.php`. ALL with `keymap` and `themes` false | `Ok`. Keys exactly `[settings.json, snippets/php.json]`, each `Text` equal to the bytes on disk. `skipped_folders` empty. `{:?}` of the result lacks `sk-LOCAL` |
| 2 | `nothing_there_is_empty` (`#[test]`) | empty C (no files, no `snippets/`, no `themes/`), ALL | `Ok`, no keys, no skipped folders |
| 3 | `size_cap_is_exact` (`#[test]`) | `settings.json` of exactly 262 144 bytes; `keymap.json` of 262 145 bytes | `Text` (262 144 bytes) / `Skipped(TooLarge)` |
| 4 | `bad_text_is_skipped_not_absent` (`#[test]`) | `snippets/a.json` bytes `ff fe 7b 7d`; `snippets/b.json` `{}` | a: key present, `Skipped(NotUtf8)`. b: `Text("{}")` |
| 5 | `links_and_special_files_are_skipped` (`#[test]`) | `settings.json` → link to OUT; `snippets/in.json` → link to `C/snippets/real.json`; `snippets/real.json` `{}`; `snippets/f.json` a FIFO; `snippets/d.json/` a folder | settings, in, f, d: key present, `Skipped(Unreadable(FsError(InvalidInput)))`. real: `Text`. Returns without blocking (a hang = fail). OUT unchanged |
| 6 | `linked_folder_is_skipped_whole` (`#[test]`) | `C/snippets` → link to ELSE; `themes/t.json` `{}` | no `snippets/…` key; `skipped_folders == [(Snippet, FsError(InvalidInput))]`; `themes/t.json` `Text` |
| 7 | `config_root_resolves_a_linked_folder` (`#[test]`) | `T/link` → link to C, which has `settings.json` OLD; `config_root(T/link)`, `config_root(T/missing)`, `config_root(OUT)` | `Ok(C)` and `read_local` from it finds `settings.json` OLD / `Err(FsError(NotFound))` / `Err(FsError(InvalidInput))` |
| 8 | `file_count_is_capped` (`#[test]`) | `settings.json`, `keymap.json` and 298 snippets `snippets/sN.json`; then one more snippet | 300 keys, `Ok` / `Err(TooManyFiles)` |
| 9 | `case_clashes_cover_every_source` (`#[test]`, pure) | (a) `[settings.json, snippets/PHP.json, themes/a.json, snippets/php.json, snippets/php.json, themes/A.json]`; (b) `[snippets/php.json, snippets/php.json]` | (a) `{snippets/PHP.json, snippets/php.json, themes/A.json, themes/a.json}`; (b) `{}` (the same spelling twice is not a clash) |
| 10 | `write_backs_up_first` (`#[test]`) | `settings.json` OLD, mode 0644; `[Write settings.json, expected OLD, text NEW]` at NOW | `Ok`, `backup_dir == Some(RUN)`. `RUN/settings.json` == OLD, mode 0600; RUN mode 0700. `C/settings.json` == NEW, regular file, mode 0600. No `.settings.json.*.tmp` left in C. `done == [settings.json]`, `changed` empty |
| 11 | `new_file_makes_its_folder_without_backup` (`#[test]`) | no `C/snippets`; `[Write snippets/php.json, expected None, text "{}"]` | `Ok`, `backup_dir == None`, BK not created. `C/snippets/php.json` == `{}`. `C/snippets` mode 0700 |
| 12 | `changed_since_read_is_left_alone` (`#[test]`) | disk: `settings.json` EDIT, `snippets/new.json` `{"n":1}`, `keymap.json` `[]`. Changes: `[Write settings.json exp OLD → NEW, Write snippets/new.json exp None → "{}", Write keymap.json exp "[]" → "[{}]"]` | `changed == [settings.json, snippets/new.json]`, `done == [keymap.json]`. settings still EDIT; new.json still `{"n":1}`; keymap `[{}]`. RUN holds only `keymap.json` == `[]` |
| 13 | `delete_and_conflict_share_one_run` (`#[test]`) | BK holds 20 stamp folders, the newest `20261216T100000Z` (= NOW); `snippets/php.json` X; `keymap.json` `[]`. Changes: `[Delete snippets/php.json exp X, BackupOnly keymap.json exp "[]"]` | new run `20261216T100001Z` holds `snippets/php.json` == X and `keymap.json` == `[]`. `C/snippets/php.json` gone, `C/snippets` kept, keymap unchanged. 20 stamp folders left, the oldest gone. `done == [snippets/php.json, keymap.json]` |
| 14 | `never_through_a_link_or_out_of_bounds` (`#[test]`) | (a) `settings.json` → link to OUT; `[Write settings.json exp OUT's text → NEW]`. (b) `C/snippets` → link to ELSE; `[Write snippets/new.json exp None → "{}"]`. (c) `settings.json` OLD; `[Write settings.json exp OLD → NEW, Write ../outside.json exp None → "{}"]` | (a) `changed == [settings.json]`; OUT unchanged; the link is still a link; no backup run. (b) `changed == [snippets/new.json]`; ELSE has no `new.json`. (c) `Err(Path(NotAllowed))`; settings.json still OLD; BK not created |
| 15 | `backup_failure_writes_nothing` (`#[test]`) | BK → link to ELSE; `settings.json` OLD; `snippets/php.json` X. Changes: `[Write settings.json exp OLD → NEW, Delete snippets/php.json exp X]` | `Err(Backup(Fs(FsError(InvalidInput))))`. settings OLD; php.json still X; ELSE unchanged |
| 16 | `write_error_stops_and_names_done` (`#[test]`) | `settings.json` OLD; `C/snippets` exists, mode 0500. Changes: `[Write settings.json exp OLD → NEW, Write snippets/b.json exp None → "{}", Write keymap.json exp None → "[]"]` | `Err(Write { path: "snippets/b.json", done: [settings.json], error: FsError(PermissionDenied) })`. settings NEW; no `keymap.json`; `C/snippets` still 0500 (not chmod-ed). Restore 0700 before T drops. Skip the row when running as root (0500 does not stop root) |

Round-1 review fixes (built, 2026-12-16; nextest 400/400): row 10 runs through a wrapper `PrivateFs` that asserts the backup exists before the first write; `apply_local` refuses `FileKind::Template` (`Err(Path(NotAllowed))`, case in row 14(c)); `ApplyError::Write` carries `backup_dir: Option<PathBuf>` (row 16 asserts it); `read_local` first lists the root and returns `Err(LocalReadError::RootGone(FsError))` (new row 17 `a_root_that_is_gone_is_an_error_not_an_empty_folder`); `LocalReadError { TooManyFiles, RootGone(FsError) }` replaces the `TooManyFiles` struct. c-2 must show `RootGone` as "settings folder unavailable", not "too many files". Note: `create_dir_private` tightens the config root to 0700 when a pull creates a missing folder (O2); existing folders below it are never chmod-ed.

Sabotage cases (show each red, then restore with `cp` + `touch`):

| Break | Red row |
|---|---|
| `read_one` reads with `std::fs::read` (follows links) | 5, 14 |
| `>=` instead of `>` against `MAX_FILE_BYTES`, or drop the cap | 3 |
| leave a skipped file out of `files` (it looks absent) | 4, 5 |
| treat any folder list error as an empty folder | 6 |
| `case_clashes` compares the exact spelling | 9 |
| drop the `MAX_FILES` count | 8 |
| skip the expected-text compare in `apply_local` | 12 |
| write before the backup | 10, 15, 16 |
| ignore a backup error | 15 |
| drop the Template refusal / `backup_dir: None` / drop the root check | 14 / 16 / 17 |
| check paths per change instead of all first | 14 |

Seams: `make_fifo` moves to `test_support.rs` (`pub(crate)`); `Redacted::new` (`pub(crate)`). No gpui test and no fake fs: rows run on real temp folders, as `private_fs/tests.rs` does.

Contract for 56.5c-2 (rows go in that chunk):
1. These paths never reach `plan_run`, and their remote entry and state base are carried unchanged into the next payload and state: every path in `case_clashes(local ∪ remote ∪ state keys)`; every `LocalFile::Skipped` path; every path of a kind in `skipped_folders`; every path of a kind `syncs()` refuses. Otherwise the PATCH deletes them from the gist.
2. `expected` = the `Text` read this run.
3. A path in `changed` keeps its old base.
4. State is saved only when `apply_local` is `Ok` and the PATCH succeeded (or no PATCH was needed).
5. Every call blocks: `cx.background_spawn`.
6. `now` = `Utc::now()`.

Gate: the §7 preamble (nextest 384 → at least 399: 16 rows added, the `ensure_within` test removed). Also `rg -n 'log::' crates/zenith_settings_sync/src/local_files.rs crates/zenith_settings_sync/src/apply.rs` and `rg -n 'ensure_within' crates/zenith_settings_sync` must print nothing; `rg -n 'std::fs::' crates/zenith_settings_sync/src/local_files.rs crates/zenith_settings_sync/src/apply.rs` must print only `config_root`'s `canonicalize` and `metadata` lines. Reviewers: security-engineer + Opus (T2); performance review at c-2 (calls block).

Risks: c-2 treating a skipped or clashed path as absent loses it from the gist (contract above). The re-read → backup → write race is milliseconds and same-user only (as `private_fs.rs:9`). At most 300 × 256 KiB = 75 MiB held per run, on a background thread. Names that fail `check_path` are ignored without a message (showing them needs the 56.6 escaping). Delete reuses `remove_dir_all` on a just-checked regular file.

Owner points (decided yes to all, 2026-12-16): O1 linked files, linked `snippets/`/`themes/` folders are skipped every run with a status naming them (a linked whole config folder works). O2 pulled files 0600; a pull that creates a missing `snippets/`/`themes/` makes it 0700 via `create_dir_private`, which also tightens the config folder to 0700 once. O3 every spelling in a case-clash group is skipped until renamed or deleted; no automatic rename handling. Plus deleting `ensure_within`.

Doc fixes to apply with the build: §3 T9 "resolved target must stay under config_dir() after canonicalizing the parent" → "the config folder is canonicalised once per run; below it every folder must be a real folder and the file a regular file (`O_NOFOLLOW`, no link is followed)"; §2 "Atomic file write" → the crate uses `DiskPrivateFs::write_private` (temp + rename, 0600 like upstream's tempfile), not `Fs::atomic_write`; 56.2 "Built" note and 56.3 note on `ensure_within` are superseded by this chunk; crate doc line "touches neither the network, the disk nor the UI" in `zenith_settings_sync.rs`.

#### 56.5c-2 test rows

Planned by lead-engineer (Opus) 2026-12-16 from code at `76f129202d`. Owner "go" 2026-12-16 accepted O1-O4. Scope: one sync run, started by crate-private `SettingsSync::start_run` (56.5d adds triggers). No watcher, no UI, no `zenith::init` (D13), no upstream line (0/5). One crate dependency line: `sysinfo.workspace = true` (O1; `sysinfo` 0.39 is already a workspace dep and in the app). Not in this chunk: triggers/"run again once" (56.5d), status item and toasts (56.5e), resolve, exec approval, "Use it anyway" (56.6, so `exec_approved = &[]`, `accept_rollback = false`), extensions (56.7, list copied unchanged).

Builds on (code at `76f129202d`): `gist.rs` `fetch_gist` :149, `update_gist` :201 (consumes `CheckedGist`; fresh GET + envelope compare → `RemoteChanged` :214-222; PATCH :225); `github.rs` `GithubError` :70, `Transport::send` :287 (no retry; 30 s timeout → `Network`; 5xx → `Status`); `engine.rs` `plan_run` :255, `Generations` :204, `PlanOptions` :247, `FileAction` :129, `Redacted::new` :86; `payload.rs` `parse_payload` :129, `Payload::build` :149, `written_at` :246, `is_machine` :297; `envelope.rs` `Header` :105, `seal` :251, `open` :298, `Kdf.salt` :85 (base64, so a header helper is needed); `state.rs` `sha256_hex` :40, `FileBase::new` :56, `SyncState` :66, `save` :119; `local_files.rs` `config_root`, `read_local`, `LocalReadError`, `case_clashes`; `apply.rs` `LocalChange`, `apply_local`, `ApplyError`; `backup.rs` `next_stamp`; `runtime.rs` `Deps` :56, `Op` :80, `Session` :88, `token_rejected` :214, `start_load` :287, `load` :341; `status.rs` `NeedsYou` :33, `Failure` :44, `Status` (`Copy`) :52, `rate_limit_time` :105; `validators.rs` `validate_pulled` :21; `test_support.rs` `Answer` :195 (`body: &'static str`), `MemStateFs::list_dir` returns nothing :170, `World` :257. Verified APIs: `AsyncApp::background_spawn` (`gpui/src/app/async_context.rs:131`), `paths::config_dir` (`paths/src/paths.rs:122`), `sysinfo::System::host_name() -> Option<String>` (0.39.6).

Files: NEW `src/run.rs` + `src/run/tests.rs`. EDIT `runtime.rs` (`Op::Run`, `start_run`, `last_run()`, `Deps.config_dir`, `Deps.machine`, `WallClock::utc()` with `SystemWallClock` = `Utc::now()`, one `github_status(error, clock)` shared by `load` and the run; the 56.5b rows stay green with no edits), `status.rs` (13 texts), `envelope.rs` (`pub(crate) fn Envelope::header(&self) -> Result<Header, SyncError>`), `test_support.rs` (seams below), `zenith_settings_sync.rs` (`mod run`), `Cargo.toml` (one line).

Design the rows pin:
- `pub(crate) fn machine_tag(hostname: &str) -> String` = first 8 chars of `sha256_hex(hostname)`.
- `local_pass(&LocalInputs) -> Result<LocalPass, RunError>`: blocking, runs inside one `cx.background_spawn`. `LocalInputs` = config fs + root, backups fs + root (`state_dir/backups` on `state_fs`), `now`, machine, settings, key, state, remote envelope. Steps in order: (1) `open`, `parse_payload`; (2) `read_local`; (3) carried set (contract 1): `case_clashes(local ∪ remote ∪ state keys)`, every `LocalFile::Skipped` path, every path of a kind in `skipped_folders`, every path of a kind `syncs()` refuses (templates included); these never reach `plan_run`, are kept in `report.carried`, remote entry and base unchanged; (4) `plan_run` with `Generations { seen, remote: envelope.generation, accept_rollback: false }`, `validate = validate_pulled`; (5) next files = remote payload's files: `Push` sets, `DeleteRemote` removes, nothing else changes the map, extensions unchanged; (6) if next files differ from remote files: `Payload::build(written_at(now), machine, …)` then `seal(key, header with generation = next())`, BEFORE any local write (O3); (7) `apply_local`: `Write` → `LocalOp::Write`, `DeleteLocal` → `Delete`, `expected` = this run's `Text` (contract 2), an unresolved `Conflict` gets no op and no backup (O4); (8) working state: bases from `SetBase` and from each `done` Write/DeleteLocal; a path in `changed` keeps its old base (contract 3).
- Async `run`: at most 3 tries of `fetch_gist` → `local_pass` → `update_gist` (if a next envelope). `RemoteChanged`: retry from the fetch, from the working state (pull bases stay in memory only); after the 3rd `KeptChanging`. Unclear PATCH: on `Network` or `Status(500..=599)` from `update_gist`, one `fetch_gist`; if its envelope equals ours the PATCH landed (success); else return the original error.
- State save only after `local_pass` succeeded AND (PATCH succeeded OR nothing needed pushing) (contract 4); in `background_spawn`; always writes on success (D22). After a PATCH: bases for pushed files, `generation_seen` = written generation; with no PATCH `generation_seen` = `new_seen`.
- `start_run` does nothing unless enabled, not busy, session has state, key and client. Moves the client into the task; the end handler puts it back; on `Unauthorized` puts it back then `token_rejected(fp)`. Status while running: Syncing. End status: any `Conflict` → CONFLICT; else any `NeedsExecConfirm` → EXEC; else `Synced(local HH:MM)`. Disable drops a `Run` like a `Load`; an apply already started finishes, state is not saved, the next run settles it (L == R gives BaseOnly).
- `RunError` → status: `Network` → Failed Network; `RateLimited` → RateLimited; `NotFound` → GIST_GONE; `Envelope(UnsupportedFormat)` → UPDATE; other `GithubError` → Failed Unexpected; `open` Decrypt → Passphrase (key kept); `parse_payload` error → REMOTE_INVALID; Rollback → ROLLBACK; `config_root` error or `RootGone` → FOLDER (never "too many files"); `TooManyFiles` → TOO_MANY; `PayloadError::{TooLarge, FileTooLarge, TooManyFiles}` and `SyncError::{TooLarge, PayloadTooLarge}` → TOO_LARGE; `ApplyError::Backup` → BACKUP; `Write`/`Path` → LOCAL_WRITE; `KeptChanging` → KEPT_CHANGING; state save error → STATE_WRITE.
- `pub struct RunReport { plans: Vec<FilePlan>, carried: BTreeMap<String, Carry>, applied: Applied, pushed: bool }`; `Carry` = `{CaseClash, Unread(LocalSkip), FolderUnread, NotSynced}`; `SettingsSync::last_run()` returns it for 56.5e and 56.6.

New texts (O2): CONFLICT `"Settings sync needs you: resolve a sync conflict"`; EXEC `"Settings sync needs you: confirm settings that run commands"`; ROLLBACK `"Settings sync needs you: the settings on GitHub are older than this Mac's"`; UPDATE `"Settings sync needs you: update Zenith to sync"`; GIST_GONE `"Settings sync needs you: the sync gist was not found"`; TOO_MANY `"Settings sync needs you: more than 300 files to sync"`; FOLDER `"Settings sync failed: the settings folder is unavailable"`; REMOTE_INVALID `"Settings sync failed: the settings on GitHub are not valid"`; KEPT_CHANGING `"Settings sync failed: the settings on GitHub kept changing"`; BACKUP `"Settings sync failed: could not back up your settings"`; LOCAL_WRITE `"Settings sync failed: could not update your settings files"`; TOO_LARGE `"Settings sync failed: your settings are too large to sync"`; STATE_WRITE `"Settings sync failed: could not save the sync state file"`.

Fixtures: everything from 56.5b-2: STATE with `user_id`, READY = after `[S, T, U, K]`. `World.config` = TempDir; C = canonical `T/config`; `deps.config_dir` = C. `deps.machine` = `machine_tag("abc")`. Fake UTC = `2026-12-15T12:29:00Z` plus executor time. RUN = `/settings_sync/backups/20261215T122900Z`. G = `GET https://api.github.com/gists/aa5a315d61ae9438b18d`; P = `PATCH` of the same URL. `remote(files, gen)` = sealed with KEY, salt `[1;16]`, 600 000 iterations, SYNC_ID; payload `written_at "2026-12-15T10:00:00Z"`, machine `"00000000"`, extensions `["php"]`. OLD = `{"theme":"A"}`, NEW = `{"theme":"B"}`, EDIT = `{"theme":"C"}`, X = `{"php":{}}`. BASES(..) = STATE with those `files` bases (`FileBase::new`), `generation_seen` 3. "Payload" = the stored gist decrypted with KEY. "S" = sabotage-proven.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `pure_run_values_are_exact` (`#[test]`) | `machine_tag("abc")`, `machine_tag("")`; every new `Status` | `"ba7816bf"`, `"e3b0c442"`; `Payload::build` accepts both. Each text equals the list above, `label() == tooltip()`, none contains `Zed` |
| 2 S | `push_sends_stripped_local_and_bumps_generation` (gpui) | READY. BASES(settings.json OLD). Remote gen 3 `{settings.json: OLD}`. C/settings.json `{"theme":"B","api_key":"sk-LOCAL"}` | After READY the log gains `[G, G, P]`. Payload: settings.json parses to NEW and lacks `sk-LOCAL`; `written_at "2026-12-15T12:29:00Z"`; machine `"ba7816bf"`; extensions `["php"]`; envelope generation 4. state.json: `generation_seen` 4, settings.json base = pushed text. Local file unchanged. `"Settings synced 12:29"` |
| 3 S | `pull_backs_up_writes_and_skips_patch` (gpui) | BASES(settings.json OLD). Remote gen 5 `{settings.json: NEW}`. C/settings.json OLD | Log gains `[G]` only (no P). C/settings.json == NEW. `RUN/settings.json` == OLD. state.json: `generation_seen` 5, base = NEW. Synced |
| 4 S | `carried_paths_stay_in_gist_and_state` (gpui) | (a) `keymap` off. Local: settings.json NEW, `snippets/PHP.json` `{}`. Remote: settings.json OLD, keymap.json `[]`, `snippets/php.json` X, `templates/PHP Class.php` `x`. Bases for all four. (b) Local: settings.json NEW, `themes/t.json` bytes `ff fe 7b 7d`, `C/snippets` a link to `T/elsewhere`. Remote: settings.json OLD, `themes/t.json` `{"t":1}`, `snippets/a.json` `{}`. Bases for all three | P sent in both. Payload settings.json = NEW. Every other remote entry is byte-identical and still present (none deleted, no `snippets/PHP.json` added). Their bases unchanged in state.json. No file created in C (no keymap.json, no templates/). `T/elsewhere` unchanged. `carried`: (a) `{keymap.json: NotSynced, snippets/PHP.json: CaseClash, snippets/php.json: CaseClash, templates/PHP Class.php: NotSynced}`; (b) `{themes/t.json: Unread(NotUtf8), snippets/a.json: FolderUnread}` |
| 5 S | `changed_since_read_keeps_old_base` (`#[test]`, `local_pass`) | Real temp folders. A wrapper `PrivateFs` writes EDIT to settings.json on its 2nd read (apply's re-read). BASES(settings.json OLD, keymap.json `[]`). Remote `{settings.json: NEW, keymap.json: "[{}]"}`. Local OLD and `[]` | `applied.changed == [settings.json]`, `done == [keymap.json]`. settings.json still EDIT. Working base for settings.json = OLD; keymap.json base = `[{}]`. No next envelope (nothing to push) |
| 6 | `rename_is_saved_by_the_run` (gpui) | `/user` `{"login":"octo-kat","id":583231}`. Remote equals local | Log `[S, T, U, K, G]`. state.json `login` = `octo-kat`, `user_id` 583231 |
| 7 S | `remote_changed_retries_then_pushes` (gpui) | As row 2, plus remote `snippets/php.json` X with no local copy and no base. One other write queued (E2: same files, gen 4) | Log gains `[G, G, G, G, P]`. C/snippets/php.json written once. Payload generation 5 and holds php.json X. state.json: seen 5, bases for settings.json and php.json |
| 8 S | `remote_changed_three_times_saves_nothing` (gpui) | As row 7 with 6 other writes queued (gens 4..9) | Log gains `[G×6]`, 0 P, no 7th GET. KEPT_CHANGING. state.json bytes unchanged even though C/snippets/php.json was written (contract 4) |
| 9 S | `unclear_patch_that_landed_counts` (gpui) | As row 2. The next PATCH is stored, then the transport answers `Down` | Log gains `[G, G, P, G]`. state.json seen 4 with the new base. Synced. No text contains `down` |
| 10 S | `unclear_patch_that_did_not_land_fails` (gpui) | As row 2: (a) PATCH 502, not stored; (b) PATCH `Down`, not stored, and the check GET `Down`; (c) PATCH 422 | (a) `[G, G, P, G]`, Failed Unexpected. (b) `[G, G, P, G]`, Failed Network. (c) `[G, G, P]` (no check GET), Failed Unexpected. In each case state.json unchanged and the stored envelope is the old one |
| 11 S | `local_write_error_stops_before_patch` (gpui, skipped as root) | As row 2, plus remote `snippets/b.json` `{}` with no base. `C/snippets` mode 0500 | Log gains `[G]` (no P). LOCAL_WRITE. state.json unchanged. Restore mode 0700 |
| 12 S | `remote_refusals_write_nothing` (gpui) | (a) remote gen 2, seen 3; (b) sealed with `[9u8;32]`; (c) a sealed payload `{"x":1}`; (d) G 404; (e) envelope `format` 2 | (a) ROLLBACK. (b) `"Settings sync needs you: enter your sync passphrase"`, key entry kept. (c) REMOTE_INVALID. (d) GIST_GONE, no POST. (e) UPDATE. Each: log gains `[G]`, C and state.json unchanged, 0 P |
| 13 S | `github_errors_during_run` (gpui) | READY, then G answers: (a) 401; (b) 429 with `retry-after: 120`; (c) `Down`, then `advance_clock(600 s)` | (a) Log gains `[G, T, D]`; `"Settings sync needs you: sign in to GitHub again"`; key entry `[7u8; 32]`; no client. (b) `"Settings sync paused: GitHub rate limit, try again after 12:31"`. (c) Failed Network, still 1 G after 600 s. state.json unchanged in each |
| 14 S | `conflict_and_exec_wait_for_the_user` (gpui) | (a) BASES(settings.json OLD), local EDIT, remote NEW, plus local `snippets/a.json` `{}` absent on remote. (b) BASES(settings.json OLD), local OLD, remote `{"theme":"A","terminal":{"shell":{"program":"/bin/zsh"}}}` | (a) settings.json stays EDIT; no backup under `/settings_sync/backups/`; P sent; payload settings.json = NEW and `snippets/a.json` = `{}`; settings.json base still OLD; CONFLICT. (b) Local still OLD; `[G]` only; EXEC; base OLD |
| 15 S | `settings_folder_errors` (gpui) | (a) C removed after READY; (b) 301 files in `C/snippets` | (a) FOLDER, never TOO_MANY; `[G]`; 0 P. (b) TOO_MANY, `[G]`, 0 P. state.json unchanged in both |
| 16 S | `run_needs_a_ready_session_and_stops_on_disable` (gpui) | (a) No key stored, `start_run`. (b) READY, `start_run`, then disable before parking | (a) Log `[S, T, U, K]` only, 0 G, tooltip unchanged. (b) 0 G, tooltip `None`, state.json unchanged, `busy` cleared |

Sabotage cases (show each red, then restore with `cp` + `touch`):

| Break | Red row |
|---|---|
| last 8 hex, or uppercase, in `machine_tag` | 1, 2 |
| generation = remote (no +1), or extensions `[]` | 2 |
| PATCH even when nothing changed | 3, 6 |
| build the next files from planned paths only, or plan the carried paths | 4 |
| `expected` = `None`, or a changed path takes the new base | 5 |
| no in-memory pull bases on retry (row 7 writes twice) / no try cap | 7 / 8 |
| save state when `update_gist` fails | 8, 10 |
| treat `Down` as a plain failure / count any check GET as landed / check after a 4xx | 9 / 10a / 10c |
| PATCH after an apply error | 11 |
| apply before the rollback, decrypt or payload checks | 12 |
| `Unauthorized` not routed to `token_rejected`, or the key deleted | 13 |
| back up or write an unresolved conflict | 14 |
| `RootGone` mapped to TOO_MANY | 15 |
| disable does not drop a `Run` | 16 |

Seams in `test_support.rs`: `Answer::Respond.body: String` plus `Answer::json(String)`; `FakeGist` in `World` serving the gist URL when the queue is empty (GET returns `gist_doc(content)` with owner `octo-cat`, `public: false`, one file; PATCH stores `files.<GIST_FILE>.content`; `queue_other_writes(Vec<Envelope>)` applies one after each GET; `fault_next_patch(Answer, stored: bool)`); `remote(files, gen)`; `stored_payload()`; `World.config: TempDir`, `deps.config_dir`, `deps.machine`; `FakeWallClock::utc`; `G`, `P`; `MemStateFs::paths_under(prefix)`.

Gate: the §7 preamble; nextest 400 → at least 416. Also `rg -n 'log::' crates/zenith_settings_sync/src/run.rs` and `rg -n 'std::fs::' crates/zenith_settings_sync/src/run.rs` must print nothing; `cargo check -p zenith` (new dependency line). Reviewers: security-engineer + Opus (T2), and performance-engineer (contract 5: `local_pass`, `open`/`seal` and the state save run inside `background_spawn`; only network awaits are foreground).

Risks: a race of milliseconds between the fresh GET and the PATCH (gists have no conditional write, §9); a run that fails after `apply_local` leaves pulled files with no saved base, the next run settles it with BaseOnly (rows 7, 8); at most 8 requests per run; up to 3 × 75 MiB of reads per run on a background thread; a sign-out during a run replaces the task so the run is cancelled and its state not saved; if a pulled file's stripped text differs in bytes from the remote's stripped text, the next run pushes once more (UNKNOWN how often). UNKNOWN: whether `UserSettingsContent::parse_json` behaves the same on a gpui background thread as on the test thread (`validators.rs:53`; rows 3 and 14 exercise it); `MemStateFs::list_dir` returns nothing so two backup runs in the same second would overwrite each other (no row does that); no row checks a backup failure inside a run (`MemStateFs` writes cannot fail; 56.5c-1 row 15 covers `apply_local`).

Owner points (decided yes to all, 2026-12-16): O1 `sysinfo::System::host_name()` for the machine tag (rejected: `libc::gethostname` needs `unsafe`; the `gethostname` crate is a new direct dep). O2 the 13 texts above; the conflict text carries no file name so `Status` stays `Copy` and the 56.6 dialog lists files from `last_run()`; the §56.5 row "keymap.json conflict" changes to CONFLICT. O3 build and seal the next payload before any local write. O4 no backup run for an unresolved conflict (made when a resolution writes, 56.6).

Doc fixes to apply with the build: §5.2 step 5 as built (`update_gist` does a fresh GET and compare before the PATCH, then up to 3 tries, then one check GET after an unclear PATCH; `history` not used; "at most GET + PATCH + GET" → "at most 8 requests"); §5.2 conflict row "back up local" moves to resolution time (O4); §4.3 `machine` = first 8 hex of SHA-256 of `System::host_name()` (empty when none); §7 row 56.5c-2 Files add `runtime.rs`, `status.rs`, `envelope.rs`, `test_support.rs`, `Cargo.toml`, ~450 lines plus tests; §7 order: build and seal before apply (O3); 56.5c-1 contract item 4 "PATCH succeeded" also covers "no PATCH needed".

#### 56.5d test rows

Planned by lead-engineer (Opus) 2026-12-16 from code at `e773bc6820`. Owner "go" 2026-12-16 accepted O1-O5 below. Scope: one watcher on the settings folder, debounce, a startup run after the load, `sync_now`, one queued rerun, one rerun after a run's own writes, the echo check. No UI, no `zenith::init` (D13), no upstream line (0/5). One crate dependency line: `fs` (O1).

Builds on (code at `e773bc6820`):
- `fs`: `Fs: Send + Sync` `fs/src/fs.rs:104`; `Fs::watch(&self, path, latency) -> (Pin<Box<dyn Send + Stream<Item = Vec<PathEvent>>>>, Arc<dyn Watcher>)` `:194` (`RealFs` `:1339`, `FakeFs` `:3729`; `FakeFs` forces latency 0 and records the watched folder); `PathEvent { path, kind: Option<PathEventKind> }` `:92`; `PathEventKind::{Removed, Created, Changed, Rescan}` `:84`; `<dyn Fs>::global(cx)` `:310`; `FakeFs::emit_fs_event` `:3057`, `watched_paths()` `:3031` (live watchers only). `fs_watcher.rs:59-61`: a failed `add` only logs, the stream stays silent. Corrected 56.5d fix round 1: the fork's `FsWatcher::add` (`fs_watcher.rs:241-243`, `:594-683`) does not fail for a missing path: it polls until the path exists, then registers it and emits `Created` + `Rescan`. `arm_watcher` deliberately does not rely on that: it resolves the folder with `config_root` first and ends when that fails, so a folder that is missing at start waits for `Sync now` (row 11). OWNER-VISIBLE: an alternative is to watch the configured path even when missing and let the `Created` + `Rescan` event start a run (no `Sync now` needed); not built. `fs_watcher.rs:33-35`: native watches cover the whole subtree only on macOS and Windows. In-tree users: `settings/src/settings_file.rs:220` (config dir watch, Rescan), test `emit_fs_event` `:49`/`:57`; `zenith_scratches.rs:678` (keeps `_watcher` alive inside the task); `zenith_scratches/Cargo.toml:20,39`.
- `paths::config_dir` is created at launch (`zed/src/main.rs:2108-2110`).
- Crate: `github.rs` `RateGate` `:243`, `send` checks it before any HTTP call `:295` (a run while rate-limited sends no request); `runtime.rs` `start_run` `:191`, `run_finished` `:221`, `settings_changed` `:347`, `start_load` `:371`, "finished task stays in its slot" `:120`; `run.rs` `local_pass` `:200`, `RunDone` `:79`; `local_files.rs` `read_one` `:72`; `apply.rs` `Applied.done`/`changed` `:42`/`:44`; `state.rs` `sha256_hex` `:40`; `sync_settings.rs` `SyncSettings.debounce` (2..=300 s) and `syncs` `:57`; `files.rs` `check_path` `:38`; `test_support.rs` `Answer::user` `:246`, `queue_other_writes` `:494`.

Files: NEW `triggers.rs` + `triggers/tests.rs`. EDIT `runtime.rs` (fields, `sync_now`, watcher, debounce, queue, startup run; the module doc loses "no trigger calls it yet"), `run.rs` (`seen`), `test_support.rs` (seams), `zenith_settings_sync.rs` (`mod triggers`), `Cargo.toml` (`fs.workspace = true`; dev-dependency `fs = { workspace = true, features = ["test-support"] }`). About 250 lines plus tests.

Design the rows pin:
- `triggers.rs`: `WATCH_LATENCY` = 100 ms (as `settings_file.rs:220`). `pub(crate) enum Trigger { Change, Rescan, Startup, Now, AfterWrites }`; only `Change` goes through the echo check; two triggers in one slot: higher rank wins (Change 0; Rescan, Startup, AfterWrites 1; Now 2). `pub(crate) type Seen = BTreeMap<String, Option<String>>`: path → `sha256_hex` of its exact bytes; `None` = present but unreadable; missing key = no file. `synced_path(event: &Path, roots: &[&Path], settings) -> Option<String>`: strip the first matching root (canonical root and configured `config_dir`), join the rest with `/` (non-UTF-8 → `None`), accept only if `check_path` passes and `syncs(kind)`. `unchanged(fs: &dyn PrivateFs, root, paths: &BTreeSet<String>, seen: &Seen) -> bool` uses `read_one`: `(Ok(None), no key)` same; `(Ok(Some(t)), Some(Some(h)))` same only when hashes are equal; anything else changed; an empty set is `true`.
- `run.rs`: `LocalPass.seen` and `RunDone.seen: Seen` built after `apply_local`: each `Text` → its hash, each `Skipped` → `None`; each written file in `done` → hash of the text written; each deleted file in `done` loses its key; each path in `changed` → `None`. `seen` is never in `RunReport` and never printed.
- `runtime.rs`: `Deps.watch: Option<Arc<dyn Fs>>` (`Deps::system` sets `Some(<dyn Fs>::global(cx))`; `None` = no automatic run of any kind, O3). New fields `watcher`, `debounce: Option<Task<()>>`, `pending`, `queued: Option<Trigger>`, `dirty: BTreeSet<String>`, `seen: Option<Seen>`; no task clears its own slot. `stop_triggers` drops watcher and debounce and clears `pending`, `queued`, `dirty`, `seen`; called on disable, `start_load`, `sign_out`, `token_rejected`.
- Load and watcher: a load that ends Ready with `watch` or `queued` set → `start_run(max(queued, Startup))`; any other load end clears `queued`. `start_run` arms the watcher for `Startup` and `Now` (so a `Sync now` that waited in `queued` also re-arms; fix round 1). `arm_watcher` replaces the task; a background task runs `config_root` (error: task ends, no status change), then `fs.watch(&root, WATCH_LATENCY)`, holds `_watcher` (so the old watcher is dropped on the background executor too) and sends each batch to a foreground task that calls `on_events`. `on_events`: kind `Rescan` or a path equal to the root or `config_dir` → `pending` at least `Rescan`; a path passing `synced_path` → `dirty`, `pending` at least `Change`; if anything matched, the debounce is replaced with a timer of `SyncSettings.debounce` ending in `debounce_fired`. `debounce_fired` takes `pending`: busy with Load or Run → raise `queued`; busy with SignOut or Rejected → nothing; else `start_run(trigger)`.
- Runs: `start_run(trigger)` keeps the guard, clears `queued`, takes `dirty`, and folds a waiting `pending` into the trigger (the higher rank wins, so a `Change` that starts with a Rescan waiting runs as a Rescan, without the echo check, and reads every file) and drops its debounce; only a non-`Change` trigger reads every file by itself, so a Rescan event followed by `Sync now` gives one run, and a queued `Change` plus a waiting Rescan gives one full run (row 19). The state and key are cloned only after the echo check says a file changed. For `Change` with `seen` set, `unchanged` runs first on `background_spawn` (any error = changed); all unchanged → 0 requests, client returned, status untouched; else status Syncing and `run` starts. `run_finished(result, trigger)`: `Ok` → `seen = Some(done.seen)`; if `applied.done` is not empty, the trigger is not `AfterWrites` and `deps.watch` is set (without it nothing starts on its own, so the 56.5b/c rows stay as they were), raise `queued` to `AfterWrites` (O2). Other `Err` → `seen = None` (`Unauthorized` still to `token_rejected`). Then `queued.take()` starts the next run. `pub fn sync_now(cx)`: nothing while sync is off; busy with Load or Run → raise `queued` to `Now`; busy otherwise or session not Ready → nothing (O4); else `start_run(Now)` (which arms the watcher).
- Errors: no new error type; a failing watcher is silent, the run's status (FOLDER) reports the problem.

Fixtures: everything from 56.5c-2 (STATE, KEY, `remote(files, gen)`, BASES, OLD/NEW/EDIT/X, G, P, C, clock 12:29:00). W = `World::watched(cx).await`: a `FakeFs` with `insert_tree(C, {})` as `deps.watch`; it only produces events, files stay on the real disk. EV(p[, kind]) = `emit_fs_event(C/p, Some(kind))`, kind `Changed` unless named; writes go through `write_config` before the EV. READY+ = W, `store_everything`, enabled, parked; log `[S, T, U, K, G]`, status `"Settings synced 12:29"`, `watched_paths() == [C]`. Times count from READY+, debounce 5 s. SLOW(d): the next PATCH answers d later on the executor clock, then is stored. USER = `{"login":"octo-cat","id":583231}`. Merge texts: B0 `{"theme":"A","buffer_font_size":14}`, L0 `{"theme":"B","buffer_font_size":14}`, R0 `{"theme":"A","buffer_font_size":16}`, M0 `{"theme":"B","buffer_font_size":16}`. "S" = sabotage-proven row.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `event_paths_are_filtered` (`#[test]`) | roots [C, D], D = `T/link` → C; keymap off. Events: C/settings.json, D/settings.json, C/snippets/php.json, C/themes/t.json, C/keymap.json, C/.settings.json.a1b2.tmp, C/templates/a.php, C/tasks.json, C/snippets/x/y.json, C/snippets/.DS_Store, T/outside.json, C | `settings.json` (twice), `snippets/php.json`, `themes/t.json`. All others `None` |
| 2 S | `startup_runs_once_after_load` (gpui) | (a) READY+ setup with `sync_now` called before parking. (b) W, sync off. (c) W, STATE and token, no key. (d) plain `World`, everything stored | (a) Before parking: `"Syncing settings…"`. After: log `[S, T, U, K, G]` (one G), 2 HTTP, Synced 12:29, `watched_paths()==[C]`, `last_run()` is `Some`. (b) Log `[]`, nothing watched. (c) Log `[S, T, U, K]`, passphrase text, nothing watched. (d) Log `[S, T, U, K]`, `"Settings sync is on"` |
| 3 S | `edits_debounce_into_one_run` (gpui) | READY+ with BASES(settings.json OLD), remote gen 3 `{settings.json: OLD}`, local OLD. Writes with EV: NEW at 0 s, EDIT at 1 s, `{"theme":"D"}` at 2 s | At 6.9 s the log is unchanged. At 7.1 s it gains `[G, G, P]`. Payload settings.json is `{"theme":"D"}`, gen 4. Nothing more after +600 s |
| 4 S | `ignored_paths_never_run` (gpui) | READY+, then keymap off (`configure_with`). Write and EV: keymap.json, `.settings.json.a1b2.tmp`, `templates/a.php`, `tasks.json`, `snippets/x/y.json`. EV `T/outside.json` | After +60 s the log, HTTP count and status are unchanged |
| 5 S | `own_writes_echo_is_ignored` (gpui) | W, BASES(keymap.json `[]`), local `[]`, remote gen 5 `{keymap.json: "[{}]"}`, start. Then EV(keymap.json) with the file unchanged. Then write `[{},{}]` and EV | Start: log `[S, T, U, K, G, G]` (pull, then a rerun that pushes nothing); keymap is `[{}]`. Echo: no request after +60 s. Edit: after +5 s the log gains `[G, G, P]` and payload keymap.json is `[{},{}]` |
| 6 S | `auto_merge_pushes_in_the_rerun` (gpui) | W, BASES(settings.json B0), local L0, remote gen 5 `{settings.json: R0}`, start | Log `[S, T, U, K, G, G, G, P]`. Local file and payload both parse to M0. Gen 6; state base = the pushed text; `generation_seen` 6. Nothing more after +600 s. Synced |
| 7 S | `rerun_after_writes_is_capped` (gpui) | Row 6 plus `queue_other_writes([gen 6 {settings.json: {"theme":"A","buffer_font_size":18}}])`. After start: EV(settings.json) as an echo. After +600 s: `sync_now` | Start: log `[S, T, U, K, G, G]`; local parses to `{"theme":"B","buffer_font_size":18}`. The echo and the +600 s cause no request. `sync_now`: log gains `[G, G, P]`, payload is that text, gen 7 |
| 8 S | `triggers_during_a_run_queue_one_rerun` (gpui) | READY+ as in row 3, SLOW(10 s). Write NEW, `sync_now`. At 1 s write EDIT and EV. At 2 s `sync_now` twice | At 9 s the log has gained `[G, G, P]` and the status is `"Syncing settings…"`. At 10.1 s it has gained `[G, G, P, G, G, P]`. Payload EDIT, gen 5. Nothing more after +600 s |
| 9 S | `rate_limit_holds_every_trigger` (gpui) | W, everything stored. Queue `[Answer::user(USER), 429 retry-after: 120]`, start. At 10 s write NEW and EV. At 60 s `sync_now`. Advance to 660 s, then write EDIT and EV | Start: log `[S, T, U, K, G]`, `"Settings sync paused: GitHub rate limit, try again after 12:31"`. At 15 s and 60 s: still 2 HTTP, same text. At 660 s: still 2 HTTP. The edit: after +5 s the log gains `[G, G, P]`, `"Settings synced 12:40"` |
| 10 S | `disable_and_sign_out_stop_triggers` (gpui) | READY+. (a) Write NEW and EV; at 2 s disable; +60 s; EV again; +60 s. (b) Enable; after parking, write EDIT and EV; at 2 s `sign_out`; +60 s | (a) Tooltip `None`, nothing watched, no G. (b) Enable: log gains `[S, T, U, K, G, G, P]` and `watched_paths()==[C]`. Sign-out: nothing watched; after that the log gains only `[T, D, S, K, X]`; status is the sign-in text |
| 11 S | `missing_config_dir_waits_for_sync_now` (gpui) | W, C removed from disk, start. Then create C, write NEW, `sync_now`. Then write EDIT and EV | Start: log `[S, T, U, K, G]`, `"Settings sync failed: the settings folder is unavailable"`, nothing watched, C not created. `sync_now`: `watched_paths()==[C]`, log gains `[G, G, P]`, Synced. Edit: after +5 s the log gains `[G, G, P]` |
| 12 S | `rescan_and_root_events_always_run` (gpui) | READY+ with BASES, remote gen 3 and local all holding settings.json OLD and snippets/php.json X. (a) EV(settings.json, Rescan) with no change. (b) Remove C; send only EV(C, Removed) | (a) After +5 s the log gains `[G]`. (b) After +5 s the log gains `[G]`; status FOLDER; 0 P. The gist still holds both files; state.json bytes unchanged. Nothing more after +600 s |
| 13 S | `echo_check_is_exact` (`#[test]`, `unchanged`) | Temp C. seen = `{settings.json: h(OLD), keymap.json: h("[]"), snippets/a.json: None, themes/l.json: h(OLD)}`. Disk: settings.json OLD, no keymap.json, a.json `{}`, b.json `{}`, `themes/l.json` a link to a file holding OLD. Path sets: {settings.json}; {settings.json} after it becomes `OLD ` (trailing space); {keymap.json}; {snippets/a.json}; {snippets/c.json}; {snippets/b.json}; {themes/l.json}; {}; {settings.json, snippets/b.json} | `true, false, false, false, true, false, false, true, false` |
| 14 S | `a_failed_run_lets_the_next_change_run` (gpui) | READY+. Write settings.json `{}`, keymap.json `[]` and 299 `snippets/sN.json` `{}`; EV(snippets/s298.json). Then delete s298 and EV(snippets/s298.json, Removed) | First: after +5 s the log gains `[G]`, `"Settings sync needs you: more than 300 files to sync"`. Then: after +5 s it gains `[G, G, P]`, the payload holds 300 files, Synced |
| 15 S | `sync_now_runs_at_once` (gpui) | (a) READY+ with no change; `sync_now`; park without advancing the clock. (b) READY+, disable, `sync_now`. (c) W, STATE and token, no key, `sync_now` | (a) The log gains `[G]`, Synced. (b) No request, tooltip `None`. (c) Log stays `[S, T, U, K]`, passphrase text |
| 16 S | `folder_back_during_the_startup_run_is_watched` (gpui; fix round 1) | W, C removed, GET of the startup run slowed 10 s. During it: create C, write NEW, `sync_now` (queued). After 10 s; then write EDIT and EV | Nothing watched before. After 10 s the log gains `[G, P, G]` and `watched_paths()==[C]`; the edit gains `[G, G, P]`. Red when only `sync_now` (not the queued run) re-arms |
| 17 S | `a_run_answers_the_waiting_rescan` (gpui; fix round 1) | READY+; EV(settings.json, Rescan); at 1 s `sync_now` | Log gains `[G]` once, and nothing after +600 s. Red when a run keeps the waiting debounce |
| 18 S | `seen_after_tracks_writes_deletes_and_changes` (`#[test]`, run.rs; fix round 1) | read: settings.json, keymap.json, two snippets, one unreadable theme. Plans: write settings.json, delete keymap.json, write snippets/a.json. done = first two, changed = a.json | seen: settings.json = hash of the written text, keymap.json gone, a.json `None`, b.json read hash, theme `None` |
| 19 S | `a_queued_change_runs_as_the_rescan_that_joined_it` (gpui; fix round 2) | READY+ as row 3, `slow_next_patch(10 s)`. Write NEW + EV at 0 s (run A starts at 5 s, in its PATCH until 15 s). At 6 s EV(settings.json) without a write (its debounce fires at 11 s while busy: queued `Change`). At 12 s write keymap.json with no event, EV(settings.json, Rescan) | At 15 s A ends and the queued run starts as a Rescan: the log gains `[G, G, P]` after A's, keymap.json is in the payload; nothing more after +600 s. Red when a waiting Rescan is dropped at run start |

Sabotage cases (show each one red, then restore with `cp` + `touch`):

| Break | Red row |
|---|---|
| drop the `syncs(kind)` or the `check_path` filter | 1, 4 |
| no startup run, or arm/run before the key | 2 |
| no debounce restart, or no debounce | 3 |
| no echo check | 5 |
| echo hash taken from the read, not from the written text | 7 |
| no rerun after own writes / no cap on it | 6 / 7 |
| drop a trigger during a run (red only when both queue sites, `sync_now` and `debounce_fired`, drop it: with one left the debounce still queues a rerun) / count instead of one slot | 8 |
| a timer run when the rate limit ends | 9 |
| disable or sign-out keeps the watcher | 10 |
| `sync_now` does not re-arm | 11 |
| Rescan through the echo check / root event dropped | 12a / 12b |
| path-only echo, follow links, or treat "absent from seen" as same for a present file | 13 |
| keep `seen` after a failed run | 14 |
| `sync_now` through the echo check | 15a |

Seams in `test_support.rs`: `async fn World::watched(cx)` (adds `watch_fs: Arc<FakeFs>`, sets `deps.watch`, runs `insert_tree(C, {})`); `World::emit(rel, kind)`; `World::slow_next_patch(Duration)` (a `GistState.patch_delay` field, executor captured in `World::new`); `USER`. `World::new` keeps `watch: None`, so every 56.5b and 56.5c row stays unchanged.

Gate: the §7 preamble; nextest count = the 56.5c-2 count (417) + 15. `rg -n 'log::' crates/zenith_settings_sync/src/{triggers,runtime,run}.rs`, `rg -n 'std::fs::' crates/zenith_settings_sync/src/triggers.rs` and `rg -n 'dead_code' crates/zenith_settings_sync/src/runtime.rs` print nothing; `cargo check -p zenith`. Reviewers: security-engineer + Opus (T2), and performance-engineer (`on_events` filters on the main thread once per 100 ms batch; echo reads and `config_root` run in `background_spawn`).

Risks: Linux inotify watches one folder (`fs_watcher.rs:33-35`), so `snippets/` and `themes/` edits are not seen there (later: `Watcher::add` for those two). An edit between the startup run's read and the watcher arming is missed until the next change (milliseconds). In a NeedsYou state a run cannot fix (Passphrase, GistGone, UpdateZenith, Rollback, Conflict), each debounced change still costs one GET. A 2 s debounce with continuous saves can approach 5 000 req/h; the rate gate then holds. After the cap, a merged result waits for the next trigger (row 7). Two exits in `start_run`'s task leave `busy` set (the `(None, None)` start and a failed `this.update`); neither can be reached today (the start is `Some` exactly when there is no echo check, and a failed update means the entity is gone). Dropping the debounce on disable or sign-out cannot be seen in any row (`start_run`'s guard already blocks). A pass already inside `apply_local` when sync is disabled or the user signs out still finishes its local writes (from 56.5c-2: the task is dropped only at its next await); built in 56.5e-2: a cancel flag, checked before the first write, closes the window except for a pass already inside `apply_local`. `seen` holds SHA-256 hashes of files that may hold secrets, in memory only, never printed. UNKNOWN: FSEvents behaviour when the folder is deleted and recreated (rows use `FakeFs`; `sync_now` re-arms). UNKNOWN (builder checks first): the `buffer_font_size` merge texts of rows 6 and 7 pass `validate_pulled` and merge clean (else copy the key shape from `engine/tests.rs:167`).

Owner points (decided yes to all, 2026-12-16):
- O1: add the `fs` crate dependency (`Fs::watch`, `FakeFs`). Rejected: `notify` directly (new direct dep); polling (D9).
- O2: rerun once after any run that wrote a local file. Also settles the 56.5c-2 stripped-bytes UNKNOWN at once, at one GET per pulling run. Alternative: rerun only after an auto-merge.
- O3: `Deps.watch: None` turns off every automatic run (otherwise about 60 existing READY rows gain a startup G).
- O4: `sync_now` does nothing unless the session is Ready, and re-arms the watcher when its run starts (at once, or after the run it waited for). 56.5e sends NeedsYou states to `retry` or sign-in instead.
- O5: the echo check compares content hashes. Rejected: a path or time window (drops user edits); no check (an extra run on every echo).

Doc fixes to apply with the build: §7 row 56.5d Files = `triggers.rs` (NEW), `runtime.rs`, `run.rs`, `test_support.rs`, `zenith_settings_sync.rs`, `Cargo.toml` (+2), about 250 lines plus tests; §5.2 "Echo" bullet = our own writes fire the watcher, the echo check (SHA-256 per path of what the last run read or wrote) drops them before any request, a run that wrote a local file is followed by one rerun, a rerun is not followed by another; §5.2 "One run at a time" bullet = a trigger during a run queues one more run (one slot), `Sync now` and Rescan skip the echo check; §56.5 table row "pull writes `keymap.json`" = "watcher event, no request".

#### 56.5e-1 test rows

Planned by lead-engineer (Opus) 2026-12-16 from code at `236aa0e2ec`. Owner "go" 2026-12-16 accepted O1-O6 below. Split of 56.5e: e-1 = status item, one action `SyncNow`, status order, `zenith::init` call (gpui-ui-engineer); e-2 = toasts, cancel flag, gist JSON parse off the main thread (rust-core-engineer). Not built: an `Open` stub (56.6), per-file toasts (56.6), ztracing spans (O4). All fork code; upstream touches 0 new (total stays 3/5).

Builds on (code at `236aa0e2ec`):
- Status bar: `add_right_item` `workspace/src/status_bar.rs:374`; `ZenithStatusOrder` `:461`; sort `:469-493` (listed types first, right items drawn reversed, last listed = rightmost); the bar is a tab group `:130` with arrow navigation `:414`.
- Patterns: `zenith_look.rs:60-67` (`observe_new` + `add_right_item`); `line_ending_indicator.rs:41-49` (`tab_index(0isize)` + tooltip); `zenith_agent_review/src/status.rs:112-122` (`ButtonLike.aria_label`, click → `window.dispatch_action`).
- ui/gpui: `ButtonLike::aria_label` `button_like.rs:602`, `tab_index` `:728`, default `Role::Button` `:777`; `with_rotate_animation(period_secs)` `ui/src/traits/animation_ext.rs:10`; `gpui/src/elements/svg.rs:162` stops rotation under reduce-motion; `Tooltip::text` `tooltip.rs:46`; Enter/Space on a focused element fires a click on KEY UP (`gpui/src/elements/div.rs:3150-3190`, test `:5721`), and `simulate_keystrokes` sends only the key down (`window.rs:6569`), so row 3c also sends a `KeyUpEvent`; icons `ArrowCircle` `icons.rs:33`, `Check` (idle, Ready/Synced; verify the `icons.rs` line), `Warning` `:289`, `XCircle` `:291`; the palette includes global action listeners (`window.rs:7785`) and renames only `zed::` (`command_palette.rs:865`), so it shows "zenith settings sync: sync now".
- Startup order in `zed/src/main.rs`: `settings::init` `:503` → HTTP client `:521` → `<dyn Fs>::set_global` `:523` → HTTP client replaced `:534` → `onboarding::init` `:766` → `zenith::init` `:767`. `<dyn Fs>::global` `fs.rs:310` panics when unset; it is set first. The Keychain needs no init. `SyncSettings` is a `RegisterSetting` (`sync_settings.rs:19`), as `zenith_look::init` already reads.
- Umbrella crate: feature `settings_sync` exists (`crates/zenith/Cargo.toml:16` default on, `:44`, `:80`); no `init` call yet (`zenith.rs:30-94`).
- Crate: `Deps::system(cx: &App) -> Result<Self, FsError>` `runtime.rs:96` (no IO, `<dyn Fs>::global` `:106`); `tooltip` `:195`, `retry` `:206`, `sync_now` `:355`; `set_status` notifies `:623`; `GlobalSettingsSync` `:791`; `init_with` `:796` (second call does nothing); `Status::tooltip` `status.rs:83` (`Off` → `None`, texts `:86-123`); `test_support.rs` `start` `:736`, `session` `:742`, state fs `fail_next_read` `:182`.

Files: NEW `status_item.rs` + `status_item/tests.rs`. EDIT `zenith_settings_sync.rs` (`mod status_item`, `pub use status_item::{SyncNow, SyncStatusItem}`, `pub fn init`), `runtime.rs` (`sync_now_or_retry`; module doc loses "There is no UI and `zenith::init` does not call this"), `Cargo.toml` (`ui`, `workspace`, `log`; dev-dependencies `theme`, `theme_settings` for the test theme, `project` and `workspace` with `test-support` for the workspace test of row 8), `crates/zenith/src/zenith.rs` (+2), `crates/zenith/src/status_order.rs` (+2 and one test). About 120 lines plus tests.

Design:
- `init`: returns at once if `GlobalSettingsSync` is set (a second call must not add a second icon per window); `Deps::system(cx)`, on `Err` logs with `log::error!` (state folder unusable) and returns; then `init_with(deps, cx); status_item::init(cx);` called last from `zenith::init` under `#[cfg(feature = "settings_sync")]`.
- Action: `actions!(zenith_settings_sync, [SyncNow])` with a `///` doc; `status_item::init` registers it with `cx.on_action` and calls `sync_now_or_retry`.
- `sync_now_or_retry`: not busy and session not ready → `retry` (reloads, or repeats a failed sign-out); otherwise → `sync_now` (during a load or run it queues one run; nothing while off).
- `SyncStatusItem`: holds `Option<Entity<SettingsSync>>` and a stored `cx.observe(.., notify)` (gpui also repaints a view that read the entity in `render`, `entity_map.rs:288`, `app.rs:3452-3482`, so the observer is belt and braces and no test can fail without it); drawn only when `look(status)` is `Some` (every status except `Off`; a failed sign-out while off still shows). Control = `ButtonLike` with id and `debug_selector` `"zenith-settings-sync-status"`, `tab_index(0isize)`, `aria_label` = tooltip text, `aria_description` = `Look.hint`, `Tooltip::text` = same text; the `debug_selector` sits on a `div` inside an `h_flex` (a block `div` is as wide as the window, so a click at its centre missed the icon); click → `dispatch_action(SyncNow)`. Icon Small, `Color` token only.
- `look(status) -> Option<Look { icon, color, spin, label, hint }>`, `label` = `status.tooltip()`, `hint` = "Press to sync now" (Syncing, Ready, Synced) or "Press to try again" (the rest):

| Status | Icon | Colour | Spins |
|---|---|---|---|
| `Syncing` | `ArrowCircle` | `Accent` | yes, `with_rotate_animation(2)` |
| `Ready`, `Synced` | `Check` | `Muted` | no |
| `NeedsYou(_)`, `RateLimited` | `Warning` | `Warning` | no |
| `Failed(_)` | `XCircle` | `Error` | no |

- Order: `#[cfg(feature = "settings_sync")] right.push(TypeId::of::<zenith_settings_sync::SyncStatusItem>())` after `IndentIndicator` (drawn rightmost).

Fixtures: everything from 56.5d (W, READY+, STATE, KEY, log `[S, T, U, K, G, P]`, clock 12:29). IW = `cx.add_window_view(|_, cx| SyncStatusItem::new(cx))` (a `VisualTestContext`). B = `debug_bounds("zenith-settings-sync-status")`.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `look_follows_status` (`#[test]`) | Off; Syncing; Ready; Synced(12:04); NeedsYou(Conflict); NeedsYou(SignInAgain); Failed(Network); RateLimited(12:31) | `None`; (ArrowCircle, Accent, spin, "Syncing settings…", sync); (Check, Muted, -, "Settings sync is on", sync); (Check, Muted, -, "Settings synced 12:04", sync); (Warning, Warning, -, "Settings sync needs you: resolve a sync conflict", retry); (Warning, Warning, -, "Settings sync needs you: sign in to GitHub again", retry); (XCircle, Error, -, "Settings sync failed: could not reach GitHub", retry); (Warning, Warning, -, "Settings sync paused: GitHub rate limit, try again after 12:31", retry) |
| 2 S | `item_shows_only_while_sync_is_on` (gpui) | plain `World`, `store_everything`, `start(.., false)`, IW. Then `configure(Some(true))`, park. Then `configure(Some(false))`, park. Then `keychain.fail_next_read()` and `sign_out`, park | B `None`; then `Some` with tooltip "Settings sync is on"; then `None`; then `Some` (a failed sign-out shows while off; no settings change redraws here) |
| 3 S | `click_action_and_enter_sync_when_ready` (gpui) | READY+, IW. (a) `simulate_click` at the centre of B. (b) `dispatch_action(SyncNow)`. (c) `window.focus_next(cx)`, then `simulate_keystrokes("enter")` and `simulate_event(KeyUpEvent enter)`. (d) the same with `space` | Each step: the log gains `[G]` and the status is "Settings synced 12:29" |
| 4 S | `sync_now_retries_a_failed_load` (gpui) | plain `World`, `store_everything`, `state_fs.fail_next_read()`, start enabled; then `dispatch_action(SyncNow)` | First "Settings sync failed: could not read the sync state file", the log is `[S]` (the fake logs the read before it fails). After: the log ends `[S, T, U, K]`, status "Settings sync is on" |
| 5 S | `init_wires_the_session_and_the_action` (gpui) | settings seam with sync **off** (never on: `Deps::system` uses the real Keychain), `<dyn Fs>::set_global(FakeFs)`, `set_http_client(FakeHttpClient)`, `init` twice, then an empty window | `GlobalSettingsSync` set, same entity id after both calls, status `Off`, the window's `available_actions` holds `SyncNow`, 0 HTTP |
| 6 S | `test_sync_item_rightmost` (`#[test]`, `crates/zenith` status_order, `cfg(feature = "settings_sync")`) | `order().right` | `last() == TypeId::of::<SyncStatusItem>()` |
| 7 S | `a_click_during_a_load_queues_a_run` (gpui) | plain `World`, `store_everything`, `start(.., true)` (watch `None`), `sync_now_or_retry` before parking | log `[S, T, U, K, G]`, "Settings synced 12:29" (the one G is the queued run) |
| 8 S | `init_adds_one_icon_to_each_workspace` (gpui, `AppState::test` + `MultiWorkspace`) | sync off, `observe_new::<SyncStatusItem>` counter, `workspace::init`, `init` twice, one workspace | the status bar holds a `SyncStatusItem`; the counter is 1 |

Sabotage (each red, then restore with `cp` + `touch`):

| Break | Red row |
|---|---|
| Failed drawn as Warning, or label not taken from `tooltip()` | 1 |
| item drawn when Off (`look` and the tooltip both) / (an `observe` that does nothing stays green: gpui repaints anyway) | 2 |
| no `on_click` / no `tab_index(0)` | 3a / 3c |
| handler calls only `sync_now` | 4 |
| `init` skips `init_with` / skips `on_action` | 5 |
| `sync_now_or_retry` drops the `busy` test | 7 |
| `init` loses its early return / `status_item::init` loses `observe_new` | 8 |
| `Check` back to `ArrowCircle` / a hint string changed / the status texts reverted | 1 |
| push placed before `IndentIndicator` | 6 |

Seams: `fn item_window(cx) -> (Entity<SyncStatusItem>, &mut VisualTestContext)` in `test_support.rs` (also sets up the theme and calls `status_item::init`, which registers `SyncNow`; rows 3 and 4 need the handler).

Gate: the §7 preamble; nextest count = the count after 56.5d (436) + 7; `cargo test -p zenith status_order`; `cargo clippy -p zenith --tests -- -D warnings`; `rg -n -e Zed crates/zenith_settings_sync/src/status_item.rs`, `rg -n -e hsla -e rgb ...status_item.rs` and `rg -n 'log::' ...status_item.rs` print nothing. Reviewers: Opus, security-engineer (the runtime runs in the app for the first time), accessibility-engineer, performance-engineer (startup `init`, one observer per window).

Owner check in the running app: (1) `"zenith": {"sync": {"enabled": true}}` → a warning icon at the far right, tooltip "Settings sync needs you: sign in with GitHub"; (2) Tab into the status bar, arrow to the icon, Enter → it reloads (one Keychain read); (3) sync off → the icon disappears; (4) Reduce motion on → the icon does not spin.

#### 56.5e-2 test rows

Builds on: `show_app_notification` `notifications.rs:2003`, `dismiss_app_notification` `:2059`, `has_notification` `:541`; `MessageNotification::zenith` `:2778`, `primary_message` / `primary_on_click` `:1222` / `:1247`; toast with a button `zenith_about/src/check.rs:705-739`, workspace test setup `check.rs:1549-1566`; `App::subscribe` to `StatusChanged` (built; `observe` merges notifies and hid a Synced followed by a same-update run). Before 56.5e-2 the gist JSON was parsed on the main thread: `cx.spawn` `runtime.rs:266` → `fetch_gist` `run.rs:449` → `check` `gist.rs:171/193/218` → `serde_json::from_slice` `:240`; list parse `:122`; `Transport::executor()` `github.rs:281`; bodies capped at 2 MiB `github.rs:35`.

Files: NEW `toasts.rs` + `toasts/tests.rs`. EDIT `runtime.rs` (`cancel: Arc<AtomicBool>`, fresh per `start_run`, set in `stop_triggers`), `run.rs` (`LocalInputs.cancel`, a check after the seal and before `apply_local`, `RunError::Cancelled` → `Failure::Unexpected`, never shown because the task is already dropped), `gist.rs` (`check` becomes a free function run on `transport.executor()`; the list parse too), no `Cargo.toml` change (dev-dependencies `workspace` and `project` with `test-support` were added in e-1). About 120 lines plus tests.

Design: `toast_step(last: Option<Status>, next) -> (Option<Status>, Step { Show, Dismiss, Nothing })`: `Syncing` → Nothing; next in T → Show when next ≠ last (T = `Failed(*)` plus `NeedsYou` except `SignIn`, `FinishSetup`, `Passphrase`); anything else → Dismiss with `last = None`. One `NotificationId::unique::<SyncToast>()`; title = `tooltip()` (fixed string, no server text); `Failed`: `XCircle`/`Error` with primary "Try again" → `SyncNow` then `DismissEvent`; `NeedsYou`: `Warning`/`Warning`, no button; `show_suppress_button(false)`; the `StatusChanged` subscriber sits in `init` after `init_with`.

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `toast_step_rules` (`#[test]`) | (None, Syncing); (None, Failed(Network)); (Failed(Network), Syncing); (Failed(Network), Failed(Network)); (Failed(Network), Failed(Folder)); (Failed(Folder), Synced 12:29); (None, NeedsYou(SignIn / FinishSetup / Passphrase)); (None, NeedsYou(Conflict)); (Some(Conflict), RateLimited); (Some(Conflict), Off) | Nothing; Show; Nothing (last kept); Nothing; Show; Dismiss with last None; Nothing ×3; Show; Dismiss; Dismiss |
| 2 S | `a_failing_run_toasts_once_until_a_success` (gpui, workspace window) | READY+. Queue `Answer::status(500)`, then `sync_now`. Dismiss the toast by hand. Queue 500 and `sync_now` again. Then a good `sync_now`. Then 500 and `sync_now` | Toast after the first failure; none after the second; none after the success; toast again after the last failure |
| 2b S | `a_success_replaced_in_the_same_update_still_counts` (gpui, workspace window) | Failure toasts, close it by hand. A slowed pull (remote gen 4 NEW) with a 500 queued while it waits; its `AfterWrites` rerun fails the same way | settings.json NEW and a toast shows (sabotage: `cx.observe` in place of `cx.subscribe` → red) |
| 3 S | `a_cancelled_pass_writes_nothing` (`#[test]`, `local_pass`) | BASES(settings.json OLD), local OLD, remote gen 3 `{settings.json: NEW}`. (a) cancel = true. (b) cancel = false | (a) `Err(Cancelled)`, settings.json bytes OLD, no backups dir. (b) a pull, settings.json NEW |
| 4 S | `disable_and_sign_out_set_the_cancel_flag` (gpui) | READY+, `slow_next_get(10 s)`, write NEW, `sync_now`, capture `cancel_flag()`. (a) Disable. (b) Enable and park; then `slow_next_get(10 s)`, write EDIT, `sync_now`, capture, `sign_out` | (a) the flag is true, no P after +600 s. (b) Enable: the log gains `[S, T, U, K, G, G, P]` (the new run has a fresh flag). Sign-out: that flag is true |

Sabotage: no "same status" memory / Syncing clears `last` → rows 2 / 1; quiet NeedsYou toasts → 1; no cancel check → 3a; `stop_triggers` does not set the flag / the flag is reused across runs → 4a / 4b. The parse move has no row: the existing 56.4 `gist` rows must stay green, and the performance review checks it. Seams: `World::workspace_window(cx)` (copied from `check.rs:1559-1564`); `#[cfg(test)] SettingsSync::cancel_flag()`. Gate: preamble; nextest = e-1 count + 5; the same `rg` checks on `toasts.rs`. Reviewers: security-engineer (the cancel flag protects local files from writes after disable or sign-out), performance-engineer, Opus.

Owner check in the running app, only if `~/Library/Application Support/Zenith/settings_sync/state.json` does not exist yet: (1) create it with the content `{`, enable sync → a warning toast "Settings sync needs you: the sync state file is damaged"; (2) delete the file, click the icon → the toast goes away and the icon shows the sign-in warning.

Risks (e-1/e-2): from e-1 on, enabling sync causes Keychain reads at launch (on Dev builds each read is a prompt, §9); until 56.5f and 56.6 nobody can sign in, so an enabled user sees only a warning icon they can retry; `Deps::system` keeps the HTTP client set at `main.rs:534` (not checked past `:540`); requests carry the explicit header `User-Agent: zenith-settings-sync` (`github.rs:353`, asserted at `github.rs:532`), not the app's default; the cancel flag shrinks the late-write window but does not close it (a pass already inside `apply_local` finishes); moving the parse changes already-reviewed 56.4 code.

Owner points (decided yes to all, 2026-12-16):
- O1: click = `SyncNow` (sync when ready, otherwise retry). No `Open` stub (a click that does nothing is a dead control); 56.6 adds `Open` and sends NeedsYou clicks there.
- O2: the icon is the rightmost status item; `RateLimited` uses the `Warning` icon (§1 does not list it).
- O3: toasts cover the T set only, once per distinct status, cleared by Synced, Ready, RateLimited, Off or a quiet NeedsYou; "Try again" on Failed only.
- O4: leave out the ztracing spans (they compile to nothing without `--cfg ztracing`, cost 3 Cargo lines plus a machete ignore); moving the parse to the transport's background executor (e-2) removes the open cost question instead of measuring it.
- O5: build the cancel flag in e-2 (about 20 lines, 2 rows).
- O6: move the §5.2 per-file toasts (re-scan skip naming file and key path; local delete with its backup path) to 56.6.

Doc fixes to apply with the build (the e-1 ones are done: §7 row split, §1 icon and palette notes, §56.5 table tooltip, status line 3): §5.2 step 1 and the last table row (toasts shown in 56.6); 56.5d Risks "cancel flag… in 56.5e" → built in 56.5e-2. All done 2026-12-16.

Built 2026-12-16 (rust-core-engineer; rows 1-4 green, each sabotage red; nextest 448 = 443 + 5). Differences from the plan above:
- Rows 3 and 4 sit in `run/tests.rs` and `triggers/tests.rs` (beside the helpers they use: `ready_plus`, `sync_now`, `since_ready`); rows 1 and 2 are in `toasts/tests.rs`. `World::workspace_window(cx)` is `async` (`Project::test` is).
- `toast_step`: a status outside the T set and not `Syncing` gives `Step::Dismiss` only when `last` is `Some`; with `last == None` it gives `Nothing` (row 1 lists `(None, NeedsYou(SignIn))` as Nothing).
- `RunError::Cancelled` maps to `Failure::Unexpected`; it is never shown (the run's task is dropped before it can be reported).
- `stop_triggers` also runs from `start_load` and `token_rejected`, but both run only when no run is in flight, so there the flag belongs to a run that already ended and has no effect. Only disable and sign-out cancel a run in flight.
- Toasts listen to a new event `StatusChanged(Status)` (emitted by `set_status`, one per status), not to `cx.observe`: `notify` merges, and a pull that ends `Synced` and starts its rerun (`Syncing`) in one update would hide the success, so the same failure on the rerun showed no toast (review MUST 1). Row 2b `a_success_replaced_in_the_same_update_still_counts` pins it.
- The shown toasts live in a process-wide list that every new workspace copies. Under plain `cargo test` (one process) the two toast rows leaked into each other, so they take a blocking `std::sync::Mutex` (an async one parks, which the test scheduler forbids) and `setup` dismisses the toast id before asserting. Nextest never showed it.
- Gist requests: `update_gist` and `create_gist` build the JSON body (`envelope_json`, up to a few MiB) on `transport.executor()`. In `update_gist` it is awaited before the fresh GET, not overlapped with it: the existing 56.4 row `test_update_errors_are_static_and_invalid_envelopes_are_not_sent` pins that an invalid envelope sends no request at all. Overlap would need that row to say "no PATCH". The envelope is copied once on the foreground (moved into the task and back); `run.rs` still clones `gist.envelope()` for the pass job because `update_gist` consumes the gist.
- Row 2 also checks that a good run after a shown toast removes it (sabotage: `Step::Dismiss` not wired, `Step::Show` not wired, both red).
- The "Try again" button (`primary_on_click` sends `SyncNow`, then `DismissEvent`) has no test row; the plan lists none and a click on a toast needs a rendered workspace. Owner check: a failing sync shows the toast, "Try again" runs it again and closes the toast.
- Gist parse: `check` is a free function (`gist.rs`), called through `GithubClient::checked`, which moves the body (`Vec<u8>`, up to 2 MiB) onto `transport.executor()`; `find_gists` parses each list page there too. No row; the 56.4 `gist` rows stay green.

#### 56.5f test rows

Planned by lead-engineer (Opus) 2026-12-16 from code at `63d222d9b1`. Runtime only: 56.6 draws every step from `setup()` and calls the methods below. Builder for each chunk: rust-core-engineer.

Builds on: `load` `runtime.rs:683` (the link check :721-749 becomes `link_and_key`, shared by load and sign-in), `start_load` end rule :645, `token_rejected` :542, `sign_out` :500, `Op` :123; `request_code` / `poll_for_token` `device_flow.rs:73/149`; `GithubClient::connect` `github.rs:391`; `find_gists` / `adopt_gist` / `fetch_gist` / `create_gist` `gist.rs:113/159/153/180`; `save_github_token` / `save_sync_key` `keychain.rs:152/212`, `delete_entry` :141; `derive_key` / `check_new_passphrase` / `random_salt` `envelope.rs:160/181/189`, `MIN_ITERATIONS` :25, `Envelope::header` :252, `seal` :268, `open` :315; `SyncState` `state.rs:66` (a link needs `user_id`, :102).

Design:
- `pub enum Setup { None, Code { user_code, expires_at }, Create { login, error }, Choose { login, gists: Vec<GistSummary> }, Join { login, gist_id, error }, SignInFailed(Denied | Expired) }`. `SetupError { TooShort, WrongPassphrase }` has the fixed texts "Use at least 12 characters" and "Wrong passphrase". `Setup` never holds the device code, token, passphrase or key. The `login` field means 56.6 always names the account before a create or join (O4).
- `Op::SignIn` and `Op::Setup` join the task slot. Disable drops them like Load/Run (`settings_changed` :615); `sign_out` replaces them. The status does not change while a setup step runs (O2), and the UI listens with `cx.notify`.
- Every method needs `enabled` and `busy == None` (O1). The one exception is `cancel_setup`, which drops a SignIn/Setup task and sets `Setup::None`.
- `sign_in`: request code → `Setup::Code` → poll → `connect` → save the token (delete-then-write, O4) → read state → `link_and_key` → Ready / OtherAccount / Passphrase / FinishSetup. It never lists gists (O3). Denied/Expired → `SignInFailed`, status unchanged. Other errors → `github_status`. `Unauthorized` before the save → Failed(Unexpected), nothing saved.
- `finish_setup` (from FinishSetup or Passphrase): a linked state → `Join { stored id }` with no request; an unlinked one → `find_gists` → Create / Join / Choose.
- `choose(id)`: only an id that is in the `Choose` list (T4, no typed ids).
- `create(Zeroizing<String>)`: only from the `Create` step. Runs `check_new_passphrase`, then on the background: salt, a v4 sync id, `derive_key` at `MIN_ITERATIONS`, an empty payload sealed at generation 1 (O8). Then `create_gist` → save the key (delete-then-write) → save the state last (`gist_id`, `sync_id`, `login`, `user_id`, `generation_seen` 1) → session → ends like a load (:645). The first run pushes local files.
- `join(Zeroizing<String>)`: `adopt_gist` if unlinked, `fetch_gist(id, sync_id)` if linked; one GET per try. On the background: `header`, `derive_key`, `open`. Decrypt → `WrongPassphrase`, nothing written, no attempt limit. Ok → save the key → save the state if unlinked, with `generation_seen` = the joined generation (O7); a linked state file is left untouched → ends like a load. `UnsupportedFormat` → UpdateZenith, other open errors → Failed(RemoteInvalid).
- `unlink`: read the state. If it is readable and names a sync id, delete that key. If it is damaged, skip the key (the entry is orphaned). An Fs error → Failed(StateUnreadable), stop. Then remove `state.json` with `remove_dir_all` (unlinks a file and never follows; `private_fs.rs:178`), keep the token, send no request to the gist, then `start_load` (O5).
- In any setup step: `Unauthorized` goes through `token_rejected` → SignInAgain; other errors → `github_status` and `Setup::None`.

56.5f-1 (sign-in)

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `sign_in_shows_the_code_then_stores_the_token` (gpui) | On, nothing stored (SignIn). Queue CODE (`user_code` `WDJB-MJHT`, interval 5, `expires_in` 900, the constant URI), PENDING, TOKEN_OK (bearer, scope `gist`). `sign_in`, then +10 s | After the code: `Code { user_code: "WDJB-MJHT" }`, status SignIn. After 10 s: entry (`octo-cat`, `gho_SECRET`), the log ends `[U, T, write zenith-settings-sync:github, S]`, status FinishSetup, `Setup::None`, no `GET …/gists?` |
| 2 S | `cancel_stops_polling_and_saves_nothing` (gpui) | Row 1 with PENDING ×3. `cancel_setup` at 12 s, then +900 s | HTTP count unchanged after the cancel; `Setup::None`; status SignIn; no write event |
| 3 S | `denied_or_expired_sign_in_says_which` (gpui) | (a) CODE, then `{"error":"access_denied"}`. (b) CODE with `expires_in` 30, PENDING ×6 | (a) `SignInFailed(Denied)`. (b) `SignInFailed(Expired)` at 30 s, no poll after 30 s. Both: no Keychain write, status SignIn |
| 4 S | `sign_in_to_the_linked_account_loads_the_key` (gpui) | STATE + key stored, no token; sign in as row 1 | After the token write: `[S, K]`, status Ready, no list request |
| 5 S | `sign_in_to_another_account_stops_before_the_key` (gpui) | Row 4, with `GET /user` = `{"login":"someone","id":999}` | Entry account `someone`, no K, status OtherAccount, state.json bytes unchanged |
| 6 S | `sign_in_replaces_an_entry_it_did_not_write` (gpui) | Keychain holds (`evil`, `gho_PLANTED`); sign in as row 1 | `delete zenith-settings-sync:github` before `write …`; entry (`octo-cat`, `gho_SECRET`) |
| 7 S | `sign_in_only_when_on_and_idle` (gpui) | (a) Off. (b) On, `sign_in` twice before the code answers. (c) A sign-in in flight, then disable | (a) 0 requests. (b) One code POST. (c) No request after the disable (+900 s), `Setup::None`, status Off |
| 8 S | `sign_in_debug_shows_no_secret` (gpui) | During `Code` and after row 1 | `{sync:?}` and `{:?}` of `setup()` contain neither the device code nor `gho_SECRET` |

Sabotage (a fresh copy of the fix each time, never left removed): token not saved → 1; cancel clears only `setup` → 2; error mapping skipped → 3; `link_and_key` skipped → 4/5; plain write → 6; no `busy`/`enabled` guard → 7; `user_code` replaced by the device code in `Setup` → 8. Gate: preamble; nextest 456; `rg -n 'log::' src/setup.rs` empty.

56.5f-2 (find, choose, create)

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `finish_setup_finds_none_one_or_many` (gpui) | Token, no state (FinishSetup). List page: (a) `[]`; (b) one of ours; (c) two of ours plus one with another owner | One list GET each. (a) `Create { login: "octo-cat" }`. (b) `Join { gist_id }`. (c) `Choose` with 2. Status FinishSetup |
| 2 S | `choose_takes_only_a_listed_gist` (gpui) | (c), then `choose("cafe0000")`, then `choose(<2nd id>)` | First: nothing changes. Second: `Join` with that id. 0 requests |
| 3 S | `create_refuses_a_short_passphrase` (gpui) | Create step; 11 chars | `Create { error: TooShort }`, 0 requests, no Keychain write |
| 4 S | `create_links_a_new_gist` (gpui) | Create step; `correct horse` (13 chars), then `sync_now` | Log: `POST …/gists`, then `write …key:<id>`. State: fake gist id, sync id v4 (36 chars, version 4), login, `user_id` 583231, `generation_seen` 1, no files. Key == `derive_key(pass, stored salt, 600 000)`. POST body: `public: false`, the description, one file; neither the passphrase nor the key (raw/base64). Ready; `sync_now` pushes settings.json at gen 2 |
| 5 S | `create_writes_the_state_last` (gpui) | (a) POST 500. (b) `fail_next_write` on the key. (c) POST 401 | (a) Failed(Unexpected), no key, no state. (b) Failed(Keychain), no state. (c) SignInAgain, token deleted, no state |
| 6 S | `create_only_from_the_create_step` (gpui) | (a) FinishSetup with no step. (b) Join step. (c) GistGone (404 on STATE's id) | `create(valid)` → 0 requests each (S7) |

Sabotage: no list → 1; no membership check → 2; length check skipped → 3; state saved before the key / no `user_id` → 5b / 4; create without the `Create` step → 6. Seams: `FakeGist` answers `POST /gists` (stores the body, returns a doc with id, owner and `public: false`); `FakeKeychain::fail_next_write`. Gate: nextest 473 (467 after f-1, plus 6). Built 2026-12-16: 477 (plus 4 review rows: `a_reload_closes_a_stale_step`, `a_failed_list_shows_the_status_and_no_step`, `cancel_during_create_keeps_the_session`, `setup_methods_wait_for_the_running_step`). Reviews: security ship, performance (static) no foreground work, Opus code pass with notes (no MUST). Deviations: new `GithubClient::duplicate` (a setup task owns its own client, so a cancel keeps the session's); `replace_sync_key` (delete, then add-only write, account = sync id); `start_load` clears an open step; `save_sync_key` and `write_entry` are test-only; row 6(c) dropped (same guard as (a)); the `enabled` and `sign_out_failed` terms of `setup_allowed` have no discriminating test (the busy term does). Risks: a Keychain add or state save already running when a create is cancelled still finishes (orphan key or late `state.json`); PBKDF2 cannot be cancelled (one busy background thread, about 0.2-0.5 s in release, unmeasured); the empty orphan gist after a cancelled create is found again by the next find; debug test cost about 1.5-2.2 s per create row (optional dev-profile `ring` opt-level, not applied).

56.5f-3 (join, passphrase, unlink)

| # | Test (kind) | Input | Expected |
|---|---|---|---|
| 1 S | `join_with_the_right_passphrase_links_the_gist` (gpui) | Token, no state; gist sealed with `derive_key("correct horse")`, SYNC_ID, gen 7; find gives One; `join("correct horse")` | `G` (adopt), `write …key:SYNC_ID`; state {gist_id, SYNC_ID, login, `user_id`, `generation_seen` 7, no files}; Ready |
| 2 S | `a_wrong_passphrase_writes_nothing` (gpui) | Row 1; `join("wrong horse!!")`, then the right passphrase | First: `Join { error: WrongPassphrase }`, no write, no state, FinishSetup. Second: as row 1 (one GET per try) |
| 3 S | `passphrase_for_a_linked_gist_replaces_the_key` (gpui) | STATE + token; gist sealed with `"new horse pass"`, gen 5. (a) No key (Passphrase). (b) Stale key `[9;32]`, a run → Decrypt → Passphrase. `finish_setup`, then `join` | `finish_setup` sends 0 requests and gives `Join` with STATE's id. `join`: `G` checked against SYNC_ID (`fetch_gist`, not adopt); (b) delete before write; state.json bytes unchanged; Ready |
| 4 S | `join_of_a_gist_that_fails_its_checks_writes_nothing` (gpui) | Find gives One; `set_gist_owner("someone-else")`; `join` | Failed(Unexpected), no Keychain write, no state, `Setup::None` |
| 5 S | `unlink_clears_the_link_and_keeps_the_token` (gpui) | (a) Ready. (b) State `{` (StateDamaged). (c) OtherAccount (user 999) | (a) `X`, state.json gone, token kept, then `S, T, U` → FinishSetup. (b) No key delete, state gone, FinishSetup. (c) `X`, gone, FinishSetup. No gist request in any case |
| 6 S | `unlink_only_when_on_and_idle` (gpui) | (a) Off. (b) During `slow_next_get(10 s)` | State and key unchanged, no delete event |
| 7 S | `setup_holds_no_secret` (gpui) | After rows 2 and 1 | `tooltip()`, `{sync:?}`, `{:?}` of `setup()` and the state.json bytes contain neither the passphrase nor the key (hex/base64) |

Sabotage: adopt not run → 1; key written before `open` → 2; `adopt_gist` used for a linked gist → 3 (sync id not checked); error ignored → 4; key kept or token deleted on unlink → 5; no guard → 6; passphrase in `Setup` → 7. Seams: `MemStateFs::remove_dir_all` really removes (today it ignores the path, `test_support.rs:204`; existing rows must stay green); helper `sealed_with(pass, sync_id, gen)`. Gate: nextest 484 planned (477 after f-2, plus 7).

56.5f-3 built 2026-12-16 (join, passphrase re-entry, unlink). nextest 491 (7 planned rows, plus `join_of_a_newer_format_says_update_zenith`, `an_unreadable_state_stops_the_unlink`, `a_key_under_another_account_is_not_trusted`, and 4 fix-round rows: `cancel_setup_leaves_an_unlink_running`, `disable_during_an_unlink_stops_it_and_enable_reloads`, `a_rejected_token_closes_an_open_join_step`, `a_linked_join_of_a_gone_gist_says_so`). Reviews: security ship (nothing at 8/10 or above); Opus code round 1 one MUST (`unlink` shared `Op::Setup`, so `cancel_setup` dropped it with the session already wiped), fixed with a separate `Op::Unlink` that `cancel_setup` leaves alone and disable may drop; SHOULD `token_rejected` now calls `clear_setup`; a linked join of a deleted gist says `GistGone`. Deviation: the planned `state.login` check in `link_and_key` was not built. The key's account is the sync id and `load_sync_key` already rejects any other account (pinned by `a_key_under_another_account_is_not_trusted`); the token entry's account is not compared with `state.login` because identity is the numeric user id from `GET /user` (security review: not worth a row). Risks: a Keychain add or state save already running when a join or create is cancelled or disabled still lands (orphan key or late `state.json`); a disable mid-unlink can leave the key deleted with `state.json` present, which loads as the passphrase step; the rollback check restarts at the first join (`generation_seen` = joined generation, O7), the Join step shows no remote date or generation (owner O2, 2026-12-16: `updated_at` is forgeable, `written_at` is readable only after the passphrase); join rows cost about 1.3 s each in debug (PBKDF2 600k).

56.5f-1 built 2026-12-16 (crate commit "GitHub sign-in with device flow, cancel, add-only token write"). Reviews: security ship; Opus code round 1 (one MUST: `sign_in` ignored `sign_out_failed`), round 2 pass with notes, four SHOULDs fixed and tested. nextest 467 (456 planned plus 11: 9 fix-round rows, `an_entry_under_another_account_is_left_alone`, `sign_in_tells_the_ui_what_it_closed`). Deviations: token saved by a new `replace_github_token` (delete, then the add-only `Keychain::write_new`; `save_github_token` is now test-only); the `Setup` methods live in `runtime.rs` (private fields); `Op::Setup` carries `#[expect(dead_code)]` until f-2; the add-only write refuses only an entry under the same account (real Keychain rule), so an item planted under another account sits next to ours, pinned by a test and closed in f-3; `Setup::Code` stays shown until the sign-in step ends; signing in again while Ready keeps the old session until the new one replaces it (56.6 offers sign-in only when not Ready). Unverified: the real macOS add-only write and the delete query (server only).

Owner decisions 2026-12-16: O1-O8 all accepted as recommended (O1 setup only while sync is on; O2 no spinner during setup; O3 sign-in ends at the link check and 56.6 calls `finish_setup`; O4 delete-then-write for token and key; O5 `unlink` keeps the token and never touches the gist; O6 `uuid` v4 for the sync id; O7 `generation_seen` = joined generation; O8 create seals an empty payload at generation 1).

Reviewers: security-engineer and Opus on every chunk; performance-engineer on f-2 and f-3 (KDF and seal off the main thread). Owner check in the app after 56.6 only.

Risks (f): the first join of an existing gist has an empty base, so every file that differs is a conflict (56.6 must work through a queue of them); if the first run after create fails the gist stays empty (harmless); unlinking a damaged state leaves an orphan key entry; each sign-in costs a Keychain prompt on Dev builds; the 56.6 password field keeps unzeroed copies of the passphrase; the gist owner check stays login-based within one session (`gist.rs:131`, fine under D18). Unverified (builders check): macOS access-list effect of delete-then-add, the `Payload::build` empty-call signature (`payload.rs:149`), PBKDF2 speed at 600k in debug tests.

### 56.6 UI: sign-in, passphrase, conflict, exec confirm, section dialog — T2
- Runtime API it drives (56.5f, built): `SettingsSync::setup()` (steps `None`, `Code`, `Create`, `Choose`, `Join`, `SignInFailed`; `SetupError` texts), `sign_in`, `cancel_setup` (also closes a finished step), `finish_setup` (from FinishSetup or Passphrase), `choose(id)`, `create(passphrase)`, `join(passphrase)`, `unlink()` ("Set up again", D12/D19). Every method needs sync on and nothing running. Sign-in is offered only when the status is not Ready (signing in again while Ready keeps the old session until the new one replaces it). Sign-in ends at the link check; the UI then calls `finish_setup`. Failed or needs-you states reach a screen reader only through the focused icon (no live region in gpui).
- Files: `src/dialog.rs` (`SettingsSyncModal`, section, status row), `src/dialog/steps.rs`, `src/dialog/tests.rs` (not `ui`: clashes with the `ui` crate); edits to `status_item.rs`, `toasts.rs`, `zenith_settings_sync.rs`. On `zenith_ui` `DialogFrame`, `AlertDialog`, `TextField`, `ZRadio`, `ZButton`, `InlineMessage`, `ZBanner`; masking is `field.editor().set_masked(..)` (as `zenith_deploy/src/dialog.rs:380`). Cargo.toml: `zenith_ui.workspace`, `menu.workspace`; dev-dep `editor` with `test-support` (real Enter/Tab). No upstream touches (3/5 stays). Template to copy: `zenith_ide_server/src/consent_modal.rs`.
- **Build plan (2026-12-16, Opus planner; owner O1-O9 accepted as recommended).** Built as 56.6a-d; the conflict queue, exec confirm, rollback "Use it anyway", Change passphrase, per-kind checkboxes and "Open gist" are a later 56.6e plan (they need runtime APIs that do not exist: `run.rs:265,270` hard-code `accept_rollback: false`, `exec_approved: &[]`). The rows below replace the generic test list that follows for 56.6a-d. Every chunk: `df -h ~` >= 30 GiB, nextest, `./script/clippy -p zenith_settings_sync`, `cargo check -p zenith`; gate grep `rg -nF -e 'rgb(' -e 'hsla(' -e Zed crates/zenith_settings_sync/src/dialog.rs crates/zenith_settings_sync/src/dialog/ crates/zenith_settings_sync/src/status_item.rs` empty (needs `-F`: without it `rgb(` is a regex error, rc 2, and proves nothing). `cargo nextest run -p zenith_ui` alone does not build (`ui` uses `chrono::Local` without the `clock` feature); run `-p zenith_ui -p zenith_settings_sync`.
- **56.6a** (gpui-ui-engineer, ~250 lines): `Open` action in `status_item.rs` (no-op if already open); modal observes the sync entity, Esc calls `cancel_setup` then dismisses; section: Off shows body plus `Turn on settings sync` (writes `zenith.sync.enabled`); `Sign in with GitHub` only for SignIn, SignInAgain, OtherAccount; signed in shows "Signed in to GitHub as @login" and `Sign out` (notice shown once as `ZBanner`); status row (Role::Alert for Failed, Role::Status otherwise, aria label = tooltip, `tab_index(0)`, focus ring) focused on open for NeedsYou, Failed, RateLimited; per-status buttons (`Sync now`, `Try again`, `Set up again` = `unlink`, with the aria description "Forgets this Mac's link; you will enter your passphrase again"); icon click: Ready, Synced, Syncing send `SyncNow`, every other status sends `Open` (hint "Press to open Settings Sync"). Rows: `open_from_the_palette_and_the_icon`, `sign_in_is_offered_only_when_not_ready`, `status_row_role_and_label` (unit), `opening_on_needs_you_focuses_the_status_row`, `set_up_again_unlinks` (keys `tab enter`), `turn_on_writes_the_setting`, `tab_cycles_the_section` (real keymaps; fails without the `ZenithDialog` Tab block), `escape_closes_and_cancels_a_step`. Sabotage: every click sends SyncNow; button always shown; status row not focused; `unlink` replaced by `retry`; Tab block removed; Esc skips `cancel_setup`.
- **56.6b** (~200 lines): code step (`AlertDialog`, fixed "Enter it within N minutes", N from `expires_at`, no ticking timer; `Copy`; `Open github.com` opens `VERIFICATION_URI` and copies the code; Cancel/Esc = `cancel_setup`); SignInFailed (Denied: "Sign-in was cancelled on GitHub." + `Close`; Expired: "The code expired." + `Try again`); the modal calls `finish_setup` once per transition into FinishSetup or Passphrase while open; a user cancel closes the modal so a step never reopens by itself; Choose = one `ZRadio` per gist ("Gist <first 8 of id> · updated <updated_at>"), first selected, `Continue` = `choose(id)`. Rows: `code_step_copies_and_opens`, `escape_on_the_code_step_stops_polling` (HTTP count unchanged after +900 s), `expired_offers_try_again_denied_does_not`, `after_sign_in_the_dialog_finishes_setup`, `a_cancelled_step_is_not_reopened`, `choose_joins_the_picked_gist`. Sabotage: Copy writes nothing; Esc only closes; Try again for Denied; no auto `finish_setup`; auto call on every notify; first id always chosen.
- **56.6c** (~200 lines): Create = "Choose a sync passphrase" + two masked `TextField`s + `Show`; `Encrypt and sync` disabled until the fields match and `check_new_passphrase` passes; texts "Use at least 12 characters" (`SetupError::TooShort.text()`) and "The passphrases do not match"; Join/re-entry = one masked field, `SetupError` text in an `InlineMessage` (Role::Alert); submit wraps the text in `Zeroizing` at once, clears the fields, disables the primary until `setup()` changes; a wrong passphrase clears the field and keeps focus; Enter submits via `menu::Confirm` on the field wrapper. Rows: `passphrase_mismatch_disables_primary`, `passphrase_min_length` (11 vs 12 with a composed `é`), `create_submits_with_enter_and_clears`, `wrong_passphrase_keeps_focus`, `re_entry_after_a_stale_key`, `tab_order_in_the_passphrase_dialog` (field1, field2, Show, primary, Cancel, wraps; fails without `ZenithDialog > Editor`), `the_ui_holds_no_passphrase` (fields empty, `{:?}` of modal and `setup()` lack it). Sabotage: no match check; length skipped; fields not cleared; focus to Cancel; `create` for re-entry; Editor Tab block removed. Unverified (the builder proves): Enter in a single-line field reaches `menu::Confirm`; `set_masked` on `Arc<dyn ErasedEditor>` compiles without `ui_input` (else add the dep).
- **56.6d** (rust-core-engineer, ~80 lines): pure `file_toasts(&RunReport) -> Vec<String>` (`Skipped(Local(e))` "<path> was not synced: <e>"; `LocalHidden`/`LocalMigration` fixed texts; `DeleteLocal` with a backup "Deleted <path> (removed on another machine). Backup: <dir>"); one toast id `SyncFileToast`, shown only when the list differs from the last shown; NeedsYou toasts get a primary `Open Settings Sync` that dispatches `Open`. Rows: `file_toasts_name_the_file_and_path` (unit), `a_skipped_file_toasts_once`, `needs_you_toast_opens_the_dialog`. Sabotage: path dropped; no dedupe; button sends SyncNow.
- **56.6a built 2026-12-16** (crate commit "Settings Sync dialog, Open action and icon routing"). nextest 588 for `-p zenith_ui -p zenith_settings_sync` (509 in the crate: 491 plus 18 dialog and status_item rows). Reviews: security ship (nothing at 8/10 or above; `OFF_HINT` reworded because "nothing is sent until you sign in" was false with a stored token); Opus code pass with notes; accessibility NEEDS CHANGES, fixed: `ZBanner` aria label (`surface.rs`, helper `banner_label`), focus follows the status when a footer button disappears (`follow`), focus on open (status row for NeedsYou/Failed/RateLimited, Turn on for Off), aria descriptions on Sign in, Turn on and Sync now while Syncing, `take_notice` so the sign-out notice shows once, `Try again` for TooManyFiles and UpdateZenith (Conflict, ConfirmExec, Rollback wait for 56.6e). Deviations: status row `tab_index(1)` (close button 0); `Set up again` also shown for Ready and Synced as a ghost button, and for Passphrase, OtherAccount, `Failed(StateUnreadable)`; click outside also cancels a running step; the palette `Open` is a silent no-op if the global is missing. Risks: `Sign in with GitHub` shows no code until 56.6b (no beta between a and b); dismissing after the token is saved but before the link check leaves a stored token with status "sign in"; Sign out and Set up again act on one click; `Set up again` on `Failed(StateUnreadable)` stops before deleting; `cancel_setup` on dismiss can drop a half-done join or create once 56.6c starts them (review in 56.6c); the `gone` branch of `follow` is not proven by its own test; aria descriptions and `ZBanner`'s label untested (no accessibility tree in tests); `NEVER_SYNCED` list not checked against `strip.rs` (check in 56.6b). Owner check pending: dialog look light and dark, VoiceOver on the status row, icon click in the app.
- **56.6b built 2026-12-17** (code step, SignInFailed, automatic `finish_setup`, Choose; `src/dialog/steps.rs`). nextest 608 for `-p zenith_ui -p zenith_settings_sync` (521 before the fix round plus 8 fix-round rows, 79 `zenith_ui`). Reviews: security ship (nothing at 8/10 or above); Opus code pass with notes (no MUST); accessibility NEEDS CHANGES, fixed: the step's own text as `aria_description` on the focused button, the code spoken letter by letter with "dash", Denied and Expired texts say what to do next, gist dates formatted ("15 December 2026, 10:00 UTC"), the radio group is one Tab stop with arrow keys (`ZRadio` gained `track_focus` and `tab_stop`), Copy says "Code copied to the clipboard", focus opens on an open step. Other fixes: `NEVER_SYNCED` now reads "Not synced: API keys, tokens and passwords Zenith recognises; MCP and agent server env and headers; language server, debugger, Node and PHP binary paths; open windows, recent projects and the trusted-folder list." (security review: the old text overclaimed binary paths and secrets; `agent_servers.*.command`, `context_servers.*.command` and `terminal.shell` do sync, gated by ConfirmExec on pull); `finish_setup` is not started on open when a step is already shown (two windows); the expired-code row no longer depends on a timer tie. Deviations: opening at FinishSetup or Passphrase starts `finish_setup` once (one list GET per open, no loop); Tab order on Choose is the selected radio, Cancel, Continue; the code is cleared from the clipboard (written empty) when the step ends if it still holds the code (a clipboard manager may keep it); `set_up_again_unlinks` now queues a user answer and an empty list because unlink leads straight to the Create step. Risks: Create and Join show a plain dialog until 56.6c (no beta between b and c); the `Copy` and `Continue` descriptions have no test (no accessibility tree); VoiceOver reading of the code, the descriptions and "Copied" unverified (owner check); real `open_url` untested; the builder used `sed -i` once for an import line.
- **56.6c built 2026-12-17** (Create and Join/re-entry passphrase steps; `src/dialog/steps.rs`, `InlineMessage` in `zenith_ui/src/field.rs`). nextest 632 for `-p zenith_ui -p zenith_settings_sync` (rc 0), fmt, clippy, `cargo check -p zenith` rc 0, grep gate rc 1. Reviews: security ship (no MUST); Opus code pass with notes (no MUST); accessibility NEEDS CHANGES, fixed: `InlineMessage` now has an aria label and `Role::Status` for non-error tones (`inline_a11y`), `Show` sets a one-line note ("Passphrases are now visible/hidden"). Security CONSIDER fixed: `CopyHighlightJson` blocked with the other clipboard actions. Deviations: the field is cleared when the passphrase is sent, not when the answer comes back (text typed during the wait stays after "wrong passphrase"); the primary is disabled while `setup_running`, not "until `setup()` changes"; Esc, Cancel and click outside are ignored during the check (`DismissDecision::Pending`); Tab order is field 1, field 2, Show, Cancel, primary (footer order; spec had primary before Cancel); `tab_order_in_the_passphrase_dialog` still passes with the `ZenithDialog > Editor` keymap block removed (single-line editors pass Tab up to the dialog), so it does not guard that block. Risks: the "too short" alert appears at the first keystroke (not fixed, ~20 lines); clipboard blocking is a deny-list (a new upstream copy action gets past it; fix is an upstream hook on masked editors); while a passphrase is checked no other modal can open (30 s HTTP timeout; a Dev-build Keychain prompt has none); passphrase copies stay in editor buffers until the step ends; `the_ui_holds_no_passphrase` is weak (modal has no `Debug`); `inline_a11y` test covers the helper, not the rendered node; VoiceOver, light/dark screenshots and the bundle are the owner check. `supercharger-memory.md` under `crates/zenith_settings_sync/src/.claude/` was committed by mistake in the WIP commit; untracked and the ignore pattern fixed to `**/`.
- **56.6d built 2026-12-17** (file toasts; `src/toasts.rs`). nextest 640 for `-p zenith_ui -p zenith_settings_sync` (rc 0), fmt, clippy, `cargo check -p zenith` rc 0, grep gate rc 1. Reviews: security ship (no findings; paths pass `check_path`, key paths pass `safe_path`, toast renders plain labels); Opus code pass with notes, fixed: a rerun whose list is a subset (or empty) keeps the toast (`has_new_line`), the title/message split is the pure `split_file_lines` (6 lines = title + 4, 1 hidden; 7 = "and 2 more"), a delete without a backup says nothing. Deviations: `LocalHidden` text includes the sanitised key path; at most 5 lines; an empty list resets nothing and dismisses nothing; `DeleteLocal` listed only when the path is in `applied.done` and `backup_dir` is set; remote-side skips are not toasted; the NeedsYou button is on the existing status toast, the file toast has none. Risks: remote-caused merge failures are filed as `Skip::Local` in `engine.rs` (571, 576, 605) and so toast as local (pre-existing, not changed); turning sync off leaves the old file toast; a repeated identical delete line does not re-toast; `ApplyError::Write` after some deletes leaves them unreported; the toast-click test scans the bottom-right toast layout; toast look and VoiceOver are the owner check.
- Decided (owner, 2026-12-16): O1 build a-d now, 56.6e later (a second Mac that joins stops at Conflict until then, and the owner app check waits for 56.6e); O2 the Join step shows no remote date or generation (GitHub's `updated_at` is forgeable, the encrypted `written_at` is readable only after the passphrase; a rollback is still caught by any machine with a higher `generation_seen`; LOW accepted); O3 icon click routing as above; O4 the screen-reader path is the focused status row, toasts never take focus; O5 the dialog calls `finish_setup` itself, Esc cancels and closes; O6 grep gate plus owner light/dark screenshots replace the S9 colour test (UNKNOWN until the screenshots exist); O7 fixed "within N minutes"; O8 wrong passphrase clears the field; O9 Turn on button when sync is off.
- Risks: passphrase copies stay in the editor buffer and undo history (clearing only shortens their life); `TextField` and masking are a first use outside `zenith_ui`; opening the modal in FinishSetup costs one list GET each time; toasts show local backup paths (this Mac only); VoiceOver on a Role::Status row unverified (owner check).
- Reviewers: security-engineer and Opus on every chunk; accessibility-engineer on a, b, c; no performance-engineer (no new background work). Owner check after 56.6c: bundle, VoiceOver on the status row, light and dark screenshot pairs.
- Tests: `test_passphrase_mismatch_disables_primary`, `test_passphrase_min_length` (11 chars ⇒ error text "Use at least 12 characters"; 12 ⇒ no error; S5), `test_wrong_passphrase_keeps_focus`, `test_conflict_enter_keeps_local`, `test_conflict_escape_writes_nothing`, `test_exec_confirm_enter_applies_without_these`, `test_device_code_copy_button`, `test_labels_never_say_zed` (scan all strings in the crate for `Zed`), `test_copy_never_says_private_gist` (S1), Tab order tests as UI-55. **Themes (S9):** each dialog (sign-in code, passphrase new/enter, conflict, exec confirm, extensions, section signed out/in) is rendered under the default light and the default dark theme; the test asserts the text and icon colours are the theme tokens (`text`, `text_muted`, `status.warning`, `status.error`), not literals, and an owner screenshot pair per dialog is attached to the PR (rendered check, else UNKNOWN).
- Reviewers: security-engineer, Opus, accessibility-engineer.

### 56.7 Extensions list — T2
- Files: `src/extensions.rs`.

| Input | Expected |
|---|---|
| local `{php}`, remote `{php, blade, toml}` | prompt lists `blade, toml` |
| user unticks `toml`, Install | `install_latest_extension("blade")` only |
| `Don't ask for these` | ids in `extensions_ignored`; next run no prompt |
| local has `x` that remote lacks | pushed list includes `x`; nothing uninstalled anywhere |
| remote id `../evil` | dropped before prompt |

## 8. Upstream hooks

| File | Inline | Appended |
|---|---|---|
| `Cargo.toml` | member `"crates/zenith_settings_sync"`; `zenith_settings_sync = { path = "crates/zenith_settings_sync" }`; `ring = "0.17"` (§10 Q1) | none |
| fork files (not upstream) | `crates/zenith/Cargo.toml` + `src` (feature, init), `crates/settings_content/src/zenith.rs` (`sync` field + struct) | |

Add the `Cargo.toml` row to `project-docs/plan/02-fork-architecture.md` when 56.1 lands. After 56.1 run `cargo tree -i ring` to confirm one `ring` version (no second copy) *verify*.

## 9. Risks

- GitHub API: truncation, no conditional PATCH, `per_page` and rate limits verified 2026-12-03 (§4.1, §5.2). Still *verify* at 56.4: `history[].version` on the gist object, and that OAuth-app token revocation needs the client secret.
- Lost-update race between two machines in the GET→PATCH window: gists have no conditional write (verified). Detected by the history check, backed up, kept in gist history; not prevented.
- Gist history keeps every revision forever. A passphrase change does not lock out someone who has an old passphrase and the URL: the old revisions stay readable to them. The only cut-off is deleting the gist on github.com and syncing again (it then creates a new one). State this next to `Change passphrase…`.
- PBKDF2 is not memory-hard; a leaked gist with a weak passphrase can be brute-forced offline. 12-char minimum + 600k iterations (R0 S5); argon2 would be stronger (§10 Q1).
- The value scan (T3) is a pattern list, so it is a backstop, not a proof. Encryption is the main protection; strip + scan cover the case where the passphrase leaks.
- `gist` scope grants write to all the user's gists; a stolen token can edit other gists (GitHub has no per-gist scope).
- Secret-name heuristic misses secrets under innocent names (`"value": "sk-…"`); `value_scan.rs` adds a value-pattern backstop (a pattern list, not a proof). Users are told what is never synced, not that everything is safe.
- New upstream settings that run commands will not be in the exec class until someone adds them; review the class list at each upstream sync (add to plan 13 checklist).
- Keymap merge by array index may misplace entries after reorders; falls back to conflict.
- Dev channel: `cx.*_credentials` hits the real Keychain (prompts) by design.
- Keychain squatting by a same-user program: the token and the sync key are saved delete-then-add-only (`replace_github_token`, `replace_sync_key`), which stops Zenith writing into an item whose access list another program set. The add-only write refuses only an entry under the same account; the key's account is the sync id and `load_sync_key` rejects any other account, but the token entry's account (the login) is not compared with `state.login`. Unverified on the real macOS Keychain: the access-list effect of delete-then-add and whether the server-only delete removes every match. Owner check after 56.6.

## 10. Owner questions

| # | Question | Recommendation |
|---|---|---|
| Q1 | Crypto dependency: add `ring` as a direct workspace dep (already compiled into Zenith through rustls; PBKDF2 + AES-GCM), or add two new crates `argon2` + `aes-gcm` for a memory-hard KDF? | **`ring`**: no new code in the app, one `Cargo.toml` line; 600k-iteration PBKDF2 with a 12-char minimum (raised from 8 by review S5) |
| Q2 | Device flow needs a GitHub OAuth App with device flow enabled. Register "Zenith Settings Sync" under the `wp-sigmadevs` org and put its public client id in the source? (owner action; no secret needed) | **Yes, org-owned app**, callback URL unused, device flow on |
| Q3 | UI-11's Zenith Settings pages are not built. Ship the sync section as a dialog (palette + status icon) now and embed the same view in the Settings page when UI-11 lands? | **Yes**: no wait on UI-11, one view reused |
| Q4 | `tasks.json` and `debug.json` contain commands. Leave them out of sync in v1? | **Leave out**; revisit with a per-task confirm if asked |

## Owner answers (2026-12-03, "go with your recommendation")
Q1 `ring` · Q2 yes, the owner registers the "Zenith Settings Sync" OAuth App (device flow) under wp-sigmadevs; steps given at chunk 56.4. **DONE 2026-12-07:** registered under the PERSONAL account `wp-sigmadevs` (it is not an organisation), device flow on, public client id `Ov23liy6tK7LSSDj64CV` (no client secret; never generate one). Ownership can be transferred to an org later without changing the client id. Owner was advised to untick "Expire user access tokens" (the plan has no refresh-token step): CONFIRM the setting before 56.4 is built; if it stays ticked, 56.4 must add refresh handling · Q3 yes, sync section as a dialog until UI-11 · Q4 leave `tasks.json` and `debug.json` out of sync.
