---
name: gpui-shrink-dialog-facts
description: Verified facts from settings-sync SG-2 shrink dialog - fixtures for held/shrinking conflicts, sed -i trap with && chain, tab_index tie mutant, Not now reuses cancel_focus (zenith_settings_sync 56.6e-3c-2)
metadata:
  type: reference
---

Fork branch ui/00-design-tokens, uncommitted at write time.

- Held fixture: Spec `(settings.json, {"a":9}, Some({"a":1,"b":2,"c":3,"d":4}), same remote text as base)` gives `Conflict{keys:[],mergeable:false,shrink:held:true removed 3 changed 1 total 4}`. Normal-with-shrink: remote `{"a":10,"b":2,..}` with the same base (mergeable, held:false). A shrink-free earlier file for batch tests: keymap `[{"bindings":{"cmd-k":"editor::Fold"}}]` vs `...UnfoldLines`, base `[]` (path order puts keymap.json before settings.json).
- Not now reuses `cancel_focus` (Back uses it in merge mode, never at once); `landing()` in dialog.rs picks it via `shrinks()`; `after_file` now focuses through `landing`.
- Tab-index shift for Not now is an equivalent mutant (tied index falls back to render order); no test can see it.
- Existing literal-note test pins `NOTE_LOCAL_GONE`; extra notes go in separate paragraphs (`recreated_note`), not in `note()`.
- BSD sed: `sed -i 's/..//' file` fails without '' and, behind `&&`, silently skips the rest of the command (a heredoc append never ran; 93 old tests "passed"). Use python3 for edits; check the new test count in the nextest summary.
- Sabotage: `nextest run --no-fail-fast -E '<new tests only>'`; fail-fast otherwise stops on an unrelated early test.
