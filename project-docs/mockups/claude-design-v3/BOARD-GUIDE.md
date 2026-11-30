# Zenith mockup boards v3: rules for every board

Goal: complete the Claude Design mockup set so EVERY editor surface has a board in the same visual language. Design is dark-only, PhpStorm-like, using the tokens in `tokens.css`. The existing 11 boards (read-only reference) are in `/Users/radiustheme/GithubRepos/zed/project-docs/mockups/claude-design/*.dc.html` (Main, Narrow, Run, ToolWindows, SearchEverywhere, Debugging, Components, AgentReview, AgentPopover, HookHover, InlineAgentEdit). READ `Main.dc.html` and `Components.dc.html` first (they use inline styles inside an `<x-dc>` wrapper; copy the look, not the wrapper) and the feature's plan doc in `/Users/radiustheme/GithubRepos/zed/project-docs/plan/NN-*.md` for what the feature does and which states exist. Do NOT invent features: design what the plan says, and mark anything you had to assume in the board's notes.

## Output
Write ONLY under `/private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/mockups-v3/<your-group>/`. Do not write anywhere else, never into a `.claude` directory, never push, never publish online (no Artifact tool), never use Fable.
Per board: `<NN>-<name>.html` (standalone, plain HTML+CSS, optional tiny inline JS for tab/hover toggles; link `../tokens.css`; page is a fixed 1640 px wide board with the app window drawn inside it, window 1568x930 unless the surface is a floating dialog, which sits over a dimmed 1568x930 window), then render to PNG:
`"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 --window-size=1640,<board height> --screenshot=<NN>-<name>.png file://<abs html path>`
(Chrome may print a "Teardown watchdog" line; the PNG is still written: check it exists, then LOOK at it with the Read tool and fix visible problems: clipped text, overlaps, wrong colours.)
Also write `<your-group>/NOTES.md`: per board, 3-6 lines: what surface, which states are shown, assumptions, which plan doc, any token you had to add.

## Design rules (non-negotiable)
1. Tokens only. Type scale: 11 caps/pill, 12 small, 13 base, 14 head, 16 title, 20 display (--fs-*), code 13.5 (--fs-code); buttons 24 (--h-btn) or 32 dialog/primary (--h-btn-lg). Colours, radii, heights from `tokens.css` (`var(--...)`). If you need a new value, add it to `../tokens.css` under a comment naming the board; do not inline a stray hex. Keep additions minimal and reuse existing tokens where possible.
2. Chrome must match Main: title bar 42 px (search box centred 340x28, project badge, branch, run controls, agent chip), left rail 40 px with 30 px buttons, islands with 5 px gap and 10 px radius and 1 px ring, tabs 36 px with a 2 px `--accent` underline on the active tab, breadcrumb row 28 px, status bar 26 px. Tree rows 24 px, no row tint. Tool-window header 36 px with only a title, a ⋮ button and a × button.
3. Show STATES, not one happy screen: each board shows the default state plus the states the plan implies (empty, loading, error, selected/hover/focus, disabled, running, success). Use a clearly labelled sub-panel or a second window when a surface has several. Include a focus ring example on interactive elements (`:focus-visible` style from tokens).
4. Accessibility in the design: normal text contrast >= 4.5:1 against its background, never colour alone for state (add an icon, label or weight), functional text >= 11 px, hit targets >= 24 px, a visible keyboard focus order, and show the keyboard shortcut on actions that have one (macOS glyphs).
5. Content must be realistic and PHP/WordPress/Laravel/Next flavoured (real class names, hook names, routes, file paths such as `app/Http/Controllers/OrderController.php`, `wp-content/plugins/larkspur-shop`). No lorem ipsum. Never put real secrets, hosts or personal data in; use `example.com`, `deploy@example.com`, `••••••••`.
6. Nothing user-visible says "Zed". The product is "Zenith". Credit to upstream is not needed on boards.
7. Icons: draw simple inline SVG (stroke 1.5, currentColor, 16 px) or use clear unicode glyphs; keep a consistent set; no external image URLs.
8. Keep each HTML file under ~60 KB; reuse small CSS classes at the top of the file instead of repeating inline styles.
9. Quality bar: it must look like a finished JetBrains-grade dark IDE screen, aligned to an 4/8 px rhythm, no overlapping text, no empty dead space inside panels, consistent icon sizes.

## Final report (SubagentHandback, max 250 words)
List each board file + PNG path, the states each covers, tokens added to tokens.css (with reason), assumptions, anything not finished. If you are near your turn limit, stop designing, render what exists, write NOTES.md and report: a short finished set beats a long unfinished one.
