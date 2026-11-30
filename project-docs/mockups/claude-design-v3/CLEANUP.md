# Cleanup pass

Backups: tokens.before.css, _before/<group>/*.png (pre-cleanup renders).

## What was merged
- tokens.css: 9 appended blocks merged into one :root with sections (surfaces, interaction, text, status, radii, sizes, type, overlays/shadows, code syntax, diff/conflict tints, special). Base tokens kept exactly except --text-3 #8c8f96 -> #9a9da4 (>= 4.5:1).
- Prefixes --g3-/--g4-/--g5- dropped; --g4-syn-*, --g3-syn-*, --g5-syn-comment now --syn-*. Kept as distinct colours: --syn-brace, --syn-paren, --syn-const (g3 chrome.css only), --syn-meth, --syn-key.
- Renamed to unified names: --syn-cm->--syn-com, --info->--accent-text, --g3-lib-green->--ok, --diff-add/--diff-del->--diff-add-bg/--diff-del-bg.
- Tokens added because the same stray value appeared in >= 3 boards: --err-soft, --err-soft-2, --ok-soft, --warn-soft, --warn-soft-2, --ok-bg-2, --err-bg-2, --err-bg-3, --badge-bg, --icon-dim, --line-on-primary(-dim), --kbd-on-primary-bg/-line, --row-tint, --focus-halo, --shadow-dialog, --shadow-dialog-lg, --shadow-menu, --logo-deep/-mid/-spark, --alt-kw/str/fn/var/com (g1 mini code palette).
- HTML/CSS: var renames; exact hex/rgba matches in <style>, style="" and fill/stroke/stop-color attributes replaced by var(--token) (var() verified to work in SVG presentation attributes). Group css (g3 chrome.css, g9 g9.css) processed too. Generator scripts (b*.py, _src) were NOT updated; regenerating would undo this pass.
- Text: .zed/ -> .zenith/ (14, 16, 51); ~/.config/zed/ -> ~/.config/zenith/ (16, 51); board 25 note changed; board 50 "separate from zed.dev" -> "separate from any other editor account". Whole-word Zed / dev.zed grep: 0 hits.

## Resolved conflicts (from tokens.css)
``` (value kept above; dropped values below, with who used them) ----
   name            | kept                      | dropped (group: value)
   --scrim         | rgba(19,20,22,.62)        | g6 rgba(0,0,0,.5); g1 rgba(12,13,15,.58); g8 rgba(0,0,0,.55)  [kept = g2+g7+g9, 14 boards]
   --shadow-pop    | 0 12px 36px rgba(0,0,0,.5)| g1 0 18px 50px rgba(0,0,0,.55); g2 0 18px 56px rgba(0,0,0,.55),0 0 0 1px #1e1f22  [g6+g9]
   --ok-bg         | rgba(109,176,131,.14)     | g1 rgba(109,176,131,.16)
   --err-bg        | rgba(244,71,71,.14)       | none (g1,g7,g8,g9 agreed)
   --err-text      | #ff7b72                   | g9 #ff8a8a  [g8 5 boards vs g9 4]
   --warn-text     | #ffb257                   | g8 #ffa94d  [was --g4-warn-text, 8 boards vs 5]
   --syn-kw        | #c88da2                   | g2,g7 #c678dd  (10 vs 10 incl. --g4-syn-kw; tie broken by Main.dc.html)
   --syn-var       | #e06c75                   | g6 #ffb98b; g4 #d4886a  (g2+g7 = 10 boards)
   --syn-cls       | #649fc4                   | g6 #4fb3be; g2 #e5c07b  (g3+g4 = 10 boards; #4fb3be survives as --syn-meth, #e5c07b as --syn-key)
   --syn-com       | #8b919c                   | g2 --syn-cm #7f848e; g5 --g5-syn-comment #7f8794
   --diff-add-bg   | rgba(109,176,131,.17)     | g7 --diff-add rgba(109,176,131,.18)  (board 43)
   --diff-del-bg   | rgba(244,71,71,.15)       | g7 --diff-del rgba(244,71,71,.18)    (board 43)
   --accent-text   | #71a1fe                   | g2 --info (identical value, name dropped)
   --ok            | #6db083                   | g3 --g3-lib-green (identical, name dropped)
   --on-primary    | #ffffff                   | g5 --g5-on-primary (identical, name dropped)
   Agreeing duplicates merged unchanged: --syn-text/str/num/fn, --syn-ns, --g4-syn-cls (=--syn-cls), --g4-syn-cmt (=--syn-com).
   Prefixes dropped: --g3-* --g4-* --g5-* (stop-*, client-bg, hl-line, lang-*, tl-*, term-bg).
```

## Boards whose look changed (> 3% pixels, fuzz 2%) and why
Mostly the unified --scrim (rgba(19,20,22,.62)) and --shadow-pop dimming/shading, plus --text-3 lighter text, --err-text/--syn-var/--syn-cls/--diff-* value picks. Each was checked (>40-level change < 2% everywhere; 42 viewed before/after, 14 and 53 viewed).
- 14-trust-and-restricted.png 36.15%
- 15-project-switcher-and-open.png 7.00%
- 17-find-in-files.png 20.71%
- 18-recent-files.png 27.08%
- 23-external-libraries-and-include-paths.png 18.73%
- 24-new-php-class.png 14.48%
- 26-refactoring.png 14.18%
- 39-interactive-rebase.png 23.10%
- 42-deployment-dialog.png 22.98%
- 46-interpreters.png 20.78%
- 49-agent-worktrees.png 3.76%
- 51-migration.png 20.50%
- 53-feedback-and-overlays.png 40.23%
- 55-narrow-new-surfaces.png 19.68%

Also changed slightly (<3%): 16, 19-22, 25, 37, 38, 40, 41 (text-3, syntax or status colours).

## Remaining stray colours (no token; decorative one-offs or values used by < 3 boards)
- 13-welcome.html (8): #8a4a7c x4, #4a7c6a x2, #7c6a4a x2
- g9.css (7): rgba(255,255,255,.14) x2, #40474f x2, rgba(244,71,71,.26) x1, #ffb14d x1, rgba(83,138,249,.3) x1
- 39-interactive-rebase.html (6): rgba(83,138,249,.5) x1, rgba(255,140,0,.5) x1, rgba(109,176,131,.5) x1, rgba(244,71,71,.5) x1, rgba(0,0,0,.5) x1, rgba(244,71,71,.1) x1
- 48-profiler-coverage.html (5): #c678dd x5
- 15-project-switcher-and-open.html (4): #8a4a7c x2, #4a7c6a x1, #7c6a4a x1
- 51-migration.html (4): #e8326a x3, #2a7de1 x1
- 45-database.html (3): rgba(255,255,255,.035) x1, rgba(83,138,249,.22) x1, rgba(83,138,249,.2) x1
- 53-feedback-and-overlays.html (3): rgba(255,255,255,.5) x2, #ffb14d x1
- 16-settings.html (2): rgba(83,138,249,.10) x1, rgba(255,140,0,.35) x1
- 25-live-templates-and-postfix.html (2): rgba(83,138,249,.10) x1, rgba(83,138,249,.20) x1
- 47-test-runner.html (2): #c678dd x2
- 19-bookmarks.html (1): rgba(255,255,255,.16) x1
- 20-notifications.html (1): #383b42 x1
- 21-context-menus.html (1): rgba(83,138,249,.3) x1
- 38-merge-conflicts.html (1): rgba(255,255,255,.045) x1
- 44-http-client.html (1): rgba(255,255,255,.035) x1
- 54-focus-and-keyboard.html (1): #538af9 x1

Notes: old #8c8f96 hard-codes were left alone (not exact match of the new --text-3). Env var ZED_MAIN_GIT_WORKTREE in board 49 is not a whole-word Zed hit but is user-visible; rename if wanted.

## Boards > 60 KB
- g2-find/21-context-menus.html 60.4 KB
- g2-find/17-find-in-files.html 61.9 KB
- g4-frameworks/30-composer-npm.html 60.7 KB
- g4-frameworks/27-wordpress.html 66.9 KB
- g4-frameworks/28-laravel.html 70.0 KB
- g5-panels/36-terminal.html 63.2 KB
- g5-panels/35-local-history.html 72.3 KB
- g6-vcs/37-git-panel-and-commit.html 66.9 KB
- g6-vcs/39-interactive-rebase.html 63.5 KB
- g6-vcs/40-diff-and-compare.html 63.1 KB
- g7-deploy-data/43-remote-host.html 61.1 KB
- g7-deploy-data/45-database.html 81.7 KB
- g8-run-agents/51-migration.html 64.5 KB
- g8-run-agents/48-profiler-coverage.html 67.4 KB

## A11y fix pass
Tokens (tokens.css): --primary #3574f0 -> #2f6be0 (white 4.88:1); --primary-hover #4a82f4 -> #2a62d4 (darker, white 5.53:1); --syn-com #8b919c -> #939aa6 (4.94:1 on --bg-editor); --syn-var #e06c75 -> #e8767f (4.89:1); --fs-caps 10.5px -> 11px.
Literal #3574f0 / #4a82f4 / #8b919c / #e06c75 (and rgba of the primary): none were left in g*/ html/css (already tokenised in the cleanup), so no replacements were needed. No --g4-syn-cmt / --g5-syn-comment copies remain. Not changed: --alt-com #7a7e85 (g1 mini code previews, 3.43:1 on --bg-editor) is a deliberately different palette; owner call.
Font sizes: 132 declarations below 11px (8, 9, 9.5, 10, 10.5; inline, <style>, font: shorthand, g3 chrome.css, g9.css) set to 11px. grep check: 0 left below 11px.
Not raised: SVG `font-size="7"` / `6.6` attributes inside the 16px file-type icon symbols (g2 boards 17-21: "{}", "php", dot glyphs). They are icon art scaled with the symbol, not running text.
Boards visually changed >1.5% (all 14 opened and checked): 22, 23, 24, 25, 26, 30, 42, 45, 52, 53, 54, 47, 49 plus 38 (opened). Others <1.4% (text/colour shifts only).
Breakage fixed: 47/48/49/50/51 ".php" file badge (16px box, text raised from 8px): now width 24px, single-letter "U" badges keep 16px; 47 tree spacer got flex:none so the selected row stays aligned. 54: tab-order panel 330 -> 372px and shortcut last column nowrap (two labels had wrapped). 38: subtitle max-width 1300 -> 1560px (it was wrapping to two lines and pushing the bottom row off the board; stale PNG had it on one line).
Noted, not new: 24 sidebar labels (Eloquent Observer, PROJECT TEMPLATES) already wrapped before this pass.

## Taste pass
- Placeholder "Acme" -> "Larkspur" (acme -> larkspur, ACME -> LARKSPUR): 164 uses in 26 board HTML files plus NOTES.md (g3, g5) and BOARD-GUIDE.md. b*.py generators left stale on purpose.
- Visible em/en dashes: 5 em (boards 26, 28 empty-cell placeholders) and 2 en (40 "Lines 29-30", 44 icon label) replaced with hyphens. None left in NOTES.md.
- Raw hex outside <svg>: 17 colour literals replaced with tokens (other hex was already tokenised). #383b42 -> --border (20), #ffb14d -> --warn-text (53); 3 avatar fills (13, 15), #c678dd (47, 48), 2 brand dots (51) became new tokens.
- Tokens added (tokens.css, "taste pass" block): --av-1, --av-2, --av-3, --syn-kw-2, --brand-a, --brand-b.
- Left as is: #482 (issue number, not a colour, 41); "--accent #538af9" in board 54 is documentation text showing the token value.
- Re-rendered 29 boards at unchanged heights; only 30 differed >1.5% (3.25%, font sub-pixel shifts, opened and compared with before: no breakage). Before copies in _before3/.

## Apple pass
- Caps tracking: new token `--track-caps:.06em`; 71 `letter-spacing` values of .05/.06/.07/.08em in g*/ html/css now use it (0 left). 0, .02em, .04em and .09em untouched.
- Tabular numbers: `.num{font-variant-numeric:tabular-nums}` added to tokens.css. `num` class added to about 480 numeric-only elements (counts, sizes, durations, times, percentages, row/line numbers outside mono) on 43 boards; `tabular-nums` added to the column classes .n/.g (line-number gutters), .gn, .no, .sc, .ln2, .cnt, .pbadge, 20px .badge and .ag. Mono numbers and prose skipped.
- MOTION.md: new "Drag and resize" and "System settings" sections.
- tokens.css: `@media (prefers-contrast:more)` block: --border #5a5d63, --text-2 #d2d5db (9.39:1 on --bg-window), --text-3 #c4c7cd (8.15:1), --text-dis #9498a0 (4.77:1), --linenum #8d95a6 (4.65:1 on --bg-editor), focus ring 3px.
- Undo over confirm. Changed: 34 scratches "Move scratch_2.js to Trash?" confirm -> toast "Moved ... to Trash. Undo (⌘Z)", menu item "Move to Trash…" -> "Move to Trash"; 49 agent-worktrees "Delete worktree?" dialog -> "Deleted worktree ... Undo ⌘Z" toast (commits and changes archived to a ref); 30 composer "Remove league/csv?" dialog -> Undo toast (Require and Update keep their command-preview dialogs); 53 "Delete 3 files?" type-to-confirm -> Undo toast (Local History keeps them), caption now says irreversible actions keep a confirm with a specific label (e.g. "Delete on server"). Kept as is: 19 bookmark Remove, 13 Remove from recent, 37 git Delete (no confirm shown), 35 Revert (already Undo toast), 40 Rollback (Undo ⌘Z noted), 41 Revert… (opens options, creates a commit), 45 Revert edits, 38 Delete file (conflict resolution choice), 26 Safe Delete "Delete anyway" (usages warning, one undo step), 21/23 Delete… menu items, 50 "Delete account and cloud data…" (irreversible, keeps confirm), 52 Delete button states. No board shows delete-on-server or drop-table confirms, so none added.
- Boards re-rendered: all 44 (tokens.css changed; heights unchanged). >1.5% opened: 30, 22, 49, 53, 35, 18; 30 had a missing closing div (fixed), 49 toast CSS selector fixed. Before copies in _before4/.

## UX pass
- Focus ring (2px --accent, 1px offset, class `.fr`): 58 on the Debug button of Run/Debug Configurations (wrapped, it is aria-disabled but focusable) and on the `$code` row of Variables; 62 already had it on "Allow once" in the first-connection prompt. Both boards got a "Focus: ..." caption line in the a11y strip. 58 grew 2424 -> 2478 px (caption wraps; old height clipped the bottom cards).
- Hit targets: `.ib` was the clickable box (not an icon inside a bigger box), so it was resized. `.tab .ib` / `.tab .x` 18 -> 24 px (13+5 boards), inline `.ib` overrides 18/20/22 -> 24, 22 `.x` (16 -> 24), 36 Profiles (20 -> 24 wide). 32 board HTML files edited plus g10/g11 lib.py and b58.py/b62.py kept in sync. Glyph sizes unchanged.
- 58 npm card: package.json field shows `.../larkspur-shop/package.json` (was clipped).
- Re-rendered all boards at unchanged heights (except 58); before copies in _before5/. >1.5% diff opened: 58, 62, 22, 18, 19, 30, 35, no breakage.
- Clickable controls still under 24 px (not icon buttons, not changed): toggles `.tgl` 34x20 / `.tog` 30x18 (13, 16, 47, 48, 50, 61, 62); segmented/filter options 22 px tall (33, 35, 52, 53, 55, 58, 59); `button.si` status-bar items 20 px (31); text links 15-18 px (14, 16); 20px `.btn` (31); 13px checkbox (33). Each needs a design decision (grow the toggle track or add a 24px hit area).

## Type scale and button pass
- Scale (tokens.css): --fs-caps 11, --fs-pill 11, --fs-small 12, --fs-base 13, --fs-head 14 (was 12.5), new --fs-title 16, --fs-display 20. --fs-code 13.5 / --lh-code 24 unchanged (editor code is a separate owner decision).
- Map (g1..g9 html/css, g3 chrome.css, g9.css, plus g10/g11 html and their lib.py/common.py/b*.py kept in sync): 11.5 -> 12 (393); 12.5 -> 13 body (940) or 14 when weight >= 600 / heading (24); 13.5 UI (non-code) -> 14 headings (10) or 13 (1); 15 -> 16 (22); 17 -> 16 (1, board 14 h2); 18 -> 20 (9); 22 -> 20 (2). Counts include both the generated html and its generator. Every px literal equal to a token (11/12/13/14/16/20) now uses var(--fs-*). Left: 13.5px only in 5 mono find-input fields (board 17). SVG font-size attributes untouched.
- Buttons: --h-btn 26 -> 24 "toolbar, row and inline buttons"; new --h-btn-lg 32 "dialog and primary actions". .btn.lg -> var(--h-btn-lg), .btn.sm and inline .btn height 24/26 -> var(--h-btn). Icon/tool buttons .ib/.tg (26x26), .tbtn, .scopeb, .act, .seg -> var(--h-btn). Dialog footers get `.X .btn{height:var(--h-btn-lg)}`: 14 (.mf), 15 (.pf), 24 and 26 (.ft), 26 (.mc-f), g3 chrome.css and g9.css (.mf). Not changed: agent chips (.chip, .chip-agent, 26, pills not buttons), .fld/.dt/.mi (inputs/menu rows, --h-input 26).
- Rendered all 52 boards (before copies in _before6/); no height changed. 44 boards differ >1.5% pixels (rows wrap-free, text sub-pixel and 2px button shifts). Opened 32 of them (all above ~3.4% plus others); no new wrapped labels, clipped text or overflowing chips found. Text fix: 52 caption "real 26 px height" -> "24 px height (32 px for dialog and primary actions)".
- Not opened (>1.5%, <=3.5%): 12, 58, 32, 36, 47, 17, 56, 62, 51, 33.
- Pre-existing, not fixed: 28 and 55 content touches the bottom edge (clipped before this pass too); 42 Mappings table path cells wrap to two lines in a 24px row; 43 "Remote · Staging" header wraps.

## Spacing, radius and shadow pass
- Radii: 874 px literals in border-radius (g*/ html, css, g10/g11 generators kept in sync) -> 0. Map: 1-2px -> new --r-hair (2px, bars/markers/highlights), 3-4 -> --r-key, 5 -> --r-badge, 6 -> --r-ctl, 7 -> --r-rail, 8 -> --r-card, 9-10 -> --r-island, 12 -> --r-window, 99/999 -> --r-pill. 50% circles untouched.
- Shadows: the only raw elevation literal (`0 10px 24px rgba(0,0,0,.5)`, board 17-21 menu) -> --shadow-menu; all other elevation already used --shadow-*. New ring tokens (repeated >= 5): --ring-island (1px --bg-ring, 99), --ring-border (1px --border, 70), --ring-gap (2px --bg-window, 30). Other rings, insets, focus halos left.
- Spacing: 662 odd px values in gap/padding/margin -> 22 left. 3->4, 7->8, 9->8, 11->12; 5 -> 6 in padding, 4 in gap/margin. Kept: 1px hairlines and 5px island container padding/gap (.main/.body/.wb, 22 values, = --gap-island).
- Fixes: 42 mapping table columns minmax(0,1fr) x2 + 88px, nowrap + ellipsis (no wrapping); 43 "Remote · Staging"/"Local" header nowrap, path ellipsis; 52 grew 1480 -> 1520 (caption now wraps the title, bottom cards were clipped). 28 and 55 already had bottom margin in the render (no clipping seen), left as is.
- Before PNGs in _before7/ (note: some were stale vs HTML, so diffs of 52, 53, 27, 31 etc. include earlier-pass changes). Opened: 52, 53, 27, 31, 28, 55, 42, 43.
