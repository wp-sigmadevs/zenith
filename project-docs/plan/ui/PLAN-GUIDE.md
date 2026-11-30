# How to write a Zenith UI plan (read fully before writing)

Goal: one plan per feature that turns a mockup board into the running Zenith app. The plans are BUILT BY WEAKER MODELS (Google Antigravity "agy" and opencode "Big Pickle"). They cannot research, cannot guess GPUI APIs, and will copy what you write. So every plan must be researched against the real code in this checkout and written so a junior can execute it step by step without making a design or architecture decision.

## Inputs (read, never edit)
- Repo: `/Users/radiustheme/GithubRepos/zed` (branch `develop`). Zenith = fork of Zed. Read `CLAUDE.md` (root) and `project-docs/docs/guides/fork-findings.md` first.
- Boards v3: `project-docs/mockups/claude-design-v3/<group>/<NN>-<name>.html` + `.png` (look at the PNG with Read, read the HTML for exact px/tokens) and `NOTES.md` per group. Tokens: `project-docs/mockups/claude-design-v3/tokens.css`. Motion: `MOTION.md`. Board rules: `BOARD-GUIDE.md`.
- Original boards: `project-docs/mockups/claude-design/*.dc.html` (Main, Narrow, Run, ToolWindows, SearchEverywhere, Debugging, Components, AgentReview, AgentPopover, HookHover, InlineAgentEdit). Render if you need to see one (headless Chrome, see BOARD-GUIDE.md) into your scratchpad folder only.
- Feature plans: `project-docs/plan/NN-*.md` (what the feature does, its status, decisions). `project-docs/plan/34-claude-design.md` (what of the look is already built), `44-phpstorm-parity-round1.md`.
- Code: `crates/zenith_*` (fork crates), upstream crates (`workspace`, `title_bar`, `ui`, `theme`, `gpui`, `editor`, `project_panel`, `git_ui`, `terminal_view`, `debugger_ui`, `agent_ui`, `settings_ui`, `keymap_editor`, `onboarding`, ...), `assets/settings/default.json`, `assets/keymaps/zenith.json`, `assets/themes/`.
- Foundation plan (wave 2 only): `/private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-00-*.md` and `UI-01-*.md`. Use ITS token→theme-key mapping and ITS component names. Never invent another mapping.

## Output
Write ONLY to `/private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/`, one file per plan: `UI-NN-<slug>.md` (IDs are assigned in your brief). Never write into the repo, never into a `.claude` dir, never run git commands that change anything, never push, never use the Artifact tool, never use any Fable model. Read-only shell (grep, ls, cargo metadata, rg) is fine. Do not build (`cargo build/check` costs disk; the disk is shared) unless your brief says so.

## Research rules (this is what makes the plan good)
1. Gap first. For every element on the board, find what the code does today: cite `path:line` and the symbol. Status per element: BUILT (matches), PARTIAL (exists, looks/behaves different: say how), MISSING, UPSTREAM-HEAVY (needs a large upstream edit), OUT (on hold / owner decided against, e.g. plan 43 AI terminal is on hold).
2. Verify every API you tell the builder to call: open the definition and cite it (`crates/ui/src/components/button/button.rs:NN fn style(...)`). If you cannot find an API, say so and design around what exists. Never write "*verify*" in build steps; resolve it now or move it to Open questions.
3. Respect fork rules: new code in `zenith_*` crates (GPL-3.0-or-later); upstream files get ONE-line hooks (or a block appended at the end of the file when one line is impossible); count and list every upstream line touched. Title bar: Zenith UI is ONE section (a 6th section panics). Do not edit upstream default keymaps: use `assets/keymaps/zenith.json`. Nothing user-visible says "Zed" except the upstream credit (About) and "Zed Agent". Changing `assets/settings/default.json` means the touched crates' tests must run.
4. Prefer, in order: setting/theme default → existing upstream component with a Zenith style → language server / extension → `zenith_*` crate code → upstream hook. Say why when you go lower.
5. Measurements: give every size in px with its token name (`--h-tab 36px`), every colour as token → theme key (from UI-00). GPUI uses `px()`/`rems()`; state which (UI text: rems from 16px base unless the code around uses px; check how `ui` does it).
6. States: list every state the board shows (default, hover, focus, selected, disabled, empty, loading, error, running, success) and how each is produced in code.
7. Keyboard and a11y: every action has a named action (`actions!` / `#[derive(Action)]`), a key binding in `zenith.json` if the board shows one (macOS glyphs → keymap syntax), is reachable from the command palette, and has a visible focus ring. Tooltips on icon buttons.
8. Assumptions on the board (see the group NOTES.md: invented shortcuts, proposals) go to Open questions for the owner, not into build steps as facts.

## Plan file template (use these headings, in this order)

```
# UI-NN — <Feature name>

| | |
|---|---|
| Boards | v3 `gN-.../NN-name.html` (+ original `X.dc.html`) |
| Feature plan | project-docs/plan/NN-*.md (status) |
| Depends on | UI-00, UI-01, ... (and feature plans that must land first) |
| Tier | T0 / T1 / T2 (workflow tiers: T2 = security, untrusted input parsing, CI, auth, process spawning from project config) |
| Size | S / M / L, number of chunks, rough builder-hours |
| Upstream lines | total upstream lines touched (list in §6) |
| Crates | zenith_x (new/existing), upstream crates hooked |

## 1. Target (what the board shows)
Region by region, with px + tokens + states. Copy exact strings from the board (labels, shortcuts). Note anything on the board that is decoration only.

## 2. Today (verified in code)
Table: element | status (BUILT/PARTIAL/MISSING/UPSTREAM-HEAVY/OUT) | where (`path:line`) | gap.

## 3. Decisions
Each decision with the reason and the rejected option. Things that need the owner go to §10, not here.

## 4. Design → code mapping
Table: board element | GPUI building block (component/element + file:line) | theme key / setting | size.

## 5. Build chunks
Chunk = one commit, builds and passes its tests alone, ≤ ~400 lines diff. For each chunk:
### Chunk N.k — <title>
- Goal (one line), files to create/edit (exact paths).
- Steps: numbered, concrete. Include code skeletons with REAL types, imports and signatures from this checkout (cite file:line of each API used). For edits to existing files, give the anchor (a unique existing line to find) and the exact text to insert; never rely on line numbers alone.
- Settings (key, type, default, JSON schema location) and actions (name, namespace, binding in zenith.json with context).
- Tests: names, what each asserts with literal values (`#[gpui::test]`, `TestAppContext`, `VisualTestContext`, FakeFs). A test must fail without the change.
- Gate commands (exact):
  `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target`
  `df -h ~` (stop if < 30 GiB free)
  `cargo check -p zenith` ; `cargo nextest run -p <crates>` ; `cargo clippy -p <crates> --tests -- -D warnings`
- Commit message (conventional: `feat(<crate>): ...`).
- Done when: observable result.

## 6. Upstream hooks
Table: file | anchor line | inserted line(s) | why it cannot live in a zenith crate.

## 7. Visual acceptance
Checklist the owner ticks against the board PNG on a screenshot of the running app (`cargo run` or the DMG): each item = element + expected px/colour/state. Include the keyboard walk (Tab order, shortcuts).

## 8. Risks and pitfalls
What a weak model will likely get wrong here (wrong crate, panics, entity re-entrancy, blocking the main thread, dropped Tasks, upstream merge pain), and how to avoid it.

## 9. Builder prompt (paste-ready)
A self-contained prompt for agy/opencode for chunk 1 (and say "repeat for chunk N"): role, repo path, branch `develop` (feature branch `ui/NN-<slug>` from develop), which plan file to follow, the fork rules in 6 bullets, the gate commands, "stop and report instead of guessing when an API in the plan does not compile", "never push, never edit upstream files beyond §6, never delete or weaken tests", and the report format (files changed, gate output with exit codes, screenshots needed).

## 10. Open questions for the owner
Numbered, each with your recommendation.
```

## Quality bar
- A junior with no context can do chunk 1 from the plan alone.
- No step says "figure out", "as appropriate", "similar to", "etc." Name the thing.
- Every file path exists (or is marked NEW). Every API cited with file:line.
- Plans are long where the work is hard and short where it is easy. Do not pad. A board element that is already BUILT gets one line.
- Use plain English, short sentences, no em dashes.

## Final report (max 200 words)
Plan files written (path, size), chunk count each, upstream lines each, the 3 biggest risks, open questions count. If near your turn limit: finish the plans you have, write them, report; fewer finished plans beat many half ones.
