---
name: gpui-newline-comment-facts
description: Editor newline comment hook facts (input.rs comment_delimiter_for_newline), test traps, pre-existing timeouts
metadata:
  type: reference
---
- Hook: `zenith_line_comment_ends_here` called inside `comment_delimiter_for_newline` (crates/editor/src/input.rs), fork sha aada8a2a3f. Mid-text Enter gives `// ` + existing leading space (`//  bar`).
- Doc-comment tests need `documentation_comment` + tree-sitter rust + `.with_override_query("[(line_comment)(block_comment)] @comment.inclusive")`; plain block_comment config does not continue.
- Trailing whitespace after cursor is kept without a grammar, trimmed with tree-sitter.
- `cargo nextest -p editor` has 3 hook-independent 60s TIMEOUTs here: test_document_colors, test_completion_without_text_edit, test_random_columnar_selections (also test_collapse_tabs_random sometimes).
- zsh: `${PIPESTATUS[0]}` is empty; use `cmd > file; echo rc=$?`. A concurrent agent may edit plan 02 / other files; stage plan docs via git hash-object + update-index.
