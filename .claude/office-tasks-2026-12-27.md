# Office session tasks — Zenith — written 2026-12-27 at home

Read with the one `.claude/handoff-*.md`. Branch `ui/00-design-tokens`, code at `29bd34c8cd`. Rules: push only on the owner's word; Sonnet builds, Opus reviews, never Fable; every new test must fail without its fix; 30 GiB free before any cargo run.

## 1. First steps

1. `git pull --ff-only origin ui/00-design-tokens`, `git status -sb`, `git log --oneline -8`, `df -g ~`.
2. `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer` (check that the path exists; `xcodebuild -showComponent MetalToolchain` before a bundle).
3. `cargo fetch --locked`: the lock file changed in `651b176eb2`, so this downloads the new library versions once. Until then `--offline` fails.
4. `cargo check --locked -p zenith -p zed`, then the two short test commands under Reproduce in the brief.

## 2. Small tasks (offered to the owner on 2026-12-26, not approved yet: ask)

| # | Task | Tier | Done when |
|---|---|---|---|
| 1 | Next private item: ask the owner to open the private report; section 7, second entry first. Keep the content out of commits and docs | T2, security review | test fails without the fix; Opus says SHIP; neutral commit message |
| 2 | Tool permission menus open again after a held Enter: `crates/settings_ui/src/pages/tool_permissions_setup.rs:1093`, `:1147`. Same idea as `2f5a8e5fa4`. Reproduce first: it is known from the code only. Upstream file: ask for the lines | T1 | a held-Enter test fails without the fix |
| 3 | Old dropdown look: `pages/audio_input_output_setup.rs:85`, `pages/edit_prediction_provider_setup.rs:149`, `pages/llm_providers_page.rs`, the "+N" files menu, the sub-page scope picker | T1 | like the design boards, compared with a screenshot |
| 4 | A test that holds Enter on a font picker inside its real menu (`zenith_pages/select.rs`, next to `test_a_held_enter_chooses_once`) | T1 | fails if the picker stays open |

## 3. Needs the owner

- Look at the What's New page (board 61b).
- In a running build: hold Enter on a theme, then release. The menu should stay closed.
- On a real remote host: open, close and reopen a folder that has its own settings. They should apply each time.
- Answers to the private report: a GitHub notification or an email. Paste questions into the session.
- At home only: 5 empty `.tmp*` folders in `~/Library/Application Support/Zenith/extensions/staging`. Checked empty on 2026-12-27; delete on the owner's word.
- `.claude/settings.local.json.bak` at home: untracked, never `git add` it; the owner deletes it.
- The two old lists `.claude/home-tasks-2026-12-14.md` and `.claude/home-session-2026-12-17.md`: delete them?

## 4. Bigger, after section 2

1. One test app for the owner, then ux-reviewer (Opus) on screenshots: light themes, high contrast, an open menu, several project folders, 650 px width, tooltips, hover card, Find, diff, terminal colours, narrow split, What's New, Close Tab on a pinned tab. A bundle only when the owner asks for one.
2. P1-P5 and the panels: `project-docs/plan/ui/feedback/2026-12-24-mockup-gap-audit.md`.
3. Beta.5: **on hold**, the owner says when.

## 5. Expected failures

- `collab`: 19 `*_postgres` tests fail with `Connection refused` where no Postgres runs, so `cargo test` ends with rc 101.
- `extensions_ui` `test_suggestion_returns_after_failed_install` and `code_lens` tests in parallel: see the end of `project-docs/docs/guides/fork-findings.md`.
