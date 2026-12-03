---
name: worktree-write-block
description: Supercharger abs-path hook blocks Edit/Write in sibling worktrees (~/GithubRepos/zenith-updates) unless .supercharger.json has additionalRoots
metadata:
  type: project
---

Edit/Write on `/Users/radiustheme/GithubRepos/zenith-updates/...` fail with "absolute path outside project root" (project root = `~/GithubRepos/zenith`). Seen 2026-12-03 on the UI-13 task.

**Why:** Supercharger `abs-path` check. A block is final: do not fall back to Bash cp/heredoc/sed to write the same files.

**How to apply:** Before starting work in a sibling worktree, try one Edit; if blocked, stop and hand back BLOCKED asking the caller to add `{"additionalRoots": ["/Users/radiustheme/GithubRepos"]}` to `/Users/radiustheme/GithubRepos/zenith/.supercharger.json` (or run the work from a session rooted in the worktree). Reads, git and cargo in the worktree work fine.

Facts gathered for the Nerd Font item (still valid unless upstream moved): `load_embedded_fonts` at `crates/zed/src/main.rs:2295` loads every `fonts/**/*.ttf` via `asset_source.list("fonts")`; `Assets::load_fonts` at `crates/assets/src/assets.rs:51` does the same (assets lib has `test = false`). Terminal fallbacks: `terminal_element.rs:1208` uses `terminal.font_fallbacks` else buffer fallbacks (replaces, not merges). Nerd Fonts latest 2026-12-03: v3.5.1, NerdFontsSymbolsOnly.zip sha256 fdca3682534f6f65e1ccb2345b0362ccf67d9b8eca7c8025330946e93e2473bc, MIT LICENSE in zip; `SymbolsNerdFontMono-Regular.ttf` 2610012 bytes.
