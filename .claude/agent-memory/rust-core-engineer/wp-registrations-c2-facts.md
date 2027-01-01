---
name: wp-registrations-c2-facts
description: WordPress panel C2 (REST routes): where the parser and storage are, design rules, and hostile-input traps found (2027-01-01)
metadata:
  type: project
---

Plan: `project-docs/plan/ui/feedback/2027-01-01-wordpress-tabs-plan.md`. C2 built on `ui/boards-batch-1` from 711b39bb94.

- Parser `zenith_wordpress/src/registrations.rs`; `WordPressIndex::insert_file(.., Option<FileExtras>)` (`None` = half-typed, keep last); routes share the 500,000 cap (`hook_count`).
- `Lexed::up_to(src, max_line_bytes, max_tokens)` sets `cut`; `Lexed::new` is unchanged for Laravel.
- A cut file always has open brackets: check `cut` before `unpaired`.
- WP facts (developer.wordpress.org, 2027-01-01): default methods `GET`; `isset($args['callback'])` = one endpoint, else numeric keys; methods split by comma, trimmed, upper-cased; EDITABLE = `POST, PUT, PATCH`.

**Traps:** looking a name up in a HashMap costs its length, so a step limit alone does not bound a 1 MiB constant name; cap name length. Class names need `MAX_CLASS_NAME_BYTES` before they are cloned per callback.

Review round 2 (2027-01-02): the rule is "wrong is worse than unknown". Never read a shown name from source text (read tokens, whole range only); WP skips an `empty()` `permission_callback`; replaceable classes are worked out by number, once (a per-lookup name hash was the same huge-name trap again).

Round 3: traits hide every `$this->x`; a sabotage that stays green usually means the test value is unknown for another reason (a number, a same-named key). Open: `$other->$name = …` from outside is not seen.

**How to apply:** C3 (block.json) and C4 (enqueue) add fields to `FileExtras` and must add them to the cap count, `remove_file`, `forget` and the early pre-check in `scan`.
