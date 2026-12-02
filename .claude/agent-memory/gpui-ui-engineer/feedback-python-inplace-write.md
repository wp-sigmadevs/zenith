---
name: feedback-python-inplace-write
description: Never write `open(p,"w").write(f(open(p).read()))` in a python edit script - the "w" open truncates before the read; it emptied crates/workspace/src/dock.rs (2026-12-02)
metadata:
  type: feedback
---

Read the file into a variable first, then open for write: `s = open(p).read(); s = f(s); open(p, "w").write(s)`.

**Why:** an edit script that wrote `open(p, "w").write(apply(open(p).read()))` truncated `dock.rs` to 0 bytes when the first `assert` failed. That file held someone else's uncommitted rustfmt-only hunks (not restorable from git), and the classifier then denied rebuilding it from `HEAD`.

**How to apply:** any scripted edit of a file with uncommitted changes that are not mine: copy the file to the scratchpad first, run the edit on a scratchpad copy, and move it back only when the asserts pass. Do not make a script that can fail halfway write the real path.
