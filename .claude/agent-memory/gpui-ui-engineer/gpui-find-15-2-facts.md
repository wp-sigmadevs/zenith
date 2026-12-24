---
name: gpui-find-15-2-facts
description: Verified facts from UI-15 15.2 (Find scope menu, libraries, changed files) at a8f9e9c978 - git status APIs, no log dep, cycle-order trap, FakeFs git test recipe
metadata:
  type: project
---

- Changed files: `project.repositories(cx).values()` -> `repo.read(cx).cached_status()` (`StatusEntry{repo_path,status}`) -> `repo.repo_path_to_project_path(&repo_path, cx)` (`project/src/git_store.rs:7121,7133`); `status.has_changes()` / `is_deleted()` are inherent, so no `git` dep needed. `Project::open_buffer(path, cx) -> Task<Result<Entity<Buffer>>>` (`project.rs:3362`). `futures` is dev-dep only: await the opened tasks in a loop, not `join_all`. `log` is NOT a zenith_search dep.
- Test recipe: FakeFs tree with `".git": {}`, `fs.set_head_and_index_for_repo(path!("/root/.git").as_ref(), &[("a.php","old\n"),("b.php","needle\n")])` BEFORE `Project::test`, then `cx.run_until_parked()`; modified + untracked files both show in `cached_status`. `.gitignore` `vendor/` is honoured by FakeFs without a `.git`.
- `SearchQuery::text/regex` 4th arg is `include_ignored` (Libraries scope); `buffers: Some(vec)` restricts to that set.
- `ContextMenu` entry end slot is icon-only: counts go in the label. `ContextMenuEntry::new(..).toggleable(IconPosition::Start, on).handler(..).documentation_aside(DocumentationSide::Left, |_| ..)` + `menu.item(entry)` gives a checked entry with a side note. Menu keyboard driving in tests still does not work (see mask-history facts): test `scope_counts` directly.
- Plan said ALL = Project, Libraries, Module, OpenFiles, Changed, Directory and the cycle follows it, but existing `test_find_in_files_scope_tabs_set_the_include_globs` needs OpenFiles -> Project on cycle. Fix: separate `Scope::CYCLE` (Open Files last).
- Module is in the cycle in tests even with no active file (`module_root` is Some for a single worktree).
