# UI plans: building the mockups into Zenith

58 plans (UI-00 to UI-56, plus UI-07b), one per feature, that turn the v3 boards (`project-docs/mockups/claude-design-v3/`) and the original boards (`project-docs/mockups/claude-design/`) into the running app. Written 2026-11-30 by Opus (high effort) from the code on `develop` @ `e18075c028`. Every API is cited `path:line` from reading the source; **nothing has been compiled**.

Files here:
- `ID-MAP.md`: which plan covers which board and feature plan.
- `PLAN-GUIDE.md`: the template every plan follows.
- `UI-00-01-NAMES.md`: token → theme key, component → Rust path. Read before any plan.
- `ERRATA-UI-00-01.md`: corrected code patterns (test settings init, key-up in tests, focus cycling). They override anything a plan says.
- `WAVE2-BRIEF.md`: the brief the plan writers used.

## Review state
- UI-00 and UI-01: reviewed by `lead-engineer` (5 MUST, 3 SHOULD, all applied).
- UI-02 to UI-54: **not reviewed**. Before building a plan, run one `lead-engineer` review of that plan (owner decision 2026-11-30: reviews later, per plan).

## Build order
Each plan's header lists its exact dependencies; this is the coarse order.

| Wave | Plans | Why first |
|---|---|---|
| 0 | UI-00 → UI-01 | Every plan uses the theme tokens and the `zenith_ui` kit |
| 1 | UI-02, UI-03, UI-04, UI-05, then UI-06, UI-07 | Window chrome; UI-03 adds `ToolWindowHeader` that panel plans reuse |
| 2 | UI-08 to UI-20 | Shell, search, navigation (UI-16 needs UI-14) |
| 3 | UI-21 to UI-35 | PHP, frameworks, panels (UI-24 needs UI-25 chunk 25.2) |
| 4 | UI-36 → UI-37 to UI-40 | Git; UI-36 chunk 36.4 adds the `zenith_git` runner the others use |
| 5 | UI-41 to UI-54 | T2 heavy (credentials, spawning, servers, untrusted parsing); UI-41 41.1 before UI-22 and UI-45 |
| 6 (added 2026-12-03, owner requests) | UI-55 dialogs + toasts → UI-07b PhpStorm menu bar → UI-56 GitHub settings sync | UI-56 uses the UI-55 dialogs; UI-07b extends UI-07 |

T2 plans or chunks (security review before merge): UI-09, 13.2-13.3, 19.2, 21.2, 22.2, 25.1, 25.5, 27 (3 chunks), 29, 30.3, 36-38, 40.1, 41-49, 51, 53, 54, 55.2, 56.

## How to build one plan with agy or opencode
1. Run a `lead-engineer` review of the plan (Opus); apply its MUST fixes to the plan.
2. Branch `ui/NN-<slug>` from `develop`.
3. Paste the plan's §9 builder prompt into agy / opencode, one chunk at a time.
4. After each chunk: the builder reports gate output with exit codes; check `git show --stat` yourself.
5. When all chunks are done: `code-reviewer` (T1) or Opus review + `security-engineer` (T2), then your screenshot against the board PNG using the plan's §7 checklist.
6. Merge to `develop`. Agents never push.

## Open questions
Each plan ends with §10 Open questions (about 300 in total). Answer the ones for a plan before building it; the plan's recommendation is the default if you say "go with the recommendations".

## Known findings to act on
- Privacy: the settings window already offers usage-data telemetry that would send events to Zed's servers (`crates/client/src/telemetry.rs:659`). Plan 18 A8 must cut or redirect it; board 61's opt-in switches stay out until then (UI-13).
- UI-01 D9 vs UI-18 Q4: undo toast is 6 s bottom-right on the board, upstream toasts are 10 s bottom-centre. Settle before UI-18.
- Not buildable as drawn: "Kept, Undo" after Keep in agent review (upstream ActionLog cannot undo a keep, UI-51); extension trust/verified/checksum (no registry support, UI-49); Accounts half of UI-52 (no plan 33 service).
- Doc fix done 2026-12-05: `gpui-ui-engineer.md` and plan 15 now say the kit lives in `zenith_ui`; `zenith_core` superseded: not built.
- Mockup gap audit 2026-12-24 (102 boards against the code, build chunks, owner decisions): [feedback/2026-12-24-mockup-gap-audit.md](feedback/2026-12-24-mockup-gap-audit.md).
- Beta.5 build plans 2026-12-24: [updater rate limit](feedback/2026-12-24-updater-rate-limit-plan.md), [shared look S1, S3, S4](feedback/2026-12-24-shared-look-plan.md), [Settings window restyle](feedback/2026-12-24-settings-restyle-plan.md) (approved).
- Upstream merge to `61d40031a8`, plan and owner decisions: [feedback/2026-12-24-upstream-merge-plan.md](feedback/2026-12-24-upstream-merge-plan.md).
- What's New notice and page (approved): [feedback/2026-12-24-whats-new-plan.md](feedback/2026-12-24-whats-new-plan.md).
- Menus against the menu boards 2026-12-24: [feedback/2026-12-24-menu-board-diff.md](feedback/2026-12-24-menu-board-diff.md).
- Board batch 2026-12-27: [owner decisions](feedback/2026-12-27-board-batch-decisions.md), [Open Project dialog](feedback/2026-12-27-open-dialog-plan.md), [Problems and TODO](feedback/2026-12-27-problems-todo-plan.md), [WordPress, Laravel, Next.js](feedback/2026-12-27-wp-laravel-next-plan.md).
- Owner app feedback 2026-12-02 (12 items, screenshots, batches, status): [feedback/2026-12-02.md](feedback/2026-12-02.md).

## Build status (code audit 2026-12-14, branch `ui/00-design-tokens` @ `2a0f30da16`)

Counted from code and git log, not plan status lines. Partial work counts as 0; gated chunks count in the total. **71 / 281 chunks built (25.3 %).** Audit 2026-12-03 was 35 / 280. UI-00..09: 44/52; UI-10..27: 16/87; UI-28..54: 0/128; UI-55 + UI-56: 11/14. Built is not app-checked: only UI-08 has a recorded owner app check. The rows below are the 2026-12-03 audit; this paragraph and the corrections after the table win where they differ.

Per plan (2026-12-14): UI-07b 4/7 (B5 R1-R5 built after the count: Run, Window, app menu, Help; R6 and B6-B7 left); UI-09 4/5; UI-11 1/5 (11.3 only); UI-10 0/6; UI-12 0/3; UI-13 5/5; UI-14 3/4 (14.4 not built); UI-15 4/4; UI-16 3/3; UI-17..27 0/62; UI-55 7/7; UI-56 4/7. UI-54 backend (plan 06) is in the tree but not mapped to a UI-54 chunk (unconfirmed).

Since then (2026-12-31, framework panels only; other plans were not recounted): 26.1, 26.2, 26.3, 27.1, 28.1 and 28.2 built and seen on screen, so at least **77 / 281 (27.4 %)**. UI-17..27 is 4/62, UI-28..54 is 2/128.

| Plans | Built / chunks | Notes |
|---|---|---|
| UI-00 tokens | 3/3 | 0.3 built 2026-12-07: default theme Zenith Dark; reversed 2026-12-09: Driftwood is the default again, Zenith Dark selectable; 0.3b board `function` blue + popup surface `#2b2d30` |
| UI-01 kit | 6/6 | |
| UI-02 title bar | 5/5 | 2.5 built 2026-12-07 (42 px bar, traffic light y 13); 2.6 threads sidebar `auto_open` false built |
| UI-03 rails, islands | 4/5 | 3.5 gated |
| UI-04 editor chrome | 3/4 | 4.4 gated breadcrumb row |
| UI-05 status bar | 3/3 | |
| UI-06 narrow layouts | 3/4 | 6.4 gated |
| UI-07 menus | 3/4 | 7.3 monochrome icons gated |
| UI-07b menu bar | 0/7 | planned 2026-12-03 |
| UI-08 welcome | 6/6 | owner app check 2026-12-03 found layout bugs, fixed |
| UI-09 trust | 1/5 | 9.1 only |
| UI-10 to UI-27 | 0/94 | many features exist in the old look (search, PHP tools, templates, refactor, WordPress, Laravel); none rebuilt on the kit |
| UI-28 to UI-54 | 0/128 | feature crates exist for Next.js, deploy, HTTP, TODO, scratches, local history, agent review (old look); database, test runner, profiler, run configs, rebase/merge, IDE server not built; UI-52 blocked |
| UI-55, UI-56 | 0/14 | planned 2026-12-03 |

Built since the audit (git log 2026-12-05; built, not yet checked in the app): UI-13 chunks 13.1-13.5 (`38b3b4f3ac`, `07960cd037`, `0adbf0bbda`, `a4d4e62aab`, `c4cca9e74c`, `c85796605a` for 13.4); UI-55 55.1-55.4 (`3025b4e8fd`, `8f277d0322`, `5fb4038b7f`, `f2ffddabea`, 55.6 `8871b80950`, 55.7 `4b3b59f5f7`; 55.5 `43b541a6ca`, built and reviewed, not app-checked); UI-56 56.1-56.3 (`c9342d8b1e`, `df3547b62f`, `eac2894fd7` + `8a90778720`); 56.4 A-D built and reviewed 2026-12-07 (`adff28b87e`, `65b59f564f`, `c559634685`); 56.5-56.7 not built.
