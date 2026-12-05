---
name: phpantom-missing-binary-facts
description: Where phpantom binary path is set/checked, how the missing-binary notice and Disable work (2026-12-05)
metadata:
  type: reference
---

- `crates/zenith_php_tools/src/phpantom.rs::sync` (called from PhpStatus on worktree/settings change) is the only place `lsp.phpantom.binary.path` is read/written; `missing_binary` + `notify_missing` live there. Spawn error comes from stock Zed (path in user settings no longer a file).
- Disable = user `languages.PHP.language_servers` with `!phpantom`; `resolve_language_servers` does NOT let `!x` beat an enabled `x` in the same list, so `without_phpantom` removes the enabled entry.
- Install = clear stale `binary.path` + `restart_phpantom`; the PHP extension then downloads its own phpantom (extensions/work/php/phpantom_lsp-*). Needs the php extension installed.
- `update_settings_file_with_completion` applies the store (`set_user_settings`) before the oneshot fires, so restarting after `await` sees new settings.
- BSD sed: `sed -i '/x/d' file` fails (needs `-i ''`); use python for edits.
- PhpStatus status item renders "PHP x.y" at the right of the status bar (verified by screenshot 2026-12-05); popover/palette entry points are tested in zenith_php_tools.rs.
