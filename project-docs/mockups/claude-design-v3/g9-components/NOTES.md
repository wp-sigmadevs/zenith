# g9-components notes (boards 52-55)

## 52-controls-states
Matrix of 14 controls x 6 states (default, hover, focus, active, disabled, error): primary/secondary/ghost/danger buttons at 26 px, input, search, checkbox, radio, toggle, dropdown, segmented FTPS|FTP|SFTP, tab, pill, slider. Static sections: open dropdown menu, tooltip, keycaps, badges/counts, scrollbar (idle/hover/drag), progress + spinner.
Assumptions: button "error" = failed action (Retry with warning icon); non-interactive items (badges, keycaps, tooltip) show variants, not states. Plan: none (extends Components board).

## 53-feedback-and-overlays
Modal (Add deployment server, plan 37) over dimmed window with toast stack (success/error with Retry/info with progress); four banners; inline validation (error/warn/ok); three empty states; skeleton; notification badges; unsaved-changes dialog; confirm-destructive (typed phrase, Cancel default focus).
Assumptions: 150 ms skeleton delay, confirm phrase pattern, toast sizes. Plans: 36 notifications, 37 deployment.

## 54-focus-and-keyboard
Main window with 12 numbered tab-order markers (placed by tiny inline JS), search box shown focused, focus ring spec with examples, 32-row shortcut legend with macOS glyphs.
Assumptions: shortcuts follow JetBrains macOS keymap (plan 31); F6 region cycling is assumed; marker order is design proposal. Plan: 31.

## 55-narrow-new-surfaces
900 px and 500 px frames: TODO tool window (plan 27) floating over the editor with shadow, and Add-server dialog (dimmed window). At 500 px title bar is icons only, dialog width = window - 32, fields stack, Test connection icon-only.
Assumption: at 900 px the branch name is hidden and agent chip shortened.

## Tokens added to ../tokens.css
--scrim, --shadow-pop, --shadow-float, --err-bg, --ok-bg, --info-bg, --err-text, --h-input, --w-modal (--w-modal unused). Shared CSS: g9.css; generators: *.py (lib.py, b52-b55).
Contrast note: --text-3 (#8c8f96) is ~4.2:1 on --bg-window; used only for placeholders/disabled.
