# Owner asks 2026-12-09: plans from Opus reviews (nothing built from these yet)

Status: PLANS ONLY, except where marked. Code at HEAD `1b67dbaedd` unless noted. The owner decides each plan.

## 1. Comment completion (BUILT, pushed 1aa79cedb4)

`/*` + Enter continues with ` * ` in every language. Fork fn `zenith_comment_delimiter_for_newline` at the end of `crates/editor/src/input.rs`, one hook at the doc-comment call; CSS gets the `/*` auto-close bracket in `crates/grammars/src/css/config.toml`. Off switch = existing `extend_comment_on_newline`. SCSS/PHP configs come from extensions (not in the repo), so SCSS gets ` * ` but no automatic `*/` until the extension changes. Open, low confidence: a template literal starting `/*` may get a stray ` * `; `/*ˇ*` in real JS now gives ` * ˇ*`. Not checked in the rendered app. Tests: `test_zenith_newline_block_comment_*`.

## 2. Built-in prompt, p10k look (PLAN, owner decisions pending)

The owner's work Mac uses `powerlevel10k/powerlevel10k` through Oh My Zsh. Zenith ALREADY ships a ZDOTDIR prompt: `crates/terminal/src/terminal.rs` ~:660-743 (private 0700 `data_dir()/zdotdir`, refuses symlinks), applied ~:1229-1242 (macOS, local, interactive, non-task, ZDOTDIR unset), robbyrussell-style, off when `~/.oh-my-zsh` exists. Plan = upgrade, not rebuild:

- Own ~150 lines of pure zsh copying the p10k look (apple, `%~`, branch, `*N`, right prompt check/cross + clock). Not vendored p10k (needs the gitstatusd binary, writes under `~/.cache`, upstream says very limited support). In p10k `*N` = N STASHES (`!` unstaged, `+` staged, `?` untracked).
- No dirty counts (`git status` runs filter drivers, see fork-findings). Branch read from `.git/HEAD` in zsh, stashes = lines of `logs/refs/stash`; branch text sanitised (`[[:alnum:]._/-]`, 40 chars, `%` doubled).
- Fork file `crates/terminal/src/zenith_prompt.rs` + `zenith_prompt/{zshenv,zprofile,zshrc,zlogin}.zsh` via `include_str!`; setting `zenith.terminal.prompt: "auto"|"off"` (default auto); upstream touches 4/5 (mod line, enabled(cx) line, one apply call replacing the 14-line block, default.json). Detection: leave alone if PROMPT/RPROMPT changed, `$ZSH`, p10k, starship, pure, spaceship, prezto.
- Fonts: `Symbols Nerd Font Mono` is already bundled (`assets/fonts/symbols-nerd-font`, MIT; `default.json` `font_fallbacks`; test `zenith_look/src/tests.rs:464`). Codepoints E0B0/E0B2/E0A0/F179/F017 are UNVERIFIED in that font.
- BROKEN now (non-OMZ users): macOS `/etc/zshrc` sets the zsh history file under `${ZDOTDIR:-$HOME}` while ZDOTDIR points at Zenith's dir, so history lands in `~/Library/Application Support/Zenith/zdotdir`. Also ZDOTDIR leaks to child shells and is set for bash/fish users; `%` in branch names is unescaped.
- Chunks: C1 move + fixes + setting (tests via `zsh -i -c` in a temp HOME), C2 p10k look, C3 glyph test in `gpui_apple zenith_tests`, C4 docs. Tier T2 (every shell, untrusted repo files): Opus plan, gates, Opus R1/R2, cap 3.
- Owner decisions (recommended): default on yes; dirty counts none; keep compinit/aliases/AUTO_CD/SHARE_HISTORY/arrow search yes; OMZ with no theme = configured yes; bash later, fish never; no first-run dialog.

## 3. Warp-like terminal features (PLAN STOPPED by the owner, nothing delivered)

Rough ranking, unverified: P1 OSC 133 shell integration through the same ZDOTDIR script + prompt jump + a history dropdown; P2 ghost autosuggestions + completion popup (paths, git, npm scripts, artisan, wp-cli); P3 command blocks; P4 CLI specs and AI suggestions (opt-in). Do NOT build a custom input editor replacing pty input (vim/tmux/fzf). Risks: secrets in history (never upload), escape-sequence spoofing (host-input only, nonce), alt-screen disable, SSH has no integration. Re-run the Opus plan when the owner wants it.

## 4. PhpStorm gutter context menu (PLAN, owner decisions pending; suggested file UI-57-gutter-context-menu.md)

Screenshot items: Annotate with Git Blame | Add Bookmark F3, Add Mnemonic Bookmark… ⌥F3 | Soft-Wrap, Configure Soft Wraps… | Appearance ▸, Configure Gutter Icons…. Upstream already has a gutter menu (`crates/editor/src/editor.rs` ~:4462-4726, opened from `element/mouse.rs` ~:802-818; `set_custom_context_menu` does NOT cover the gutter) and bookmarks (`bookmarks.rs`, workspace DB). Plan: new `crates/zenith_menus/src/gutter_menu.rs` (zenith_menus already depends on editor), 2 upstream touches (call site at `editor.rs` ~:6223 + an appended block with `set_gutter_menu_builder`), keep upstream's menu for rows with a breakpoint or run status.

- M1 menu shell + Git Blame + Bookmark + Soft-Wrap check + Configure items as `zed::OpenSettingsAt` links + F3 to `editor::ToggleBookmark` (T1, ~3 h).
- M2 Appearance ▸ with check marks writing user settings (line numbers, gutter icons, indent guides, whitespace, breadcrumbs, wrap guides, inlay hints; the real PhpStorm list is UNVERIFIED, needs an owner screenshot).
- M3 mnemonic bookmarks = UI-17 17.1-17.4. M4 real dialogs only if the links are refused.
- No accelerator underlines (ContextMenu has none; a shared upstream change). F3 is Mission Control on Mac keyboards.
- Decisions (all recommended yes): Settings links, breakpoint rows keep the upstream menu, skip underlines, Appearance persists, no default key for `ShowGutterMenu`.

## 5. UI-14.2 Search Everywhere (plan approved 2026-12-09; build PARTIAL, uncommitted)

See `UI-14-search-everywhere.md` §11. The owner stopped the builder mid-way: UNREVIEWED, ungated edits sit in the tree in `crates/zenith_search/{Cargo.toml,src/zenith_search.rs,src/se_view.rs}`, `crates/picker/src/render.rs` (the one ListBox line) and `Cargo.lock`. The builder's last words included "revert that unrelated reformat": check `git diff` for a stray reformat before keeping anything. Next session: read the diff, finish 14.2a (tabs, 44 px search row, dim), run `cargo nextest run -p zenith_search -p picker`, clippy, `cargo check -p zenith`, then review, then 14.2b.

## 6. Soft wrap

Default stays `"soft_wrap": "none"` (PhpStorm parity). Per-file wrap comes from the gutter menu (section 4). The owner can set `"soft_wrap": "editor_width"` in user settings; whether that stops before the minimap is UNKNOWN.
