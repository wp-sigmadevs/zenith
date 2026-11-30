# Zenith Security Audit — 2026-11-30

Scope: All `crates/zenith*` crates (28 crates), `.github/workflows/`, and `script/` evaluated against F1 (Injection & Code Execution), F2 (Client-Side Security), F3 (Auth & Permissions), F4 (Files & Cloud Infra), and F5 (Supply Chain & Actions).

**Summary:** No **Critical** or **High** vulnerabilities found. **1 Medium** and **2 Low** findings open, and **1 Low** fixed, in build/packaging scripts and CI workflow; all `crates/zenith*` Rust crates passed verification.

---

## Findings

### [Medium — F5 Supply Chain] Unpinned `cargo install` branch and `npm install --global` in `script/bundle-mac`
- **Location:** `script/bundle-mac:78-81`, `script/bundle-mac:312-318`
- **Details:**
  - Line `80`: `cargo install cargo-bundle --git https://github.com/zed-industries/cargo-bundle.git --branch zed-deploy` tracks a mutable branch without `--rev` or `--locked`.
  - Line `316`: `npm install --global dmg-license minimist` has no version pin or lockfile integrity check.
- **Mitigation Status:** CI (`.github/workflows/build-mac-dmg.yml:88-117`) mitigates both by pre-installing `cargo-bundle` at `--rev 2be2669972dff3ddd4daf89a2cb29d2d06cad7c7 --locked` and setting `ZENITH_SKIP_DMG_LICENSE=1`. Local runs without those flags/pre-installs still hit the unpinned installs.
- **Recommendation:** Pin `cargo-bundle` to the commit SHA with `--locked` and remove/pin the `dmg-license` install in `script/bundle-mac`.

### [Low — F4 Temp File Race] Predictable `/tmp/zed-certificate.p12` path in `script/bundle-mac`
- **Location:** `script/bundle-mac:153-155`
- **Details:** `echo "$MACOS_CERTIFICATE" | base64 --decode > /tmp/zed-certificate.p12` writes to a fixed path in world-writable `/tmp` when `can_code_sign=true` (unlike line `298`, which uses `mktemp`).
- **Recommendation:** Use `mktemp` for the temporary `.p12` file and remove it via `trap`.

### [Low — F5 Supply Chain] Unverified binary downloads in `script/squawk` and `script/setup-sccache`
- **Location:** `script/squawk:21-31`, `script/setup-sccache:57-64`
- **Details:** Inherited upstream helper scripts download and execute `squawk` and `sccache` via `curl` without SHA-256 checksum verification.
- **Recommendation:** Verify SHA-256 checksums before extracting/executing downloaded binaries.

### [Low — F5 Supply Chain] Abbreviated 10-char `--rev` for `phpantom_lsp` in `build-mac-dmg.yml` — FIXED
- **Location:** `.github/workflows/build-mac-dmg.yml:104-109`
- **Details:** `cargo install phpantom_lsp` uses `--locked` and all `uses:` actions are pinned to 40-hex SHAs, but `--rev b759b41da6` uses a 10-character short SHA rather than a full 40-hex commit SHA.
- **Status:** Fixed: pinned to `--rev b759b41da61efc31c66e823245cc0118ef5f87bb` with `--locked`. `script/check-release-workflow` (rule 5) now rejects unpinned `cargo install --git` lines (line-based lint; folded YAML scalars and `&&` chains are not parsed), i.e. those without a 40-hex `--rev` and `--locked`.

---

## Verified Clean (`crates/zenith*`)

- **`zenith_deploy`**:
  - `src/sftp.rs`: `build_args` enforces `is_plain` on host/username, passes `--`, forces `BatchMode=yes` and `StrictHostKeyChecking=yes`; `quote`/`batch_line` block control chars, `\`, glob metacharacters, and lines `>= 1024` bytes.
  - `src/ftp.rs`: FTPS uses `http_client_tls::tls_config()`, refuses to connect if `suppaftp` trace logging would log passwords, enables `set_passive_nat_workaround(true)`, and redacts passwords in errors.
  - `src/remote_path.rs`, `src/transport.rs`, `src/on_save.rs`: Rejects `/`, `\`, `..`, `.`, and control chars; downloads into `0o700` temp dirs (`0o600` files, 64 MiB cap) and atomically renames; auto-upload requires explicit single-file save, local unshared worktree, confirmation fingerprint match, and `check_real_path` symlink guard.
  - `src/config.rs`, `src/secrets.rs`: Passwords skipped in `servers.json` (`0o600` in `0o700` dir); Keychain secrets bound to length-prefixed `target_account`.
- **`zenith_http`**:
  - `src/upload.rs`, `src/editor_actions.rs`: `< path` uploads and `.env` reads reject symlinks, FIFOs/dirs, oversized files (50 MiB / 1 MiB), and require canonicalized paths inside the project root.
  - `src/zenith_http.rs`: Restricts schemes to `http`/`https`, disables automatic redirects (`NoFollow`, max 5), blocks redirects to loopback/link-local/`localhost` from non-local origins, and strips sensitive headers cross-origin.
  - `src/history.rs`: `0o700`/`0o600` storage with secret masking across headers, URLs, JSON, form, and multipart bodies.
- **`zenith_local_settings_trust`**:
  - `src/zenith_local_settings_trust.rs`: Filters `vendor`, `node_modules`, `wp-includes`, `wp-admin`, and user/session library roots before loading local settings/tasks/debug configs.
- **`zenith_php_tools`**:
  - `src/zenith_php_tools.rs`: `read_regular` uses `O_NONBLOCK` + `is_file()` + size caps; `download_composer` verifies SHA-256; `install` runs only bundled manifests inside `~/.local/share/zenith/tools/php/<profile>`; `worktree_trust` + `folder_inside` gate project tool execution.
  - `src/php_config.rs`, `src/phpantom.rs`: `resolve_inside_project` canonicalizes `.phpantom.toml` inside `root`; `phpantom::sync` reads only user settings and falls back only to the bundled binary next to `current_exe()`.
- **`zenith_inspections`**:
  - `src/zenith_inspections.rs`, `src/since_branch.rs`: Requires `project.is_local()` and `worktree_trusted`; runs git with `GIT_HARDENING`, `--end-of-options`, `--`, and `check_base`.
- **`zenith_local_history`**:
  - `src/store.rs`, `src/capture.rs`, `src/recover.rs`: `0o700`/`0o600` DB, parameterized SQL, `.env*`/`wp-config.php` excluded, 64 MiB zstd cap, `O_NOFOLLOW`/`O_EXCL` and canonical containment checks.
- **`zenith_scratches`**:
  - `src/zenith_scratches.rs`: `inside_store` canonicalizes paths inside the scratch store; `validate_name` blocks traversal; exclusive create and `fs.trash` delete.
- **`zenith_templates` & `zenith_refactor`**:
  - `TrustedWorktrees::can_trust` / `check_inside_project` enforce worktree trust and symlink-free canonical containment before writes/deletes.
- **`zenith_external_libraries`, `zenith_laravel`, `zenith_nextjs`, `zenith_wordpress`, `zenith`, `zenith_agent_review`, `zenith_menus`**:
  - All indexers gate on `worktree_trusted` and bounded `read_regular`; remaining crates contain no process spawning, `unsafe`, or direct filesystem mutation sinks.
