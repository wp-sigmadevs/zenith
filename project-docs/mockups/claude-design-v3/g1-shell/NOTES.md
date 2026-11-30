# g1-shell notes

## 12-empty-editor (plan 44 R1)
Empty pane with logo, "No file is open" and 4 hint rows (Search Everywhere double Shift, Go to File shift-cmd-O, Recent Files cmd-E, Open Project cmd-O) as keyboard-focusable buttons. States: hover, focus ring, no project open (Go to File hidden), compact empty pane after a split.
Assumed: key glyphs and wording, "Drop a file here" tip, hiding Go to File with no project.

## 13-welcome (plan 32)
Projects page (search focused, selected and hovered rows, framework badges Laravel/WordPress/Next.js/Node, branch, last opened, remove), New Project / Open / Clone. Mini windows: Customize (theme, keymap "Zenith (default)", import, vim, trust-all, agents, Skip / Finish setup), Plugins (installed, installing with progress, install, failed + retry), first run with no recents.
Assumed: shortcuts for nav (cmd-1..4) and actions, plugin names (PHP, Laravel Blade, WordPress Hooks LS, Twig, Tailwind CSS), 62% progress. No telemetry toggles (plan 32 req 4).

## 14-trust-and-restricted (plan 44 R11, security audit 2026-11-30)
Trust modal over dimmed window (title, path chip, three bullets with icons, trust-all-in-parent checkbox, Learn more, Stay in Restricted Mode ctrl-cmd-S, Trust and Continue Enter). Restricted window: title-bar badge with popover, inline banner, status text. States: badge default/focus/trusted chip, disabled Run/Debug tooltip, save-error modal.
Assumed: exact blocked list wording (from audit: local settings, tasks, debug configs, project tools), Manage trust button, 4 s trusted chip, dismissable banner while badge stays.

## 15-project-switcher-and-open (plan 32, plan 44 R9)
Switcher popup from the title-bar project button: filter, Windows list, Recent projects, footer actions. Open Project dialog: valid path with folder list and project detection, invalid path with disabled Open. Cards: "Open in This Window / New Window / Attach" prompt with Don't ask again, loading, permission denied.
Assumed: shortcuts (ctrl-cmd-P, cmd-backtick, shift-cmd-N), windows list, hidden folders toggle.

## 16-settings (plan 29, plan 44)
Settings center item: left section nav, search, User/Project scope, groups, toggles, dropdowns, number stepper, chips list, Modified marker plus per-setting reset. Contains pinned-tabs-separate-row (default on) and font ligatures (key buffer_font_features.calt, ASSUMED key and default on). States: search highlight, Project scope with overrides and inherited, validation error, no results.
Assumed: section list, "Open settings.json" link.

## tokens added (tokens.css, g1-shell block)
--scrim, --err-bg, --ok-bg, --primary-hover, --track-off, --shadow-pop.
Generator scripts (_lib.py, bNN.py, run.sh) live in this folder.
