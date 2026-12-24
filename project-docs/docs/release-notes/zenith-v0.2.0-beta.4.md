# Zenith 0.2.0-beta.4 release notes (DRAFT)

Draft of 2026-12-24 against HEAD `7e80705f97` (510 commits since `zenith-v0.2.0-beta.3`, upstream merges included). The owner holds the release until the pull request into `develop` is merged.
The workflow puts the "Release body" section below on the release page, above the install, Gatekeeper and checksum text from `.github/release-notes-template.md`. Commit this file before tagging. Check it with `script/zenith-release-notes 0.2.0-beta.4 wp-sigmadevs/zenith`.

Released: 2026-12-24

## Release body

### New

**Settings Sync (experimental)**

Zenith can now keep your settings, keymap, snippets and themes the same on several Macs. It is off by default. Open it from the Settings Sync button in the title bar, sign in with GitHub and choose a passphrase.

- Your files are encrypted on your Mac with that passphrase, then stored in a secret GitHub gist. The passphrase is never uploaded. Without it the synced copy cannot be read, so keep it safe.
- If both sides changed, Zenith asks which copy to keep.
- If a synced change could run a program on this Mac, Zenith shows it and asks first.
- Zenith makes a backup before it replaces a file.
- You can choose what syncs, and change the passphrase later.

**Search Everywhere, Recent Files and Find in Files**

- Search Everywhere has tab pills, results grouped under headers, and key hints that are always visible.
- Recent Files has a preview at your last position, a switch between opened and edited files, and tool windows in the list. You can remove an entry.
- Find in Files groups results by file. Its scope menu can include libraries or only changed files, and it tells you when a pattern is wrong.

**Menus in PhpStorm order**

The File, Edit, View, Navigate, Run, Window and Help menus follow the PhpStorm layout. File > Open Recent lists your recent projects. Shortcuts shown in the menus now match the keys that work.

**Send to Claude Code**

Select code and press ⌘⌥K, or use the editor's right-click menu, to send the selection to a connected Claude Code session.

**The IDE server is on by default**

The local server that Claude Code connects to now starts without a setting. The first time a client connects, Zenith still asks you to allow or deny it. To turn the server off:

```json
{ "zenith": { "ide_server": { "enabled": false } } }
```

Setting `claude_code_lockfile` to `false` stops Claude Code from finding it. Other MCP clients can connect over HTTP if you set `mcp_http` to `true`. This is experimental.

**Restricted Mode**

- Every way to start a task or a debug session is now blocked until you trust the project. In beta.3 only the title-bar buttons were.
- A banner and a title-bar badge show when a project is restricted. You can also take trust back from the title bar.

**Terminal**

- Quit, Restart and closing a window now ask first when a terminal is running a working Claude Code session or another program, such as `npm`. An idle shell, an agent that waits for you, and `tmux`, `screen`, `less`, `more`, `man`, `top` and `htop` never ask. To turn the question off, set `zenith.terminal.confirm_quit_with_running` to `false`.
- The built-in zsh prompt has a new look. It stays out of the way if your shell already has a prompt. Set `zenith.terminal.prompt` to `off` to turn it off.
- Bangla text is readable in the terminal.
- A restored terminal tab starts its shell as soon as it is shown.

**Editor and PHP**

- Enter inside a block comment continues it with `*`, in every language.
- PHPCS underlines the whole token. ⌥Enter offers "PHPCBF: fix the whole file".
- Password and passphrase fields show centred dots.

**Look**

- Driftwood is the default dark theme again. Zenith Dark is still included.
- The line under the title bar is gone.
- Notifications share one style.

**Updates**

A beta build is now offered newer betas by default. Set `zenith.updates.beta` to `false` to get stable releases only, or to `true` to get betas on any build.

**From upstream Zed**

This release merges recent work from Zed, including faster editor drawing, several memory leak fixes, Quick Look in the project panel, and more kinds of Mermaid diagram.

### Known limits

- Settings Sync is experimental. Keep your own copy of important settings.
- Settings Sync stores the list of your installed extensions, but another Mac cannot install from that list yet.
- Settings Sync may ask for your passphrase again after you install a new build.
- Restricted Mode does not block external agents, or formatting with a project's own Prettier.
- The quit question does not cover terminals inside the agent panel.
- MCP over HTTP has not been tested with a real client yet.
- Apple Silicon (M1 and newer) only. The build is ad-hoc signed and not notarised, so the first launch needs the steps in the install section.

### Upgrade notes

- **Updating from beta.3:** beta.3 does not offer newer betas by default. Add `{ "zenith": { "updates": { "beta": true } } }` to your settings and run Check for Updates, or install the DMG from this page. You can remove the setting after the update.
- Deployment: FTP, FTPS and SFTP passwords saved by builds from before 2026-11-23 are not found any more, because Keychain entries are now tied to user, host, port and protocol. Enter each saved password once more in Deployment Settings (Remote Host panel).
- HTTP client history: URLs are now stored without `user:password@`, and without default ports or uppercase schemes. More field names are masked (`pin`, `otp`, `cvv`, `ssn`, card numbers, `tokens`, `refresh` and others).
- The IDE server runs after the update unless you turn it off. Each client still needs your allow.
- If you had Zenith Dark only because it was the beta.3 default, you now get Driftwood. Set `theme.dark` to `Zenith Dark` to keep the old look.
- From beta.4 on, releases are published as normal releases, not marked pre-release.

## Sources (not part of the release body)

| Claim | Source |
|---|---|
| Sync off by default, what syncs | `crates/settings_content/src/zenith.rs` `ZenithSyncSettingsContent` |
| Encryption, passphrase key | `crates/zenith_settings_sync/src/envelope.rs` (AES-256-GCM, PBKDF2) |
| Conflict, exec confirm, backup, passphrase change | commits 9148fb5317, 6874f5178f, 1f6deca518, 8e4461d50a |
| Extension list has no install step | UI-56 56.7c not built; `crates/zenith_settings_sync/src/extensions.rs` header |
| Passphrase asked again after an install | seen by the owner 2026-12-24; cause not proved |
| Search Everywhere, Recent Files, Find in Files | UI-14 14.2-14.3, UI-16 16.1-16.3, UI-15 15.1-15.4 |
| Menus, Open Recent, shortcuts | UI-07b B1-B7; commit f7945a837b |
| Send to Claude Code | commits da6e53834b, 29259687cc; `assets/keymaps/zenith.json:206` |
| IDE server default on; HTTP default off, untested | commit d0d0d3ec14; `assets/settings/default.json` `ide_server`; HANDOFF §2 row 06.8a |
| Run gate covers tasks and debug | commits 5493c80423, 1852364e6c; `crates/zenith_trust/src/run_gate.rs` |
| External agents, Prettier not gated | `project-docs/docs/guides/fork-findings.md` "Dialog claims vs code" |
| Quit guard, ignore list, setting | commits 5932a6fa1c, 0f0c49ee0a; `crates/terminal_view/src/zenith_agent_tab/quit_guard.rs` |
| Agent panel terminals not covered | fork-findings "Quit guard coverage (2026-12-09)" |
| Prompt, Bangla, restored tab | commits 81e36266c1, 47d3486fee, 4d23b4e48b |
| Block comments, PHPCS, PHPCBF | commits 7bc22511ac, 0b7841b115, ab2d796e33 |
| Masked dots, title-bar line, toasts | commits baa45bc3f7, 29e9f5841b, fd8b8de23a, 43b541a6ca |
| Driftwood default | commit db42f3419a; `assets/settings/default.json` |
| Betas offered to beta builds; `true` forces them | commit 642b8a8119; `crates/zenith_about/src/check.rs:53` `effective_beta` |
| Deployment passwords, HTTP history | `project-docs/docs/guides/release-compliance.md` pending lines, added 2026-11-29 (fd763334c9); on no earlier release page |
| Normal releases, not pre-release | commit 0f730b22be |
| Upstream items | merges ce71de1007, d0c9fa5b27; upstream #67202, #67920, #67815, #67824 |
