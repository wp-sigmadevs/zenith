# Zenith 0.2.0-beta.4 release notes (DRAFT, ON HOLD)

DRAFT of 2026-12-09 against HEAD `d0d0d3ec14` (7 commits since `zenith-v0.2.0-beta.3` @ `b01ac01261`). Beta.4 is ON HOLD: the owner holds the release, and the upstream sync is parked at branch `sync/upstream-9c4be02`. Upstream sync items are not listed because nothing is merged.
The workflow puts the "Release body" section below on the release page, above the install, Gatekeeper and checksum text from `.github/release-notes-template.md`. Commit this file before tagging. Check it with `script/zenith-release-notes 0.2.0-beta.4 wp-sigmadevs/zenith`.

Items marked UNVERIFIED have no source in the repo; resolve or delete them before publishing.

## Release body

### What is new

**Confirm before you lose a running agent**

Quit, Restart and closing a window now ask first when a terminal tab is running Claude Code (working) or another program that is not a shell, such as `npm`. An idle shell, an agent that waits for you, and `tmux`, `screen`, `less`, `more`, `man`, `top` and `htop` never ask. To turn the question off:

```json
{ "zenith": { "terminal": { "confirm_quit_with_running": false } } }
```

**The IDE server is on by default**

The local server that Claude Code connects to now starts without a setting. The first time a client connects, the same allow or deny dialog appears. To turn the server off:

```json
{ "zenith": { "ide_server": { "enabled": false } } }
```

Setting `claude_code_lockfile` to `false` also stops Claude Code from finding it.

**Driftwood is the default dark theme again**

Zenith Dark is still bundled and selectable.

**Updates**

A beta build is now offered newer betas by default. Set `zenith.updates.beta` to `false` to get stable releases only, or `true` to get betas on any build.

### Known limits

- The quit question does not cover terminals inside the agent panel.
- Apple Silicon (M1 and newer) only. The build is ad-hoc signed and not notarised, so the first launch needs the steps in the install section.

### Upgrade notes

- The IDE server runs after the update unless you turn it off. Each client still needs your allow.
- If you chose Zenith Dark in beta.3 through the default, you now get Driftwood. Set `theme.dark` to `Zenith Dark` to keep the old look.
- From beta.4 on, releases are published as normal releases, not marked pre-release.

## Sources (not part of the release body)

| Claim | Source |
|---|---|
| Quit guard, ignore list, setting | commits 5932a6fa1c, 0f0c49ee0a; `crates/terminal_view/src/zenith_agent_tab/quit_guard.rs:15`; `crates/settings_content/src/zenith.rs:89` |
| Agent panel terminals not covered | `project-docs/docs/guides/fork-findings.md` "Quit guard coverage (2026-12-09)" |
| IDE server default on | commit d0d0d3ec14; `crates/zenith_ide_server/src/zenith_ide_server.rs:66` |
| Driftwood default | commit db42f3419a; `assets/settings/default.json:12` |
| Betas offered to beta builds | commit 642b8a8119; `assets/settings/default.json` `zenith.updates` comment |
| Normal releases, not pre-release | commit 0f730b22be |
| Agent tab status dot | already in beta.3 notes, not repeated |
| Whether `zenith.updates.beta: true` forces betas on a stable build | UNVERIFIED (default.json comment says "set true or false to force") |
