# UI plans: building the mockups into Zenith

55 plans (UI-00 to UI-54), one per feature, that turn the v3 boards (`project-docs/mockups/claude-design-v3/`) and the original boards (`project-docs/mockups/claude-design/`) into the running app. Written 2026-11-30 by Opus (high effort) from the code on `develop` @ `e18075c028`. Every API is cited `path:line` from reading the source; **nothing has been compiled**.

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
- Doc fix: `.claude/agents/gpui-ui-engineer.md` and plan 15 still say `zenith_core::ui`; the kit lives in `zenith_ui`.
- Owner app feedback 2026-12-02 (12 items, screenshots, batches, status): [feedback/2026-12-02.md](feedback/2026-12-02.md).
