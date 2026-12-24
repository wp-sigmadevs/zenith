<!-- Written by the lead-engineer agent (Opus), 2026-12-24, read-only. -->

> **Owner approved 2026-12-24:** the recommendations in section 7, including the release workflow check and the one line in `auto_update_ui.rs`. Question 3 is settled by GitHub: beta.3 was published 2026-12-09. Build after the upstream merge; re-check line numbers first.

# What's New: build plan

Checked by reading only, at `48ddbf96b7` plus the uncommitted `zenith_about` / `zenith_menus` work. No cargo ran and nothing was rendered. Re-check line numbers after the upstream merge.

## 1. Decision
- **Crate: `zenith_about`.** It already has the version stamp, `release_version`, the updater's stored keys, the toast pattern, the GitHub links and the About window. It is always linked. A new crate would cost 2 root `Cargo.toml` lines for nothing.
- **Why fork code:** a centre tab, a notice and menu rows cannot come from an extension or a language server.
- **New files** in `crates/zenith_about/src/`: `notes.rs` (read the files), `whats_new.rs` (page, action), `updated.rs` (detection, notice). New dependencies, both already in the workspace: `markdown`, `rust-embed`.
- **Upstream lines: 0 needed, 1 recommended** (section 4). No root `Cargo.toml` line, no gpui edit.
- **Not built:** pictures (W5, later), an on/off setting (the notice shows once), restoring the page after a restart.

## 2. "Just updated"
**beta.4 did store something usable.** Every start writes `session_id` and first reads the previous one (`session/src/session.rs:15-22`; beta.4 calls it at `main.rs:388`). `AppState.session.last_session_id()` is therefore `Some` for anyone who ran Zenith before and `None` on a fresh install. It is ready before `zenith::init` (`main.rs:641`, then `:767`).
- Do not use `first_open`: it is written only when the welcome page opens (`zenith_welcome.rs:122`), so someone who always opens a folder may lack it.
- Do not use `zenith-updates-last-check`: it is written only after a successful check (`check.rs:501-504`).

**New key:** `zenith-whats-new-seen` in `KeyValueStore`, holding the highest version handled. beta.4 and today's builds use the same database (`RELEASE_CHANNEL` is `stable` in both).

`decide(current, seen, ran_before)`:

| Case | Result |
|---|---|
| Dev build (`release_version` is `None`) | nothing, never writes |
| No key, no earlier session (fresh install) | write the version silently |
| No key, earlier session (from beta.4 or older) | show |
| `seen` < current (semver, so beta.9 < beta.10 < stable) | show |
| `seen` == current | nothing |
| `seen` > current (downgrade) | nothing, key kept, so going up again does not repeat it |
| Unreadable database | nothing |
| Junk value in the key | treat as no key |

- **Written when shown:** the write goes inside the closure given to `show_app_notification`, which runs when a workspace builds the notice (`notifications.rs:676-690, 2003-2055`). A crash before that shows it next start; quitting without closing it does not bring it back.
- **Several windows:** it shows in each; closing one closes all (`notifications.rs:2059`). Opening the page also dismisses it.
- **Accepted edge:** a fresh install that crashes before `zenith::init` gets one wrong notice.

## 3. Notes format
Changes to each file:
1. Add `Released: 2026-12-24` above `## Release body`.
2. Use `### New`, `### Improved`, `### Fixed` in the body. In beta.3 and beta.4, only rename `### What is new` to `### New`.

- **Allow-list:** the page shows only those three sections, from `## Release body` only. The draft preamble, Sources, Known limits and any unknown heading are never displayed. GitHub still gets the whole body.
- **Section rules** copy the awk in `script/zenith-release-notes` (code fences, `##` ends the body).
- **Embedding:** `util::fs_embed!` (`util.rs:854`; pattern `grammars.rs:8-13`) on `project-docs/docs/release-notes`, `include = ["zenith-v*.md"]`. New files are picked up without a list. The full file, Sources included, sits compressed in the binary; it is already public in the repo.
- **Rendering:** reuse `markdown::MarkdownElement`, one entity per section, no language registry.
- **Which versions:** a release build lists versions up to its own, newest 5. A dev build lists all, drafts included.
- **Current version has no notes:** the page says "There are no notes for this version.", links to GitHub, and lists older ones.
- **Release check:** a tag without a file already fails before the build (`build-mac-dmg.yml:83-88`). Add `script/zenith-whats-new-check VERSION [DIR]` and one workflow step after it. It gets the body by calling `zenith-release-notes` with a one-line template, then fails on:
  - a missing or bad `Released:` date
  - none of the three sections, or an empty or repeated one
  - `![` or `<img`

  It is a separate script because about 13 fixtures of the existing one would otherwise need rewriting.

## 4. Can Zed's own notice appear today?
**Not in normal use; one leftover path exists.**
- It needs the stored key `auto-updater-should-show-updated-notification`. The only writer is `auto_update.rs:870`, inside `update()`, which fails at `:749-752`.
- `alpha.1` had no such guard (beta.1 on do). If its Zed updater ever ran, the key could still be there. `notify_if_app_was_updated` (`auto_update_ui.rs:349`) has no guard, so that user would see the **Delta** advert, because our base version 1.32.0 is above 1.22.0 (`:207-214`).
- The test action is registered only on Nightly and Dev (`:42-49`).
- **Fix, 1 line:** replace the call at `auto_update_ui.rs:36` with a `// Zenith:` comment. The function is `pub`, so no dead-code warning.

## 5. Page and notice
**Notice:** `MessageNotification::zenith("Updated to Zenith <v>", None, Sparkle, Accent)`, button "What's New", close button, no suppress button. It never takes focus or hides itself.

**Page:** an `Item` with tab "What's New" and no toolbar.

| Part | Spec |
|---|---|
| Column | centred, full width up to `W_MODAL` (640), padding 24, one vertical scroll, background `colors.background` |
| Title | "What's New in Zenith", `FS_DISPLAY`, semibold |
| Version block | version `FS_TITLE` semibold, Beta badge (`release_tag_label`, `Tone::Warn`), date `FS_SMALL` muted, link "View on GitHub"; the row wraps |
| Sections | `FS_HEAD` semibold plus icon: New `Sparkle` accent, Improved `BoltFilled` muted, Fixed `Check` success |
| Body | `MarkdownStyle::themed(Editor)`, overridden to `FS_BASE`, line height 1.5, code `FS_SMALL` |
| Older versions | `border_variant` line, "Earlier versions", same blocks, then "All releases on GitHub" |
| Empty | `EmptyState` "No release notes in this build" plus the GitHub button |

- **Light and dark:** theme colours only; muted text through `tokens::readable_on`.
- **420 px:** no breakpoint; text wraps, code blocks scroll sideways.
- **Keyboard:** context `ZenithWhatsNew` in `assets/keymaps/zenith.json`. Tab / Shift-Tab use `FocusNextControl` / `FocusPreviousControl`; Up/Down scroll 40 px; Home/End go to the ends. Page Up/Down need two small actions, because the base keymap sends them to the ends. Focus starts on the page root.
- **Screen reader:** title `Heading` level 1, version 2, section 3. The markdown element exposes nothing, so each body gets `Role::Label` with a plain-text label.
- **Links:** `on_url_click` opens `https://` only. Links inside notes are mouse-only, so the GitHub button is the keyboard route.
- **Opening:** `show()` uses the active, else the front, workspace window. Plain `with_active_or_new_workspace` would open a new window from About (`workspace.rs:13279-13306`). An open page is re-activated, not duplicated.
- **Pictures (W5):** `assets/images/whats-new/<version>/*.webp` or `.png`, already bundled by `assets.rs`. At most 3 per version, 200 KB each, 1280 px wide, alt text required. The page uses `image_resolver`; the script rewrites paths to tag-pinned GitHub URLs.

## 6. Chunks
Build after the upstream merge. Builders are Sonnet, T2 reviews Opus.

| Chunk | Tier | Files | Owner, reviewers |
|---|---|---|---|
| W1 notes and check | T2 (CI, line loop) | both notes files, `notes.rs`, `feed.rs` (`notes_url(version)` helper), `zenith_about/Cargo.toml`, new script and its test, workflow step, `check-release-workflow` plus its test | rust-core + release-ops; Opus code-reviewer, security |
| W2 page | T1 | `whats_new.rs`, action `zenith_about::WhatsNew`, `zenith.json` | gpui-ui; code-reviewer, accessibility, ux |
| W3 notice | T1 | `updated.rs`, `init`; upstream line in its own commit | rust-core; code-reviewer |
| W4 entries | T1 | `bar_items.rs` `help()`: `Item("What's New", "zenith_about::WhatsNew")` after Welcome Screen; About: `ZButton::link` on the version row | gpui-ui; code-reviewer, ux |
| W5 pictures | later | | |

W4 waits until the other agent's `window.rs` and `zenith_menus` work is committed.

**Tests (each must fail without its change)**

| # | Test | Expected |
|---|---|---|
| 1 | `decide("0.2.0-beta.5", None, true)` | Show |
| 2 | same, `ran_before` false | Remember |
| 3 | seen `0.2.0-beta.5` | Nothing |
| 4 | `beta.10` over seen `beta.9`; `0.2.0` over seen `0.2.0-beta.9` | Show, Show |
| 5 | current `beta.5`, seen `beta.6` | Nothing; key still `0.2.0-beta.6` |
| 6 | `dev` and `0.0.0-dev.g0123456`, `ran_before` true | Nothing; key absent |
| 7 | seen `junk`, `ran_before` true | Show |
| 8 | notice due, no workspace yet; then open one | key absent, then `7.8.1` and notice present |
| 9 | two workspaces, dismiss in one | gone in both |
| 10 | click "What's New" | one page in that window; notice gone |
| 11 | parse a file with preamble, `### New`, `### Known limits`, `## Sources` | only New; no `Draft of`, no `Claim` |
| 12 | `## x` or `### Fixed` inside a code fence | stays body text |
| 13 | every embedded file | valid date, at least 1 section, no `UNVERIFIED`; beta.3 and beta.4 present |
| 14 | list for `0.2.0-beta.4` with a beta.5 file present; for `dev` | `[beta.4, beta.3]`; all three |
| 15 | current version has no file | "There are no notes for this version." plus older ones |
| 16 | action dispatched twice | 1 page item |
| 17 | About link with one workspace open | still 1 workspace window, page open, About closed |
| 18 | 420x700, dark and light | every block's bounds within 0..420 |
| 19 | `down`; `tab enter` | scroll offset changes; opened URL is `.../releases/tag/zenith-v0.2.0-beta.4` |
| 20 | body link `http://x.test`, then `https://x.test` | nothing opened; opened |
| 21 | check script: good file; no date; `Released: 2026-13-40`; no section; empty `### New`; `![a](b)` | rc 0; the other five rc 1 |
| 22 | workflow without the new step | `check-release-workflow` rc 1 |
| 23 | Help menu shape and labels | 7 entries; "What's New" after "Welcome Screen" |

Two existing tests must grow, with nothing removed: `HELP_SHAPE` and its labels (`zenith_menus/src/tests.rs:2294, 2331`), and `test_tab_order_with_build_hash` (`["check","licences","copy","close","whats-new","hash"]`).

**Gates** (unpiped, quote rc; `df -g ~` must show 30 GiB or more)
```
CARGO_INCREMENTAL=0 cargo check -p zenith
CARGO_INCREMENTAL=0 cargo nextest run -p zenith_about -p zenith_menus -p zenith
CARGO_INCREMENTAL=0 cargo test -p zenith_about --features util/debug-embed notes
./script/clippy -p zenith_about
script/test-zenith-release-notes ; script/test-zenith-whats-new-check ; script/test-check-release-workflow ; script/check-release-workflow
script/zenith-whats-new-check 0.2.0-beta.4
```
W3 also: `cargo check -p auto_update_ui`. The third command runs the release embedding path, which normal tests skip; its flag form is unverified.

**Screenshots (real app):**
1. Page, dark and light, wide.
2. Page at 420 px, including the beta.3 table and a code block.
3. Notice, dark and light.
4. Help menu.
5. About with the link.

To see the notice, quit Zenith, then use a throwaway `--user-data-dir`: start a dev build once, then a build stamped with `ZENITH_VERSION`. **Never run a stamped test build on the real data folder:** a high fake version would silence later notices.

**Docs (docs-editor):** plan 02 hook row for `auto_update_ui.rs:36`, UI-13 section, `DOCS.md` release-notes row, release-compliance (run both scripts before tagging), HANDOFF beta.5 list.

## 7. Owner questions
1. **Show "Upgrade notes" and "Known limits" in the app too?** No. Keep the three approved sections; put any step a user must take first under New.
2. **Leave all the old beta.3 and beta.4 text under "New", without sorting it?** Yes. The published GitHub pages do not change.
3. **Is 9 December 2026 right for beta.3?** That is the tag's commit date; please confirm.
4. **Add the CI step that stops a tag whose notes the page cannot read?** Yes.
5. **Switch off Zed's own "updated" notice with the one upstream line?** Yes.
6. **If someone quits without closing the notice, should it stay gone?** Yes. It is "first start only", and Help > What's New remains.

## Issues
- **RISK** — Zed's Delta advert can still appear for a machine whose alpha.1 ran Zed's updater. Fix: W3 upstream line.
- **RISK** — `zenith_about/src/window.rs` and `zenith_menus` have another agent's uncommitted changes. Fix: W4 waits.
- **RISK** — a local release build may miss a newly added notes file if `zenith_about` is not rebuilt. Tagged CI builds change `ZENITH_VERSION`, which should force it. Fix: touch the crate.
- **RISK** — the beta.4 text names Zed ("From upstream Zed"). I read it as allowed upstream credit. Fix: owner may reword.
- **NOT DONE** — pictures, and collapsing older versions.
- **UNKNOWN** — beta.3's table at 420 px, screen-reader output, and the release embedding path: none were run.
- **UNKNOWN** — whether the merge changes `markdown`, `fs_embed!` or the notification code. Fix: re-check before W1.
- **UNKNOWN** — there is no mockup board for this page; ux-reviewer can only judge it against the Welcome page.
