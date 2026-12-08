# Zenith 0.2.0-beta.3 release notes (DRAFT)

Draft of 2026-12-08 against HEAD `02bac358bc` (77 commits, 109 files, +20,137/-356 since `zenith-v0.2.0-beta.2`).
Paste the "Release body" part below the generated header into the draft GitHub Release. The install, Gatekeeper and checksum text is the template in `.github/release-notes-template.md`; the workflow adds it by itself.

Items marked UNVERIFIED have no source in the repo; resolve or delete them before publishing.

## Release body

### What is new

**IDE support for Claude Code**

Zenith runs a local server that Claude Code can connect to. It is off by default. To turn it on, add this to your settings:

```json
{ "zenith": { "ide_server": { "enabled": true } } }
```

Then run `claude` in a Zenith terminal and type `/ide`.

- The first time a Claude Code session connects, a dialog asks you to allow or deny it. You can revoke the consent later.
- Claude Code can read the open files, your current selection, and the diagnostics (errors and warnings), and can ask Zenith to open a file.
- Private files are never sent. The default private list includes `.env` style files, keys, `auth.json`, `.npmrc`, `.netrc`, `.htpasswd`, `id_rsa` and `id_ed25519`. A project can add to the list but cannot remove entries.
- `.git` and any path the project scan excludes are private to every tool.
- The status bar shows the server and a call log.

**Agent tab in the terminal**

A terminal tab running Claude Code shows a bot icon, the session name, and a tag: Running while it works, Waiting when it needs you.

**Terminal restore**

New setting `zenith.terminal.restore`:

| Value | Behaviour |
|---|---|
| `when_opened` (default) | Terminal tabs and their folders come back after a restart. A shell starts when you click its tab. |
| `at_startup` | Shells start at launch (the previous behaviour). |
| `off` | Nothing is restored. |

**Look and layout**

- Zenith Dark is the default theme. Driftwood is still available.
- The title bar is 42 px high.
- Tool-window rails are 40 px wide and show icons only. The setting `zenith.rails.labels` turns the names back on (60 px). It is in Settings > Window & Layout.
- Settings rows show a Modified badge and a Project badge, an accent border, and a reset arrow after the control.
- The Search Everywhere card is 640 px wide.
- Five dialogs use the new dialog frame.
- The threads sidebar no longer opens by itself.

**Restricted Mode**

The title-bar Run, Debug and Rerun buttons and Run Scratch now refuse until the project is trusted, and open the trust dialog.

### Known limits

- Restricted Mode: the keyboard and gutter routes to run are not gated. This covers ⌘⇧R, ⌘⌥R, F4, F5, the gutter run buttons, the tasks modal and the debug panel. A project's own task and debug files are not loaded while the folder is untrusted, so only global or language tasks you start yourself can run.
- `openDiff` is not available yet.
- GitHub settings sync is not available. The client is built; there is no UI.
- Codex over HTTP is not available.
- The IDE integration and the agent tab were checked with Claude Code v2.1.337 only.
- The Waiting tag appears only while the Claude tab is not focused. It clears when you focus the tab.
- Apple Silicon (M1 and newer) only. The build is ad-hoc signed and not notarised, so the first launch needs the steps in the install section.

### Verify the download

```sh
gh attestation verify Zenith-0.2.0-beta.3-aarch64.dmg --repo wp-sigmadevs/zenith --signer-workflow wp-sigmadevs/zenith/.github/workflows/build-mac-dmg.yml
shasum -a 256 -c Zenith-0.2.0-beta.3-aarch64.dmg.sha256
```

The attestation shows this repository's release workflow built the file. The checksum only shows the download is intact.

### Upgrade notes

- If your user settings set `theme.dark` to Driftwood, you keep Driftwood. Only an unset theme changes to Zenith Dark.
- Terminal restore now defaults to `when_opened`. To get the old behaviour set `zenith.terminal.restore` to `at_startup`.
- Rails are narrower (40 px, icons only). Set `zenith.rails.labels` to `true` for names.

## Sources (not part of the release body)

| Claim | Source |
|---|---|
| Restore modes, default | `crates/terminal_view/src/zenith_restore.rs:4`, commit 272347d0b5, fork-findings "Default (2026-12-08)" |
| Run gate scope | `project-docs/docs/guides/fork-findings.md` section "Run gate scope in Restricted Mode"; commits 3e015e3380, 4b3b59f5f7 |
| Agent tab, Claude v2.1.337, Waiting | `project-docs/plan/ui/feedback/2026-12-08-terminal-agent-tab-plan.md`; commits 78d38901e9, a8784c743d, 02bac358bc |
| Driftwood stays selectable | `project-docs/plan/ui/feedback/2026-12-07-ui-00-02-03-theme-review.md` line 27 |
| Private files, `.git` | commits d2c88e01b8, 4a34ab4f0f |
| Upstream layout test failures | UNVERIFIED, left out (no mention in fork-findings) |
