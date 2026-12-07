> [!IMPORTANT]
> Remove this line to confirm you've reviewed this PR before submitting.

<div align="center">

<img src="project-docs/brand/zenith-icon-512.png" alt="Zenith logo" width="160" height="160">

# Zenith

**IDE depth. Editor speed.**

A native, GPU-rendered code editor for PHP, WordPress and Laravel developers, built to give you PhpStorm-style tooling without the JVM.

[Download](https://github.com/wp-sigmadevs/zenith/releases/latest) · [Features](#what-you-get) · [Status](#status) · [FAQ](#faq) · [Build](#build-from-source) · [Docs](project-docs/README.md)

[![Release](https://img.shields.io/github/v/release/wp-sigmadevs/zenith?include_prereleases&label=release&color=6c8cff)](https://github.com/wp-sigmadevs/zenith/releases/latest)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE-GPL)
[![Platform](https://img.shields.io/badge/macOS-Apple%20Silicon-lightgrey)](#download)

<img src="project-docs/docs/screenshots/splash-preview.png" alt="The Zenith splash screen: a mountain at sunrise with the tagline IDE depth. Editor speed." width="640">

<sub>Splash screen design preview.</sub>

</div>

> [!WARNING]
> **Pre-release.** Apple Silicon macOS only. Many features are built, tested and reviewed but have not all been used in the running app yet, so expect rough edges. See [Status](#status) for what is done and what is not.

## Why Zenith

PhpStorm is the standard for PHP because of everything around the editor: deployment, local history, inspections, an HTTP client, framework awareness. It is also heavy. Light editors are fast, but you assemble the rest yourself from plugins.

Zenith takes a fast, native editor core and builds the missing PhpStorm-class tooling on top of it, for the way PHP, WordPress and Laravel developers work. It is a fork, built in the open, and credits its upstream below.

**If you use this PhpStorm feature, Zenith has a counterpart:**

| You reach for | In Zenith |
|---|---|
| Search Everywhere (double Shift) | Search Everywhere with All, Classes, Files, Symbols, Hooks and Actions tabs |
| Recent Files | Recent Files |
| Local History | Local History: browse, revert, recover after an external change |
| Deployment (FTP/SFTP) | Deployment over FTP, FTPS and SFTP, upload on save, Keychain passwords |
| HTTP Client | HTTP client with gutter run, history, cURL import |
| Scratch files | Runnable scratch files |
| TODO tool window | TODO panel with author and age filters |
| Inspections and Problems | Project-wide inspections, with a "new since branch" view |
| Live templates, postfix completion | Live templates and postfix completion |
| File templates, New PHP Class | Templates with PSR-4 placement |
| External Libraries | External Libraries node and PHP Include Paths dialog |

## What you get

### Familiar chrome, native speed
A PhpStorm-style title bar with project switcher and run widget, a bottom navigation bar, tool-window stripes, hover cards, thin indent guides, parameter hints and a quick-fix bulb. Built in Rust on a GPU renderer: there is no JVM in the process.

### Real PHP intelligence, set up for you
- The **PHPantom** language server is the default, with code lens on, and a build of it is bundled in the app.
- **Toolchain on demand**: PHPCS, PHPCBF, PHPStan, Pint and PHP CS Fixer are offered per project profile, and installed only after you say yes.
- Project-wide **inspections** and a Problems panel.
- **Refactoring** on the same rails.

### Made for WordPress, Laravel and Next.js
- **WordPress**: hook-aware tooling for plugin and theme work.
- **Laravel**: route-name completion inside `route()` strings.
- **Next.js and React**: route-path completion in `href` and `router.push`.

### Ship from the editor
- **Deployment**: server profiles, mappings, excluded paths, Test Connection, a Remote Host panel, upload on save.
- **HTTP client**: run requests from the gutter, session history, Basic and Bearer auth, file uploads.
- **Agent review queue**: see exactly what an AI agent changed before you accept it.

### Works with your AI agents
*Pre-release: built and tested, not yet checked in the running app.*

Zenith can run a local, token-protected server so `claude` in Zenith's terminal sees your open file and selection.

- Every connection must be approved in a dialog first.
- Private files (`.env`, keys, `.git`) are never exposed.
- Codex over HTTP and diff review are planned.

<div align="center">
<img src="project-docs/docs/screenshots/2026-11-27-round2/r3-search-everywhere.png" alt="Search Everywhere with tabs for All, Classes, Files, Symbols, Hooks and Actions" width="520">
&nbsp;
<img src="project-docs/docs/screenshots/2026-11-27-round2/r2-deployment-dialog-host-and-user-hidden.png" alt="The Deployment dialog, with host and username hidden" width="520">
</div>

## Built to be trusted

Opening a project you did not write should not run its code.

- A **trust gate** covers project-controlled settings, tasks and tool execution. Untrusted folders stay inert.
- `.env` values are **redacted** on screen by default.
- The terminal prompt makes only two hardened `git` calls and never `git status`, so a hostile repository's filters cannot execute code when you open a terminal.
- Deployment shows a clear warning for plain FTP, uses strict host-key checking for SFTP, and never writes passwords to `servers.json`.
- Every release is **built by CI from a tag** with a **build-provenance attestation**, so you can prove a download came from this repository.

Found a problem? See [SECURITY.md](SECURITY.md).

## Download

Latest build: <https://github.com/wp-sigmadevs/zenith/releases/latest>

1. Download the `.dmg` for Apple Silicon and drag Zenith to Applications.
2. The build is ad-hoc signed and **not notarised**, so macOS blocks the first launch. Open **System Settings → Privacy & Security → Open Anyway**, or run `xattr -dr com.apple.quarantine /Applications/Zenith.app`. The release notes repeat these steps.
3. Optional, recommended: verify the download.

```sh
gh attestation verify <file> --repo wp-sigmadevs/zenith
```

## Status

| Area | State |
|---|---|
| Editor chrome, Search Everywhere, Recent Files, scratches, TODO | ✅ built |
| PHP language server, toolchain install, inspections, refactoring | ✅ built |
| WordPress, Laravel, Next.js tools, live templates, postfix | ✅ built |
| Local History, Deployment, HTTP client, agent review queue | ✅ built |
| IDE server for Claude Code (file, selection, diagnostics, openFile, consent dialog) | 🔨 built, app check pending |
| Test runner UI | ⬜ planned |
| Git merge and interactive rebase UI | ⬜ planned |
| Docker and remote interpreters | ⬜ planned |
| Database tool | ⬜ planned |
| Settings sync (GitHub gist, encrypted) | ⬜ planned |
| Composer and npm panel, bookmarks | ⬜ planned |
| Xdebug profiler and code coverage | ⬜ planned |
| PhpStorm settings migration | ⬜ planned |
| Linux and Windows builds | ⬜ not planned yet |

🔨 means built, not yet checked in the running app.

"Built" means implemented, tested and code-reviewed. It does **not** yet mean every screen has been used by many people. The detailed plans and current state live in [`project-docs/`](project-docs/README.md).

## FAQ

<details>
<summary><b>Is it ready for daily use?</b></summary>

Not yet for client work you cannot afford to lose time on. It is pre-release. Try it on a side project, keep your current editor installed, and tell us what breaks.
</details>

<details>
<summary><b>Does it run on Intel, Linux or Windows?</b></summary>

No. Apple Silicon macOS only for now.
</details>

<details>
<summary><b>Do I need PHP and Composer installed?</b></summary>

No. Zenith offers to install the PHP tools it needs per project, into its own folder, and only after you agree. Your own tools on the project or system path are used first.
</details>

<details>
<summary><b>Why is the first launch blocked by macOS?</b></summary>

Builds are not yet notarised with an Apple Developer ID. Follow the steps in [Download](#download). You can verify the build came from this repository with `gh attestation verify`.
</details>

<details>
<summary><b>How does Zenith relate to its upstream editor?</b></summary>

Zenith is a fork of [Zed](https://github.com/zed-industries/zed). The upstream provides the editor core: rendering, text engine, language-server plumbing and extensions. Zenith adds its own code in the `zenith_*` crates and keeps edits to upstream files small, so upstream changes can be merged in regularly.
</details>

<details>
<summary><b>What is the licence?</b></summary>

GPL-3.0-or-later, with some crates under Apache-2.0. See [License](#license).
</details>

## Build from source

You need Rust (the version is pinned in `rust-toolchain.toml`), full Xcode, `cmake` and about 80 GB of free disk.

```sh
git clone https://github.com/wp-sigmadevs/zenith.git
cd zenith
cargo run            # debug build; the first build takes 30 to 60 minutes
script/bundle-mac    # release .app and .dmg
```

macOS setup details: [`docs/src/development/macos.md`](docs/src/development/macos.md).

## Contributing

Issues and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the project rules in [CLAUDE.md](CLAUDE.md). The plans for every feature are in [`project-docs/plan/`](project-docs/plan/README.md); pick an item that is not started.

## Built on Zed

Zenith is a fork of [Zed](https://github.com/zed-industries/zed) by Zed Industries and exists because of their editor core. It is not affiliated with or endorsed by Zed Industries; "Zed" is their trademark.

## License

GPL-3.0-or-later; some crates are Apache-2.0. See [`LICENSE-GPL`](LICENSE-GPL), [`LICENSE-APACHE`](LICENSE-APACHE) and each crate's licence file. The source for every build is in this repository at the release tag.
