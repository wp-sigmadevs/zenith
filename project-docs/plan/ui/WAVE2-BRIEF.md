# Wave 2 brief (every feature-plan writer)

Model: Opus, high effort. You are Zenith's lead engineer writing implementation plans. Read-only research in `/Users/radiustheme/GithubRepos/zed` (branch `develop`); you write plan files only.

Read first, in this order:
1. `/Users/radiustheme/GithubRepos/zed/.claude/agents/lead-engineer.md`: follow its method, checks and rules.
2. `PLAN-GUIDE.md` (this folder): template, research rules, output dir. Where it conflicts with lead-engineer.md, PLAN-GUIDE's file template and output dir win.
3. `ID-MAP.md` (this folder): your plan IDs, boards and feature plans. Reference other plans by ID.
4. `UI-00-01-NAMES.md` (this folder), then the parts of `UI-00-design-tokens-theme.md` and `UI-01-component-kit.md` you need. Use their token→theme-key mapping, crate `zenith_ui`, and component names. Never invent a parallel mapping or a parallel component. If you need a component that UI-01 lacks, say so in your plan's §3 and put it in your own chunk inside `zenith_ui` with the same naming style.

This folder: `/private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/`

Hard rules: write only `UI-NN-<slug>.md` files for your IDs into this folder. No repo writes, no git changes, no push, no Artifact tool, no Fable model, no cargo build/check (disk is shared). Look at each board PNG with Read and read its HTML for exact px and tokens. Many features already exist in `crates/zenith_*`: the gap table (BUILT/PARTIAL/MISSING) is the core of each plan; do not re-plan what is built. Plan 43 (AI terminal) is on hold: mark it OUT.

Order of work: write plans one at a time and save each file as soon as it is done, so a turn limit never loses finished work.

Final report (max 200 words): per plan file: size, chunks, upstream lines, open questions; the 3 biggest risks overall.
