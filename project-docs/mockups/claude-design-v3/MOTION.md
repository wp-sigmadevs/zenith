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
