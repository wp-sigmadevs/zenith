# UI-56: Settings Sync via a GitHub gist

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
- Opened by action `zenith_settings_sync::Open` (palette "settings sync: open") and by clicking the status-bar icon. Built as a `DialogFrame` view so UI-11's Zenith page can embed the same view (§10 Q3).
- Signed out: GitHub icon, title "Settings Sync", body "Keep your Zenith settings in a private, encrypted gist on your GitHub account.", primary `Sign in with GitHub`, muted "Opens github.com. Zenith only touches the one gist it creates."
- Signed in: "Signed in to GitHub as @login", `Sign out`; switch "Sync settings across machines"; checkboxes `Settings`, `Keymap`, `Snippets`, `Themes`, `File templates`, `Extensions list`; "Last synced 12:04" or the error; `Sync now` (primary); `Change passphrase…`; link `Open gist on GitHub`; muted "Never synced: API keys, tokens, passwords, MCP/agent server env, binary paths, window layout, recent projects, trusted folders."
- Label rule: never "Sign In" alone (upstream title bar `crates/title_bar/src/title_bar.rs:1241` already has a "Sign In" for the upstream account) and never "Zenith account" (no service, UI-52). Always "Sign in with GitHub" inside the Settings Sync surface.

### Status-bar icon (right side, `add_right_item` as `zenith_look.rs:64`)
- Hidden when sync is off. `IconName::ArrowCircle` muted = synced (tooltip "Settings synced 12:04"); same icon accent + rotating = syncing; `IconName::Warning` = needs you (conflict, passphrase, sign-in expired, extension prompt waiting; tooltip names it); `IconName::XCircle` error colour = failed (tooltip = error). Click opens the section. AccessKit role button, label = tooltip text.

### Sign-in flow (OAuth device flow)
1. `Sign in with GitHub` → POST device code → `AlertDialog` (Tone::Info, icon Github): "Enter this code on GitHub", the user code in mono 20 px with `Copy`, primary `Open github.com` (opens `verification_uri`, copies the code), secondary `Cancel` (Esc). Muted countdown "Code expires in 14:32".
2. Polling in the background (interval from GitHub, `slow_down` +5 s, hard deadline = `expires_in`).
3. Success → `GET /user` → login → token to Keychain → find or create the gist (§5.1) → passphrase prompt.
4. Errors: denied → toast "Sign-in cancelled on GitHub"; expired → dialog body "The code expired." + `Try again`.

### Passphrase prompt (once per machine)
- First machine: "Choose a sync passphrase", two password fields (masked, `Show` toggle), body "Your settings are encrypted with it before they leave this Mac. GitHub cannot read them. You will type it once on each machine. If you forget it, the synced copy cannot be recovered." Primary `Encrypt and sync` disabled until both match and length ≥ 8 (shorter = inline error).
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
| Atomic file write | yes | `Fs::atomic_write` `crates/fs/src/fs.rs:157` | none |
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
| T1 | **Token theft** from disk or logs | Token only in the macOS Keychain (`zenith-settings-sync:github`), via `cx.*_credentials` directly; never in `settings.json`, state file, logs, error strings or panics (`Debug` of the token type prints `***`). Scope `gist` only. Sign out deletes it and links github.com/settings/applications (an OAuth app cannot revoke without its client secret *verify*) | `test_token_debug_is_redacted`, `test_state_file_has_no_token` (56.4) |
| T2 | **Gist leak** (secret gists are unlisted, URL is guessable by anyone who sees it) | Whole payload AEAD-encrypted with a passphrase key the server never sees; only the envelope header is plain (magic, version, KDF params, salt, sync id, generation, nonce). Secrets are stripped **before** encryption anyway (defence in depth) | 56.1, 56.2 |
| T3 | **Secrets uploaded** (MCP env, API keys, db/deploy passwords, licence keys) | Strip by path deny-list + secret-name rule at any depth; then **re-parse the stripped text and re-scan; any hit = refuse to upload that file** (fail closed; lesson from the HTTP masking rounds, fork-findings 2026-11-26) | 56.2 table |
| T4 | **Wrong-gist overwrite** (another user gist, a stale id, a gist id typed by an attacker) | Store gist id + sync id locally. Before every PATCH: `GET /gists/{id}`, require owner login == token login, exactly the file `zenith-settings-sync.json`, its envelope magic and the stored sync id. Any mismatch = stop, status "needs you". Only PATCH that one file name; never DELETE a gist; never list-and-write. Create only when the user confirms none was found | `test_patch_refused_*` (56.4) |
| T5 | **Malicious content on pull** (attacker with the token but not the passphrase) | AES-256-GCM authenticates header (as AAD) + payload: a forged or edited gist fails to decrypt → nothing applied, status error "Synced data failed its integrity check" | `test_tampered_*` (56.1) |
| T6 | **Rollback** (attacker restores an older genuine revision from gist history) | `generation` u64 in AAD; local state keeps the highest seen; remote generation < seen = refuse pull, status "needs you" with `Use it anyway` | `test_rollback_refused` (56.3) |
| T7 | **Untrusted input parsing** (also a genuine but broken or huge payload) | Response body read capped at 2 MiB, gist file content ≤ 1.5 MiB, plaintext ≤ 1 MiB, ≤ 300 files, each ≤ 256 KiB, `serde(deny_unknown_fields)` on envelope + payload, `format` must equal 1 (higher = "Update Zenith to sync"), path allowlist (§4.3), every JSON file must parse with `parse_json_with_comments` before writing, `settings.json` must parse as `SettingsContent`, keymap as `KeymapFile` *verify type name*; a failure skips that file and keeps local | 56.2, 56.3 tables |
| T8 | **Settings that run commands or redirect traffic** applied silently | Executable class (§4.4) is diffed on pull; any change needs the confirm prompt. Machine-local executables (binary paths) are never synced at all. `tasks.json` / `debug.json` not synced (§10 Q4) | `test_exec_class_*` (56.2), `test_pull_waits_for_exec_confirm` (56.5) |
| T9 | **Path traversal / symlink escape** when writing pulled files | Paths only from the allowlist, no `..`, no absolute, no `\`, names `[A-Za-z0-9._ -]{1,96}`; resolved target must stay under `config_dir()` after canonicalizing the parent; refuse to write through an existing symlink | `test_path_rules` (56.2) |
| T10 | **Data loss** (pull overwrites local edits, lost update between machines) | Every local file a pull changes or deletes is copied to `data_dir()/settings_sync/backups/<utc-stamp>/` first (keep last 20 runs); conflicts always prompt; push only after a fresh GET shows the base we merged from; overwritten remote revisions stay in gist history | 56.3, 56.5 |
| T11 | **Device-flow hang / spam** | Poll loop honours `interval`, `slow_down`, and a hard deadline = `expires_in` (cap 900 s); Cancel drops the task | `test_poll_stops_at_deadline` (56.4) |
| T12 | **Keychain stall** | 120 s timeout as `zenith_deploy/src/secrets.rs:9`; timeout = status error, no retry loop | `test_keychain_timeout_is_error` (56.4) |

Out of scope: an attacker who has the Mac unlocked (has the Keychain), an attacker who knows the passphrase and the token.

## 4. Data

### 4.1 Gist
- One secret gist, description `Zenith settings sync (encrypted). Do not edit.`, one file `zenith-settings-sync.json` = the envelope. API: `POST /gists`, `GET /gists/{id}`, `PATCH /gists/{id}`, `GET /gists?per_page=100` (find), `GET /user` *verify all*. File content above 1 MB comes back `truncated: true` with a `raw_url` *verify*: treat `truncated` as an error (payload is capped below it).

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
{ "written_at": "2026-12-03T12:04:11Z", "machine": "<hostname hash, 8 hex>",
  "files": { "settings.json": { "sha256": "<hex>", "text": "..." }, "keymap.json": {..},
             "snippets/php.json": {..}, "themes/my.json": {..}, "templates/PHP Class.php": {..} },
  "extensions": ["php", "blade"] }
```
- Path allowlist: `settings.json`, `keymap.json`, `snippets/<name>.json`, `themes/<name>.json`, `templates/<name>` (depth 1 *verify* the template dir layout in `zenith_templates/src/template.rs`). Extension ids `[a-z0-9_-]{1,64}`, ≤ 200.
- `sha256` is over the stripped text; it is checked after decrypt (mismatch = reject payload).

### 4.4 Field classes in `settings.json` (paths are JSON key paths; `*` = any key)

| Class | Paths | Push | Pull |
|---|---|---|---|
| Secret (never leaves) | any key the secret-name rule flags at any depth; `context_servers.*.env`, `context_servers.*.headers`, `agent_servers.*.env`, `lsp.*.binary.env`, `dap.*.binary.env` *verify path*, `terminal.env`, `language_models.*.api_key` if present | stripped, then re-scan must be clean | local value kept |
| Machine-local | `zenith.sync`, `lsp.*.binary`, `dap.*.binary`, `node`, `journal.path`, `ssh_connections`, `zenith.php_tools.php_binary`, `zenith.open_project.window`, `terminal.working_directory`, `terminal.detect_venv` | stripped | local value kept |
| Executable / redirect (synced, confirmed) | `terminal.shell`, `context_servers.*.command`, `context_servers.*` (url), `agent_servers.*` (command/args), `formatter`, `languages.*.formatter`, `language_models.*.api_url`, `edit_predictions.*.api_url`, `proxy`, `server_url` *verify each key name in `crates/settings_content/src`* ; keymap bindings whose action is `terminal::SendText`, `terminal::SendKeystroke`, `workspace::SendKeystrokes`, `task::Spawn` | synced | changed value ⇒ confirm prompt (§1) |
| Everything else | | synced | applied |

Struct anchors for the builder: `LspSettings.binary` `project.rs:275`, `BinarySettings{path,arguments,env}` :313, `DapSettingsContent.env` :483, `ContextServerCommand{path,args,env}` :598, `NodeBinarySettings` :1046, `JournalSettingsContent.path` `settings_content.rs:1220`, `SshConnection` :1464, `ProjectTerminalSettingsContent{shell,env,detect_venv}` `terminal.rs:15-30`, `agent_servers` `settings_content.rs:214`.

### 4.5 Local state `data_dir()/settings_sync/state.json` (0600)
`{ "gist_id", "sync_id", "login", "generation_seen", "files": { "<path>": { "base_sha256", "base_text" } }, "extensions_base": [..], "extensions_ignored": [..] }`. `base_text` is the stripped text (no secrets) and feeds the 3-way merge. No token, no key.

### 4.6 Settings key `zenith.sync` (machine-local, never synced)
`{ "enabled": false, "settings": true, "keymap": true, "snippets": true, "themes": true, "templates": true, "extensions": true, "debounce_seconds": 5 }` (debounce clamped 2..=300).

## 5. Sync algorithm

### 5.1 Find or create (first run on a machine)
1. Stored gist id → GET → checks of T4 → done.
2. None: list the user's gists (paginate, stop at 10 pages), keep those with file `zenith-settings-sync.json`. 0 → `AlertDialog` "Create a private gist for Zenith settings?" → POST. 1 → use it (passphrase prompt decrypts it). >1 → choose dialog listing id + updated time.

### 5.2 One run (startup, after debounce, `Sync now`)
1. Collect local: read each enabled file, strip (§4.4), re-scan; hash. A file that fails the re-scan is skipped with a toast naming the file and key path.
2. GET gist → checks → decrypt → validate (T7) → generation check (T6).
3. Per file, with L = local hash, R = remote hash, B = `base_sha256` (∅ = absent):

| L vs B | R vs B | L vs R | Action |
|---|---|---|---|
| = | = | | nothing |
| ≠ | = | | push L |
| = | ≠ | | pull R (exec-class diff ⇒ confirm first) |
| ≠ | ≠ | = | base := L, nothing written |
| ≠ | ≠ | ≠ | **conflict**: back up local, prompt Keep local / Use remote / Merge |
| B = ∅, L = ∅ | R ≠ ∅ | | pull R |
| B = ∅, R = ∅ | L ≠ ∅ | | push L |
| B = ∅ | L, R ≠ ∅, L ≠ R | | conflict (merge base = empty) |
| L = ∅, B ≠ ∅ | R = B | | delete remote entry (snippets/themes/templates only; `settings.json`/`keymap.json` never deleted) |
| L = B | R = ∅, B ≠ ∅ | | back up, delete local (snippets/themes/templates only), toast with backup path |

4. Pull writes: backup, then for `settings.json`/`keymap.json` re-insert the local secret + machine-local values into the remote text with `replace_value_in_json_text` (comments kept), parse-check, `atomic_write`. SettingsStore picks the change up through its existing watcher.
5. If anything to push: build payload from the post-merge local set, `generation = max(seen, remote) + 1`, encrypt, PATCH. Then GET once: if the revision before ours in `history` is not the one we read in step 2 *verify field*, another machine wrote in between → next run handles it as a normal pull/conflict (its revision is in history, nothing is lost).
6. Update `state.json` (bases, generation) only after the PATCH and writes succeed.

- Echo: our own writes fire the watcher; their hash equals the new base ⇒ no push.
- One run at a time (a `Task` slot; a trigger during a run sets "run again once").
- Offline / 5xx: status error, retry on next trigger only; no background retry loop. 401 → status "sign in again", token deleted.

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

### 56.1 Crate, envelope, crypto (pure)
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
| 1.6 MiB input | `Err` too large, before JSON parse |

### 56.2 Collect, strip, classify, path rules (pure)
- Files: `src/strip.rs`, `src/files.rs`, `src/secret_name.rs` (copy of `zenith_http/src/history.rs:20-90` with a `shortcut:` note pointing to plan 15).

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

| Input (exec class diff, old → new) | Expected |
|---|---|
| `terminal.shell` `"zsh"` → `"/tmp/evil"` | `[("terminal.shell", ..)]` |
| `context_servers.a.command` unchanged, `theme` changed | `[]` |
| keymap adds `["terminal::SendText", "rm -rf ~\n"]` | 1 hit |
| `language_models.openai.api_url` changed | 1 hit |

| Path | Expected |
|---|---|
| `settings.json`, `snippets/php.json`, `themes/a b.json`, `templates/PHP Class.php` | `Ok` |
| `../x`, `/etc/passwd`, `snippets/../settings.json`, `snippets\\a.json`, `tasks.json`, `snippets/a/b.json`, `themes/.json`, name of 97 chars | `Err` (each) |
| target whose parent is a symlink out of `config_dir` (FakeFs) | `Err` |
| extension id `php`, `blade-2` / `PHP`, `../x`, 65 chars | Ok / Err |

### 56.3 Decision engine, merge, backups, state (pure + FakeFs)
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
| 21 backup runs | oldest removed, 20 left |
| `state.json` written | mode 0600, contains no `"ghu_"`/`"gho_"` and no key bytes |

### 56.4 GitHub client, device flow, Keychain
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

### 56.5 Runtime: watchers, debounce, startup, Sync now, status item
- Files: `src/runtime.rs`, `src/status_item.rs`; settings struct `ZenithSyncSettingsContent` in `crates/settings_content/src/zenith.rs` (fork file).
- `#[gpui::test]`:

| Input | Expected |
|---|---|
| sync off, edit `settings.json` | 0 HTTP calls |
| on, 3 edits within 2 s, debounce 5 | exactly 1 run, 5 s after the last edit |
| startup with stored gist + key | 1 run |
| pull writes `keymap.json` | watcher event, no push (echo) |
| `Sync now` during a run | exactly 1 more run after it ends |
| pulled change in exec class, no answer yet | file not written; status `NeedsYou` |
| network error | status `Failed`, no retry until next trigger |
| status item | hidden when off; tooltip strings exact: `"Settings synced 12:04"`, `"Settings sync needs you: keymap.json conflict"` |

### 56.6 UI: sign-in, passphrase, conflict, exec confirm, section dialog
- Files: `src/ui/*.rs` on UI-55 `AlertDialog`/`DialogFrame`, `ZButton`, `ZCheckbox`, a masked `ZField` *verify kit name*.
- Tests: `test_passphrase_mismatch_disables_primary`, `test_passphrase_min_length` (7 chars ⇒ error text "Use at least 8 characters"), `test_wrong_passphrase_keeps_focus`, `test_conflict_enter_keeps_local`, `test_conflict_escape_writes_nothing`, `test_exec_confirm_enter_applies_without_these`, `test_device_code_copy_button`, `test_labels_never_say_zed` (scan all strings in the crate for `Zed`), Tab order tests as UI-55.
- Reviewers: security-engineer, Opus, accessibility-engineer.

### 56.7 Extensions list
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

- GitHub API details (truncation, `history`, no conditional PATCH, OAuth token revocation) are from memory *verify* before 56.4.
- Lost-update race between two machines in the GET→PATCH window: no conditional write on gists *verify*; mitigated by history check + backups, not prevented.
- PBKDF2 is not memory-hard; a leaked gist with a weak passphrase can be brute-forced offline. 8-char minimum + 600k iterations; argon2 would be stronger (§10 Q1).
- `gist` scope grants write to all the user's gists; a stolen token can edit other gists (GitHub has no per-gist scope).
- Secret-name heuristic misses secrets under innocent names (`"value": "sk-…"`); value-pattern scanning not planned. Users are told what is never synced, not that everything is safe.
- New upstream settings that run commands will not be in the exec class until someone adds them; review the class list at each upstream sync (add to plan 13 checklist).
- Keymap merge by array index may misplace entries after reorders; falls back to conflict.
- Dev channel: `cx.*_credentials` hits the real Keychain (prompts) by design.

## 10. Owner questions

| # | Question | Recommendation |
|---|---|---|
| Q1 | Crypto dependency: add `ring` as a direct workspace dep (already compiled into Zenith through rustls; PBKDF2 + AES-GCM), or add two new crates `argon2` + `aes-gcm` for a memory-hard KDF? | **`ring`**: no new code in the app, one `Cargo.toml` line; 600k-iteration PBKDF2 with an 8-char minimum |
| Q2 | Device flow needs a GitHub OAuth App with device flow enabled. Register "Zenith Settings Sync" under the `wp-sigmadevs` org and put its public client id in the source? (owner action; no secret needed) | **Yes, org-owned app**, callback URL unused, device flow on |
| Q3 | UI-11's Zenith Settings pages are not built. Ship the sync section as a dialog (palette + status icon) now and embed the same view in the Settings page when UI-11 lands? | **Yes**: no wait on UI-11, one view reused |
| Q4 | `tasks.json` and `debug.json` contain commands. Leave them out of sync in v1? | **Leave out**; revisit with a per-task confirm if asked |

## Owner answers (2026-12-03, "go with your recommendation")
Q1 `ring` · Q2 yes, the owner registers the "Zenith Settings Sync" OAuth App (device flow) under wp-sigmadevs; steps given at chunk 56.4 · Q3 yes, sync section as a dialog until UI-11 · Q4 leave `tasks.json` and `debug.json` out of sync.
