---
name: ext-plan-56-7a-facts
description: 56.7a extensions planner design (extensions.rs), run() extra param, redundant-term simplification, run-level test harness (drive/PassJob), disk stop
metadata:
  type: project
---

Built 2026-12-20 on ui/00-design-tokens @16dc907113 (uncommitted): `src/extensions.rs` (`plan_extensions(Option<&LocalExtensions>, R, B, I) -> ExtPlan{remote,changed,base,ignored,offers,skip}`, `ExtSkip{TooManyHere,ListFull}`), `run()` gained a param `extensions: Option<LocalExtensions>` before `cx` (runtime.rs passes `None` until 56.7b), `PassJob.extensions`, `LocalInputs.extensions`, `LocalPass.ext_plan`, `RunReport.extension_offers/extension_skip`. Saved after PATCH in `run()` (`saved.extensions_base/ignored = ext_plan...`), never in `work`.

- Brief formula `B' = ((B-D) + L) & (L+R')` and `offers = R'-L-O-B'-I-D-snoozed` have two redundant terms (`-D` on B, `-L` in offers: L is inside B'); sabotage proved they are untestable, so code uses `B + L` and drops `-L`. Docs say so.
- `expect(dead_code)` NOT needed: the planner is called from run.rs, so nothing is dead; RunReport pub fields don't warn.
- Run-level test harness: `run/extension_tests.rs` `drive()` builds `Transport::new(world.deps.http, cx.executor())` + `GithubClient::connect(.., GithubToken::parse(TOKEN))` and awaits `run(...)` directly with `cx.to_async()`; works in a `#[gpui::test]` body (no run_until_parked). `PassJob{..}.run()` gives a `LocalPass` (private items visible to run's child test modules). `test_support::remote_with_extensions` / `remote_raw(bytes, gen)` added.
- Existing fixtures that had to gain a field: 2 `LocalInputs {` in run/tests.rs (`extensions: None`), `RunReport {` in toasts/tests.rs (`extension_offers`, `extension_skip`). Unavoidable literal edits, not row changes.
- Sabotage driver: scratchpad `sab_56_7a.py` (mutation list, one cargo test per mutation, ~35 s each). A pattern like `next.len() > MAX_EXTENSIONS` also matches `ignored_next.len() > ...`: prefix `if `.
- df fell from 31.2 to 27.9 GiB during the work (target = 84 GB): full nextest/clippy/check -p zenith were NOT run (stop rule).
