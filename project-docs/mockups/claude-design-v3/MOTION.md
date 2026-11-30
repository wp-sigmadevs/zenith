# Zenith motion rules

Speed is the product, so motion is rare, short and never in the way. Tokens live in `tokens.css` (motion section).

## Never animate
Anything opened from the keyboard or used many times a day: Search Everywhere, Recent Files, command palette, Go to File/Symbol, tab switching, tool-window show/hide, panel resize, completion list, editor scrolling, caret moves. They appear and disappear instantly.

## Allowed motion
| Surface | Enter | Exit | Notes |
|---|---|---|---|
| Popover, hover card, quick-fix menu (mouse-opened) | none, or `opacity` + `scale(.97 to 1)`, `--dur-pop`, `--ease-out` | instant | Scale from the trigger or caret, never from centre. |
| Dialog (Deployment, Settings, Include Paths) | `opacity` + `scale(.98 to 1)`, `--dur-dialog-in`, `--ease-out`, centred | `--dur-dialog-out` | Exit faster than enter. |
| Tooltip | after `--delay-tooltip` | instant | Once one is open, neighbours open instantly with no animation. |
| Toast / notification | slide in from bottom-right, `--dur-toast`, `--ease-out` | same direction, same speed | |
| Loading spinner | `rotate`, `--dur-spin` linear | | |
| Running status dot | opacity pulse `.6 to 1`, 1.6s ease-in-out | | Only on states that are actually running. |

## Rules
- Animate `opacity` and `transform` only. Never `ease-in`. Never from `scale(0)`. UI motion stays under 300ms.
- Buttons: colour change on press, no scaling (desktop IDE convention).
- Reduced motion (macOS "Reduce motion"): no movement or scale; keep instant state changes and the spinner.

## Drag and resize
- Splitters, tool windows and tabs track the pointer 1:1 from the point where they were grabbed (no offset jump, no smoothing lag).
- A drag starts only after about 4px of pointer movement; a plain click never moves anything.
- No springs, no bounce, no overshoot.
- Tab reorder: the neighbouring tabs slide aside over 120ms with `--ease-out` (`transform` only).
- Resizing past a min or max resists softly (rubber-band, the pointer moves further than the edge) and settles back at the limit on release.

## System settings
- macOS Increase contrast: the `@media (prefers-contrast:more)` block in `tokens.css` raises `--border`, `--text-2`, `--text-3`, `--text-dis`, `--linenum` and the focus ring width.
- macOS Reduce transparency: nothing to do. All chrome is opaque; do not add blur or translucency.

## Editor, debugger and agent surfaces (boards 56-63)
| Surface | Rule |
|---|---|
| Completion popup, parameter info, find and replace bar | Instant open and close, no animation (keyboard, used constantly). |
| Quick documentation, hook hover card | Open after `--delay-tooltip` hover with a `--dur-pop` opacity fade; neighbours open instantly; close instantly. |
| Debugger paused line, step over/into | Highlight and jump instantly; no scroll animation or fade. |
| Extension install progress | Determinate bar moves linear with real progress; spinner (`--dur-spin`) only when size is unknown. |
| Streaming agent text | Text appears as it arrives; no per-token fade; a steady (non-blinking) caret at the end. |
| Undo toast | In `--dur-toast`, out 150ms; timer pauses on hover and while the window is in the background; auto-dismiss after about 6s. |
