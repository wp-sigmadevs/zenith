# Docs router

Open the row for your task, then only the file it links.

| Task | Where | Notes |
|---|---|---|
| What's built, what's next, machine setup | [HANDOFF.md](../../HANDOFF.md) | §2 short state + machine facts, §4 open next steps; old state rows, §2b rebrand keep-as-"Zed" list and dated statuses are in [HANDOFF-archive.md](../../HANDOFF-archive.md) |
| Resume the last session | [.claude/handoff-*.md](../../../.claude) | Exactly one brief; newest session's state, failures, reproduce commands. Task list for the office: `.claude/office-tasks-2026-12-27.md` |
| Roadmap, phases, plan status | [plan/README.md](../../plan/README.md) | Index of the 44 plan docs; status ⬜ 🟨 🔨 ⏸ ✅ (legend in the file) |
| Plan status vs code, audit (2026-11-22) | [plan/status-2026-11-22.md](../../plan/status-2026-11-22.md), [plan/audit-2026-11-22.md](../../plan/audit-2026-11-22.md) | Snapshot: what's left per plan; security/code audit |
| UI build plans (UI-00 to UI-56), build status, owner feedback | [plan/ui/README.md](../../plan/ui/README.md) | Also in that folder: [HANDOFF.md](../../plan/ui/HANDOFF.md) (Wave 1 history), [ID-MAP.md](../../plan/ui/ID-MAP.md) (board to plan), [PLAN-GUIDE.md](../../plan/ui/PLAN-GUIDE.md) (template), [feedback/](../../plan/ui/feedback/) (owner app checks and batches) |
| Build timings and env notes (plan 17) | [plan/build-log.md](../../plan/build-log.md) | Append-only |
| Upstream sync history | [plan/sync-log.md](../../plan/sync-log.md) | Append-only; procedure in plan 13 |
| First on-screen check of the fork (2026-11-19) | [plan/visual-check-2026-11-19.md](../../plan/visual-check-2026-11-19.md) | Snapshot; superseded by the owner app checks in plan 44 |
| Security audit of all `zenith*` crates (2026-11-30) | [docs/guides/security-audit-2026-11-30.md](../guides/security-audit-2026-11-30.md) | Findings F1-F4 by crate |
| Spec for one feature | `plan/NN-*.md` | `§Progress` lists fork commits once work starts |
| Fork gotchas: build, disk, tests, GPUI, upstream edits, PHP tools | [docs/guides/fork-findings.md](../guides/fork-findings.md) | Grouped by topic; read the group your change touches |
| Upstream hooks and extension tracking | [plan/16-upstream-and-extensions.md](../../plan/16-upstream-and-extensions.md) | Hook budget table |
| gpui source (external since the 2026-12-24 merge) | `~/.cargo/git/checkouts/gpui-*/<rev>/crates/` | Rev pinned in root `Cargo.toml`; read-only, we carry no patches; `crates/gpui*/…` in our docs means this |
| Upstream merge 2026-12-24: plan, state | [merge plan](../../plan/ui/feedback/2026-12-24-upstream-merge-plan.md), [merge status](../../plan/ui/feedback/2026-12-24-upstream-merge-status.md) | Conflicts, tests edited, gates; what is left is in the handoff brief |
| Stock-Zed config layer (plan 03) | [zed-kit/README.md](../../zed-kit/README.md) | install.sh, templates, zed-php-fmt, verify checklist |
| Engineer agents, routing, hooks | [.claude/agents/README.md](../../../.claude/agents/README.md) | Roster and per-phase routing |
| Target look | [mockups/zenith-v2.html](../../mockups/zenith-v2.html) | v1 = all features; v2 = target; plan 14 |
| Mockup boards for every feature and Settings page (102) | [mockups/claude-design-v3/index.html](../../mockups/claude-design-v3/index.html) | HTML sources; the canvas files are in [mockups/claude-design/](../../mockups/claude-design/index.html); convert with `to-canvas.py` |
| Owner app-check screenshots | [docs/screenshots/2026-11-27-round2/](../screenshots/2026-11-27-round2/) | 14 PNGs behind plan 44 Round 2 (R1-R16); FTP host and username hidden in the Deployment one |
| Brand assets | [brand/](../../brand/) | Icon SVG + PNGs |
| gh accounts, repo admin, licences, issue tracking | [docs/guides/repo-admin.md](../guides/repo-admin.md) | Which account for admin tasks |
| Releasing a build, GPL source offer, Zed trademark/credit, Zed cloud terms | [docs/guides/release-compliance.md](../guides/release-compliance.md) | Checklist before sharing any build |
| Free AI for users: free model tiers, local models, Pi/OpenCode via ACP | [docs/guides/free-ai-options.md](../guides/free-ai-options.md) | Research 2026-11-23; limits change often, re-check before UI use |
| Release notes per tag (required) | [docs/release-notes/](../release-notes/) | `zenith-v<VERSION>.md` must exist before the tag; its `## Release body` section is put on the GitHub Release by `script/zenith-release-notes`, above the install block from `.github/release-notes-template.md`; `script/zenith-whats-new-check` stops a tag whose notes the What's New page cannot read |
| Security reporting | [SECURITY.md](../../../SECURITY.md) | |
